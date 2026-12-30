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
use std::collections::VecDeque;
use std::future::Future;
use std::rc::{Rc, Weak};

use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, EventTarget};

use crate::listen::{ListenOptions, Listeners};
use crate::observer::{Kind, Memo, ObserverInner};
use crate::runtime::{self, batch};
use crate::store::{Fields, Store, Value};
use crate::task::{self, Abort, Owned, TaskCx};

/// A piece of component-local state, held as a one-field store.
pub type State<T> = Store<Value<T>>;

#[derive(Default)]
pub(crate) struct ScopeInner {
    parent: Weak<ScopeInner>,
    children: RefCell<Vec<Rc<ScopeInner>>>,
    observers: RefCell<Vec<Rc<ObserverInner>>>,
    cleanups: RefCell<Vec<Box<dyn FnOnce()>>>,
    disposed: Cell<bool>,
    listeners: RefCell<Listeners>,
    tasks: RefCell<Vec<Owned>>,
    registry: RefCell<Option<Rc<JsValue>>>,
    row: RefCell<Option<State<usize>>>,
}

thread_local! {
    static ENTERED: RefCell<Vec<Rc<ScopeInner>>> = const { RefCell::new(Vec::new()) };
}

/// The innermost entered scope.
pub(crate) fn current() -> Rc<ScopeInner> {
    ENTERED
        .with(|x| x.borrow().last().cloned())
        .expect("no scope is entered: this call belongs inside a component")
}

/// Keeps a scope entered, and store reads untracked, until dropped.
pub struct Entered(Option<Rc<ObserverInner>>);

impl Drop for Entered {
    fn drop(&mut self) {
        ENTERED.with(|x| x.borrow_mut().pop());
        let previous = self.0.take();
        runtime::with(|rt| *rt.current.borrow_mut() = previous);
    }
}

pub(crate) fn enter(scope: Rc<ScopeInner>) -> Entered {
    ENTERED.with(|x| x.borrow_mut().push(scope));
    Entered(runtime::with(|rt| rt.current.take()))
}

/// Keeps a scope current, with store reads still tracked, until dropped.
pub(crate) struct Within;

impl Drop for Within {
    fn drop(&mut self) {
        ENTERED.with(|x| x.borrow_mut().pop());
    }
}

pub(crate) fn within(scope: Rc<ScopeInner>) -> Within {
    ENTERED.with(|x| x.borrow_mut().push(scope));
    Within
}

/// Enter a new child of the current scope, which lives as long as its
/// parent.
#[doc(hidden)]
pub fn enter_component() -> Entered {
    enter(current().child())
}

impl ScopeInner {
    pub(crate) fn child(self: &Rc<Self>) -> Rc<Self> {
        let inner = Rc::new(ScopeInner {
            parent: Rc::downgrade(self),
            ..ScopeInner::default()
        });

        self.children.borrow_mut().push(inner.clone());
        inner
    }

    /// Run `body` now, and again in each flush after a field it read changes.
    pub(crate) fn effect(self: &Rc<Self>, body: Box<dyn Fn()>) {
        let observer = ObserverInner::new(Kind::Effect, body);
        observer.set_scope(self);
        observer.run();
        self.observers.borrow_mut().push(observer);
    }

    pub(crate) fn listen(
        &self,
        nodes: &JsValue,
        k: u32,
        name: u32,
        flags: u32,
        handler: Rc<dyn Fn(Event)>,
    ) {
        self.listeners
            .borrow_mut()
            .add(nodes, k, name, flags, handler);
    }

    pub(crate) fn listen_on(
        &self,
        target: &JsValue,
        name: &str,
        flags: u32,
        handler: Rc<dyn Fn(Event)>,
    ) {
        self.listeners
            .borrow_mut()
            .add_on(target, name, flags, handler);
    }

    pub(crate) fn on_cleanup(&self, f: Box<dyn FnOnce()>) {
        self.cleanups.borrow_mut().push(f);
    }

    /// Keep `task` until it is done or this scope is released.
    pub(crate) fn own_task(&self, task: Owned) {
        if self.disposed.get() {
            task.release();
            return;
        }

        let mut tasks = self.tasks.borrow_mut();
        tasks.retain(|x| !x.is_done());
        tasks.push(task);
    }

    pub(crate) fn set_registry(&self, registry: JsValue) {
        *self.registry.borrow_mut() = Some(Rc::new(registry));
    }

    /// The element registry of the root this scope was mounted under.
    pub(crate) fn registry(&self) -> Option<Rc<JsValue>> {
        let registry = self.registry.borrow().clone();
        registry.or_else(|| self.parent.upgrade()?.registry())
    }

    pub(crate) fn set_row(&self, index: State<usize>) {
        *self.row.borrow_mut() = Some(index);
    }

    /// The position of the `for` row this scope is in.
    pub(crate) fn row(&self) -> Option<State<usize>> {
        let row = self.row.borrow().clone();
        row.or_else(|| self.parent.upgrade()?.row())
    }

