use super::InjectedCallSite;
use proc_macro2::TokenStream;
use quote::{quote, ToTokens};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BorrowCardinality {
    ExactlyOne,
    ZeroOrOne,
    ZeroOrMore,
}

// a borrowed service is resolved into a temporary that lives until the end of the activation expression; therefore, the
// borrow cannot outlive the injected function. the compiler enforces this rule. mutable borrows coerce through an
// explicit cast because a trait object behind a &mut is invariant when nested in Option or Vec
// (e.g. Vec<&mut (dyn T + 'static)> != Vec<&mut (dyn T + 'a)>)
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
        let resolve = match self.cardinality {
            BorrowCardinality::ExactlyOne => {
                if self.mutable {
                    quote! { &mut *di::borrow_mut(&sp.get_required_mut::<#svc>()) }
                } else {
                    quote! { &*sp.get_required::<#svc>() }
                }
            }
            BorrowCardinality::ZeroOrOne => {
                if self.mutable {
                    quote! {
                        sp.get_mut::<#svc>()
                          .as_ref()
                          .map(di::borrow_mut)
                          .as_mut()
                          .map(|s| &mut **s as &mut #svc)
                    }
                } else {
                    quote! { sp.get::<#svc>().as_deref() }
                }
            }
            BorrowCardinality::ZeroOrMore => {
                if self.mutable {
                    quote! {
                        sp.get_all_mut::<#svc>()
                          .collect::<Vec<_>>()
                          .iter()
                          .map(di::borrow_mut)
                          .collect::<Vec<_>>()
                          .iter_mut()
                          .map(|s| &mut **s as &mut #svc)
                          .collect()
                    }
                } else {
                    quote! {
                        sp.get_all::<#svc>()
                          .collect::<Vec<_>>()
                          .iter()
                          .map(std::ops::Deref::deref)
                          .collect()
                    }
                }
            }
        };
        let type_ = if self.mutable {
            quote! { di::Mut<#svc> }
        } else {
            svc.to_token_stream()
        };
        let cardinality = Self::cardinality(self.cardinality);

        InjectedCallSite {
            resolve,
            dependency: Some(quote! {
            di::ServiceDependency::new(
                di::Type::of::<#type_>(),
                di::ServiceCardinality::#cardinality) }),
        }
    }

    fn cardinality(cardinality: BorrowCardinality) -> TokenStream {
        match cardinality {
            BorrowCardinality::ExactlyOne => quote! { ExactlyOne },
            BorrowCardinality::ZeroOrOne => quote! { ZeroOrOne },
            BorrowCardinality::ZeroOrMore => quote! { ZeroOrMore },
        }
    }
}
