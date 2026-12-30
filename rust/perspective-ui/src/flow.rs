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

//! Blocks of a template whose content changes: `if`, `match`, `for`, and
//! the children of a component.

use std::any::Any;
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use wasm_bindgen::JsValue;

use crate::bind::{BindValue, Values};
use crate::dom;
use crate::runtime::{batch, building};
use crate::scope::{self, ScopeInner, State};
use crate::store::{Store, Value};
use crate::view::{IntoView, View};

const BUILD: usize = usize::MAX;

type Key = Rc<dyn Any>;

#[derive(Clone)]
struct Step {
    slot: usize,
    key: Key,
}

/// The update function of one `html!`, and the blocks which lead from its
/// outermost template to one of the templates inside it.
#[doc(hidden)]
pub struct Context {
    top: Rc<dyn Fn(&mut Cursor<'_>)>,
    path: Vec<Step>,
}

enum Op<'a> {
    Values(&'a mut Values<'a>),
    Key {
        previous: Option<&'a Key>,
        next: Option<Key>,
    },
    Items {
        rows: &'a [Row],
        next: Option<Vec<Paired>>,
    },
    Build(Option<View>),
}

/// One call of an `html!`'s update function: which of its templates the
/// call is for, and what that template is asked to compute.
#[doc(hidden)]
pub struct Cursor<'a> {
    context: &'a Rc<Context>,
    depth: usize,
    slot: usize,
    op: Op<'a>,
}

impl Context {
    pub fn new(top: impl Fn(&mut Cursor<'_>) + 'static) -> Rc<Self> {
        Rc::new(Self {
            top: Rc::new(top),
            path: Vec::new(),
        })
    }

    fn run<'a>(self: &'a Rc<Self>, slot: usize, op: Op<'a>) -> Op<'a> {
        let mut cursor = Cursor {
            context: self,
            depth: 0,
            slot,
            op,
        };

        (self.top)(&mut cursor);
        cursor.op
    }

    /// The values of the bindings at `slot` of this context's template.
    pub(crate) fn values<'a>(self: &'a Rc<Self>, slot: usize, out: &'a mut Values<'a>) {
        self.run(slot, Op::Values(out));
    }

    /// Build the content the block at `slot` has for `key`.
    fn build(self: &Rc<Self>, slot: usize, key: Key) -> Option<View> {
        let mut path = self.path.clone();
        path.push(Step { slot, key });
        let nested = Rc::new(Context {
            top: self.top.clone(),
            path,
        });

        match nested.run(BUILD, Op::Build(None)) {
            Op::Build(view) => view,
            _ => None,
        }
    }
}

impl<'a> Cursor<'a> {
    /// The slot of the current template this call is for, or the block of
    /// it this call goes through.
    pub fn slot(&self) -> usize {
        let step = self.context.path.get(self.depth);
        step.map_or(self.slot, |x| x.slot)
    }

    /// The context of the template this call is building.
    pub fn context(&self) -> &'a Rc<Context> {
        self.context
    }

    fn descend(&mut self) -> Option<&'a Key> {
        let context: &'a Context = self.context;
        let step = context.path.get(self.depth)?;
        self.depth += 1;
        Some(&step.key)
    }

    pub fn push(&mut self, value: BindValue) {
        if let Op::Values(out) = &mut self.op {
            out.push(value);
        }
    }

    /// Whether binding `index` of the current template is to compute its
    /// value in this call.
    pub fn wants(&mut self, index: usize) -> bool {
        match &mut self.op {
            Op::Values(out) => out.wants(index),
            _ => false,
        }
    }

    pub fn built(&mut self, view: View) {
        if let Op::Build(out) = &mut self.op {
            *out = Some(view);
        }
    }

    /// An `if` or `match` block: compute its key, or go on into the content
    /// built for the key it has.
    pub fn when<K: PartialEq + Clone + 'static>(
        &mut self,
        key: impl FnOnce() -> K,
        body: impl FnOnce(&K, &mut Self),
    ) {
        if let Some(stored) = self.descend() {
            if let Some(stored) = stored.downcast_ref::<K>() {
                body(stored, self);
            }
        } else if let Op::Key { previous, next } = &mut self.op {
            let key = key();
            if previous.and_then(|x| x.downcast_ref::<K>()) != Some(&key) {
                *next = Some(Rc::new(key));
            }
        }
    }

    /// A `for` block: compute its items, or go on into the row built for
    /// one of them.
    pub fn each<I, K>(&mut self, items: impl FnOnce() -> I, body: impl FnOnce(&K, &mut Self))
    where
        I: IntoIterator<Item = K>,
        K: Eq + Hash + Clone + 'static,
    {
        if let Some(stored) = self.descend() {
            if let Some(stored) = stored.downcast_ref::<K>() {
                body(stored, self);
            }
        } else if let Op::Items { rows, next } = &mut self.op {
            *next = pair(rows, items().into_iter().collect());
        }
    }

    /// The children of a component: go on into them.
    pub fn children(&mut self, body: impl FnOnce(&mut Self)) {
        if self.descend().is_some() {
            body(self);
        }
    }
}