    /// This scope's position among its siblings, at each level from the root.
    pub(crate) fn path(self: &Rc<Self>) -> Vec<usize> {
        let mut path = Vec::new();
        let mut scope = self.clone();
        while let Some(parent) = scope.parent.upgrade() {
            let index = parent
                .children
                .borrow()
                .iter()
                .position(|x| Rc::ptr_eq(x, &scope))
                .unwrap_or_default();

            path.push(index);
            scope = parent;
        }

        path.reverse();
        path
    }

    pub(crate) fn dispose(self: &Rc<Self>) {
        if self.disposed.replace(true) {
            return;
        }

        if let Some(parent) = self.parent.upgrade() {
            parent
                .children
                .borrow_mut()
                .retain(|x| !Rc::ptr_eq(x, self));
        }

        let children = std::mem::take(&mut *self.children.borrow_mut());
        for child in children {
            child.dispose();
        }

        let observers = std::mem::take(&mut *self.observers.borrow_mut());
        for observer in observers {
            observer.dispose();
        }

        std::mem::take(&mut *self.listeners.borrow_mut()).release();
        let tasks = std::mem::take(&mut *self.tasks.borrow_mut());
        for task in tasks {
            task.release();
        }

        let cleanups = std::mem::take(&mut *self.cleanups.borrow_mut());
        for cleanup in cleanups.into_iter().rev() {
            cleanup();
        }
    }
}

/// The owner of everything a component creates, all of which is released
/// when the scope is dropped.
pub struct Scope {
    inner: Rc<ScopeInner>,
    owner: bool,
}

impl Default for Scope {
    fn default() -> Self {
        Self {
            inner: Rc::default(),
            owner: true,
        }
    }
}

impl Scope {
    pub fn new() -> Self {
        Self::default()
    }

    /// A handle to the scope of the component being built, which does not
    /// release it when dropped.
    ///
    /// # Panics
    ///
    /// Panics if no scope is entered, which is the case outside a component
    /// and outside the closure given to [`mount`](crate::mount).
    pub fn current() -> Self {
        Self {
            inner: current(),
            owner: false,
        }
    }

    /// A scope which is also released when this one is.
    pub fn child(&self) -> Scope {
        Scope {
            inner: self.inner.child(),
            owner: true,
        }
    }

    /// Make this the current scope until the returned guard is dropped.
    pub fn enter(&self) -> Entered {
        enter(self.inner.clone())
    }

    /// Run `body` now, and again in each flush after a field it read changes,
    /// until this scope is released.
    pub fn effect(&self, body: impl Fn() + 'static) {
        self.inner.effect(Box::new(body));
    }

    /// Call `handler` for each `name` event at `target`, until this scope is
    /// released.
    pub fn listen_on<E, F>(
        &self,
        target: &EventTarget,
        name: &str,
        options: ListenOptions,
        handler: F,
    ) where
        E: JsCast + 'static,
        F: Fn(E) + 'static,
    {
        self.inner.listen_on(
            target.as_ref(),
            name,
            options.flags(),
            Rc::new(move |event: Event| handler(event.unchecked_into())),
        );
    }

    pub(crate) fn inner(&self) -> &Rc<ScopeInner> {
        &self.inner
    }

