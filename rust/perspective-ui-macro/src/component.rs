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

use proc_macro2::{Delimiter, Ident, Spacing, TokenStream, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, Expr, ExprLit, FnArg, GenericArgument, GenericParam, ItemFn, Lit, Meta,
    MetaNameValue, Pat, PathArguments, Result, Type,
};

struct Prop {
    name: Ident,
    pattern: Pat,
    ty: Type,
    optional: bool,
    value: Type,
    dynamic: Option<Type>,
    docs: Vec<String>,
}

/// The source text of `tokens`, spaced as a type is written.
fn type_text(tokens: TokenStream, out: &mut String) {
    let mut is_word = false;
    let mut is_arrow = false;
    let mut is_quote = false;
    let mut is_apart = false;
    for token in tokens {
        let was_word = std::mem::take(&mut is_word);
        let was_arrow = std::mem::take(&mut is_arrow);
        let was_quote = std::mem::take(&mut is_quote);
        let was_apart = std::mem::take(&mut is_apart);
        match token {
            TokenTree::Group(group) => {
                if was_apart {
                    out.push(' ');
                }

                let (open, close) = match group.delimiter() {
                    Delimiter::Parenthesis => ("(", ")"),
                    Delimiter::Bracket => ("[", "]"),
                    Delimiter::Brace => ("{", "}"),
                    Delimiter::None => ("", ""),
                };

                out.push_str(open);
                type_text(group.stream(), out);
                out.push_str(close);
            },
            TokenTree::Punct(punct) => match punct.as_char() {
                ',' => out.push_str(", "),
                ';' => out.push_str("; "),
                '+' => out.push_str(" + "),
                '=' => out.push_str(" = "),
                '-' => {
                    is_arrow = true;
                    out.push_str(" -");
                },
                '>' if was_arrow => out.push_str("> "),
                '\'' if punct.spacing() == Spacing::Joint => {
                    if was_word {
                        out.push(' ');
                    }

                    out.push('\'');
                    is_quote = true;
                },
                other => out.push(other),
            },
            other => {
                if was_word {
                    out.push(' ');
                }

                let word = other.to_string();
                out.push_str(&word);
                is_word = true;
                is_apart = was_quote || matches!(&*word, "mut" | "const" | "dyn" | "impl");
            },
        }
    }
}

/// The text of the doc comments among `attrs`, or an error for any other
/// attribute.
fn docs_of(attrs: &[Attribute]) -> Result<Vec<String>> {
    attrs
        .iter()
        .map(|attr| match &attr.meta {
            Meta::NameValue(MetaNameValue {
                path,
                value:
                    Expr::Lit(ExprLit {
                        lit: Lit::Str(text),
                        ..
                    }),
                ..
            }) if path.is_ident("doc") => Ok(text.value().trim().to_owned()),
            _ => Err(Error::new(
                attr.span(),
                "a component property takes doc comments and no other attribute",
            )),
        })
        .collect()
}

/// The `# Properties` section of a component's documentation.
fn properties_doc(props: &[Prop]) -> Vec<String> {
    if props.is_empty() {
        return Vec::new();
    }

    let mut lines = vec![String::new(), "# Properties".to_owned(), String::new()];
    for prop in props {
        let mut line = format!("- `{}: ", prop.name);
        type_text(prop.value.to_token_stream(), &mut line);
        line.push('`');
        if prop.optional {
            line.push_str(" (optional)");
        }

        if !prop.docs.is_empty() {
            line.push_str(": ");
            line.push_str(&prop.docs.join(" "));
        }

        lines.push(line);
    }

    lines
}

/// The `T` of a type written as `name<T>`.
fn argument_of(ty: &Type, name: &str) -> Option<Type> {
    let Type::Path(path) = ty else {
        return None;
    };

    let segment = path.path.segments.last()?;
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };

    match (segment.ident == name, arguments.args.first()) {
        (true, Some(GenericArgument::Type(inner))) => Some(inner.clone()),
        _ => None,
    }
}

