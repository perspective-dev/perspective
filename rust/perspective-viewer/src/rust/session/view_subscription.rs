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

use perspective_client::config::*;
use perspective_client::proto::ViewDimensionsResp;
use perspective_client::{OnUpdateOptions, View};
use wasm_bindgen::prelude::*;
use yew::prelude::*;

use crate::utils::*;
use crate::*;

/// Metadata snapshot of the current `Table()`/`View()` state which may be of
/// interest to components.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ViewStats {
    pub is_group_by: bool,
    pub is_split_by: bool,
    pub is_filtered: bool,
    pub num_table_cells: Option<(u32, u32)>,
    pub num_view_cells: Option<(u32, u32)>,
}

#[derive(Clone)]
struct ViewSubscriptionData {
    view: View,
    config: Rc<ViewConfig>,
    build_config: Rc<ViewConfig>,
    callback_id: Rc<Cell<u32>>,
    on_stats: Callback<ViewStats>,
    on_update: Option<Callback<()>>,
    is_deleted: Rc<Cell<bool>>,

    /// Set by [`ViewSubscription::quiesce`]: the engine registration is gone
    /// and BOTH emit channels are dead, including any update already in
    /// flight when the flag flipped.
    quiesced: Rc<Cell<bool>>,

    /// The bound `View`'s latest known dimensions, written before
    /// `on_update`/`on_stats` fire.
    dimensions: Rc<RefCell<Option<ViewDimensionsResp>>>,
}

/// A subscription to `on_update()` events from a Perspective `View()`, managing
/// the `Closure` state as well as cleanup via `on_delete()`.
pub struct ViewSubscription {
    data: ViewSubscriptionData,
}

impl ViewSubscriptionData {
    /// Main handler when underlying `View()` calls `on_update()`.
    async fn on_view_update(self) -> ApiResult<JsValue> {
        if self.quiesced.get() {
            return Ok(JsValue::UNDEFINED);
        }

        self.clone().update_view_stats().await?;
        if let Some(on_update) = &self.on_update
            && !self.quiesced.get()
        {
            on_update.emit(());
        };

        Ok(JsValue::UNDEFINED)
    }

    async fn update_view_stats(self) -> ApiResult<JsValue> {
        if self.quiesced.get() {
            return Ok(JsValue::UNDEFINED);
        }

        let dimensions = self.view.dimensions().await?;
        let num_rows = dimensions.num_table_rows;
        let num_cols = dimensions.num_table_columns;
        let virtual_rows = dimensions.num_view_rows;
        let virtual_cols = dimensions.num_view_columns;
        *self.dimensions.borrow_mut() = Some(dimensions);
        let stats = ViewStats {
            num_table_cells: Some((num_rows, num_cols)),
            num_view_cells: Some((virtual_rows, virtual_cols)),
            is_filtered: virtual_rows != num_rows,
            is_group_by: !self.config.group_by.is_empty(),
            is_split_by: !self.config.split_by.is_empty(),
        };

        if !self.quiesced.get() {
            self.on_stats.emit(stats);
        }

        Ok(JsValue::UNDEFINED)
    }

    async fn internal_delete(&self) -> ApiResult<()> {
        if self.is_deleted.replace(true) {
            return Ok(());
        }

        let view = &self.view;
        if self.on_update.is_some() && !self.quiesced.get() {
            view.remove_update(self.callback_id.get()).await?;
        }

        view.delete().await?;
        Ok(())
    }
}

