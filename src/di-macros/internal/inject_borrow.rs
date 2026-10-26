use super::InjectedCallSite;
use proc_macro2::{Ident, TokenStream};
use quote::{quote, ToTokens};
use syn::TypePath;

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
// nested in Option or Vec (e.g. Vec<&mut (dyn T + 'static)> != Vec<&mut (dyn T + 'a)>).
//
// a resolved service is either Ref<T> or KeyedRef<K, T>, both of which dereference to T, and a resolved, mutable service
// is either RefMut<T> or KeyedRefMut<K, T>, both of which dereference to Mut<T>; therefore, &**s borrows either one. a
// keyed borrow is wrapped in Keyed<K, &T> or Keyed<K, &mut T> so the key remains part of the function signature
pub struct Borrow {
    service: TokenStream,
    keyed: bool,
    mutable: bool,
    cardinality: BorrowCardinality,
}

impl Borrow {
    pub fn apply(&self, resolved: &Ident) -> TokenStream {
        let svc = &self.service;
        let wrap = |borrow: TokenStream| {
            if self.keyed {
                quote! { di::Keyed::new(#borrow) }
            } else {
                borrow
            }
        };

        match self.cardinality {
            BorrowCardinality::ExactlyOne => {
                if self.mutable {
                    wrap(quote! { &mut *di::__private::borrow_mut(&*#resolved) })
                } else {
                    wrap(quote! { &*#resolved })
                }
            }
            BorrowCardinality::ZeroOrOne => {
                if self.mutable {
                    let borrow = wrap(quote! { &mut **s as &mut #svc });
                    quote! {
                        #resolved.as_ref()
                          .map(|s| di::__private::borrow_mut(&**s))
                          .as_mut()
                          .map(|s| #borrow)
                    }
                } else {
                    let borrow = wrap(quote! { &**s });
                    quote! { #resolved.as_ref().map(|s| #borrow) }
                }
            }
            BorrowCardinality::ZeroOrMore => {
                if self.mutable {
                    let borrow = wrap(quote! { &mut **s as &mut #svc });
                    quote! {
                        #resolved.iter()
                          .map(|s| di::__private::borrow_mut(&**s))
                          .collect::<Vec<_>>()
                          .iter_mut()
                          .map(|s| #borrow)
                          .collect()
                    }
                } else {
                    let borrow = wrap(quote! { &**s });
                    quote! { #resolved.iter().map(|s| #borrow).collect() }
                }
            }
        }
    }
}

pub struct BorrowInjector<'a> {
    service: &'a dyn ToTokens,
    key: Option<&'a TypePath>,
    mutable: bool,
    cardinality: BorrowCardinality,
}

impl<'a> BorrowInjector<'a> {
    pub fn new(
        service: &'a dyn ToTokens,
        key: Option<&'a TypePath>,
        mutable: bool,
        cardinality: BorrowCardinality,
    ) -> Self {
        Self {
            service,
            key,
            mutable,
            cardinality,
        }
    }

    pub fn inject(&self) -> InjectedCallSite {
        let svc = self.service;
        let resolve = if let Some(key) = self.key {
            match (self.cardinality, self.mutable) {
                (BorrowCardinality::ExactlyOne, true) => quote! { sp.get_required_by_key_mut::<#key, #svc>() },
                (BorrowCardinality::ExactlyOne, false) => quote! { sp.get_required_by_key::<#key, #svc>() },
                (BorrowCardinality::ZeroOrOne, true) => quote! { sp.get_by_key_mut::<#key, #svc>() },
                (BorrowCardinality::ZeroOrOne, false) => quote! { sp.get_by_key::<#key, #svc>() },
                (BorrowCardinality::ZeroOrMore, true) => {
                    quote! { sp.get_all_by_key_mut::<#key, #svc>().collect::<Vec<_>>() }
                }
                (BorrowCardinality::ZeroOrMore, false) => {
                    quote! { sp.get_all_by_key::<#key, #svc>().collect::<Vec<_>>() }
                }
            }
        } else {
            match (self.cardinality, self.mutable) {
                (BorrowCardinality::ExactlyOne, true) => quote! { sp.get_required_mut::<#svc>() },
                (BorrowCardinality::ExactlyOne, false) => quote! { sp.get_required::<#svc>() },
                (BorrowCardinality::ZeroOrOne, true) => quote! { sp.get_mut::<#svc>() },
                (BorrowCardinality::ZeroOrOne, false) => quote! { sp.get::<#svc>() },
                (BorrowCardinality::ZeroOrMore, true) => quote! { sp.get_all_mut::<#svc>().collect::<Vec<_>>() },
                (BorrowCardinality::ZeroOrMore, false) => quote! { sp.get_all::<#svc>().collect::<Vec<_>>() },
            }
        };
        let type_ = if self.mutable {
            quote! { di::Mut<#svc> }
        } else {
            svc.to_token_stream()
        };
        let cardinality = self.cardinality;
        let (dependency, identity) = if let Some(key) = self.key {
            (
                quote! { di::Type::keyed::<#key, #type_>() },
                quote! { di::KeyedRef<#key, #type_> },
            )
        } else {
            (quote! { di::Type::of::<#type_>() }, type_)
        };

        InjectedCallSite {
            resolve,
            borrow: Some(Borrow {
                service: svc.to_token_stream(),
                keyed: self.key.is_some(),
                mutable: self.mutable,
                cardinality,
            }),
            dependency: Some(quote! {
            di::ServiceDependency::new(
                #dependency,
                di::ServiceCardinality::#cardinality) }),
            identity: Some(identity),
        }
    }
}
