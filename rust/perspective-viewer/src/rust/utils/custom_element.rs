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

//! Utilities for building JavaScript Custom Elements with Rust.

use wasm_bindgen::prelude::*;

#[wasm_bindgen(inline_js = r#"
    const CLASSES = new Map();

    export function bootstrap(psp, name, clsname, statics, static_getters) {
        if (CLASSES.has(name)) {
            return;
        }

        const cls = psp[clsname];
        const proto = cls.prototype;
        class x extends HTMLElement {
            constructor() {
                super();
                this._instance = new cls(this);
            }
        }

        const names = Object.getOwnPropertyNames(proto);
        for (const key of names.filter((x) => x !== "constructor")) {
            if ('get' in Object.getOwnPropertyDescriptor(proto, key)) {
                Object.defineProperty(x.prototype, key, {
                    get: function() {
                        return this._instance[key];
                    }
                });
            } else {
                Object.defineProperty(x.prototype, key, {
                    value: function(...args) {
                        return this._instance[key].call(this._instance, ...args);
                    }
                });
            }
        }

        for (const key of statics) {
            Object.defineProperty(x, key, {
                value: function(...args) {
                    return psp[key].call(psp, ...args);
                }
            });
        }

        for (const key of static_getters) {
            Object.defineProperty(x, key, {
                get: function() {
                    return psp[key].call(psp);
                }
            });
        }

        CLASSES.set(name, x);
    }

    export function bootstrap_plain(name) {
        if (!CLASSES.has(name)) {
            CLASSES.set(name, class extends HTMLElement {});
        }
    }

    export function define(registry) {
        for (const [name, cls] of CLASSES) {
            const existing = registry.get(name);
            if (existing === undefined) {
                registry.define(name, cls);
            } else if (existing !== cls) {
                console.warn(`Custom element "${name}" is already registered; skipping duplicate registration (Perspective was loaded more than once on this page).`);
            }
        }
    }

    export function create_element(tag, registry) {
        return document.createElement(tag, { customElementRegistry: registry ?? undefined });
    }
"#)]
extern "C" {
    #[wasm_bindgen(js_name = "bootstrap")]
    fn js_bootstrap(
        psp: &JsValue,
        name: &str,
        cls: &str,
        statics: js_sys::Array,
        static_getters: js_sys::Array,
    ) -> JsValue;

    #[wasm_bindgen(js_name = "bootstrap_plain")]
    fn js_bootstrap_plain(name: &str);

    #[wasm_bindgen(js_name = "define")]
    fn js_define(registry: &JsValue);

    #[wasm_bindgen(js_name = "create_element")]
    fn js_create_element(tag: &str, registry: &JsValue) -> web_sys::Element;
}

#[wasm_bindgen(inline_js = r#"
    export function attach_shadow(elem, registry) {
        return elem.attachShadow({ mode: "open", customElementRegistry: registry ?? undefined });
    }
"#)]
extern "C" {
    #[wasm_bindgen(js_name = "attach_shadow")]
    fn js_attach_shadow(elem: &web_sys::Element, registry: &JsValue) -> web_sys::ShadowRoot;
}

#[wasm_bindgen(inline_js = r#"
    export function registry_of(elem) {
        return elem.customElementRegistry ?? undefined;
    }
"#)]
extern "C" {
    #[wasm_bindgen(js_name = "registry_of")]
    fn js_registry_of(elem: &web_sys::Element) -> JsValue;
}

thread_local! {
    static INTERNAL_REGISTRY: std::cell::RefCell<JsValue> = const { std::cell::RefCell::new(JsValue::UNDEFINED) };
}

/// A trait which allows the [`define_web_component`] method to create a
/// Custom Element (which must by definition inherit from `HTMLElement`) from
/// a `[wasm_bindgen]` annotated Rust struct (for which this trait is
/// implemented).
pub trait CustomElementMetadata {
    /// The name of the element to register.
    const CUSTOM_ELEMENT_NAME: &'static str;

    /// [optional] The names of the methods which should be static on the
    /// element.
    const STATICS: &'static [&'static str] = [].as_slice();

    /// [optional] The names of the module functions which should be static
    /// getters on the element.
    const STATIC_GETTERS: &'static [&'static str] = [].as_slice();

    /// [optional] The name of the Rust struct.
    const TYPE_NAME: &'static str = std::any::type_name::<Self>();

    /// [optional] A custom implementation of struct name to class name.
    #[must_use]
    fn struct_name() -> &'static str {
        match &Self::TYPE_NAME.rfind(':') {
            Some(pos) => &Self::TYPE_NAME[pos + 1..],
            None => Self::TYPE_NAME,
        }
    }
}

/// Build the Custom Element class for `T`, to be registered by
/// [`define_web_components`].
pub fn define_web_component<T: CustomElementMetadata>(module: &JsValue) {
    js_bootstrap(
        module,
        T::CUSTOM_ELEMENT_NAME,
        T::struct_name(),
        T::STATICS.iter().cloned().map(JsValue::from).collect(),
        T::STATIC_GETTERS
            .iter()
            .cloned()
            .map(JsValue::from)
            .collect(),
    );
}

/// Build an empty Custom Element class for `name`, to be registered by
/// [`define_web_components`].
pub fn define_plain_web_component(name: &str) {
    js_bootstrap_plain(name);
}

/// Register every built Custom Element class with `registry`, skipping tag
/// names it already defines.
pub fn define_web_components(registry: &JsValue) {
    js_define(registry);
}

/// Set the registry holding this crate's private element dependencies.
pub fn set_internal_registry(registry: JsValue) {
    INTERNAL_REGISTRY.with_borrow_mut(|x| *x = registry);
}

/// The registry holding this crate's private element dependencies.
pub fn internal_registry() -> JsValue {
    INTERNAL_REGISTRY.with_borrow(|x| x.clone())
}

/// The registry `elem` was created in.
pub fn element_registry(elem: &web_sys::Element) -> JsValue {
    js_registry_of(elem)
}

/// Create a `tag` element bound to `registry`, or to the global registry when
/// `registry` is `undefined`.
pub fn create_scoped_element(tag: &str, registry: &JsValue) -> web_sys::Element {
    js_create_element(tag, registry)
}

/// Attach an open `ShadowRoot` to `elem` whose content resolves against
/// `registry`.
pub fn attach_scoped_shadow(elem: &web_sys::Element, registry: &JsValue) -> web_sys::ShadowRoot {
    js_attach_shadow(elem, registry)
}
