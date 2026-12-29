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

use std::cell::{Ref, RefCell, RefMut};
use std::rc::Rc;

use crate::components::viewer::{Link, PerspectiveViewer, PerspectiveViewerProps};

/// The mounted view of a `<perspective-viewer>`, which is unmounted when
/// dropped.
pub struct Mounted {
    _root: perspective_ui::Root,
    link: Link,
}

impl Mounted {
    /// What runs the root's handlers.
    pub fn link(&self) -> &Link {
        &self.link
    }
}

/// The view of a `<perspective-viewer>`, which is `None` once the element is
/// deleted.
#[derive(Clone)]
pub struct Root(Rc<RefCell<Option<Mounted>>>);

// We want to use libraries that are designed to require thread-safety, in the
// JavaScript environment that (currently) does not allow threads. If we were
// to implement a threaded build, we'd need to replace with true
// synchronization.
unsafe impl Send for Root {}
unsafe impl Sync for Root {}

impl Root {
    pub fn new(shadow_root: web_sys::Element, props: PerspectiveViewerProps) -> Self {
        let (root, link) = PerspectiveViewer::mount(&shadow_root, props);
        Self(Rc::new(RefCell::new(Some(Mounted { _root: root, link }))))
    }

    pub fn borrow(&self) -> Ref<'_, Option<Mounted>> {
        self.0.borrow()
    }

    pub fn borrow_mut(&self) -> RefMut<'_, Option<Mounted>> {
        self.0.borrow_mut()
    }
}
