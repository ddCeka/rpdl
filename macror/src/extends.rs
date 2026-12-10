use {
    proc_macro2::TokenStream,
    quote::quote,
    syn::{Ident, ItemFn, Result, parse::Parse},
};

pub(crate) struct ExtendsConfig {
    target: Ident,
}

impl Parse for ExtendsConfig {
    fn parse(input: syn::parse::ParseStream) -> Result<Self> {
        let target: Ident = input.parse()?;
        Ok(ExtendsConfig { target })
    }
}

pub(crate) fn expand_extends(config: ExtendsConfig, input: ItemFn) -> Result<TokenStream> {
    let target = &config.target;
    let fn_vis = &input.vis;
    let fn_sig = &input.sig;
    let fn_block = &input.block;
    let fn_attrs = &input.attrs;

    Ok(quote! {
        impl #target {
            #(#fn_attrs)*
            #fn_vis #fn_sig #fn_block
        }
    })
}