/// The content of one branch or one row: its scope, and its first and last
/// nodes.
struct Body {
    scope: Rc<ScopeInner>,
    extent: Option<JsValue>,
}

impl Body {
    fn build(
        owner: &Rc<ScopeInner>,
        context: &Rc<Context>,
        slot: usize,
        key: Key,
        row: Option<State<usize>>,
    ) -> (Self, Option<View>) {
        let scope = owner.child();
        if let Some(row) = row {
            scope.set_row(row);
        }

        let view = {
            let _entered = scope::enter(scope.clone());
            context.build(slot, key)
        };

        let body = Self {
            scope,
            extent: None,
        };

        (body, view)
    }

    fn place(&mut self, view: View, before: &JsValue) {
        self.extent = Some(dom::place(&view.node, view.edges, before));
    }

    fn release(self) {
        self.scope.dispose();
        if let Some(extent) = self.extent {
            dom::clear(&extent);
        }
    }
}

/// Keep the content of the `if` or `match` block at `slot` before the node
/// marked `k`.
pub(crate) fn when(nodes: &JsValue, k: u32, slot: usize, context: &Rc<Context>) {
    let scope = scope::current();
    let owner = Rc::downgrade(&scope);
    let anchor = JsValue::from(dom::node(nodes, k as i32));
    let context = context.clone();
    let state = RefCell::new(None::<(Key, Body)>);
    scope.effect(Box::new(move || {
        let Some(owner) = owner.upgrade() else {
            return;
        };

        let _within = scope::within(owner.clone());
        let next = {
            let state = state.borrow();
            let previous = state.as_ref().map(|x| &x.0);
            match context.run(slot, Op::Key {
                previous,
                next: None,
            }) {
                Op::Key { next, .. } => next,
                _ => None,
            }
        };

        let Some(key) = next else {
            return;
        };

        batch(|| {
            let _building = building();
            let previous = state.borrow_mut().take();
            if let Some((_, body)) = previous {
                body.release();
            }

            let (mut body, view) = Body::build(&owner, &context, slot, key.clone(), None);
            if let Some(view) = view {
                body.place(view, &anchor);
            }

            *state.borrow_mut() = Some((key, body));
        });
    }));
}

struct Row {
    key: Key,
    hash: u64,
    index: State<usize>,
    body: Body,
}

enum Paired {
    Old(usize),
    New(Key, u64),
}

/// Keep the rows of the `for` block at `slot` before the node marked `k`.
pub(crate) fn each(nodes: &JsValue, k: u32, slot: usize, context: &Rc<Context>) {
    let scope = scope::current();
    let owner = Rc::downgrade(&scope);
    let anchor = JsValue::from(dom::node(nodes, k as i32));
    let context = context.clone();
    let rows = RefCell::new(Vec::<Row>::new());
    scope.effect(Box::new(move || {
        let Some(owner) = owner.upgrade() else {
            return;
        };

        let _within = scope::within(owner.clone());
        let next = {
            let rows = rows.borrow();
            match context.run(slot, Op::Items {
                rows: &rows,
                next: None,
            }) {
                Op::Items { next, .. } => next,
                _ => None,
            }
        };

        let Some(next) = next else {
            return;
        };

        batch(|| {
            let _building = building();
            let previous = std::mem::take(&mut *rows.borrow_mut());
            let next = reconcile(&owner, &context, slot, &anchor, previous, next);
            *rows.borrow_mut() = next;
        });
    }));
}

