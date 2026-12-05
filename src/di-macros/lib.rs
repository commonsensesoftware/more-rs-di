mod alias;
mod internal;

extern crate proc_macro;

use crate::internal::*;
use internal::{Constructor, DeriveContext, InjectableTrait};
use proc_macro2::TokenStream;
use syn::{
    punctuated::Punctuated,
    spanned::Spanned,
    token::{PathSep, Plus},
    *,
};

#[proc_macro_attribute]
pub fn inject(_metadata: proc_macro::TokenStream, input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    // this attribute is intentionally inert
    input
}

#[proc_macro_attribute]
pub fn injectable(metadata: proc_macro::TokenStream, input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    proc_macro::TokenStream::from(_injectable(TokenStream::from(metadata), TokenStream::from(input)))
}

fn _injectable(metadata: TokenStream, input: TokenStream) -> TokenStream {
    let original = input.clone();
    let result = match parse2::<InjectableAttribute>(metadata) {
        Ok(attribute) => {
            if let Ok(impl_) = parse2::<ItemImpl>(input.clone()) {
                derive_from_struct_impl(impl_, attribute, original)
            } else if let Ok(struct_) = parse2::<ItemStruct>(input) {
                derive_from_struct(struct_, attribute, original)
            } else {
                Err(Error::new(
                    original.span(),
                    "Attribute can only be applied to a structure or structure implementation block.",
                ))
            }
        }
        Err(error) => Err(error),
    };

    match result {
        Ok(output) => output,
        Err(error) => error.to_compile_error(),
    }
}

fn derive_from_struct_impl(
    impl_: ItemImpl,
    attribute: InjectableAttribute,
    original: TokenStream,
) -> Result<TokenStream> {
    if let Type::Path(type_) = &*impl_.self_ty {
        let imp = &type_.path;
        let svc = service_from_attribute(imp, attribute);
        match Constructor::select(&impl_, imp) {
            Ok(method) => {
                let context = DeriveContext::for_method(&impl_.generics, imp, svc, method);
                derive(context, original)
            }
            Err(error) => Err(error),
        }
    } else {
        Err(Error::new(impl_.span(), "Expected implementation type."))
    }
}

fn derive_from_struct(
    struct_: ItemStruct,
    attribute: InjectableAttribute,
    original: TokenStream,
) -> Result<TokenStream> {
    let imp = &build_path_from_struct(&struct_);
    let svc = service_from_attribute(imp, attribute);
    let context = DeriveContext::for_struct(&struct_.generics, imp, svc, &struct_);

    derive(context, original)
}

fn service_from_attribute(impl_: &Path, mut attribute: InjectableAttribute) -> Punctuated<Path, Plus> {
    let mut punctuated = attribute.trait_.take().unwrap_or_default();

    if punctuated.is_empty() {
        punctuated.push(impl_.clone());
    }

    punctuated
}

fn build_path_from_struct(struct_: &ItemStruct) -> Path {
    let generics = &struct_.generics;
    let mut segments = Punctuated::<PathSegment, PathSep>::new();
    let segment = PathSegment {
        ident: struct_.ident.clone(),
        arguments: if generics.params.is_empty() {
            PathArguments::None
        } else {
            let mut args = Punctuated::<GenericArgument, Token![,]>::new();

            for param in &generics.params {
                args.push(match param {
                    GenericParam::Const(_) => continue,
                    GenericParam::Type(type_) => GenericArgument::Type(Type::Path(TypePath {
                        qself: None,
                        path: Path::from(type_.ident.clone()),
                    })),
                    GenericParam::Lifetime(param) => GenericArgument::Lifetime(param.lifetime.clone()),
                });
            }

            PathArguments::AngleBracketed(AngleBracketedGenericArguments {
                colon2_token: None,
                gt_token: Default::default(),
                args,
                lt_token: Default::default(),
            })
        },
    };

    segments.push(segment);

    Path {
        leading_colon: None,
        segments,
    }
}

