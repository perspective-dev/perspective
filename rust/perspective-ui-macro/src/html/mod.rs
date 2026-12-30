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

mod scan;

use proc_macro2::{Ident, Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::spanned::Spanned;

use self::scan::{Block, Once, PartKind, Scanned};

/// How the bindings of one template are shared among observers.
#[derive(Clone, Copy, PartialEq)]
pub enum Grouping {
    /// One observer for each binding.
    PerBinding,

    /// One observer for the template, which computes the bindings whose
    /// fields changed.
    Selective,
}

/// Where the code which sets up one template's positions is going.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    /// Inside the update function, which exists.
    Body,

    /// At the top of an `html!`, before its update function exists.
    Early,

    /// At the top of an `html!`, after its update function exists.
    Late,
}

struct Expand {
    grouping: Grouping,
    private: TokenStream,
    nodes: Ident,
    cursor: Ident,
    key: Ident,
    context: Ident,
    view: Ident,
}

/// The slot of each of `scanned`'s positions which is a template of its
/// own, after the slots of its bindings.
fn slots(scanned: &Scanned) -> Vec<Option<usize>> {
    let mut next = scanned.parts.len();
    let slots = scanned.once.iter().map(|x| {
        let is_template = matches!(
            x,
            Once::Block { .. }
                | Once::Component {
                    children: Some(_),
                    ..
                }
        );

        is_template.then(|| {
            next += 1;
            next - 1
        })
    });

    slots.collect()
}

/// The names `scanned`'s positions write to and listen for, each once.
fn names(scanned: &Scanned) -> Vec<&str> {
    let written = scanned.parts.iter().filter_map(|x| match &x.kind {
        PartKind::Text => None,
        PartKind::Attr(name) | PartKind::Prop(name) | PartKind::Class(name) => Some(name),
    });

    let heard = scanned.once.iter().filter_map(|x| match x {
        Once::Listen { event, .. } => Some(event),
        _ => None,
    });

    let mut names = Vec::<&str>::new();
    for name in written.chain(heard) {
        if !names.contains(&name.as_str()) {
            names.push(name);
        }
    }

    names
}

/// The number of `name` among `names`.
fn number(names: &[&str], name: &str) -> u32 {
    names.iter().position(|x| *x == name).unwrap_or_default() as u32
}

impl Expand {
    fn new(grouping: Grouping) -> Self {
        let local = |name: &str| Ident::new(name, Span::mixed_site());
        Self {
            grouping,
            private: quote! { ::perspective_ui::__private },
            nodes: local("__nodes"),
            cursor: local("__cursor"),
            key: local("__key"),
            context: local("__context"),
            view: local("__view"),
        }
    }

    /// The statements which make a copy of `scanned`'s template.
    fn copy(&self, scanned: &Scanned, names: &[&str]) -> TokenStream {
        let Self { private, nodes, .. } = self;
        let html = &scanned.html;
        let marks = scanned.marks;
        let edges = scanned.edges();
        let names = names.join(" ");
        quote! {
            static __TEMPLATE: #private::Template =
                #private::Template::new(#html, #marks, #edges, #names);

            let #nodes = #private::Template::instantiate(&__TEMPLATE);
        }
    }