fn props_of(item: &ItemFn) -> Result<Vec<Prop>> {
    item.sig
        .inputs
        .iter()
        .map(|input| {
            let FnArg::Typed(input) = input else {
                return Err(Error::new(input.span(), "a component takes no `self`"));
            };

            let Pat::Ident(pattern) = &*input.pat else {
                return Err(Error::new(
                    input.pat.span(),
                    "a component property is written `name: Type`",
                ));
            };

            let docs = docs_of(&input.attrs)?;
            let inner = argument_of(&input.ty, "Option");
            let value = inner.clone().unwrap_or_else(|| (*input.ty).clone());

            Ok(Prop {
                name: pattern.ident.clone(),
                pattern: (*input.pat).clone(),
                ty: (*input.ty).clone(),
                optional: inner.is_some(),
                dynamic: argument_of(&value, "Dyn"),
                value,
                docs,
            })
        })
        .collect()
}

pub fn expand(args: TokenStream, item: ItemFn) -> Result<TokenStream> {
    if !args.is_empty() {
        return Err(Error::new(args.span(), "`#[component]` takes no arguments"));
    }

    let signature = &item.sig;
    let unsupported = signature
        .asyncness
        .map(|x| x.span())
        .or(signature.constness.map(|x| x.span()))
        .or(signature.unsafety.map(|x| x.span()))
        .or(signature.variadic.as_ref().map(|x| x.span()));

    if let Some(span) = unsupported {
        return Err(Error::new(span, "a component is a plain function"));
    }

    let mut type_names = Vec::new();
    for param in &signature.generics.params {
        match param {
            GenericParam::Type(x) => type_names.push(x.ident.clone()),
            other => {
                return Err(Error::new(
                    other.span(),
                    "a component's generic parameters are types",
                ));
            },
        }
    }

    let props = props_of(&item)?;
    let name = &signature.ident;
    let vis = &item.vis;
    let builder = format_ident!("{}Builder", name);
    let output = &signature.output;
    let block = &item.block;
    let (impl_generics, type_generics, where_clause) = signature.generics.split_for_impl();
    let type_params = signature.generics.params.iter().collect::<Vec<_>>();
    let (docs, attrs): (Vec<_>, Vec<_>) = item.attrs.iter().partition(|x| x.path().is_ident("doc"));
    let marker = quote! { ::core::marker::PhantomData<fn() -> (#(#type_names,)*)> };
    let body = if type_names.is_empty() {
        quote! { ; }
    } else {
        quote! { (#marker); }
    };

    let required = props.iter().filter(|x| !x.optional).collect::<Vec<_>>();

    let states = (0..required.len())
        .map(|i| format_ident!("__P{}", i))
        .collect::<Vec<_>>();

    let state_of = |prop: &Prop| {
        required
            .iter()
            .position(|x| x.name == prop.name)
            .map(|i| &states[i])
    };

    let fields = props.iter().map(|prop| {
        let field = &prop.name;
        match state_of(prop) {
            Some(state) => quote! { #field: #state },
            None => {
                let ty = &prop.ty;
                quote! { #field: #ty }
            },
        }
    });

    let initial = props.iter().map(|prop| {
        let field = &prop.name;
        if prop.optional {
            quote! { #field: ::core::option::Option::None }
        } else {
            quote! { #field: () }
        }
    });

    let setters = props.iter().map(|prop| {
        let field = &prop.name;
        let ty = &prop.value;
        let (parameter, value) = match &prop.dynamic {
            Some(inner) => (
                quote! { impl ::perspective_ui::IntoDyn<#inner> },
                quote! { ::perspective_ui::IntoDyn::into_dyn(value) },
            ),
            None => (quote! { #ty }, quote! { value }),
        };

        let value = if prop.optional {
            quote! { ::core::option::Option::Some(#value) }
        } else {
            value
        };

        let Some(state) = state_of(prop) else {
            return quote! {
                impl<#(#type_params,)* #(#states),*> #builder<#(#type_names,)* #(#states),*>
                #where_clause
                {
                    pub fn #field(mut self, value: #parameter) -> Self {
                        self.#field = #value;
                        self
                    }
                }
            };
        };

        let others = states.iter().filter(|x| *x != state);
        let before = states.iter().map(|x| {
            if x == state {
                quote! { () }
            } else {
                quote! { #x }
            }
        });

        let after = states.iter().map(|x| {
            if x == state {
                quote! { #ty }
            } else {
                quote! { #x }
            }
        });

        let moved = props.iter().filter(|x| x.name != prop.name).map(|x| {
            let other = &x.name;
            quote! { #other: self.#other }
        });

        quote! {
            impl<#(#type_params,)* #(#others),*> #builder<#(#type_names,)* #(#before),*>
            #where_clause
            {
                pub fn #field(self, value: #parameter) -> #builder<#(#type_names,)* #(#after),*> {
                    #builder {
                        #field: #value,
                        #(#moved,)*
                        __marker: ::core::marker::PhantomData,
                    }
                }
            }
        }
    });

    let required_types = required.iter().map(|x| &x.ty);
    let unset = required.iter().map(|_| quote! { () });
    let patterns = props.iter().map(|x| &x.pattern);
    let types = props.iter().map(|x| &x.ty);
    let names = props.iter().map(|x| &x.name);
    let properties = properties_doc(&props);
    Ok(quote! {
        #(#docs)*
        #(#[doc = #properties])*
        #vis struct #name #impl_generics #body

        #[doc(hidden)]
        #vis struct #builder<#(#type_names,)* #(#states),*> {
            #(#fields,)*
            __marker: #marker,
        }

        impl #impl_generics #name #type_generics #where_clause {
            #[doc(hidden)]
            pub fn builder() -> #builder<#(#type_names,)* #(#unset),*> {
                #builder {
                    #(#initial,)*
                    __marker: ::core::marker::PhantomData,
                }
            }

            #(#attrs)*
            #[allow(clippy::too_many_arguments)]
            fn __render(#(#patterns: #types),*) #output #block
        }

        #(#setters)*

        impl #impl_generics #builder<#(#type_names,)* #(#required_types),*> #where_clause {
            pub fn build(self) -> ::perspective_ui::View {
                let __entered = ::perspective_ui::__private::enter_component();
                <#name #type_generics>::__render(#(self.#names),*)
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use quote::quote;

    use super::*;

    fn text(tokens: TokenStream) -> String {
        let mut out = String::new();
        type_text(tokens, &mut out);
        out
    }

    #[test]
    fn a_type_is_spaced_as_it_is_written() {
        assert_eq!(text(quote! { Dyn<String> }), "Dyn<String>");
        assert_eq!(text(quote! { &'static str }), "&'static str");
        assert_eq!(
            text(quote! { Rc<dyn Fn() -> View> }),
            "Rc<dyn Fn() -> View>"
        );
        assert_eq!(
            text(quote! { &'static [(&'static str, &'static str)] }),
            "&'static [(&'static str, &'static str)]"
        );
        assert_eq!(
            text(quote! { Rc<dyn Fn(web_sys::DragEvent) + 'static> }),
            "Rc<dyn Fn(web_sys::DragEvent) + 'static>"
        );
        assert_eq!(text(quote! { &mut [u8; 4] }), "&mut [u8; 4]");
    }

    #[test]
    fn properties_are_listed_with_what_a_caller_passes() {
        let item: ItemFn = syn::parse_quote! {
            fn Panel(
                /// Shown at the top.
                title: Dyn<String>,
                class: Option<&'static str>,
            ) -> View {
                todo!()
            }
        };

        assert_eq!(properties_doc(&props_of(&item).unwrap()), [
            "",
            "# Properties",
            "",
            "- `title: Dyn<String>`: Shown at the top.",
            "- `class: &'static str` (optional)",
        ]);
    }

    #[test]
    fn an_attribute_on_a_property_is_an_error() {
        let item: ItemFn = syn::parse_quote! {
            fn Panel(#[prop] title: String) -> View {
                todo!()
            }
        };

        assert!(props_of(&item).is_err());
    }
}
