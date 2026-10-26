use super::{CallSite, CallSiteKind, InjectedCallSite};
use syn::{ItemStruct, Result};

pub struct Fields;

impl Fields {
    pub fn visit(struct_: &ItemStruct) -> Result<Vec<InjectedCallSite>> {
        let mut callsites: Vec<InjectedCallSite>;

        match &struct_.fields {
            syn::Fields::Named(fields) => {
                callsites = Vec::with_capacity(fields.named.len());

                for field in &fields.named {
                    callsites.push(CallSite::visit(&field.ty, CallSiteKind::Field)?);
                }
            }
            syn::Fields::Unnamed(fields) => {
                callsites = Vec::with_capacity(fields.unnamed.len());

                for field in &fields.unnamed {
                    callsites.push(CallSite::visit(&field.ty, CallSiteKind::Field)?);
                }
            }
            syn::Fields::Unit => {
                callsites = Vec::new();
            }
        }

        Ok(callsites)
    }
}
