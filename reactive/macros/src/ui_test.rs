//! Matrix cases are independent libtest tests, so every failure is reported
//! with a reproducible name, and setup runs afresh for every contract.
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{Error, Expr, Ident, ItemFn, LitStr, Token, parse_macro_input, punctuated::Punctuated};

pub fn expand(attr: TokenStream, item: TokenStream, component: bool) -> TokenStream {
    let marker = if component && !attr.is_empty() {
        Some(parse_macro_input!(attr as Ident))
    } else if !attr.is_empty() {
        return Error::new(proc_macro2::Span::call_site(), "expected #[ui_test]")
            .to_compile_error()
            .into();
    } else {
        None
    };
    let input = parse_macro_input!(item as ItemFn);
    generate(input, component, marker)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn generate(mut input: ItemFn, component: bool, marker: Option<Ident>) -> syn::Result<Tokens> {
    let mut devices = vec![format_ident!("desktop")];
    let mut themes = vec![format_ident!("light")];
    let mut locales = vec![LitStr::new("en", proc_macro2::Span::call_site())];
    let mut contracts = Vec::<Ident>::new();
    let mut attrs = vec![];
    let name = &input.sig.ident;
    for attr in core::mem::take(&mut input.attrs) {
        let parse = || {
            attr.parse_args_with(Punctuated::<Ident, Token![,]>::parse_terminated)
                .map(|list| list.into_iter().collect::<Vec<_>>())
        };
        if attr.path().is_ident("devices") {
            devices = parse()?;
        } else if attr.path().is_ident("themes") {
            themes = parse()?;
        } else if attr.path().is_ident("locales") {
            locales = attr
                .parse_args_with(Punctuated::<Expr, Token![,]>::parse_terminated)?
                .into_iter()
                .map(|expr| match expr {
                    Expr::Path(ref p) if p.path.get_ident().is_some() => {
                        let id = p.path.get_ident().unwrap();
                        Ok(LitStr::new(&id.to_string(), id.span()))
                    }
                    Expr::Lit(syn::ExprLit {
                        lit: syn::Lit::Str(s),
                        ..
                    }) => Ok(s),
                    other => Err(Error::new_spanned(
                        other,
                        "expected locale tag, e.g. en, \"es-MX\"",
                    )),
                })
                .collect::<syn::Result<_>>()?;
        } else if component && attr.path().is_ident("contracts") {
            contracts = parse()?;
        } else if attr.path().is_ident("ignore") || attr.path().is_ident("should_panic") {
            attrs.push(attr);
        } else {
            if attr.path().is_ident("cfg") {
                attrs.push(attr.clone());
            }
            input.attrs.push(attr);
        }
    }
    if devices.is_empty()
        || themes.is_empty()
        || locales.is_empty()
        || (component && contracts.is_empty())
    {
        return Err(Error::new_spanned(
            name,
            "test matrix must not be empty, component tests require #[contracts(...)]",
        ));
    }
    let arity = input.sig.inputs.len();
    if arity > 1 || (!component && arity != 1) || input.sig.asyncness.is_some() {
        return Err(Error::new_spanned(
            &input.sig,
            "expected fn test(app: &mut TestApp) or a synchronous component fixture taking zero arguments or &mut Ui",
        ));
    }
    let mut output = quote!(#input);
    let base = quote!(::craft_ui::testing);
    for device in devices {
        let screen = match device.to_string().as_str() {
            "phone" => quote!(#base::Device::Phone),
            "tablet" => quote!(#base::Device::Tablet),
            "desktop" => quote!(#base::Device::Desktop),
            _ => {
                return Err(Error::new_spanned(
                    device,
                    "expected phone, tablet, or desktop",
                ));
            }
        };
        for theme in &themes {
            let appearance = match theme.to_string().as_str() {
                "light" => quote!(#base::Appearance::Light),
                "dark" => quote!(#base::Appearance::Dark),
                _ => return Err(Error::new_spanned(theme, "expected light or dark")),
            };
            for locale in &locales {
                let lang = locale.value().to_lowercase().replace('-', "_");
                if lang.is_empty() || !lang.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                    return Err(Error::new_spanned(
                        locale,
                        "expected a language tag such as \"en-US\"",
                    ));
                }
                let emit = |test: Ident, body: Tokens| {
                    quote! {
                        #(#attrs)*
                        #[test]
                        fn #test() {
                            let mut app = #base::TestApp::new(#screen, #appearance, #locale);
                            #body
                            app.expect_valid_frames();
                        }
                    }
                };
                if component {
                    let fixture = if arity == 1 {
                        quote!(#name(cx))
                    } else {
                        quote!(#name())
                    };
                    let prefix = marker.as_ref().map_or_else(String::new, |m| {
                        format!("{}_", m.to_string().to_lowercase())
                    });
                    for contract in &contracts {
                        let suffix = contract.to_string().to_lowercase();
                        let test = format_ident!("{name}_{prefix}{suffix}_{device}_{theme}_{lang}");
                        output.extend(emit(
                            test,
                            quote! {
                                app.mount(|cx| ::craft_ui::rx::IntoView::into_view(#fixture));
                                app.check(#base::Contract::#contract);
                            },
                        ));
                    }
                } else {
                    let test = format_ident!("{name}_{device}_{theme}_{lang}");
                    output.extend(emit(test, quote! { let () = #name(&mut app); }));
                }
            }
        }
    }
    Ok(output)
}
