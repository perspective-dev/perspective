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
use futures::channel::oneshot;
use perspective_ui::task::{
    Abort, Latest, Ledger, Locked, Queue, QueueKind, Tail, TaskCx, poll_tasks,
};
use perspective_ui::{ReducerCx, Scope, Store};

type Log = Rc<RefCell<Vec<String>>>;

fn log() -> Log {
    Rc::default()
}

fn push(log: &Log, entry: impl Into<String>) {
    log.borrow_mut().push(entry.into());
}

fn take(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

struct Trace(Log, &'static str);

impl Drop for Trace {
    fn drop(&mut self) {
        push(&self.0, format!("dropped:{}", self.1));
    }
}

#[derive(Clone, Default)]
struct Gates(Rc<RefCell<Vec<(String, oneshot::Sender<bool>)>>>);

impl Gates {
    fn wait(&self, name: &str) -> oneshot::Receiver<bool> {
        let (sender, receiver) = oneshot::channel();
        self.0.borrow_mut().push((name.to_owned(), sender));
        receiver
    }

    fn settle(&self, name: &str, ok: bool) {
        let at = self.0.borrow().iter().position(|x| x.0 == name);
        let (_, sender) = self.0.borrow_mut().remove(at.expect("no such gate"));
        let _ = sender.send(ok);
        poll_tasks();
    }

    fn open(&self, name: &str) {
        self.settle(name, true);
    }
}

#[test]
fn a_task_starts_after_the_segment_and_gives_its_output_to_on_done() {
    let scope = Scope::new();
    let log = log();
    let (sender, receiver) = oneshot::channel::<u32>();
    scope.spawn(
        Abort::Drop,
        {
            let log = log.clone();
            move |_| async move {
                push(&log, "start");
                receiver.await.unwrap_or_default()
            }
        },
        {
            let log = log.clone();
            move |out| push(&log, format!("done:{out}"))
        },
    );

    assert!(take(&log).is_empty());
    poll_tasks();
    assert_eq!(take(&log), ["start"]);
    sender.send(7).unwrap();
    assert!(take(&log).is_empty());
    poll_tasks();
    assert_eq!(take(&log), ["done:7"]);
}

#[test]
fn a_released_scope_drops_a_drop_task_where_it_waits() {
    let scope = Scope::new();
    let log = log();
    let (sender, receiver) = oneshot::channel::<u32>();
    scope.spawn(
        Abort::Drop,
        {
            let trace = Trace(log.clone(), "read");
            move |_| async move {
                let _trace = trace;
                receiver.await.unwrap_or_default()
            }
        },
        {
            let log = log.clone();
            move |out| push(&log, format!("done:{out}"))
        },
    );

    poll_tasks();
    drop(scope);
    assert_eq!(take(&log), ["dropped:read"]);
    assert!(sender.send(7).is_err());
    poll_tasks();
    assert!(take(&log).is_empty());
}

#[test]
fn a_released_scope_lets_a_checkpoint_task_finish_and_discards_its_output() {
    let scope = Scope::new();
    let log = log();
    let (sender, receiver) = oneshot::channel::<u32>();
    scope.spawn(
        Abort::AtCheckpoint,
        {
            let log = log.clone();
            move |cx: TaskCx| async move {
                push(&log, format!("made:{}", cx.is_live()));
                let out = receiver.await.unwrap_or_default();
                if !cx.is_live() {
                    push(&log, "cleaned");
                }

                out
            }
        },
        {
            let log = log.clone();
            move |out| push(&log, format!("done:{out}"))
        },
    );

    poll_tasks();
    drop(scope);
    assert_eq!(take(&log), ["made:true"]);
    sender.send(7).unwrap();
    poll_tasks();
    assert_eq!(take(&log), ["cleaned"]);
}

#[test]
fn on_done_is_dropped_with_the_scope_while_its_task_runs_on() {
    let scope = Scope::new();
    let held = Rc::new(());
    let (sender, receiver) = oneshot::channel::<()>();
    scope.spawn(
        Abort::AtCheckpoint,
        move |_| async move {
            let _ = receiver.await;
        },
        {
            let held = held.clone();
            move |()| drop(held)
        },
    );

    poll_tasks();
    assert_eq!(Rc::strong_count(&held), 2);
    drop(scope);
    assert_eq!(Rc::strong_count(&held), 1);
    sender.send(()).unwrap();
    poll_tasks();
}

#[test]
fn each_poll_of_a_task_is_one_commit() {
    let scope = Scope::new();
    let (a, b) = (scope.state(0_u32), scope.state(0_u32));
    let seen = log();
    scope.effect({
        let (a, b, seen) = (a.clone(), b.clone(), seen.clone());
        move || push(&seen, format!("{}:{}", a.value(), b.value()))
    });

    let (first, on_first) = oneshot::channel::<()>();
    let (second, on_second) = oneshot::channel::<()>();
    scope.spawn(
        Abort::Drop,
        {
            let (a, b) = (a.clone(), b.clone());
            move |_| async move {
                let _ = on_first.await;
                a.set(1);
                b.set(1);
                let _ = on_second.await;
                a.set(2);
            }
        },
        {
            let b = b.clone();
            move |()| b.set(2)
        },
    );

    poll_tasks();
    first.send(()).unwrap();
    poll_tasks();
    assert_eq!(take(&seen), ["0:0", "1:1"]);
    second.send(()).unwrap();
    poll_tasks();
    assert_eq!(take(&seen), ["2:2"]);
}

#[test]
fn a_task_which_releases_its_own_scope_is_dropped_after_its_poll() {
    let holder = Rc::new(RefCell::new(Some(Scope::new())));
    let log = log();
    let (sender, receiver) = oneshot::channel::<()>();
    let scope = holder.borrow_mut().take().unwrap();
    scope.spawn(
        Abort::Drop,
        {
            let holder = holder.clone();
            let trace = Trace(log.clone(), "self");
            let log = log.clone();
            move |_| async move {
                let _trace = trace;
                let scope = holder.borrow_mut().take();
                drop(scope);
                push(&log, "released");
                let _ = receiver.await;
            }
        },
        |()| (),
    );

    *holder.borrow_mut() = Some(scope);
    poll_tasks();
    assert_eq!(take(&log), ["released", "dropped:self"]);
    assert!(sender.send(()).is_err());
}

#[test]
fn a_task_of_a_scope_which_is_already_released_never_reaches_on_done() {
    let parent = Scope::new();
    let child = parent.child();
    let log = log();
    drop(parent);
    child.spawn(
        Abort::AtCheckpoint,
        {
            let log = log.clone();
            move |cx: TaskCx| async move { push(&log, format!("checkpoint:{}", cx.is_live())) }
        },
        {
            let log = log.clone();
            move |()| push(&log, "done")
        },
    );

    child.spawn(
        Abort::Drop,
        {
            let log = log.clone();
            move |_| async move { push(&log, "drop") }
        },
        {
            let log = log.clone();
            move |()| push(&log, "done")
        },
    );

    poll_tasks();
    assert_eq!(take(&log), ["checkpoint:false"]);
}

#[derive(Store, Clone, Default)]
struct Model {
    count: u32,
    label: String,
}

enum Action {
    Load,
    Loaded(u32),
    Twice,
}

#[test]
fn a_reducer_can_send_an_action_and_spawn_a_task() {
    let scope = Scope::new();
    let (sender, receiver) = oneshot::channel::<u32>();
    let receiver = RefCell::new(Some(receiver));
    let reduce = move |model: &Model, action, cx: &ReducerCx<Action>| match action {
        Action::Load => {
            let receiver = receiver.borrow_mut().take();
            cx.spawn(
                Abort::Drop,
                |_| async move {
                    match receiver {
                        Some(receiver) => receiver.await.unwrap_or_default(),
                        None => 0,
                    }
                },
                Action::Loaded,
            );

            Model {
                label: "loading".to_owned(),
                ..model.clone()
            }
        },
        Action::Loaded(count) => Model {
            count,
            label: "loaded".to_owned(),
        },
        Action::Twice => {
            cx.send(Action::Loaded(1));
            cx.send(Action::Loaded(2));
            Model {
                label: "twice".to_owned(),
                ..model.clone()
            }
        },
    };

    let (model, dispatch) = scope.reducer(Model::default(), reduce);
    let seen = Rc::new(RefCell::new(Vec::new()));
    scope.effect({
        let (model, seen) = (model.clone(), seen.clone());
        move || seen.borrow_mut().push((model.count(), model.label()))
    });

    dispatch.send(Action::Load);
    poll_tasks();
    sender.send(5).unwrap();
    poll_tasks();
    dispatch.send(Action::Twice);
    let entry = |count: u32, label: &str| (count, label.to_owned());
    let expected = [
        entry(0, ""),
        entry(0, "loading"),
        entry(5, "loaded"),
        entry(2, "loaded"),
    ];

    assert_eq!(*seen.borrow(), expected);
}

#[test]
fn a_ledger_counts_its_guards_and_emits_the_count_on_each_change() {
    let ledger = Ledger::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let _subscription = ledger.changed().add_listener({
        let seen = seen.clone();
        move |count| seen.borrow_mut().push(count)
    });

    assert!(ledger.is_empty());
    let first = ledger.guard();
    let second = ledger.guard();
    assert_eq!(ledger.count(), 2);
    drop(first);
    drop(second);
    assert!(ledger.is_empty());
    assert_eq!(*seen.borrow(), [1, 2, 1, 0]);
}

#[test]
fn settle_resolves_once_nothing_is_in_flight() {
    let scope = Scope::new();
    let ledger = Ledger::default();
    let log = log();
    let wait = |name: &'static str| {
        let (ledger, log) = (ledger.clone(), log.clone());
        scope.spawn(
            Abort::Drop,
            move |_| async move { ledger.settle().await },
            move |()| push(&log, name),
        );

        poll_tasks();
    };

    wait("empty");
    assert_eq!(take(&log), ["empty"]);
    let first = ledger.guard();
    let second = ledger.guard();
    wait("busy");
    drop(first);
    poll_tasks();
    assert!(take(&log).is_empty());
    drop(second);
    poll_tasks();
    assert_eq!(take(&log), ["busy"]);
}

struct Write {
    name: &'static str,
    keys: u8,
    joins: bool,
}

impl QueueKind for Write {
    type Error = String;

    fn covers(&self, earlier: &Self) -> bool {
        earlier.keys & !self.keys == 0
    }

    fn merge(&self, later: &Self) -> bool {
        self.joins && later.joins
    }
}

struct Bench {
    owner: Option<Scope>,
    watch: Scope,
    queue: Queue<Write>,
    gates: Gates,
    log: Log,
}

impl Bench {
    fn new() -> Self {
        let owner = Scope::new();
        let queue = Queue::new(&owner);
        Self {
            owner: Some(owner),
            watch: Scope::new(),
            queue,
            gates: Gates::default(),
            log: log(),
        }
    }

    fn submit(&self, kind: Write, has_tail: bool) {
        let name = kind.name;
        let (gates, log) = (self.gates.clone(), self.log.clone());
        let ticket = self.queue.push(kind, move |cx| async move {
            push(&log, format!("start:{name}"));
            let ok = gates.wait(name).await.unwrap_or_default();
            push(&log, format!("end:{name}:{}", cx.is_live()));
            if !ok {
                return Err(format!("failed:{name}"));
            }

            let tail = has_tail.then(|| -> Tail<String> {
                let wait = gates.wait("tail");
                async move {
                    let _ = wait.await;
                    Ok(())
                }
                .boxed_local()
            });

            Ok(tail)
        });

        let log = self.log.clone();
        self.watch.spawn(
            Abort::Drop,
            move |_| ticket.settle(),
            move |settled| push(&log, format!("ticket:{name}:{settled:?}")),
        );

        poll_tasks();
    }

    fn push(&self, name: &'static str, keys: u8) {
        let kind = Write {
            name,
            keys,
            joins: false,
        };

        self.submit(kind, false);
    }

    fn watch_idle(&self) {
        let (queue, log) = (self.queue.clone(), self.log.clone());
        self.watch.spawn(
            Abort::Drop,
            move |_| async move { queue.idle().await },
            move |()| push(&log, "idle"),
        );

        poll_tasks();
    }

    fn take(&self) -> Vec<String> {
        take(&self.log)
    }
}

#[test]
fn operations_run_one_at_a_time_in_the_order_submitted() {
    let bench = Bench::new();
    bench.push("a", 1);
    bench.push("b", 2);
    assert_eq!(bench.take(), ["start:a"]);
    bench.gates.open("a");
    assert_eq!(bench.take(), ["end:a:true", "start:b", "ticket:a:Done"]);
    bench.gates.open("b");
    assert_eq!(bench.take(), ["end:b:true", "ticket:b:Done"]);
}

#[test]
fn a_covered_operation_never_starts_and_settles_with_the_one_which_covered_it() {
    let bench = Bench::new();
    bench.push("a", 1);
    bench.push("b", 2);
    bench.push("c", 2 | 4);
    assert_eq!(bench.take(), ["start:a"]);
    bench.gates.open("a");
    assert_eq!(bench.take(), ["end:a:true", "start:c", "ticket:a:Done"]);
    bench.gates.open("c");
    assert_eq!(bench.take(), [
        "end:c:true",
        "ticket:b:Done",
        "ticket:c:Done"
    ]);
}

#[test]
fn a_failed_step_fails_its_ticket_and_each_ticket_it_covered() {
    let bench = Bench::new();
    bench.push("a", 1);
    bench.push("b", 2);
    bench.push("c", 2 | 4);
    bench.gates.open("a");
    bench.take();
    bench.gates.settle("c", false);
    let failed = "Failed(\"failed:c\")";
    assert_eq!(bench.take(), [
        "end:c:true".to_owned(),
        format!("ticket:b:{failed}"),
        format!("ticket:c:{failed}"),
    ]);

    bench.push("d", 1);
    assert_eq!(bench.take(), ["start:d"]);
}

#[test]
fn a_waiting_operation_can_take_a_later_one_into_itself() {
    let bench = Bench::new();
    let joining = |name, keys| Write {
        name,
        keys,
        joins: true,
    };

    bench.push("a", 1);
    bench.submit(joining("j", 2), false);
    bench.submit(joining("k", 4), false);
    bench.gates.open("a");
    assert_eq!(bench.take(), [
        "start:a",
        "end:a:true",
        "start:j",
        "ticket:a:Done"
    ]);

    bench.gates.open("j");
    assert_eq!(bench.take(), [
        "end:j:true",
        "ticket:j:Done",
        "ticket:k:Done"
    ]);
}

#[test]
fn a_ticket_waits_for_the_tail_while_the_next_operation_starts() {
    let bench = Bench::new();
    let kind = Write {
        name: "a",
        keys: 1,
        joins: false,
    };

    bench.submit(kind, true);
    bench.push("b", 2);
    bench.gates.open("a");
    assert_eq!(bench.take(), ["start:a", "end:a:true", "start:b"]);
    bench.gates.open("tail");
    assert_eq!(bench.take(), ["ticket:a:Done"]);
}

#[test]
fn a_running_step_sees_a_later_operation_which_covers_it() {
    let bench = Bench::new();
    bench.push("a", 1);
    assert!(bench.queue.any(|x| x.name == "a"));
    bench.push("b", 1 | 2);
    assert!(bench.queue.any(|x| x.name == "b"));
    bench.gates.open("a");
    assert_eq!(bench.take(), [
        "start:a",
        "end:a:false",
        "start:b",
        "ticket:a:Done"
    ]);

    assert!(!bench.queue.any(|x| x.name == "a"));
    bench.gates.open("b");
    assert!(!bench.queue.any(|_| true));
}

#[test]
fn a_released_owner_cancels_what_has_not_started() {
    let mut bench = Bench::new();
    bench.push("a", 1);
    bench.push("b", 2);
    bench.owner = None;
    poll_tasks();
    assert_eq!(bench.take(), ["start:a", "ticket:b:Cancelled"]);
    bench.gates.open("a");
    assert_eq!(bench.take(), ["end:a:false", "ticket:a:Done"]);
    bench.push("c", 1);
    assert_eq!(bench.take(), ["ticket:c:Cancelled"]);
}

#[test]
fn idle_resolves_once_every_ticket_has_settled() {
    let bench = Bench::new();
    bench.watch_idle();
    assert_eq!(bench.take(), ["idle"]);
    let kind = Write {
        name: "a",
        keys: 1,
        joins: false,
    };

    bench.submit(kind, true);
    bench.push("b", 2);
    bench.watch_idle();
    bench.gates.open("a");
    bench.gates.open("b");
    assert_eq!(bench.take(), [
        "start:a",
        "end:a:true",
        "start:b",
        "end:b:true",
        "ticket:b:Done"
    ]);

    bench.gates.open("tail");
    assert_eq!(bench.take(), ["ticket:a:Done", "idle"]);
}

struct Burst {
    scope: Scope,
    latest: Latest,
    gates: Gates,
    log: Log,
    running: Rc<Cell<u32>>,
    most: Rc<Cell<u32>>,
}

impl Burst {
    fn new() -> Self {
        Self {
            scope: Scope::new(),
            latest: Latest::new(),
            gates: Gates::default(),
            log: log(),
            running: Rc::default(),
            most: Rc::default(),
        }
    }

    fn section(&self, name: &'static str) -> impl Future<Output = Result<u32, String>> + 'static {
        let (gates, log) = (self.gates.clone(), self.log.clone());
        let (running, most) = (self.running.clone(), self.most.clone());
        async move {
            running.set(running.get() + 1);
            most.set(most.get().max(running.get()));
            push(&log, format!("start:{name}"));
            let ok = gates.wait(name).await.unwrap_or_default();
            running.set(running.get() - 1);
            if ok {
                Ok(1)
            } else {
                Err(format!("failed:{name}"))
            }
        }
    }

    fn call_in(&self, scope: &Scope, latest: &Latest, name: &'static str) {
        let (latest, section, log) = (latest.clone(), self.section(name), self.log.clone());
        scope.spawn(
            Abort::Drop,
            move |_| async move { latest.run(|_: Locked| section).await },
            move |out| push(&log, format!("settled:{name}:{out:?}")),
        );

        poll_tasks();
    }

    fn call(&self, name: &'static str) {
        self.call_in(&self.scope, &self.latest, name);
    }

    fn lock(&self, name: &'static str) {
        let (latest, section, log) = (self.latest.clone(), self.section(name), self.log.clone());
        self.scope.spawn(
            Abort::Drop,
            move |_| async move { latest.lock(|_: Locked| section).await },
            move |out| push(&log, format!("unlocked:{name}:{out:?}")),
        );

        poll_tasks();
    }

    fn take(&self) -> Vec<String> {
        take(&self.log)
    }
}

#[test]
fn a_burst_of_callers_makes_two_runs_and_every_caller_settles() {
    let burst = Burst::new();
    for name in ["a", "b", "c", "d"] {
        burst.call(name);
    }

    assert_eq!(burst.take(), ["start:a"]);
    burst.gates.open("a");
    assert_eq!(burst.take(), ["settled:a:Ok(1)", "start:b"]);
    burst.gates.open("b");
    assert_eq!(burst.take(), [
        "settled:b:Ok(1)",
        "settled:c:Ok(0)",
        "settled:d:Ok(0)"
    ]);

    assert_eq!(burst.most.get(), 1);
    assert!(!burst.latest.is_held());
}

#[test]
fn a_caller_which_arrives_during_the_second_run_waits_for_a_third() {
    let burst = Burst::new();
    burst.call("a");
    burst.call("b");
    burst.gates.open("a");
    burst.call("c");
    burst.call("d");
    assert_eq!(burst.take(), ["start:a", "settled:a:Ok(1)", "start:b"]);
    burst.gates.open("b");
    assert_eq!(burst.take(), ["settled:b:Ok(1)", "start:c"]);
    burst.gates.open("c");
    assert_eq!(burst.take(), ["settled:c:Ok(1)", "settled:d:Ok(0)"]);
    assert_eq!(burst.most.get(), 1);
}

#[test]
fn a_failed_run_fails_its_own_caller_and_releases_those_which_waited_for_it() {
    let burst = Burst::new();
    for name in ["a", "b", "c"] {
        burst.call(name);
    }

    burst.gates.open("a");
    burst.take();
    burst.gates.settle("b", false);
    assert_eq!(burst.take(), [
        "settled:b:Err(\"failed:b\")",
        "settled:c:Ok(0)"
    ]);

    burst.call("d");
    assert_eq!(burst.take(), ["start:d"]);
}

#[test]
fn a_run_which_is_dropped_frees_its_place_and_releases_those_which_waited_for_it() {
    let burst = Burst::new();
    let parked = Scope::new();
    burst.call("a");
    burst.call_in(&parked, &burst.latest, "b");
    burst.call("c");
    drop(parked);
    poll_tasks();
    assert_eq!(burst.take(), ["start:a", "settled:c:Ok(0)"]);
    burst.call("d");
    burst.gates.open("a");
    assert_eq!(burst.take(), ["settled:a:Ok(1)", "start:d"]);
}

#[test]
fn a_run_which_is_dropped_while_it_runs_passes_the_lock_on() {
    let burst = Burst::new();
    let running = Scope::new();
    burst.call_in(&running, &burst.latest, "a");
    burst.call("b");
    burst.call("c");
    assert!(burst.latest.is_held());
    drop(running);
    poll_tasks();
    assert_eq!(burst.take(), ["start:a", "start:b"]);
    burst.gates.open("b");
    assert_eq!(burst.take(), ["settled:b:Ok(1)", "settled:c:Ok(0)"]);
    assert!(!burst.latest.is_held());
}

#[test]
fn slots_exclude_each_other_and_share_runs_only_among_their_own_callers() {
    let burst = Burst::new();
    let other = burst.latest.slot();
    burst.call("a");
    burst.call("b");
    burst.call_in(&burst.scope, &other, "x");
    burst.call_in(&burst.scope, &other, "y");
    burst.call("c");
    assert_eq!(burst.take(), ["start:a"]);
    burst.gates.open("a");
    assert_eq!(burst.take(), ["settled:a:Ok(1)", "start:b"]);
    burst.gates.open("b");
    assert_eq!(burst.take(), [
        "settled:b:Ok(1)",
        "start:x",
        "settled:c:Ok(0)"
    ]);

    burst.gates.open("x");
    assert_eq!(burst.take(), ["settled:x:Ok(1)", "settled:y:Ok(0)"]);
    assert_eq!(burst.most.get(), 1);
}

#[test]
fn a_plain_lock_waits_its_turn_and_shares_no_run() {
    let burst = Burst::new();
    burst.call("a");
    burst.lock("p");
    burst.lock("q");
    assert_eq!(burst.take(), ["start:a"]);
    burst.gates.open("a");
    assert_eq!(burst.take(), ["settled:a:Ok(1)", "start:p"]);
    burst.gates.open("p");
    assert_eq!(burst.take(), ["unlocked:p:Ok(1)", "start:q"]);
    burst.gates.open("q");
    assert_eq!(burst.take(), ["unlocked:q:Ok(1)"]);
    assert_eq!(burst.most.get(), 1);
}

struct Guard(u32);

impl From<Locked> for Guard {
    fn from(_: Locked) -> Self {
        Guard(3)
    }
}

fn guarded(guard: &Guard) -> u32 {
    guard.0
}

#[test]
fn a_witness_of_the_callers_own_type_is_made_inside_the_lock() {
    let scope = Scope::new();
    let latest = Latest::<Guard>::new();
    let seen = Rc::new(Cell::new(0));
    scope.spawn(
        Abort::Drop,
        move |_| async move { latest.lock(|guard| async move { guarded(&guard) }).await },
        {
            let seen = seen.clone();
            move |out| seen.set(out)
        },
    );

    poll_tasks();
    assert_eq!(seen.get(), 3);
}
