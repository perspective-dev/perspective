// ┏━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┓
// ┃ ██████ ██████ ██████       █      █      █      █      █ █▄  ▀███ █       ┃
// ┃ ▄▄▄▄▄█ █▄▄▄▄▄ ▄▄▄▄▄█  ▀▀▀▀▀█▀▀▀▀▀ █ ▀▀▀▀▀█ ████████▌▐███ ███▄  ▀█ █ ▀▀▀▀▀ ┃
// ┃ █▀▀▀▀▀ █▀▀▀▀▀ █▀██▀▀ ▄▄▄▄▄ █ ▄▄▄▄▄█ ▄▄▄▄▄█ ████████▌▐███ █████▄   █ ▄▄▄▄▄ ┃
// ┃ █      ██████ █  ▀█▄       █ ██████      █      ███▌▐███ ███████▄ █       ┃
// ┣━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┫
// ┃ Copyright (c) 2017, the Perspective Authors.                              ┃
// ┃ ╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌ ┃
// ┃ This file is part of the Perspective library, distributed under the terms ┃
// ┃ of the [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0). ┃
// ┗━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━┛
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use futures::FutureExt;
use perspective_ui::event::Event;
use perspective_ui::{
    Memo, Observer, ReducerCx, Scope, Store, Value, after_commit, batch, flush_sync, flushed,
};

#[derive(Store, Clone, Default)]
struct Model {
    count: u32,
    label: String,
}

enum Action {
    Increment,
    Rename(String),
}

type Log = Rc<RefCell<Vec<String>>>;

fn log() -> Log {
    Rc::default()
}

fn push(log: &Log, entry: impl Into<String>) {
    log.borrow_mut().push(entry.into());
}

#[test]
fn a_memo_recomputes_only_when_a_dependency_changes() {
    let model: Store<Model> = Store::default();
    let runs = Rc::new(Cell::new(0));
    let memo = Memo::new({
        let model = model.clone();
        let runs = runs.clone();
        move || {
            runs.set(runs.get() + 1);
            model.count() % 2 == 0
        }
    });

    assert!(memo.get());
    assert_eq!(runs.get(), 1);
    model.set_label("a".to_owned());
    flush_sync();
    assert_eq!(runs.get(), 1);
    model.set_count(1);
    assert!(!memo.get());
    assert_eq!(runs.get(), 2);
    flush_sync();
    assert_eq!(runs.get(), 2);
}

#[test]
fn a_memo_reports_a_change_only_when_its_result_differs() {
    let model: Store<Model> = Store::default();
    let memo = Memo::new({
        let model = model.clone();
        move || model.count() / 10
    });

    let seen = Rc::new(RefCell::new(Vec::new()));
    let _observer = Observer::effect({
        let memo = memo.clone();
        let seen = seen.clone();
        move || seen.borrow_mut().push(memo.get())
    });

    model.set_count(5);
    flush_sync();
    model.set_count(12);
    flush_sync();
    assert_eq!(*seen.borrow(), [0, 1]);
}

#[test]
fn a_memo_of_a_memo_is_never_read_stale() {
    let model: Store<Model> = Store::default();
    let double = Memo::new({
        let model = model.clone();
        move || model.count() * 2
    });

    let plus_one = Memo::new({
        let double = double.clone();
        move || double.get() + 1
    });

    model.set_count(3);
    assert_eq!(plus_one.get(), 7);
    batch(|| {
        model.set_count(4);
        assert_eq!(plus_one.get(), 9);
    });
}

#[test]
fn a_notifier_which_reads_a_memo_hears_its_change() {
    let model: Store<Model> = Store::default();
    let memo = Memo::new({
        let model = model.clone();
        move || model.count() > 0
    });

    let changes = Rc::new(Cell::new(0));
    let notifier = Observer::notifier({
        let changes = changes.clone();
        move || changes.set(changes.get() + 1)
    });

    notifier.track(|| memo.get());
    model.set_count(1);
    flush_sync();
    assert_eq!(changes.get(), 1);
    model.set_count(2);
    flush_sync();
    assert_eq!(changes.get(), 1);
}

