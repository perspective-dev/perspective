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

use perspective_ui::{Observer, Store, batch, flush_sync, untracked};

#[derive(Store, Clone, Default)]
struct Session {
    config: Rc<Vec<String>>,
    title: Option<String>,
    error: Option<String>,
    stats: Option<u32>,
    metadata: Rc<Vec<u32>>,
}

#[derive(Store, Clone, Default)]
struct Renderer {
    plugin: Option<String>,
    theme: Option<String>,
}

fn counter() -> (Rc<Cell<u32>>, Rc<Cell<u32>>) {
    let count = Rc::new(Cell::new(0));
    (count.clone(), count)
}

#[test]
fn f1_swap_of_one_field_runs_one_observer() {
    let session: Store<Session> = Store::default();
    let (config, config_count) = counter();
    let (title, title_count) = counter();
    let (error, error_count) = counter();
    let (stats, stats_count) = counter();
    let (metadata, metadata_count) = counter();
    let _observers = [
        Observer::effect({
            let session = session.clone();
            move || {
                session.config();
                config.set(config.get() + 1);
            }
        }),
        Observer::effect({
            let session = session.clone();
            move || {
                session.title();
                title.set(title.get() + 1);
            }
        }),
        Observer::effect({
            let session = session.clone();
            move || {
                session.error();
                error.set(error.get() + 1);
            }
        }),
        Observer::effect({
            let session = session.clone();
            move || {
                session.stats();
                stats.set(stats.get() + 1);
            }
        }),
        Observer::effect({
            let session = session.clone();
            move || {
                session.metadata();
                metadata.set(metadata.get() + 1);
            }
        }),
    ];

    let counts = || {
        [
            config_count.get(),
            title_count.get(),
            error_count.get(),
            stats_count.get(),
            metadata_count.get(),
        ]
    };

    assert_eq!(counts(), [1, 1, 1, 1, 1]);
    session.set_stats(Some(1));
    flush_sync();
    assert_eq!(counts(), [1, 1, 1, 2, 1]);
    session.set_title(Some("a".to_owned()));
    flush_sync();
    assert_eq!(counts(), [1, 2, 1, 2, 1]);
    session.swap(Session {
        error: Some("failed".to_owned()),
        stats: Some(2),
        ..(*session.peek()).clone()
    });

    flush_sync();
    assert_eq!(counts(), [1, 2, 2, 3, 1]);
}

#[test]
fn swap_of_an_equal_value_runs_no_observer() {
    let session: Store<Session> = Store::default();
    let (runs, count) = counter();
    let _observer = Observer::effect({
        let session = session.clone();
        move || {
            session.get();
            runs.set(runs.get() + 1);
        }
    });

    session.swap((*session.peek()).clone());
    session.set_title(None);
    flush_sync();
    assert_eq!(count.get(), 1);
}

#[test]
fn rc_fields_are_compared_by_pointer() {
    let session: Store<Session> = Store::default();
    let (runs, count) = counter();
    let _observer = Observer::effect({
        let session = session.clone();
        move || {
            session.config();
            runs.set(runs.get() + 1);
        }
    });

    let config = Rc::new(vec!["a".to_owned()]);
    session.set_config(config.clone());
    flush_sync();
    assert_eq!(count.get(), 2);
    session.set_config(config.clone());
    flush_sync();
    assert_eq!(count.get(), 2);
    session.set_config(Rc::new((*config).clone()));
    flush_sync();
    assert_eq!(count.get(), 3);
}

#[test]
fn accessors_return_owned_values() {
    let session: Store<Session> = Store::default();
    session.set_title(Some("a".to_owned()));
    let title: Option<String> = session.title();
    session.set_title(Some("b".to_owned()));
    assert_eq!(title.as_deref(), Some("a"));
    assert_eq!(session.peek().title.as_deref(), Some("b"));
}

#[test]
fn dependencies_follow_conditional_reads() {
    let session: Store<Session> = Store::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let _observer = Observer::effect({
        let session = session.clone();
        let seen = seen.clone();
        move || {
            let value = match session.error() {
                Some(error) => error,
                None => session.title().unwrap_or_default(),
            };

            seen.borrow_mut().push(value);
        }
    });

    session.set_title(Some("a".to_owned()));
    flush_sync();
    session.set_error(Some("failed".to_owned()));
    flush_sync();
    session.set_title(Some("b".to_owned()));
    flush_sync();
    session.set_error(None);
    flush_sync();
    assert_eq!(*seen.borrow(), ["", "a", "failed", "b"]);
}