/// Pair `items` with the rows which show an equal item, in order of
/// occurrence, or give `None` if the rows already show exactly `items`.
fn pair<K: Eq + Hash + 'static>(rows: &[Row], items: Vec<K>) -> Option<Vec<Paired>> {
    let shown = |i: usize| rows[i].key.downcast_ref::<K>();
    if rows.len() == items.len() && items.iter().enumerate().all(|(i, x)| shown(i) == Some(x)) {
        return None;
    }

    let hash = |item: &K| {
        let mut hasher = DefaultHasher::new();
        item.hash(&mut hasher);
        hasher.finish()
    };

    let hashes = items.iter().map(hash).collect::<Vec<_>>();
    let previous = rows.iter().map(|x| x.hash).collect::<Vec<_>>();
    let matched = match_rows(&previous, &hashes, &|i, j| shown(i) == Some(&items[j]));
    let paired = items
        .into_iter()
        .zip(hashes)
        .zip(matched)
        .map(|((item, hash), row)| match row {
            Some(i) => Paired::Old(i),
            None => Paired::New(Rc::new(item), hash),
        })
        .collect();

    Some(paired)
}

/// For each of `next`, the first unused one of `previous` with the same
/// hash which `equal` accepts.
fn match_rows(
    previous: &[u64],
    next: &[u64],
    equal: &dyn Fn(usize, usize) -> bool,
) -> Vec<Option<usize>> {
    let mut order = previous
        .iter()
        .enumerate()
        .map(|(i, hash)| (*hash, i))
        .collect::<Vec<_>>();

    order.sort_unstable();
    let mut used = vec![false; previous.len()];
    let mut skip = vec![0; order.len()];
    let mut matched = Vec::with_capacity(next.len());
    for (j, hash) in next.iter().enumerate() {
        let start = order.partition_point(|x| x.0 < *hash);
        let mut found = None;
        let mut at = start + skip.get(start).copied().unwrap_or_default();
        while let Some((_, i)) = order.get(at).filter(|x| x.0 == *hash) {
            if !used[*i] && equal(*i, j) {
                used[*i] = true;
                found = Some(*i);
                if at == start + skip[start] {
                    skip[start] += 1;
                }

                break;
            }

            at += 1;
        }

        matched.push(found);
    }

    matched
}

/// Which members of `sequence`, whose values are distinct, form its
/// longest increasing run.
fn longest_increasing(sequence: &[usize]) -> Vec<bool> {
    let mut tails = Vec::<usize>::new();
    let mut before = vec![usize::MAX; sequence.len()];
    for (i, value) in sequence.iter().enumerate() {
        let at = tails.partition_point(|x| sequence[*x] < *value);
        if at > 0 {
            before[i] = tails[at - 1];
        }

        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }

    let mut stays = vec![false; sequence.len()];
    let mut at = tails.last().copied().unwrap_or(usize::MAX);
    while at != usize::MAX {
        stays[at] = true;
        at = before[at];
    }

    stays
}

/// Turn the rows `previous` into the rows of `next`: release the rows
/// whose items are gone, build the new ones, and move the fewest of the
/// rest.
fn reconcile(
    owner: &Rc<ScopeInner>,
    context: &Rc<Context>,
    slot: usize,
    anchor: &JsValue,
    previous: Vec<Row>,
    next: Vec<Paired>,
) -> Vec<Row> {
    let kept = next
        .iter()
        .filter_map(|x| match x {
            Paired::Old(i) => Some(*i),
            Paired::New(..) => None,
        })
        .collect::<Vec<_>>();

    let stays = longest_increasing(&kept);
    let mut previous = previous.into_iter().map(Some).collect::<Vec<_>>();
    let mut used = vec![false; previous.len()];
    for i in &kept {
        used[*i] = true;
    }

    for (row, used) in previous.iter_mut().zip(used) {
        if let Some(row) = row.take_if(|_| !used) {
            row.body.release();
        }
    }

    let mut at = 0;
    let mut rows = Vec::with_capacity(next.len());
    for (position, paired) in next.into_iter().enumerate() {
        match paired {
            Paired::Old(i) => {
                let moves = !stays[at];
                at += 1;
                if let Some(row) = previous[i].take() {
                    rows.push((row, None, moves));
                }
            },
            Paired::New(key, hash) => {
                let index = Store::new(Value(position));
                let row = Some(index.clone());
                let (body, view) = Body::build(owner, context, slot, key.clone(), row);
                let row = Row {
                    key,
                    hash,
                    index,
                    body,
                };

                rows.push((row, view, false));
            },
        }
    }

    for i in (0..rows.len()).rev() {
        let (head, tail) = rows.split_at_mut(i + 1);
        let before = tail.iter().find_map(|x| x.0.body.extent.as_ref());
        let before = before.unwrap_or(anchor);
        let (row, view, moves) = &mut head[i];
        if let Some(view) = view.take() {
            row.body.place(view, before);
        } else if let Some(extent) = row.body.extent.as_ref().filter(|_| *moves) {
            dom::move_before(extent, before);
        }
    }

    let rows = rows.into_iter().map(|x| x.0).collect::<Vec<_>>();
    for (i, row) in rows.iter().enumerate() {
        if row.index.peek().0 != i {
            row.index.set(i);
        }
    }

    rows
}