#[test]
fn a_flush_runs_memos_then_effects_then_after_commit() {
    let model: Store<Model> = Store::default();
    let order = log();
    let _effect = Observer::effect({
        let model = model.clone();
        let order = order.clone();
        move || {
            model.count();
            push(&order, "effect");
        }
    });

    let memo = Memo::new({
        let model = model.clone();
        let order = order.clone();
        move || {
            push(&order, "memo");
            model.count()
        }
    });

    order.borrow_mut().clear();
    after_commit({
        let order = order.clone();
        move || push(&order, "after_commit")
    });

    model.set_count(1);
    flush_sync();
    assert_eq!(*order.borrow(), ["memo", "effect", "after_commit"]);
    assert_eq!(memo.get(), 1);
}

#[test]
fn effects_run_parent_before_child_in_sibling_order() {
    let model: Store<Model> = Store::default();
    let order = log();
    let root = Scope::new();
    let first = root.child();
    let second = root.child();
    let grandchild = first.child();
    let watch = |scope: &Scope, name: &'static str| {
        let model = model.clone();
        let order = order.clone();
        scope.effect(move || {
            model.count();
            push(&order, name);
        });
    };

    watch(&grandchild, "grandchild");
    watch(&second, "second");
    watch(&first, "first");
    watch(&root, "root");
    order.borrow_mut().clear();
    model.set_count(1);
    flush_sync();
    assert_eq!(*order.borrow(), ["root", "first", "grandchild", "second"]);
}

#[test]
fn a_swap_in_after_commit_runs_a_following_flush() {
    let model: Store<Model> = Store::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let _effect = Observer::effect({
        let model = model.clone();
        let seen = seen.clone();
        move || seen.borrow_mut().push(model.count())
    });

    after_commit({
        let model = model.clone();
        move || model.set_count(2)
    });

    model.set_count(1);
    flush_sync();
    assert_eq!(*seen.borrow(), [0, 1, 2]);
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "binding phase")]
fn a_swap_in_the_binding_phase_panics() {
    let model: Store<Model> = Store::default();
    let _effect = Observer::effect({
        let model = model.clone();
        move || {
            if model.count() == 1 {
                model.set_label("a".to_owned());
            }
        }
    });

    model.set_count(1);
    flush_sync();
}

#[test]
fn flushed_resolves_after_the_next_flush() {
    let model: Store<Model> = Store::default();
    let mut waiter = Box::pin(flushed());
    assert!(waiter.as_mut().now_or_never().is_none());
    model.set_count(1);
    flush_sync();
    assert!(waiter.as_mut().now_or_never().is_some());
}

#[test]
fn a_released_scope_stops_its_effects_and_runs_its_cleanups() {
    let model: Store<Model> = Store::default();
    let order = log();
    let root = Scope::new();
    let child = root.child();
    child.effect({
        let model = model.clone();
        let order = order.clone();
        move || {
            model.count();
            push(&order, "effect");
        }
    });

    child.on_cleanup({
        let order = order.clone();
        move || push(&order, "first")
    });

    child.on_cleanup({
        let order = order.clone();
        move || push(&order, "second")
    });

    root.on_cleanup({
        let order = order.clone();
        move || push(&order, "root")
    });

    drop(root);
    model.set_count(1);
    flush_sync();
    assert_eq!(*order.borrow(), ["effect", "second", "first", "root"]);
    drop(child);
    assert_eq!(order.borrow().len(), 4);
}

#[test]
fn an_effect_queued_before_its_scope_is_released_does_not_run() {
    let model: Store<Model> = Store::default();
    let runs = Rc::new(Cell::new(0));
    let scope = Scope::new();
    scope.effect({
        let model = model.clone();
        let runs = runs.clone();
        move || {
            model.count();
            runs.set(runs.get() + 1);
        }
    });

    batch(|| {
        model.set_count(1);
        drop(scope);
    });

    assert_eq!(runs.get(), 1);
}

#[test]
fn an_action_sent_after_a_reducers_own_commit_is_applied() {
    let scope = Scope::new();
    let reduce = |model: &Model, action, _: &ReducerCx<Action>| match action {
        Action::Increment => Model {
            count: model.count + 1,
            ..model.clone()
        },
        Action::Rename(label) => Model {
            label,
            ..model.clone()
        },
    };

    let (model, dispatch) = scope.reducer(Model::default(), reduce);
    scope.effect({
        let model = model.clone();
        let dispatch = dispatch.clone();
        move || {
            if model.count() == 1 {
                let dispatch = dispatch.clone();
                after_commit(move || dispatch.send(Action::Rename("a".to_owned())));
            }
        }
    });

    dispatch.send(Action::Increment);
    assert_eq!(model.label(), "a");
}

