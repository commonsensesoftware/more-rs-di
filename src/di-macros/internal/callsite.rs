use super::{
    BorrowCardinality, BorrowInjector, CallSiteContext, CallSiteContextBuilder, DefaultInjector, InjectedCallSite,
    InjectionStrategy, ServiceProviderInjector, StructInjector, TraitInjector,
};
use proc_macro2::{Ident, Span};
use quote::quote;
use syn::{
    spanned::Spanned, Error, GenericArgument, PathArguments, Result, Type, TypeParamBound, TypePath, TypeReference,
};

use crate::alias::{try_get_aliases, Aliases};

const UNSUPPORTED_TYPE: &str = "Injection is unsupported for the specified type.";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CallSiteKind {
    Argument,
    Field,
}

pub struct CallSite;

struct BorrowedType<'a> {
    reference: &'a TypeReference,
    key: Option<&'a TypePath>,
    cardinality: BorrowCardinality,
}

impl<'a> BorrowedType<'a> {
    fn new(reference: &'a TypeReference, key: Option<&'a TypePath>, cardinality: BorrowCardinality) -> Self {
        Self {
            reference,
            key,
            cardinality,
        }
    }
}

struct KnownType {
    name: String,
    mutable: bool,
}

impl KnownType {
    fn new<S: AsRef<str>>(name: S, mutable: bool) -> Self {
        Self {
            name: name.as_ref().into(),
            mutable,
        }
    }
}

impl CallSite {
    pub fn visit(callsite: &Type, kind: CallSiteKind) -> Result<InjectedCallSite> {
        let aliases = try_get_aliases().unwrap_or_default();
        let types = Self::get_known_types(&aliases);
        let keyed_types = Self::get_keyed_types(&aliases);

        let borrowed = match Self::try_visit_borrow(callsite, &keyed_types) {
            Ok(borrowed) => borrowed,
            // a field cannot be borrowed. a type with the same name as Keyed that does not borrow a service is assumed to
            // be some other type, which retains the default behavior for a field
            Err(_) if kind == CallSiteKind::Field => None,
            Err(error) => return Err(error),
        };

        if let Some(borrowed) = borrowed {
            return if kind == CallSiteKind::Field {
                Err(Error::new(
                    callsite.span(),
                    "A borrowed reference can only be injected as a function argument. \
                              The borrow cannot outlive the function.",
                ))
            } else {
                Self::visit_borrow(borrowed, &types, &keyed_types)
            };
        }

        let context = Self::new_context(callsite, &types)?;
        let strategy = Self::get_strategy(callsite, &types, &context, kind)?;
        Ok(strategy.inject(&context))
    }

