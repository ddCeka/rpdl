use {
    proc_macro2::TokenStream,
    quote::quote,
    syn::{Error, ItemFn, Result, ReturnType, Token, Type, parse::Parse},
};

pub struct MainConfig {
    is_async: bool,
}

impl Parse for MainConfig {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        if input.is_empty() {
            return Ok(MainConfig { is_async: false });
        }

        let lookahead = input.lookahead1();
        if lookahead.peek(syn::Ident) {
            let ident: syn::Ident = input.parse()?;
            if ident == "async" {
                return Ok(MainConfig { is_async: true });
            }
            return Err(Error::new_spanned(
                ident,
                "expected `async` or no parameters",
            ));
        }

        Err(lookahead.error())
    }
}

fn is_result_type(ty: &Type) -> bool {
    if let Type::Path(type_path) = ty
        && let Some(segment) = type_path.path.segments.last()
    {
        return segment.ident == "Result";
    }
    false
}

pub(crate) fn expand_main(config: MainConfig, mut input: ItemFn) -> Result<TokenStream> {
    let original_name = &input.sig.ident;

    if !input.sig.inputs.is_empty() {
        return Err(Error::new_spanned(
            &input.sig.inputs,
            "main function with #[macror::main] cannot have parameters",
        ));
    }

    let fn_vis = &input.vis;
    let fn_attrs = &input.attrs;
    let fn_block = &input.block;
    let stmts = &fn_block.stmts;

    let renamed_fn = quote::format_ident!("__macror_inner_{}", original_name);

    let (new_return_type, needs_ok_wrap) = match &input.sig.output {
        ReturnType::Default => (
            quote! { -> ::std::result::Result<(), ::std::boxed::Box<dyn ::std::error::Error>> },
            true,
        ),
        ReturnType::Type(arrow, ty) if is_result_type(ty) => (quote! { #arrow #ty }, false),
        ReturnType::Type(arrow, ty) => (
            quote! { #arrow ::std::result::Result<#ty, ::std::boxed::Box<dyn ::std::error::Error>> },
            false,
        ),
    };

    let inner_body = if needs_ok_wrap {
        quote! {
            #(#stmts)*
            ::std::result::Result::Ok(())
        }
    } else {
        quote! {
            #(#stmts)*
        }
    };

    let error_handler = quote! {
        ::std::eprintln!("Error: {}", e);
        let mut source = ::std::error::Error::source(&*e);
        while let ::std::option::Option::Some(cause) = source {
            ::std::eprintln!("Caused by: {}", cause);
            source = ::std::error::Error::source(cause);
        }
        ::std::process::exit(1);
    };

    if config.is_async {
        if input.sig.asyncness.is_none() {
            input.sig.asyncness = Some(Token![async](proc_macro2::Span::call_site()));
        }

        Ok(quote! {
            #(#fn_attrs)*
            async fn #renamed_fn() #new_return_type {
                #inner_body
            }

            #fn_vis fn main() {
                ::tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("Failed to build Tokio runtime")
                    .block_on(async {
                        if let ::std::result::Result::Err(e) = #renamed_fn().await {
                            #error_handler
                        }
                    })
            }
        })
    } else {
        if input.sig.asyncness.is_some() {
            return Err(Error::new_spanned(
                input.sig.asyncness,
                "function is async but `async` parameter not specified in macro",
            ));
        }

        Ok(quote! {
            #(#fn_attrs)*
            fn #renamed_fn() #new_return_type {
                #inner_body
            }

            #fn_vis fn main() {
                if let ::std::result::Result::Err(e) = #renamed_fn() {
                    #error_handler
                }
            }
        })
    }
}