#[test]
fn a_reducer_applies_actions_in_order_as_one_commit() {
    let scope = Scope::new();
    let reduce = |model: &Model, action, _: &ReducerCx<Action>| match action {
        Action::Increment => Model {
            count: model.count + 1,
            ..model.clone()
        },
        Action::Rename(label) => Model {
            label,
            ..model.clone()
        },
    };

    let (model, dispatch) = scope.reducer(Model::default(), reduce);
    let seen = Rc::new(RefCell::new(Vec::new()));
    scope.effect({
        let model = model.clone();
        let seen = seen.clone();
        move || seen.borrow_mut().push((model.count(), model.label()))
    });

    dispatch.send(Action::Increment);
    batch(|| {
        dispatch.send(Action::Increment);
        dispatch.send(Action::Rename("a".to_owned()));
    });

    let entry = |count: u32, label: &str| (count, label.to_owned());
    assert_eq!(*seen.borrow(), [entry(0, ""), entry(1, ""), entry(2, "a")]);
    drop(scope);
    dispatch.send(Action::Increment);
    assert_eq!(model.peek().count, 2);
}

#[test]
fn scope_state_is_a_tracked_value() {
    let scope = Scope::new();
    let open = scope.state(false);
    let seen = Rc::new(RefCell::new(Vec::new()));
    scope.effect({
        let open = open.clone();
        let seen = seen.clone();
        move || seen.borrow_mut().push(open.value())
    });

    open.set(true);
    open.set(true);
    flush_sync();
    assert_eq!(*seen.borrow(), [false, true]);
}

#[test]
fn a_scope_memo_stops_with_its_scope() {
    let scope = Scope::new();
    let count = Store::new(Value(1));
    let runs = Rc::new(Cell::new(0));
    let memo = scope.memo({
        let count = count.clone();
        let runs = runs.clone();
        move || {
            runs.set(runs.get() + 1);
            count.value() * 2
        }
    });

    assert_eq!(memo.get(), 2);
    drop(scope);
    count.set(2);
    flush_sync();
    assert_eq!(memo.get(), 2);
    assert_eq!(runs.get(), 1);
}

#[test]
fn event_listeners_run_in_order_until_unsubscribed() {
    let event: Event<u32> = Event::default();
    let order = log();
    let first = event.add_listener({
        let order = order.clone();
        move |x| push(&order, format!("first {x}"))
    });

    let _second = event.subscriber().add_listener({
        let order = order.clone();
        move |x| push(&order, format!("second {x}"))
    });

    event.emit(1);
    drop(first);
    event.emit(2);
    assert_eq!(*order.borrow(), ["first 1", "second 1", "second 2"]);
}

#[test]
fn an_event_listener_may_change_the_listeners() {
    let event: Rc<Event<u32>> = Rc::default();
    let order = log();
    let held = Rc::new(RefCell::new(Vec::new()));
    let later = Rc::new(RefCell::new(None));
    let first = event.add_listener({
        let event = event.clone();
        let order = order.clone();
        let held = held.clone();
        let later = later.clone();
        move |x| {
            push(&order, format!("first {x}"));
            later.borrow_mut().take();
            let order = order.clone();
            let added = event.add_listener(move |x| push(&order, format!("added {x}")));
            held.borrow_mut().push(added);
        }
    });

    *later.borrow_mut() = Some(event.add_listener({
        let order = order.clone();
        move |x| push(&order, format!("later {x}"))
    }));

    event.emit(1);
    drop(first);
    event.emit(2);
    assert_eq!(*order.borrow(), ["first 1", "added 2"]);
}

#[test]
fn event_next_resolves_with_the_next_value() {
    let event: Event<u32> = Event::default();
    let mut next = Box::pin(event.next());
    assert!(next.as_mut().now_or_never().is_none());
    event.emit(7);
    assert_eq!(next.as_mut().now_or_never(), Some(Ok(7)));
}