#[inline]
fn derive<'a>(context: DeriveContext<'a>, mut original: TokenStream) -> Result<TokenStream> {
    match InjectableTrait::derive(&context) {
        Ok(injectable) => {
            original.extend(injectable);
            Ok(original)
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn attribute_should_implement_injectable_by_convention() {
        // arrange
        let metadata = TokenStream::from_str(r#"Foo"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new() -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "fn new () -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Foo , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new () , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            "} ",
            "}"
        );

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_implement_injectable_using_decorated_method() {
        // arrange
        let metadata = TokenStream::from_str(r#"Foo"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                #[inject]
                fn create() -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "# [inject] ",
            "fn create () -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Foo , Self > (",
            "| sp : & di :: ServiceProvider | Self :: create () , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            "} ",
            "}"
        );

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_inject_required_dependency() {
        // arrange
        let metadata = TokenStream::from_str(r#"Foo"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bar: Rc<dyn Bar>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "fn new (_bar : Rc < dyn Bar >) -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Foo , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new (sp . get_required :: < dyn Bar > ()) , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < dyn Bar > () , di :: ServiceCardinality :: ExactlyOne)) ",
            "} ",
            "}");

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_inject_legacy_service_ref_dependency() {
        // arrange
        let metadata = TokenStream::from_str(r#"Foo"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bar: ServiceRef<dyn Bar>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("Self :: new (sp . get_required :: < dyn Bar > ())"));
    }

    #[test]
    fn attribute_should_inject_optional_dependency() {
        // arrange
        let metadata = TokenStream::from_str(r#"Foo"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bar: Option<Rc<dyn Bar>>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "fn new (_bar : Option < Rc < dyn Bar >>) -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Foo , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new (sp . get :: < dyn Bar > ()) , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < dyn Bar > () , di :: ServiceCardinality :: ZeroOrOne)) ",
            "} ",
            "}");

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_inject_dependency_collection() {
        // arrange
        let metadata = TokenStream::from_str(r#"Foo"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bars: Vec<Rc<dyn Bar>>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "fn new (_bars : Vec < Rc < dyn Bar >>) -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Foo , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new (sp . get_all :: < dyn Bar > () . collect ()) , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < dyn Bar > () , di :: ServiceCardinality :: ZeroOrMore)) ",
            "} ",
            "}");

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_inject_multiple_dependencies() {
        // arrange
        let metadata = TokenStream::from_str(r#"Thing"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl ThingImpl {
                #[inject]
                fn create_new(_foo: Ref<dyn Foo>, _bar: Option<Ref<dyn Bar>>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl ThingImpl { ",
            "# [inject] ",
            "fn create_new (_foo : Ref < dyn Foo >, _bar : Option < Ref < dyn Bar >>) -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for ThingImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Thing , Self > (",
            "| sp : & di :: ServiceProvider | Self :: create_new (sp . get_required :: < dyn Foo > () , sp . get :: < dyn Bar > ()) , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < dyn Foo > () , di :: ServiceCardinality :: ExactlyOne)) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < dyn Bar > () , di :: ServiceCardinality :: ZeroOrOne)) ",
            "} ",
            "} ",
            "const _ : () = { ",
            "trait InjectOnce < T : ? Sized > { } ",
            "impl InjectOnce < dyn Foo > for ThingImpl { } ",
            "impl InjectOnce < dyn Bar > for ThingImpl { } ",
            "} ;");

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_implement_injectable_for_self() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new() -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "fn new () -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < Self , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new () , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            "} ",
            "}"
        );

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_implement_injectable_for_struct() {
        // arrange
        let metadata = TokenStream::from_str(r#"Foo"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bar: Rc<Bar>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "fn new (_bar : Rc < Bar >) -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Foo , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new (sp . get_required :: < Bar > ()) , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < Bar > () , di :: ServiceCardinality :: ExactlyOne)) ",
            "} ",
            "}");

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_implement_injectable_for_generic_struct() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl<T: Default> GenericBar<T> {
                fn new() -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl < T : Default > GenericBar < T > { ",
            "fn new () -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl < T : Default > di :: Injectable for GenericBar < T > { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < Self , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new () , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            "} ",
            "}"
        );

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_implement_injectable_for_generic_trait() {
        // arrange
        let metadata = TokenStream::from_str(r#"Pair<TKey, TValue>"#).unwrap();
        let input = TokenStream::from_str(
            r#"
            impl<TKey, TValue> PairImpl<TKey, TValue>
            where
                TKey: Debug,
                TValue: Debug
            {
                fn new(key: Ref<TKey>, value: Ref<TValue>) -> Self {
                    Self { key, value }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl < TKey , TValue > PairImpl < TKey , TValue > ",
            "where ",
            "TKey : Debug , ",
            "TValue : Debug ",
            "{ ",
            "fn new (key : Ref < TKey >, value : Ref < TValue >) -> Self { ",
            "Self { key , value } ",
            "} ",
            "} ",
            "impl < TKey , TValue > di :: Injectable for PairImpl < TKey , TValue > ",
            "where ",
            "TKey : Debug , ",
            "TValue : Debug ",
            "{ ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < dyn Pair < TKey , TValue > , Self > (",
            "| sp : & di :: ServiceProvider | Self :: new (sp . get_required :: < TKey > () , sp . get_required :: < TValue > ()) , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < TKey > () , di :: ServiceCardinality :: ExactlyOne)) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < TValue > () , di :: ServiceCardinality :: ExactlyOne)) ",
            "} ",
            "}");

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_inject_borrowed_dependency() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bar: &Bar, _baz: &mut dyn Baz) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input);

        // assert
        let expected = concat!(
            "impl FooImpl { ",
            "fn new (_bar : & Bar , _baz : & mut dyn Baz) -> Self { ",
            "Self { } ",
            "} ",
            "} ",
            "impl di :: Injectable for FooImpl { ",
            "fn inject (lifetime : di :: ServiceLifetime) -> di :: InjectBuilder { ",
            "di :: InjectBuilder :: new (",
            "di :: Activator :: from_constructor :: < Self , Self > (",
            "| sp : & di :: ServiceProvider | { ",
            "let __di_0 = sp . get_required :: < Bar > () ; ",
            "let __di_1 = sp . get_required_mut :: < dyn Baz > () ; ",
            "let __di_self = Self :: new (& * __di_0 , & mut * di :: __private :: borrow_mut (& * __di_1)) ; ",
            "__di_self ",
            "} , ",
            "| s | di :: Ref :: new (s) , ",
            "| s | di :: RefMut :: new (s . into ())) , ",
            "lifetime) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < Bar > () , di :: ServiceCardinality :: ExactlyOne)) ",
            ". depends_on (di :: ServiceDependency :: new (di :: Type :: of :: < di :: Mut < dyn Baz > > () , di :: ServiceCardinality :: ExactlyOne)) ",
            "} ",
            "} ",
            "const _ : () = { ",
            "trait InjectOnce < T : ? Sized > { } ",
            "impl InjectOnce < Bar > for FooImpl { } ",
            "impl InjectOnce < di :: Mut < dyn Baz > > for FooImpl { } ",
            "} ;");

        assert_eq!(expected, result.to_string());
    }

    #[test]
    fn attribute_should_inject_borrowed_service_provider() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_sp: &ServiceProvider) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("| sp : & di :: ServiceProvider | Self :: new (sp) ,"));
        assert!(!result.contains("depends_on"));
    }

    #[test]
    fn attribute_should_not_allow_borrowed_field() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(r#"struct Foo<'a> { bar: &'a Bar }"#).unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("compile_error"));
        assert!(result.contains("The borrow cannot outlive the function."));
    }

    #[test]
    fn attribute_should_not_allow_borrowed_wrapper() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bar: &Ref<Bar>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("compile_error"));
        assert!(result.contains("Ref cannot be borrowed. Borrow the service itself, such as &T instead of &Ref<T>."));
    }

    #[test]
    fn attribute_should_not_allow_same_service_more_than_once() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_first: &mut Bar, _second: Option<RefMut<Bar>>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("compile_error"));
        assert!(result.contains("This service is resolved more than once."));
    }

    #[test]
    fn attribute_should_allow_shared_and_mutable_borrow_of_same_type() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_shared: &Bar, _mutable: &mut Bar) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(!result.contains("compile_error"));
    }

    #[test]
    fn attribute_should_not_check_generic_service_for_duplicates() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl<T: 'static> FooImpl<T> {
                fn new(_generic: &T, _bar: &Bar, _baz: &Baz) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(!result.contains("InjectOnce < T >"));
        assert!(result.contains("impl < T : 'static > InjectOnce < Bar > for FooImpl < T >"));
        assert!(result.contains("impl < T : 'static > InjectOnce < Baz > for FooImpl < T >"));
    }

    #[test]
    fn attribute_should_not_allow_mutably_borrowed_service_provider() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_sp: &mut ServiceProvider) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("compile_error"));
        assert!(result.contains("ServiceProvider can only be borrowed as &ServiceProvider."));
    }

    #[test]
    fn attribute_should_inject_keyed_borrowed_dependency() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl CatInTheHat {
                fn new(_thing1: Keyed<Thing1, &dyn Thing>, _thing2: Keyed<Thing2, &mut dyn Thing>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("let __di_0 = sp . get_required_by_key :: < Thing1 , dyn Thing > () ;"));
        assert!(result.contains("let __di_1 = sp . get_required_by_key_mut :: < Thing2 , dyn Thing > () ;"));
        assert!(result.contains(
            "Self :: new (di :: Keyed :: new (& * __di_0) , \
             di :: Keyed :: new (& mut * di :: __private :: borrow_mut (& * __di_1)))"
        ));
        assert!(result.contains("di :: Type :: keyed :: < Thing1 , dyn Thing > ()"));
        assert!(result.contains("di :: Type :: keyed :: < Thing2 , di :: Mut < dyn Thing > > ()"));
    }

    #[test]
    fn attribute_should_inject_optional_and_many_keyed_borrowed_dependencies() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl CatInTheHat {
                fn new(_thing1: Option<Keyed<Thing1, &dyn Thing>>, _thing2: Vec<Keyed<Thing2, &mut dyn Thing>>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("let __di_0 = sp . get_by_key :: < Thing1 , dyn Thing > () ;"));
        assert!(result.contains("let __di_1 = sp . get_all_by_key_mut :: < Thing2 , dyn Thing > ()"));
        assert!(result.contains("di :: ServiceCardinality :: ZeroOrOne"));
        assert!(result.contains("di :: ServiceCardinality :: ZeroOrMore"));
    }

    #[test]
    fn attribute_should_not_allow_keyed_and_owned_keyed_service_more_than_once() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl CatInTheHat {
                fn new(_owned: KeyedRef<Thing1, dyn Thing>, _borrowed: Keyed<Thing1, &dyn Thing>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("This service is resolved more than once."));
    }

    #[test]
    fn attribute_should_allow_same_service_with_different_keys() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl CatInTheHat {
                fn new(_thing1: Keyed<Thing1, &dyn Thing>, _thing2: Keyed<Thing2, &dyn Thing>, _any: &dyn Thing) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(!result.contains("compile_error"));
    }

    #[test]
    fn attribute_should_not_allow_keyed_without_borrow() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl CatInTheHat {
                fn new(_thing1: Keyed<Thing1, Ref<dyn Thing>>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("Keyed requires a key and a borrowed service, such as Keyed<K, &T>"));
    }

    #[test]
    fn attribute_should_not_allow_keyed_field() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(r#"struct Foo<'a> { thing: Keyed<Thing1, &'a dyn Thing> }"#).unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("The borrow cannot outlive the function."));
    }

    #[test]
    fn attribute_should_inject_default_for_field_named_keyed_without_borrow() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(r#"struct Foo { thing: Keyed<Thing1, Thing2> }"#).unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(!result.contains("compile_error"));
        assert!(result.contains("thing : Default :: default ()"));
    }

    #[test]
    fn attribute_should_inject_borrowed_trait_with_additional_bounds() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_bar: &(dyn Bar + Send + Sync), _baz: Option<&mut (dyn Baz + Send + Sync)>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(!result.contains("compile_error"));
        assert!(result.contains("sp . get_required :: < dyn Bar + Send + Sync > ()"));
        assert!(result.contains("sp . get_mut :: < dyn Baz + Send + Sync > ()"));
    }

    #[test]
    fn attribute_should_not_allow_borrowed_keyed_wrapper() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl CatInTheHat {
                fn new(_thing1: &KeyedRef<Thing1, dyn Thing>, _thing2: &KeyedRefMut<Thing2, dyn Thing>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("compile_error"));
        assert!(result.contains(
            "KeyedRef cannot be borrowed. Borrow the keyed service itself, such as Keyed<K, &T> instead of &KeyedRef<K, T>."
        ));
    }

    #[test]
    fn attribute_should_not_allow_keyed_service_provider() {
        // arrange
        let metadata = TokenStream::new();
        let input = TokenStream::from_str(
            r#"
            impl FooImpl {
                fn new(_sp: Keyed<Thing1, &ServiceProvider>) -> Self {
                    Self { }
                }
            }
        "#,
        )
        .unwrap();

        // act
        let result = _injectable(metadata, input).to_string();

        // assert
        assert!(result.contains("ServiceProvider can only be borrowed as &ServiceProvider."));
    }
}