/// The position of a `for` row among the rows of its block, which follows
/// the row when it moves.
#[derive(Clone)]
pub struct RowIndex(State<usize>);

impl RowIndex {
    /// The position of the row being built or updated.
    ///
    /// # Panics
    ///
    /// Panics if called outside the content of a `for` block.
    pub fn current() -> Self {
        let row = scope::current().row();
        Self(row.expect("`row_index` is called outside a `for` row"))
    }

    /// The position now, read as a dependency.
    pub fn get(&self) -> usize {
        self.0.value()
    }
}

/// The position of the `for` row being built or updated, read as a
/// dependency.
///
/// # Panics
///
/// Panics if called outside the content of a `for` block.
pub fn row_index() -> usize {
    RowIndex::current().get()
}

/// The content written between a component's tags, which the component
/// puts where it wants it.
#[derive(Clone, Default)]
pub struct Children(Option<(Rc<Context>, usize)>);

impl Children {
    #[doc(hidden)]
    pub fn new(context: &Rc<Context>, slot: usize) -> Self {
        Self(Some((context.clone(), slot)))
    }

    /// Whether the tags held nothing.
    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// Build the content, in the scope of the component being built.
    ///
    /// # Panics
    ///
    /// Panics if no scope is entered.
    pub fn build(&self) -> View {
        let view = self
            .0
            .as_ref()
            .and_then(|(context, slot)| context.build(*slot, Rc::new(())));

        view.unwrap_or_default()
    }
}

impl IntoView for Children {
    fn into_view(self) -> View {
        self.build()
    }
}

impl IntoView for &Children {
    fn into_view(self) -> View {
        self.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stays(sequence: &[usize]) -> Vec<usize> {
        let stays = longest_increasing(sequence);
        sequence
            .iter()
            .zip(stays)
            .filter_map(|(value, stays)| stays.then_some(*value))
            .collect()
    }

    #[test]
    fn rows_in_order_all_stay() {
        assert_eq!(stays(&[]), [] as [usize; 0]);
        assert_eq!(stays(&[0, 1, 2, 3]), [0, 1, 2, 3]);
        assert_eq!(stays(&[1, 3, 4]), [1, 3, 4]);
    }

    #[test]
    fn one_moved_row_is_the_only_one_which_moves() {
        assert_eq!(stays(&[3, 0, 1, 2, 4]), [0, 1, 2, 4]);
        assert_eq!(stays(&[1, 2, 3, 4, 0]), [1, 2, 3, 4]);
        assert_eq!(stays(&[0, 2, 3, 1, 4]), [0, 2, 3, 4]);
    }

    #[test]
    fn reversed_rows_keep_one() {
        assert_eq!(stays(&[3, 2, 1, 0]).len(), 1);
    }

    #[test]
    fn equal_items_pair_in_order_of_occurrence() {
        let previous = [7, 9, 7, 7];
        let next = [7, 7, 5, 9, 7, 7];
        let matched = match_rows(&previous, &next, &|_, _| true);
        assert_eq!(matched, [Some(0), Some(2), None, Some(1), Some(3), None]);
    }

    #[test]
    fn rows_with_one_hash_and_unequal_items_do_not_pair() {
        let previous = [1, 1, 1];
        let next = [1, 1];
        let matched = match_rows(&previous, &next, &|i, j| i == j + 1);
        assert_eq!(matched, [Some(1), Some(2)]);
    }
}
