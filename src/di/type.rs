use crate::{Ref, ServiceProvider};
use std::any::{type_name, TypeId};
use std::collections::hash_map::DefaultHasher;
use std::fmt::{Display, Formatter, Result as FormatResult};
use std::hash::{Hash, Hasher};

// a type is identified by its TypeId, which is guaranteed to be unique, and optionally the TypeId of its key. the
// names are only used for diagnostics because type_name makes no guarantees about uniqueness or stability.
//
// typeid::of is used instead of TypeId::of because it does not require T: 'static. requiring 'static would tighten
// the bounds of the public API, which is a breaking change for generic callers. lifetimes are erased, which is
// consistent with type_name; for example, &'a str and &'static str are the same type. for a 'static type, the result
// is identical to TypeId::of.

/// Represents a type.
#[derive(Clone, Copy, Debug)]
pub struct Type {
    id: TypeId,
    key: Option<TypeId>,
    name: &'static str,
    key_name: Option<&'static str>,
}

impl Type {
    /// Initializes a new instance of a type.
    pub fn of<T: ?Sized>() -> Self {
        Self {
            id: typeid::of::<T>(),
            key: None,
            name: type_name::<T>(),
            key_name: None,
        }
    }

    /// Initializes a new instance of a type based on another type as a key.
    pub fn keyed<TKey, TType: ?Sized>() -> Self {
        Self::of::<TType>().with_key(&Self::of::<TKey>())
    }

    /// Initializes a new instance of a type for a factory function based
    /// on the specified return type.
    pub fn factory_of<TSvc: ?Sized>() -> Self {
        Self::of::<dyn Fn(&ServiceProvider) -> Ref<TSvc>>()
    }

    /// Initializes a new instance for an unknown type.
    pub fn unknown() -> Self {
        Self::of::<()>()
    }

    /// Creates and returns a new type based on the specified key.
    ///
    /// # Arguments
    ///
    /// * `key` - The type to use as a key
    pub fn with_key(&self, key: &Self) -> Self {
        Self {
            id: self.id,
            key: Some(key.id),
            name: self.name,
            key_name: Some(key.name),
        }
    }

    /// Gets the type identifier.
    ///
    /// # Remarks
    ///
    /// The identifier is a hash of the type and its key, if any. Use equality to compare types.
    pub fn id(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }

    /// Gets the type name.
    #[inline]
    pub fn name(&self) -> &str {
        self.name
    }

    /// Deconstructs the specified type into its name component
    /// and key component, if it is defined.
    #[inline]
    pub fn deconstruct(t: &Type) -> (&str, Option<&str>) {
        (t.name, t.key_name)
    }
}

impl PartialEq<Type> for Type {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.key == other.key
    }
}

impl PartialEq<Type> for &Type {
    #[inline]
    fn eq(&self, other: &Type) -> bool {
        (*self).eq(other)
    }
}

impl Eq for Type {}

impl Hash for Type {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.key.hash(state);
    }
}

impl Display for Type {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FormatResult {
        formatter.write_str(self.name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::{key, Thing};

    // the type parameter is intentionally unbounded. requiring 'static would break generic callers
    fn type_of<T: ?Sized>() -> Type {
        Type::of::<T>()
    }

    #[test]
    fn of_should_not_require_static_type() {
        // arrange
        let text = String::from("test");

        fn borrowed<'a>(_: &'a str) -> Type {
            type_of::<&'a str>()
        }

        // act
        let type_ = borrowed(&text);

        // assert
        assert_eq!(type_, Type::of::<&'static str>());
    }

    #[test]
    fn types_should_be_equal_when_types_are_the_same() {
        // arrange
        let type1 = type_of::<dyn Thing>();
        let type2 = Type::of::<dyn Thing>();

        // act
        let equal = type1 == type2;

        // assert
        assert!(equal);
    }

    #[test]
    fn types_should_not_be_equal_when_types_are_different() {
        // arrange
        let type1 = Type::of::<dyn Thing>();
        let type2 = Type::of::<key::Thing1>();

        // act
        let equal = type1 == type2;

        // assert
        assert!(!equal);
    }

    #[test]
    fn keyed_types_should_not_be_equal_when_keys_are_different() {
        // arrange
        let type1 = Type::keyed::<key::Thing1, dyn Thing>();
        let type2 = Type::keyed::<key::Thing2, dyn Thing>();

        // act
        let equal = type1 == type2;

        // assert
        assert!(!equal);
        assert_ne!(type1, Type::of::<dyn Thing>());
    }
}