#[test]
fn an_observer_follows_the_store_it_reads() {
    let first: Store<Session> = Store::default();
    let second: Store<Session> = Store::default();
    let active = Store::new(perspective_ui::Value(first.clone()));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let _observer = Observer::effect({
        let active = active.clone();
        let seen = seen.clone();
        move || seen.borrow_mut().push(active.value().title())
    });

    first.set_title(Some("first".to_owned()));
    flush_sync();
    second.set_title(Some("second".to_owned()));
    flush_sync();
    active.set(second.clone());
    flush_sync();
    first.set_title(Some("ignored".to_owned()));
    flush_sync();
    second.set_title(Some("third".to_owned()));
    flush_sync();
    let seen = seen.borrow();
    let seen = seen.iter().map(|x| x.as_deref()).collect::<Vec<_>>();
    assert_eq!(seen, [None, Some("first"), Some("second"), Some("third")]);
}

#[test]
fn untracked_reads_record_no_dependency() {
    let session: Store<Session> = Store::default();
    let (runs, count) = counter();
    let _observer = Observer::effect({
        let session = session.clone();
        move || {
            untracked(|| session.title());
            session.peek();
            runs.set(runs.get() + 1);
        }
    });

    session.set_title(Some("a".to_owned()));
    flush_sync();
    assert_eq!(count.get(), 1);
}

#[test]
fn f2_batch_commits_two_stores_as_one() {
    let session: Store<Session> = Store::default();
    let renderer: Store<Renderer> = Store::default();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let _observer = Observer::effect({
        let session = session.clone();
        let renderer = renderer.clone();
        let seen = seen.clone();
        move || seen.borrow_mut().push((renderer.plugin(), session.title()))
    });

    batch(|| {
        renderer.set_plugin(Some("grid".to_owned()));
        session.set_title(Some("a".to_owned()));
    });

    let both = |plugin: &str, title: &str| (Some(plugin.to_owned()), Some(title.to_owned()));
    assert_eq!(*seen.borrow(), [(None, None), both("grid", "a")]);
    renderer.set_plugin(Some("chart".to_owned()));
    session.set_title(Some("b".to_owned()));
    assert_eq!(seen.borrow().len(), 2);
    flush_sync();
    assert_eq!(seen.borrow().len(), 3);
    assert_eq!(seen.borrow()[2], both("chart", "b"));
}

#[test]
fn nested_batches_flush_once_at_the_outermost() {
    let session: Store<Session> = Store::default();
    let (runs, count) = counter();
    let _observer = Observer::effect({
        let session = session.clone();
        move || {
            session.get();
            runs.set(runs.get() + 1);
        }
    });

    batch(|| {
        batch(|| session.set_title(Some("a".to_owned())));
        assert_eq!(count.get(), 1);
        session.set_stats(Some(1));
    });

    assert_eq!(count.get(), 2);
}

#[test]
fn a_notifier_hears_an_unbatched_swap_at_once() {
    let session: Store<Session> = Store::default();
    let (changes, count) = counter();
    let notifier = Observer::notifier(move || changes.set(changes.get() + 1));
    notifier.track(|| session.title());
    session.set_stats(Some(1));
    assert_eq!(count.get(), 0);
    session.set_title(Some("a".to_owned()));
    assert_eq!(count.get(), 1);
    session.set_title(Some("b".to_owned()));
    assert_eq!(count.get(), 2);
}

#[test]
fn a_notifier_hears_a_batch_once_when_it_ends() {
    let session: Store<Session> = Store::default();
    let renderer: Store<Renderer> = Store::default();
    let (changes, count) = counter();
    let notifier = Observer::notifier(move || changes.set(changes.get() + 1));
    notifier.track(|| (session.title(), renderer.plugin()));
    batch(|| {
        session.set_title(Some("a".to_owned()));
        renderer.set_plugin(Some("grid".to_owned()));
        assert_eq!(count.get(), 0);
    });

    assert_eq!(count.get(), 1);
}

#[test]
fn a_dropped_observer_hears_nothing() {
    let session: Store<Session> = Store::default();
    let (changes, count) = counter();
    let notifier = Observer::notifier(move || changes.set(changes.get() + 1));
    notifier.track(|| session.title());
    drop(notifier);
    session.set_title(Some("a".to_owned()));
    assert_eq!(count.get(), 0);
}

#[test]
fn many_short_lived_observers_leave_a_store_usable() {
    let session: Store<Session> = Store::default();
    for _ in 0..1000 {
        let notifier = Observer::notifier(|| {});
        notifier.track(|| session.title());
    }

    let (changes, count) = counter();
    let notifier = Observer::notifier(move || changes.set(changes.get() + 1));
    notifier.track(|| session.title());
    session.set_title(Some("a".to_owned()));
    assert_eq!(count.get(), 1);
}
