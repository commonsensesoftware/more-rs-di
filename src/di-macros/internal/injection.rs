use super::{Borrow, CallSiteContext};
use proc_macro2::TokenStream;

#[derive(Default)]
pub struct InjectedCallSite {
    // the expression that resolves the service
    pub resolve: TokenStream,
    // how the resolved service is borrowed, if at all
    pub borrow: Option<Borrow>,
    pub dependency: Option<TokenStream>,
    // the type that uniquely identifies the resolved service, if any. a service can only be resolved once per call site
    pub identity: Option<TokenStream>,
}

pub trait InjectionStrategy {
    fn inject(&self, context: &CallSiteContext) -> InjectedCallSite;
}
