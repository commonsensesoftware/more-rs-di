use super::{Constructor, DeriveContext, Fields, InjectedCallSite, MacroTarget};
use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{format_ident, quote, quote_spanned};
use syn::{spanned::Spanned, Error, FnArg, GenericParam, Generics, Ident, Result, Type};

pub struct InjectableTrait;

impl InjectableTrait {
    pub fn derive<'a>(context: &'a DeriveContext<'a>) -> Result<TokenStream> {
        let (callsites, types) = match *context.target() {
            MacroTarget::Method(method) => (
                Constructor::visit(method)?,
                method
                    .inputs
                    .iter()
                    .filter_map(|input| match input {
                        FnArg::Typed(arg) => Some(&*arg.ty),
                        FnArg::Receiver(_) => None,
                    })
                    .collect::<Vec<_>>(),
            ),
            MacroTarget::Struct(struct_) => (Fields::visit(struct_)?, struct_.fields.iter().map(|f| &f.ty).collect()),
        };
        let deps = callsites.iter().filter_map(|c| c.dependency.as_ref());
        let service = if context.is_trait() {
            let svc = context.service.iter();
            quote! { dyn #(#svc)+* }
        } else {
            quote! { Self }
        };

        let implementation = &context.implementation;
        let depends_on = quote! { #(.depends_on(#deps))* };
        let (generics, _, where_) = context.generics.split_for_impl();
        let inject_once = Self::inject_once(context, &callsites, &types)?;
        let (prelude, args) = Self::resolve(&callsites);
        let activate = match *context.target() {
            MacroTarget::Method(method) => {
                let fn_ = &method.ident;
                quote! { Self::#fn_(#(#args),*) }
            }
            MacroTarget::Struct(struct_) => match &struct_.fields {
                syn::Fields::Named(fields) => {
                    let names = fields.named.iter().map(|f| f.ident.as_ref().unwrap());
                    quote! { Self { #(#names: #args),* } }
                }
                syn::Fields::Unnamed(_) => quote! { Self(#(#args),*) },
                syn::Fields::Unit => quote! { Self },
            },
        };
        let (activate, activate_mut) = if let Some(prelude) = prelude {
            // temporaries in a tail expression can outlive the locals they borrow, depending on the edition; therefore,
            // activation is a separate statement so that every borrow ends before the resolved locals are dropped
            (
                quote! {{ #prelude let __di_self = #activate; di::Ref::new(__di_self) }},
                quote! {{ #prelude let __di_self = #activate; di::RefMut::new(__di_self.into()) }},
            )
        } else {
            (
                quote! { di::Ref::new(#activate) },
                quote! { di::RefMut::new(#activate.into()) },
            )
        };
        let code = quote! {
            impl #generics di::Injectable for #implementation #where_ {
                fn inject(lifetime: di::ServiceLifetime) -> di::InjectBuilder {
                    di::InjectBuilder::new(
                        di::Activator::new::<#service, Self>(
                            |sp: &di::ServiceProvider| #activate,
                            |sp: &di::ServiceProvider| #activate_mut
                        ),
                        lifetime
                    )#depends_on
                }
            }
            #inject_once
        };

        Ok(code)
    }

    // when nothing is borrowed, each service is resolved inline as an argument. when any service is borrowed, every
    // service is resolved into a local before anything is borrowed. this guarantees that resolving a service, which may
    // transitively borrow other services, never happens while a service at this call site is mutably borrowed
    fn resolve(callsites: &[InjectedCallSite]) -> (Option<TokenStream>, Vec<TokenStream>) {
        if callsites.iter().all(|c| c.borrow.is_none()) {
            return (None, callsites.iter().map(|c| c.resolve.clone()).collect());
        }

        let vars: Vec<_> = (0..callsites.len()).map(|i| format_ident!("__di_{i}")).collect();
        let resolves = callsites.iter().map(|c| &c.resolve);
        let prelude = quote! { #(let #vars = #resolves;)* };
        let args = callsites
            .iter()
            .zip(&vars)
            .map(|(c, var)| match &c.borrow {
                Some(borrow) => borrow.apply(var),
                None => quote! { #var },
            })
            .collect();

        (Some(prelude), args)
    }

    // a service can only be resolved once per call site. an exact duplicate is reported with a friendly error.
    // otherwise, a trait is implemented once per resolved service so that the compiler rejects a duplicate as a
    // conflicting implementation. unlike a syntactic comparison, the compiler sees through type aliases and paths.
    // a service that depends on a generic parameter is excluded because it might overlap with any other service
    fn inject_once(context: &DeriveContext, callsites: &[InjectedCallSite], types: &[&Type]) -> Result<TokenStream> {
        let mut seen = Vec::with_capacity(callsites.len());

        for (callsite, type_) in callsites.iter().zip(types) {
            if let Some(identity) = &callsite.identity {
                let key = identity.to_string();

                if seen.iter().any(|(k, _, _)| k == &key) {
                    return Err(Error::new_spanned(
                        type_,
                        "This service is resolved more than once. A service can only be resolved once per call \
                         site; consider registering it with a key.",
                    ));
                }

                seen.push((key, identity, type_.span()));
            }
        }

        let generic_params = Self::generic_params(context);
        let impls: Vec<_> = seen
            .iter()
            .filter(|(_, identity, _)| !Self::mentions_any(identity, &generic_params))
            .map(|(_, identity, span)| (identity, span))
            .collect();

        if impls.len() < 2 {
            return Ok(TokenStream::new());
        }

        let implementation = &context.implementation;
        let (generics, _, where_) = context.generics.split_for_impl();
        let impls = impls.into_iter().map(|(identity, span)| {
            quote_spanned! { *span=> impl #generics InjectOnce<#identity> for #implementation #where_ {} }
        });

        Ok(quote! {
            const _: () = {
                trait InjectOnce<T: ?Sized> {}
                #(#impls)*
            };
        })
    }

    fn generic_params(context: &DeriveContext) -> Vec<Ident> {
        let mut params = vec![Ident::new("Self", Span::call_site())];
        let mut add = |generics: &Generics| {
            for param in &generics.params {
                match param {
                    GenericParam::Type(type_) => params.push(type_.ident.clone()),
                    GenericParam::Const(const_) => params.push(const_.ident.clone()),
                    GenericParam::Lifetime(_) => {}
                }
            }
        };

        add(context.generics);

        if let MacroTarget::Method(method) = context.target() {
            add(&method.generics);
        }

        params
    }

    fn mentions_any(tokens: &TokenStream, idents: &[Ident]) -> bool {
        tokens.clone().into_iter().any(|token| match token {
            TokenTree::Ident(ident) => idents.contains(&ident),
            TokenTree::Group(group) => Self::mentions_any(&group.stream(), idents),
            _ => false,
        })
    }
}
