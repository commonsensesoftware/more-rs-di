use super::InjectedCallSite;
use proc_macro2::{Ident, TokenStream};
use quote::{quote, ToTokens};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BorrowCardinality {
    ExactlyOne,
    ZeroOrOne,
    ZeroOrMore,
}

impl ToTokens for BorrowCardinality {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        tokens.extend(match self {
            Self::ExactlyOne => quote! { ExactlyOne },
            Self::ZeroOrOne => quote! { ZeroOrOne },
            Self::ZeroOrMore => quote! { ZeroOrMore },
        })
    }
}

// a borrowed service is activated in two phases. first, every service at the call site is resolved into a local. second,
// the locals are borrowed when the injected function is invoked. if a service were borrowed as it is resolved, then
// resolving a later argument could transitively borrow a service that is already mutably borrowed (e.g. &mut Bar, &Foo
// where Foo also borrows &mut Bar) and panic. each borrow cannot outlive the injected function, which the compiler
// enforces. mutable borrows coerce through an explicit cast because a trait object behind a &mut is invariant when
// nested in Option or Vec (e.g. Vec<&mut (dyn T + 'static)> != Vec<&mut (dyn T + 'a)>)
pub struct Borrow {
    service: TokenStream,
    mutable: bool,
    cardinality: BorrowCardinality,
}

impl Borrow {
    pub fn apply(&self, resolved: &Ident) -> TokenStream {
        let svc = &self.service;

        match self.cardinality {
            BorrowCardinality::ExactlyOne => {
                if self.mutable {
                    quote! { &mut *di::__private::borrow_mut(&#resolved) }
                } else {
                    quote! { &*#resolved }
                }
            }
            BorrowCardinality::ZeroOrOne => {
                if self.mutable {
                    quote! {
                        #resolved.as_ref()
                          .map(di::__private::borrow_mut)
                          .as_mut()
                          .map(|s| &mut **s as &mut #svc)
                    }
                } else {
                    quote! { #resolved.as_deref() }
                }
            }
            BorrowCardinality::ZeroOrMore => {
                if self.mutable {
                    quote! {
                        #resolved.iter()
                          .map(di::__private::borrow_mut)
                          .collect::<Vec<_>>()
                          .iter_mut()
                          .map(|s| &mut **s as &mut #svc)
                          .collect()
                    }
                } else {
                    quote! {
                        #resolved.iter()
                          .map(std::ops::Deref::deref)
                          .collect()
                    }
                }
            }
        }
    }
}

pub struct BorrowInjector<'a> {
    service: &'a dyn ToTokens,
    mutable: bool,
    cardinality: BorrowCardinality,
}

impl<'a> BorrowInjector<'a> {
    pub fn new(service: &'a dyn ToTokens, mutable: bool, cardinality: BorrowCardinality) -> Self {
        Self {
            service,
            mutable,
            cardinality,
        }
    }

    pub fn inject(&self) -> InjectedCallSite {
        let svc = self.service;
        let resolve = match (self.cardinality, self.mutable) {
            (BorrowCardinality::ExactlyOne, true) => quote! { sp.get_required_mut::<#svc>() },
            (BorrowCardinality::ExactlyOne, false) => quote! { sp.get_required::<#svc>() },
            (BorrowCardinality::ZeroOrOne, true) => quote! { sp.get_mut::<#svc>() },
            (BorrowCardinality::ZeroOrOne, false) => quote! { sp.get::<#svc>() },
            (BorrowCardinality::ZeroOrMore, true) => quote! { sp.get_all_mut::<#svc>().collect::<Vec<_>>() },
            (BorrowCardinality::ZeroOrMore, false) => quote! { sp.get_all::<#svc>().collect::<Vec<_>>() },
        };
        let type_ = if self.mutable {
            quote! { di::Mut<#svc> }
        } else {
            svc.to_token_stream()
        };
        let cardinality = self.cardinality;

        InjectedCallSite {
            resolve,
            borrow: Some(Borrow {
                service: svc.to_token_stream(),
                mutable: self.mutable,
                cardinality,
            }),
            dependency: Some(quote! {
            di::ServiceDependency::new(
                di::Type::of::<#type_>(),
                di::ServiceCardinality::#cardinality) }),
            identity: Some(type_),
        }
    }
}