impl ViewSubscription {
    /// Create a new `ViewSubscription` with the provided Perspective `Table()`
    /// and `View()` pair.  During initialization, any necessary Perspective
    /// API events will be subscribed to and subsequently cleaned up via
    /// `Drop` trait.
    ///
    /// # Arguments
    /// * `table` - a Perspective `Table()`
    /// * `view` - a Perspective `View()` on this `table`.
    /// * `on_stats` - a callback for metadata notifications, from Perspective's
    ///   `View.on_update()`.
    pub async fn new(
        view: perspective_client::View,
        config: Rc<ViewConfig>,
        build_config: Rc<ViewConfig>,
        on_stats: Callback<ViewStats>,
        on_update: Option<Callback<()>>,
    ) -> Result<Self, ApiError> {
        let data = ViewSubscriptionData {
            view,
            config,
            build_config,
            on_stats,
            callback_id: Rc::default(),
            on_update,
            is_deleted: Rc::default(),
            quiesced: Rc::default(),
            dimensions: Rc::default(),
        };

        if data.on_update.is_some() {
            let emit = perspective_js::utils::LocalPollLoop::new({
                clone!(data);
                move |_| {
                    ApiFuture::spawn(data.clone().on_view_update());
                    Ok(JsValue::UNDEFINED)
                }
            });

            clone!(data.view, data.callback_id);
            let result = view
                .on_update(
                    Box::new(move |msg| emit.poll(msg)),
                    OnUpdateOptions::default(),
                )
                .await?;

            callback_id.set(result);
        }

        ApiFuture::spawn(data.clone().update_view_stats());
        Ok(Self { data })
    }

    /// It is possible to re-use a `ViewSubscription` without a costly
    /// resubscribe when the new config is engine-equivalent to the one the
    /// bound `View` was built from (placeholder-only differences); the
    /// snapshots still need updating so reads stay consistent with the run
    /// that adopted them.
    pub fn set_configs(&mut self, config: Rc<ViewConfig>, build_config: Rc<ViewConfig>) {
        self.data.config = config;
        self.data.build_config = build_config;
    }

    /// Getter for the underlying `View()`.
    pub const fn get_view(&self) -> &View {
        &self.data.view
    }

    /// The bound `View`'s latest known dimensions (`None` until the first
    /// fetch resolves).
    pub fn dimensions(&self) -> Option<ViewDimensionsResp> {
        self.data.dimensions.borrow().clone()
    }

    /// User-facing snapshot of the [`ViewConfig`] the bound `View` was
    /// constructed from (the persisted config at build time — global-filter
    /// overlay excluded). This is the [`ViewConfig`] consistent with the
    /// data the active plugin is currently rendering — not the live session
    /// config, which may have been mutated synchronously ahead of the next
    /// queued run.
    pub fn get_view_config(&self) -> Rc<ViewConfig> {
        self.data.config.clone()
    }

    /// The EFFECTIVE [`ViewConfig`] the bound `View` was built from
    /// (persisted config + global-filter overlay at build time). This is
    /// the value `Session::bind_view` compares a run's snapshot against to
    /// decide SKIP / REUSE / REBUILD.
    pub fn build_config(&self) -> Rc<ViewConfig> {
        self.data.build_config.clone()
    }

    /// Permanently detach this subscription from its `Session` — the engine
    /// `on_update` registration removed and both emit channels silenced
    /// (in-flight updates included) — leaving a bare keep-alive handle for a
    /// `View` that now feeds a derived `Table` rather than this panel.
    pub async fn quiesce(&self) -> ApiResult<()> {
        if self.data.quiesced.get() {
            return Ok(());
        }

        if self.data.on_update.is_some() {
            self.data
                .view
                .remove_update(self.data.callback_id.get())
                .await?;
        }

        self.data.quiesced.set(true);
        Ok(())
    }

    /// Delete this `View`. Neglecting to call this method before a
    /// `ViewSubscription` is dropped will result in a log warning, but the
    /// `View` will not leak.
    pub async fn delete(self) -> ApiResult<()> {
        self.data.internal_delete().await
    }

    pub fn dismiss(self) {
        self.data.is_deleted.set(true);
    }
}

// Conveniently lift [`ViewSubscription::delete`] to a commonly used storage
// container.
pub trait OptionViewSubscriptionExt {
    async fn delete(self) -> ApiResult<()>;
}

impl OptionViewSubscriptionExt for Option<ViewSubscription> {
    async fn delete(self) -> ApiResult<()> {
        if let Some(x) = self {
            x.delete().await?;
        }

        Ok(())
    }
}

impl Drop for ViewSubscription {
    fn drop(&mut self) {
        if !self.data.is_deleted.get() {
            tracing::debug!("View dropped without calling `delete()`");
            let view = self.data.clone();
            ApiFuture::spawn(async move { view.internal_delete().await })
        }
    }
}