    /// A value computed from stores, kept current until this scope is
    /// released.
    pub fn memo<T: PartialEq + Clone + 'static>(
        &self,
        compute: impl Fn() -> T + 'static,
    ) -> Memo<T> {
        let memo = Memo::new(compute);
        self.own(memo.observer().clone());
        memo
    }

    pub fn state<T: PartialEq + Clone + 'static>(&self, value: T) -> State<T> {
        Store::new(Value(value))
    }

    /// A store of `model` which changes only by sending an action through
    /// `reduce`, until this scope is released.
    ///
    /// `reduce` takes the current model and an action, and returns the next
    /// model. Through its [`ReducerCx`] it can send a further action, which
    /// is handled after this one, and start a task whose output becomes an
    /// action.
    ///
    /// # Examples
    ///
    /// ```
    /// use perspective_ui::{Scope, Value};
    ///
    /// enum Action {
    ///     Add(u32),
    ///     Double,
    ///     Reset,
    /// }
    ///
    /// let scope = Scope::new();
    /// let (total, dispatch) = scope.reducer(Value(0u32), |total, action, cx| match action {
    ///     Action::Add(n) => Value(total.0 + n),
    ///     Action::Reset => Value(0),
    ///     Action::Double => {
    ///         cx.send(Action::Add(total.0));
    ///         total.clone()
    ///     },
    /// });
    ///
    /// dispatch.send(Action::Add(2));
    /// dispatch.send(Action::Double);
    /// assert_eq!(total.value(), 4);
    /// dispatch.send(Action::Reset);
    /// assert_eq!(total.value(), 0);
    /// ```
    pub fn reducer<M: Fields, A: 'static>(
        &self,
        model: M,
        reduce: impl Fn(&M, A, &ReducerCx<A>) -> M + 'static,
    ) -> (Store<M>, Dispatch<A>) {
        let store = Store::new(model);
        let scope = Rc::downgrade(&self.inner);
        let reducer = Rc::new_cyclic(|weak: &Weak<Reducer<M, A>>| {
            let weak = weak.clone();
            let dispatch = Dispatch::new(move |action| {
                if let Some(reducer) = weak.upgrade() {
                    reducer.send(action);
                }
            });

            Reducer {
                store: store.clone(),
                reduce: Box::new(reduce),
                queue: RefCell::default(),
                running: Cell::new(false),
                cx: ReducerCx { scope, dispatch },
            }
        });

        let dispatch = reducer.cx.dispatch.clone();
        self.on_cleanup(move || drop(reducer));
        (store, dispatch)
    }

    /// Run the future `task` makes, and call `on_done` with its output if
    /// this scope has not been released by then.
    ///
    /// `abort` says what becomes of the future if the scope is released
    /// first: see [`Abort`]. The future starts once the current synchronous
    /// segment has ended.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::cell::Cell;
    /// use std::rc::Rc;
    ///
    /// use futures::channel::oneshot;
    /// use perspective_ui::Scope;
    /// use perspective_ui::task::{Abort, poll_tasks};
    ///
    /// let scope = Scope::new();
    /// let loaded = Rc::new(Cell::new(0));
    /// let (sender, receiver) = oneshot::channel::<u32>();
    /// scope.spawn(
    ///     Abort::Drop,
    ///     move |_| async move { receiver.await.unwrap_or_default() },
    ///     {
    ///         let loaded = loaded.clone();
    ///         move |count| loaded.set(count)
    ///     },
    /// );
    ///
    /// poll_tasks();
    /// sender.send(7).unwrap();
    /// poll_tasks();
    /// assert_eq!(loaded.get(), 7);
    /// ```
    pub fn spawn<T, F, Fut>(&self, abort: Abort, task: F, on_done: impl FnOnce(T) + 'static)
    where
        T: 'static,
        F: FnOnce(TaskCx) -> Fut,
        Fut: Future<Output = T> + 'static,
    {
        task::spawn(&self.inner, abort, task, Box::new(on_done));
    }

    /// Run `f` when this scope is released.
    pub fn on_cleanup(&self, f: impl FnOnce() + 'static) {
        self.inner.on_cleanup(Box::new(f));
    }

    fn own(&self, observer: Rc<ObserverInner>) {
        self.inner.observers.borrow_mut().push(observer);
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if self.owner {
            self.inner.dispose();
        }
    }
}

/// What a reducer can start besides returning the next model.
pub struct ReducerCx<A> {
    scope: Weak<ScopeInner>,
    dispatch: Dispatch<A>,
}

impl<A: 'static> ReducerCx<A> {
    /// Send `action` to this reducer, to be handled after the one it is
    /// handling.
    pub fn send(&self, action: A) {
        self.dispatch.send(action);
    }

    /// Run a task of the reducer's scope, and send the action `then`
    /// makes of its output.
    pub fn spawn<T, F, Fut>(&self, abort: Abort, task: F, then: impl FnOnce(T) -> A + 'static)
    where
        T: 'static,
        F: FnOnce(TaskCx) -> Fut,
        Fut: Future<Output = T> + 'static,
    {
        if let Some(scope) = self.scope.upgrade() {
            let dispatch = self.dispatch.clone();
            let on_done = move |out| dispatch.send(then(out));
            task::spawn(&scope, abort, task, Box::new(on_done));
        }
    }
}

type Reduce<M, A> = Box<dyn Fn(&M, A, &ReducerCx<A>) -> M>;

struct Reducer<M, A> {
    store: Store<M>,
    reduce: Reduce<M, A>,
    queue: RefCell<VecDeque<A>>,
    running: Cell<bool>,
    cx: ReducerCx<A>,
}

impl<M: Fields, A> Reducer<M, A> {
    fn send(&self, action: A) {
        self.queue.borrow_mut().push_back(action);
        if self.running.replace(true) {
            return;
        }

        while !self.queue.borrow().is_empty() {
            batch(|| {
                loop {
                    let next = self.queue.borrow_mut().pop_front();
                    let Some(action) = next else {
                        break;
                    };

                    let model = (self.reduce)(&self.store.peek(), action, &self.cx);
                    self.store.swap(model);
                }
            });
        }

        self.running.set(false);
    }
}

/// A handle which sends actions to a reducer.
pub struct Dispatch<A>(Rc<dyn Fn(A)>);

impl<A> Clone for Dispatch<A> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<A> PartialEq for Dispatch<A> {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl<A> Dispatch<A> {
    pub fn new(f: impl Fn(A) + 'static) -> Self {
        Self(Rc::new(f))
    }

    pub fn send(&self, action: A) {
        (self.0)(action)
    }
}