    // &T
    // &mut T
    // Keyed<K, &T>
    // Keyed<K, &mut T>
    // Option<&T>
    // Option<&mut T>
    // Option<Keyed<K, &T>>
    // Option<Keyed<K, &mut T>>
    // Vec<&T>
    // Vec<&mut T>
    // Vec<Keyed<K, &T>>
    // Vec<Keyed<K, &mut T>>
    fn try_visit_borrow<'a>(arg: &'a Type, keyed_types: &[String]) -> Result<Option<BorrowedType<'a>>> {
        match arg {
            Type::Reference(reference) => Ok(Some(BorrowedType::new(reference, None, BorrowCardinality::ExactlyOne))),
            Type::Path(path) => {
                if let Some(inner) = Self::try_visit_option(path) {
                    Self::try_visit_borrowed_item(inner, keyed_types, BorrowCardinality::ZeroOrOne)
                } else if let Some(inner) = Self::try_visit_vector(path) {
                    Self::try_visit_borrowed_item(inner, keyed_types, BorrowCardinality::ZeroOrMore)
                } else {
                    Self::try_visit_keyed(path, keyed_types, BorrowCardinality::ExactlyOne)
                }
            }
            _ => Ok(None),
        }
    }

    fn try_visit_borrowed_item<'a>(
        item: &'a Type,
        keyed_types: &[String],
        cardinality: BorrowCardinality,
    ) -> Result<Option<BorrowedType<'a>>> {
        match item {
            Type::Reference(reference) => Ok(Some(BorrowedType::new(reference, None, cardinality))),
            Type::Path(path) => Self::try_visit_keyed(path, keyed_types, cardinality),
            _ => Ok(None),
        }
    }

    fn try_visit_keyed<'a>(
        path: &'a TypePath,
        keyed_types: &[String],
        cardinality: BorrowCardinality,
    ) -> Result<Option<BorrowedType<'a>>> {
        for name in keyed_types {
            match Self::visit_generic_type_args(path, name).as_slice() {
                [] => continue,
                [Type::Path(key), Type::Reference(reference)] => {
                    return Ok(Some(BorrowedType::new(reference, Some(key), cardinality)))
                }
                _ => {
                    return Err(Error::new(
                        path.span(),
                        format!(
                            "{name} requires a key and a borrowed service, such as {name}<K, &T> or \
                             {name}<K, &mut T>. Use KeyedRef<K, T> to own the service."
                        ),
                    ))
                }
            }
        }

        Ok(None)
    }

    fn visit_borrow(
        borrowed: BorrowedType,
        known_types: &[KnownType],
        keyed_types: &[String],
    ) -> Result<InjectedCallSite> {
        let BorrowedType {
            reference,
            key,
            cardinality,
        } = borrowed;
        let mutable = reference.mutability.is_some();
        let mut elem = &*reference.elem;

        // a trait object with additional bounds must be parenthesized when borrowed (e.g. &(dyn Foo + Send + Sync))
        loop {
            match elem {
                Type::Paren(paren) => elem = &paren.elem,
                Type::Group(group) => elem = &group.elem,
                _ => break,
            }
        }

        match elem {
            Type::TraitObject(trait_) => Ok(BorrowInjector::new(trait_, key, mutable, cardinality).inject()),
            Type::Path(struct_) => {
                let name = &struct_.path.segments.last().unwrap().ident;

                if name == "ServiceProvider" {
                    if mutable || key.is_some() || cardinality != BorrowCardinality::ExactlyOne {
                        Err(Error::new(
                            reference.span(),
                            "ServiceProvider can only be borrowed as &ServiceProvider.",
                        ))
                    } else {
                        Ok(InjectedCallSite {
                            resolve: quote! { sp },
                            ..Default::default()
                        })
                    }
                } else if let Some(known_type) = known_types.iter().find(|t| name == &t.name) {
                    let borrow = if known_type.mutable { "&T" } else { "&mut T" };
                    let keyed = matches!(
                        &struct_.path.segments.last().unwrap().arguments,
                        PathArguments::AngleBracketed(generics) if generics.args.len() == 2
                    );

                    // the hint for a keyed service must retain the key; otherwise, the unkeyed service is resolved
                    let message = if keyed {
                        let keyed_type = &keyed_types[0];
                        format!(
                            "{name} cannot be borrowed. Borrow the keyed service itself, \
                             such as {keyed_type}<K, {borrow}> instead of &{name}<K, T>."
                        )
                    } else {
                        format!("{name} cannot be borrowed. Borrow the service itself, such as {borrow} instead of &{name}<T>.")
                    };

                    Err(Error::new(reference.elem.span(), message))
                } else if name == "Option" || name == "Vec" {
                    Err(Error::new(
                        reference.elem.span(),
                        format!("{name} cannot be borrowed. Did you mean {name}<&T>?"),
                    ))
                } else if keyed_types.iter().any(|t| name == t) {
                    Err(Error::new(
                        reference.elem.span(),
                        format!("{name} cannot be borrowed. Did you mean {name}<K, &T>?"),
                    ))
                } else if ["Lazy", "RefCell", "RwLock", "ScopedServiceProvider"]
                    .iter()
                    .any(|t| name == t)
                {
                    Err(Error::new(reference.elem.span(), format!("{name} cannot be borrowed.")))
                } else {
                    Ok(BorrowInjector::new(struct_, key, mutable, cardinality).inject())
                }
            }
            _ => Err(Error::new(reference.elem.span(), "Expected a trait or struct.")),
        }
    }

    fn get_known_types(aliases: &Aliases) -> Vec<KnownType> {
        let mut types = vec![
            KnownType::new("Ref", true),
            KnownType::new("Rc", true),
            KnownType::new("Arc", true),
            KnownType::new("KeyedRef", true),
            KnownType::new("RefMut", false),
            KnownType::new("KeyedRefMut", false),
            // the primary alias in previous versions; always recognized for backward compatibility
            KnownType::new("ServiceRef", true),
        ];

        Self::merge_type_aliases(&mut types, aliases);

        types
    }

    // Keyed<K, &T>
    // Keyed<K, &mut T>
    fn get_keyed_types(aliases: &Aliases) -> Vec<String> {
        let mut types = vec![String::from("Keyed")];

        if let Some(name) = &aliases.keyed {
            if !types.contains(name) {
                types.insert(0, name.clone())
            }
        }

        types
    }

    fn merge_type_aliases(types: &mut Vec<KnownType>, aliases: &Aliases) {
        if let Some(name) = &aliases.keyed_ref_mut {
            if !types.iter().any(|t| &t.name == name) {
                types.insert(0, KnownType::new(name, false))
            }
        }

        if let Some(name) = &aliases.ref_mut {
            if !types.iter().any(|t| &t.name == name) {
                types.insert(0, KnownType::new(name, false))
            }
        }

        if let Some(name) = &aliases.keyed_ref {
            if !types.iter().any(|t| &t.name == name) {
                types.insert(0, KnownType::new(name, true))
            }
        }

        if let Some(name) = &aliases.r#ref {
            if !types.iter().any(|t| &t.name == name) {
                types.insert(0, KnownType::new(name, true))
            }
        }
    }

    fn get_strategy<'a>(
        arg: &Type,
        known_types: &Vec<KnownType>,
        context: &CallSiteContext<'a>,
        kind: CallSiteKind,
    ) -> Result<Box<dyn InjectionStrategy + 'a>> {
        let args = Self::visit_first_of(context, known_types);
        let count = args.len();

        if count > 0 {
            if context.optional_of_many() {
                return Err(Error::new(
                    arg.span(),
                    "Option<Vec> is not supported. Did you mean Vec?",
                ));
            }

            match count {
                1 => match args[0] {
                    Type::TraitObject(ref trait_) => Ok(Box::new(TraitInjector::new(trait_))),
                    Type::Path(ref struct_) => Ok(Box::new(StructInjector::new(struct_))),
                    _ => Err(Error::new(args[0].span(), "Expected a trait or struct.")),
                },
                2 => {
                    if let Type::Path(ref key) = args[0] {
                        match args[1] {
                            Type::TraitObject(ref trait_) => Ok(Box::new(TraitInjector::keyed(trait_, key))),
                            Type::Path(ref struct_) => Ok(Box::new(StructInjector::keyed(struct_, key))),
                            _ => Err(Error::new(args[1].span(), "Expected a trait or struct.")),
                        }
                    } else {
                        Err(Error::new(args[0].span(), "Expected a struct."))
                    }
                }
                count => Err(Error::new(
                    arg.span(),
                    format!("Expected 1-2 type arguments, but found {count}."),
                )),
            }
        } else if context.scoped
            || context.type_.path.segments.last().unwrap().ident == Ident::new("ServiceProvider", Span::call_site())
        {
            Ok(Box::new(ServiceProviderInjector))
        } else if kind == CallSiteKind::Field {
            Ok(Box::new(DefaultInjector))
        } else {
            Err(Error::new(context.type_.span(), UNSUPPORTED_TYPE))
        }
    }

    fn new_context<'a>(arg: &'a Type, known_types: &'a [KnownType]) -> Result<CallSiteContext<'a>> {
        let mut builder = CallSiteContextBuilder::default();
        let mut read_only = true;
        let input = if let Some(ty) = Self::try_visit_iterator(arg) {
            builder.is_iterator();
            ty
        } else {
            arg
        };

        if let Type::Path(outer) = input {
            if Self::is_mutable_type(outer, known_types) {
                builder.is_mutable();
                read_only = false;
            }

            let type_ = if let Some(inner) = Self::try_visit_lazy(outer) {
                match inner {
                    Type::Path(path) => {
                        builder.is_lazy();
                        path
                    }
                    _ => outer,
                }
            } else {
                outer
            };

            if let Some(inner) = Self::try_visit_option(type_) {
                if let Type::Path(path) = inner {
                    if read_only && Self::is_mutable_type(path, known_types) {
                        builder.is_mutable();
                    }

                    builder.is_optional();
                    builder.has_type(path);
                    Ok(builder.build())
                } else {
                    Err(Error::new(inner.span(), UNSUPPORTED_TYPE))
                }
            } else if let Some(inner) = Self::try_visit_vector(type_) {
                if let Type::Path(path) = inner {
                    if read_only && Self::is_mutable_type(path, known_types) {
                        builder.is_mutable();
                    }

                    builder.has_many();
                    builder.has_type(path);
                    Ok(builder.build())
                } else {
                    Err(Error::new(inner.span(), UNSUPPORTED_TYPE))
                }
            } else {
                if read_only && Self::is_mutable_type(type_, known_types) {
                    builder.is_mutable();
                }

                if type_.path.segments.last().unwrap().ident == Ident::new("ScopedServiceProvider", Span::call_site()) {
                    builder.is_scoped();
                }

                builder.has_type(type_);
                Ok(builder.build())
            }
        } else {
            Err(Error::new(arg.span(), "Expected type path."))
        }
    }

    fn is_mutable_type(type_: &TypePath, known_types: &[KnownType]) -> bool {
        if let Some(name) = type_.path.segments.last() {
            if let Some(known_type) = known_types
                .iter()
                .find(|t| name.ident == Ident::new(&t.name, Span::call_site()))
            {
                // Mut<T> = RefCell<T> | RwLock<T>
                // Rc<Mut<T>>
                // Arc<Mut<T>>
                // Ref<Mut<T>>
                // KeyedRef<K,Mut<T>>
                if known_type.mutable {
                    if let PathArguments::AngleBracketed(ref generics) = name.arguments {
                        if let GenericArgument::Type(Type::Path(ty)) = generics.args.last().unwrap() {
                            if let Some(name) = ty.path.segments.last() {
                                return name.ident == Ident::new("RefCell", Span::call_site())
                                    || name.ident == Ident::new("RwLock", Span::call_site());
                            }
                        }
                    }
                } else {
                    // RefMut<T> = Ref<Mut<T>>
                    // KeyedRefMut<K,T> = KeyedRef<K,Mut<T>>
                    return true;
                }
            }
        }

        false
    }

    #[inline]
    fn try_visit_lazy(type_: &TypePath) -> Option<&Type> {
        Self::visit_generic_type_arg(type_, "Lazy")
    }

    #[inline]
    fn try_visit_option(type_: &TypePath) -> Option<&Type> {
        Self::visit_generic_type_arg(type_, "Option")
    }

    #[inline]
    fn try_visit_vector(type_: &TypePath) -> Option<&Type> {
        Self::visit_generic_type_arg(type_, "Vec")
    }

    #[inline]
    fn visit_generic_type_arg<'a>(type_: &'a TypePath, name: &str) -> Option<&'a Type> {
        let args = Self::visit_generic_type_args(type_, name);

        if args.is_empty() {
            None
        } else {
            Some(args[0])
        }
    }

    fn visit_first_of<'a>(context: &CallSiteContext<'a>, known_types: &Vec<KnownType>) -> Vec<&'a Type> {
        for KnownType { name, mutable } in known_types {
            let mut args = Self::visit_generic_type_args(context.type_, name);

            if let Some(mut arg) = args.pop() {
                if *mutable {
                    if let Type::Path(path) = arg {
                        if let Some(ty) = Self::visit_generic_type_arg(path, "RefCell") {
                            arg = ty;
                        } else if let Some(ty) = Self::visit_generic_type_arg(path, "RwLock") {
                            arg = ty;
                        }
                    }
                }

                args.push(arg);
                return args;
            }
        }

        Vec::new()
    }

    /* visit generic type arguments of:
     *
     * Rc<T>
     * Arc<T>
     * Ref<T>
     * RefMut<T>
     * KeyedRef<K,T>
     * KeyedRefMut<K,T>
     * Lazy<T>
     * Option<T>
     * Vec<T>
     */
    fn visit_generic_type_args<'a>(type_: &'a TypePath, name: &str) -> Vec<&'a Type> {
        let path = &type_.path;
        let segment = path.segments.last().unwrap();

        if segment.ident == Ident::new(name, Span::call_site()) {
            if let PathArguments::AngleBracketed(ref type_args) = segment.arguments {
                let count = type_args.args.len();

                if count > 0 {
                    let mut args = Vec::with_capacity(count);

                    for type_arg in type_args.args.iter() {
                        if let GenericArgument::Type(ref inner_type) = type_arg {
                            args.push(inner_type);
                        }
                    }

                    if args.len() == count {
                        return args;
                    }
                }
            }
        }

        Vec::new()
    }

    // impl Iterator<Item = ?>
    fn try_visit_iterator(arg: &Type) -> Option<&Type> {
        if let Type::ImplTrait(impl_) = arg {
            for bound in impl_.bounds.iter() {
                if let TypeParamBound::Trait(trait_) = bound {
                    let iterator = trait_.path.segments.last().unwrap();

                    if iterator.ident == Ident::new("Iterator", Span::call_site()) {
                        if let PathArguments::AngleBracketed(ref generic) = iterator.arguments {
                            if generic.args.len() == 1 {
                                if let GenericArgument::AssocType(item) = generic.args.first().unwrap() {
                                    return Some(&item.ty);
                                }
                            }
                        }
                    }
                }
            }
        }

        None
    }
}