    /// The statement which binds `scanned`'s reactive positions to the
    /// update function of `context`.
    fn bind(
        &self,
        scanned: &Scanned,
        names: &[&str],
        context: &TokenStream,
    ) -> Option<TokenStream> {
        let Self { private, nodes, .. } = self;
        let each = self.grouping == Grouping::PerBinding;
        let table = scanned.parts.iter().map(|x| {
            let index = x.index;
            let (kind, name) = match &x.kind {
                PartKind::Text => return quote! { #private::Part::text(#index) },
                PartKind::Attr(name) => (quote! { attr }, name),
                PartKind::Prop(name) if matches!(name.as_str(), "value" | "checked") => {
                    (quote! { live }, name)
                },
                PartKind::Prop(name) => (quote! { prop }, name),
                PartKind::Class(name) => (quote! { class }, name),
            };

            let name = number(names, name);
            quote! { #private::Part::#kind(#index, #name) }
        });

        (!scanned.parts.is_empty()).then(|| {
            quote! {
                const __PARTS: &[#private::Part] = &[#(#table),*];
                #private::Instance::bind(&#nodes, __PARTS, #each, #context);
            }
        })
    }

    /// The statement which sets up one position which is evaluated once,
    /// or the part of it which belongs to `stage`.
    fn once(
        &self,
        once: &Once,
        names: &[&str],
        slot: Option<usize>,
        context: &TokenStream,
        stage: Stage,
    ) -> Option<TokenStream> {
        let Self { private, nodes, .. } = self;
        let now = stage != Stage::Late;
        match once {
            Once::Listen {
                index,
                event,
                ty,
                flags,
                expr,
            } => now.then(|| {
                let ty = Ident::new(ty, Span::call_site());
                let event = number(names, event);
                quote! {
                    #[allow(unused_braces)]
                    #private::Instance::listen::<::perspective_ui::web_sys::#ty, _>(
                        &#nodes, #index, #event, #flags, #expr,
                    );
                }
            }),
            Once::Ref { index, expr } => now.then(|| {
                quote! {
                    #[allow(unused_braces)]
                    #private::Instance::set_ref(&#nodes, #index, &#expr);
                }
            }),
            Once::Insert { index, expr } => now.then(|| {
                quote! {
                    #private::Instance::insert(
                        &#nodes, #index, ::perspective_ui::IntoView::into_view(#expr),
                    );
                }
            }),
            Once::Component {
                index,
                path,
                span,
                props,
                children,
            } => {
                let start = quote! { #path::builder() };
                let builder = props
                    .iter()
                    .fold(start, |builder, (name, value, is_optional)| {
                        if !is_optional {
                            return quote! { #builder.#name(#value) };
                        }

                        let span = Span::mixed_site().located_at(name.span());
                        let held = Ident::new("__builder", span);
                        quote_spanned! { span => {
                            let #held = #builder;
                            match #value {
                                ::core::option::Option::Some(__value) => #held.#name(__value),
                                ::core::option::Option::None => #held,
                            }
                        } }
                    });

                let build = quote_spanned! { *span => .build() };
                let children = children.as_ref().zip(slot).map(|(_, slot)| {
                    quote_spanned! { *span =>
                        .children(::perspective_ui::Children::new(#context, #slot))
                    }
                });

                let held = Ident::new(&format!("__builder_{index}"), Span::mixed_site());
                match (stage, children) {
                    (Stage::Body, children) | (Stage::Early, children @ None) => Some(quote! {
                        #[allow(unused_braces)]
                        #private::Instance::insert(&#nodes, #index, #builder #children #build);
                    }),
                    (Stage::Early, Some(_)) => Some(quote! {
                        #[allow(unused_braces)]
                        let #held = #builder;
                    }),
                    (Stage::Late, Some(children)) => Some(quote! {
                        #private::Instance::insert(&#nodes, #index, #held #children #build);
                    }),
                    (Stage::Late, None) => None,
                }
            },
            Once::Block { index, block } => (stage != Stage::Early).then(|| {
                let method = match block {
                    Block::For { .. } => quote! { each },
                    Block::If { .. } | Block::Match { .. } => quote! { when },
                };

                quote! { #private::Instance::#method(&#nodes, #index, #slot, #context); }
            }),
        }
    }

    /// The arms of the update function for `scanned`: one for its
    /// bindings, or one for each, and one for each template inside it.
    fn arms(&self, scanned: &Scanned) -> TokenStream {
        let Self {
            private, cursor, ..
        } = self;

        let pushes = scanned.parts.iter().map(|x| {
            let expr = &x.expr;
            quote! { #private::Cursor::push(#cursor, ::core::convert::Into::into(#expr)) }
        });

        let bindings = match self.grouping {
            Grouping::Selective if scanned.parts.len() > 1 => {
                let pushes = pushes.enumerate().map(|(i, push)| {
                    quote! {
                        if #private::Cursor::wants(#cursor, #i) {
                            #[allow(unused_braces)]
                            #push;
                        }
                    }
                });

                quote! { 0usize => { #(#pushes)* }, }
            },
            _ => {
                let arms = pushes.enumerate().map(|(i, push)| {
                    quote! {
                        #[allow(unused_braces)]
                        #i => #push,
                    }
                });

                quote! { #(#arms)* }
            },
        };

        let templates = scanned.once.iter().zip(slots(scanned)).map(|(once, slot)| {
            let slot = slot?;
            match once {
                Once::Block { block, .. } => Some(self.block(slot, block)),
                Once::Component {
                    children: Some(children),
                    ..
                } => {
                    let body = self.body(children);
                    Some(quote! {
                        #slot => #private::Cursor::children(#cursor, |#cursor| #body),
                    })
                },
                _ => None,
            }
        });

        quote! { #bindings #(#templates)* }
    }

    /// The arm of the update function for one block: its key, and the way
    /// from a key into the template built for it.
    fn block(&self, slot: usize, block: &Block) -> TokenStream {
        let Self { cursor, key, .. } = self;
        let clone = |span: Span, value: TokenStream| {
            quote_spanned! { span => ::perspective_ui::__private::clone(#value) }
        };

        let (span, method, value, route) = match block {
            Block::If {
                condition,
                pattern: None,
                then,
                otherwise,
            } => {
                let then = self.body(then);
                let otherwise = otherwise.as_ref().map(|x| self.body(x));
                (
                    condition.span(),
                    "when",
                    quote! { || -> ::core::primitive::bool { #condition } },
                    quote! { if *#key { #then } else { #otherwise } },
                )
            },
            Block::If {
                condition,
                pattern: Some(pattern),
                then,
                otherwise,
            } => {
                let then = self.body(then);
                let otherwise = otherwise.as_ref().map(|x| self.body(x));
                let stored = clone(condition.span(), quote! { #key });
                (
                    condition.span(),
                    "when",
                    quote! { || #condition },
                    quote! { if let #pattern = #stored { #then } else { #otherwise } },
                )
            },
            Block::Match {
                span,
                scrutinee,
                arms,
            } => {
                let value = Ident::new("__value", Span::mixed_site());
                let arm = Ident::new("__arm", Span::mixed_site());
                let keyword = quote_spanned! { *span => match };
                let computed = clone(scrutinee.span(), quote! { &#value });
                let stored = clone(scrutinee.span(), quote! { &#key.1 });
                let chosen = arms.iter().enumerate().map(|(i, x)| {
                    let pattern = &x.pattern;
                    let guard = x.guard.as_ref().map(|x| quote! { if #x });
                    quote! { #pattern #guard => #i, }
                });

                let routes = arms.iter().enumerate().map(|(i, x)| {
                    let pattern = &x.pattern;
                    let body = self.body(&x.body);
                    quote! { (#i, #pattern) => #body, }
                });

                (
                    scrutinee.span(),
                    "when",
                    quote! {
                        || {
                            let #value = #scrutinee;
                            #[allow(unused_variables)]
                            let #arm: ::core::primitive::usize = #keyword #computed {
                                #(#chosen)*
                            };

                            (#arm, #value)
                        }
                    },
                    quote! {
                        match (#key.0, #stored) {
                            #(#routes)*
                            _ => (),
                        }
                    },
                )
            },
            Block::For {
                pattern,
                items,
                body,
            } => {
                let body = self.body(body);
                let stored = clone(items.span(), quote! { #key });
                (items.span(), "each", quote! { || #items }, quote! {
                    let #pattern = #stored;
                    #body
                })
            },
        };

        let method = Ident::new(method, span);
        quote_spanned! { span =>
            #slot => ::perspective_ui::__private::Cursor::#method(
                #cursor,
                #value,
                |#key, #cursor| { #route },
            ),
        }
    }

    /// The part of the update function for a template inside an `html!`:
    /// an arm which builds it, and the arms of its own positions.
    fn body(&self, scanned: &Scanned) -> TokenStream {
        let Self {
            private,
            nodes,
            cursor,
            view,
            ..
        } = self;

        let context = quote! { #private::Cursor::context(#cursor) };
        let names = names(scanned);
        let copy = self.copy(scanned, &names);
        let bind = self.bind(scanned, &names, &context);
        let slots = slots(scanned);
        let once = scanned.once.iter().zip(&slots);
        let once =
            once.filter_map(|(once, slot)| self.once(once, &names, *slot, &context, Stage::Body));
        let arms = self.arms(scanned);
        quote! {
            match #private::Cursor::slot(#cursor) {
                ::core::primitive::usize::MAX => {
                    let #view = {
                        #copy
                        #(#once)*
                        #bind
                        #private::Instance::view(#nodes)
                    };

                    #private::Cursor::built(#cursor, #view)
                },
                #arms
                _ => (),
            }
        }
    }

    /// The code for a whole `html!`.
    fn top(&self, scanned: &Scanned) -> TokenStream {
        let Self {
            private,
            nodes,
            cursor,
            ..
        } = self;

        let held = &self.context;
        let context = quote! { &#held };
        let errors = scanned.errors.iter().map(syn::Error::to_compile_error);
        let names = names(scanned);
        let copy = self.copy(scanned, &names);
        let slots = slots(scanned);
        let staged = |stage: Stage| {
            let once = scanned.once.iter().zip(&slots);
            once.filter_map(|(once, slot)| self.once(once, &names, *slot, &context, stage))
                .collect::<Vec<_>>()
        };

        let early = staged(Stage::Early);
        let late = staged(Stage::Late);
        let has_update = !scanned.parts.is_empty() || slots.iter().any(Option::is_some);
        let bind = self.bind(scanned, &names, &context);
        let update = has_update.then(|| {
            let arms = self.arms(scanned);
            quote! {
                let #held = #private::Context::new(
                    move |#cursor: &mut #private::Cursor<'_>| match #private::Cursor::slot(#cursor) {
                        #arms
                        _ => (),
                    },
                );
            }
        });

        quote! {
            {
                #(#errors;)*
                #copy
                #(#early)*
                #update
                #(#late)*
                #bind
                #private::Instance::view(#nodes)
            }
        }
    }
}

/// The code for one `html!`: a template, the positions set up once, and
/// the update function, with its bindings shared among observers by
/// `grouping`.
pub fn expand(input: TokenStream, grouping: Grouping) -> TokenStream {
    Expand::new(grouping).top(&scan::scan(input))
}

#[cfg(test)]
mod tests {
    use quote::quote;

    use super::*;

    #[test]
    fn each_name_of_a_template_is_listed_once() {
        let out = scan::scan(quote! {
            <a title={a} class:on={b} prop:title={c} onclick={d} on:on={e}>{f}</a>
        });

        let names = names(&out);
        assert_eq!(names, ["title", "on", "click"]);
        assert_eq!(number(&names, "click"), 2);
    }

    #[test]
    fn a_template_is_made_with_its_names() {
        let out = expand(quote! { <a title={a} onclick={b} /> }, Grouping::Selective);
        let out = out.to_string().replace(' ', "");
        assert!(out.contains(r#","titleclick")"#));
        assert!(out.contains("Part::attr(0u32,0u32)"));
        assert!(out.contains("0u32,1u32,0u32,{b}"));
    }

    #[test]
    fn value_and_checked_are_compared_with_the_element() {
        let out = expand(
            quote! { <input prop:value={a} prop:checked={b} prop:title={c} /> },
            Grouping::Selective,
        );
        let out = out.to_string().replace(' ', "");
        assert!(out.contains("Part::live(0u32,0u32)"));
        assert!(out.contains("Part::live(0u32,1u32)"));
        assert!(out.contains("Part::prop(0u32,2u32)"));
    }

    #[test]
    fn a_template_sets_up_its_blocks_before_its_bindings() {
        let select = quote! { <select prop:value={a}>for x in b { <option /> }</select> };
        let nested = quote! { if c { #select } };
        for input in [select, nested] {
            let out = expand(input, Grouping::Selective);
            let out = out.to_string().replace(' ', "");
            let each = out.find("Instance::each(").unwrap();
            let bind = out.find("Instance::bind(").unwrap();
            assert!(each < bind);
        }
    }
}
