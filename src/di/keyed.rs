use crate::{Mut, Ref};
use std::fmt::{Debug, Formatter, Result as FormatResult};
use std::ops::{Deref, DerefMut};
use std::{any::Any, borrow::Borrow, marker::PhantomData};

/// Represents a holder for a keyed service.
#[derive(Debug)]
pub struct KeyedRef<TKey, TSvc: Any + ?Sized> {
    service: Ref<TSvc>,
    _key: PhantomData<TKey>,
}

/// Represents a holder for a keyed, mutable service.
pub type KeyedRefMut<TKey, TSvc> = KeyedRef<TKey, Mut<TSvc>>;

impl<TKey, TSvc: Any + ?Sized> KeyedRef<TKey, TSvc> {
    /// Initializes a new holder for the specified keyed service.
    ///
    /// * `service` - The keyed service reference the holder is for
    pub fn new(service: Ref<TSvc>) -> Self {
        Self {
            service,
            _key: PhantomData,
        }
    }
}

impl<TKey, TSvc: Any + ?Sized> Clone for KeyedRef<TKey, TSvc> {
    fn clone(&self) -> Self {
        Self {
            service: self.service.clone(),
            _key: PhantomData,
        }
    }
}

impl<TKey, TSvc: Any + ?Sized> From<KeyedRef<TKey, TSvc>> for Ref<TSvc> {
    fn from(value: KeyedRef<TKey, TSvc>) -> Self {
        value.service
    }
}

impl<TKey, TSvc: Any + ?Sized> AsRef<TSvc> for KeyedRef<TKey, TSvc> {
    fn as_ref(&self) -> &TSvc {
        self.service.as_ref()
    }
}

impl<TKey, TSvc: Any + ?Sized> Borrow<TSvc> for KeyedRef<TKey, TSvc> {
    fn borrow(&self) -> &TSvc {
        self.service.borrow()
    }
}

impl<TKey, TSvc: Any + ?Sized> Deref for KeyedRef<TKey, TSvc> {
    type Target = TSvc;

    fn deref(&self) -> &Self::Target {
        self.service.deref()
    }
}

/// Represents a keyed, borrowed service.
///
/// # Remarks
///
/// [`Keyed`] is the borrowed counterpart of [`KeyedRef`]. It pairs a reference with a key so that the key and service
/// type are enforced by the compiler; for example, `Keyed<Thing1, &dyn Thing>` cannot be used where
/// `Keyed<Thing2, &dyn Thing>` is expected. `Keyed<TKey, &T>` dereferences to `T` and `Keyed<TKey, &mut T>` also
/// mutably dereferences to `T`.
pub struct Keyed<TKey, TRef> {
    service: TRef,
    _key: PhantomData<TKey>,
}

impl<TKey, TRef> Keyed<TKey, TRef> {
    /// Initializes a new keyed, borrowed service.
    ///
    /// # Arguments
    ///
    /// * `service` - The borrowed service
    pub fn new(service: TRef) -> Self {
        Self {
            service,
            _key: PhantomData,
        }
    }

    /// Unwraps and returns the borrowed service.
    pub fn into_inner(self) -> TRef {
        self.service
    }
}

impl<TKey, T: ?Sized> Clone for Keyed<TKey, &T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<TKey, T: ?Sized> Copy for Keyed<TKey, &T> {}

impl<TKey, T: Debug + ?Sized> Debug for Keyed<TKey, &T> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FormatResult {
        self.service.fmt(formatter)
    }
}

impl<TKey, T: Debug + ?Sized> Debug for Keyed<TKey, &mut T> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FormatResult {
        self.service.fmt(formatter)
    }
}

impl<TKey, T: ?Sized> AsRef<T> for Keyed<TKey, &T> {
    fn as_ref(&self) -> &T {
        self.service
    }
}

impl<TKey, T: ?Sized> AsRef<T> for Keyed<TKey, &mut T> {
    fn as_ref(&self) -> &T {
        self.service
    }
}

impl<TKey, T: ?Sized> AsMut<T> for Keyed<TKey, &mut T> {
    fn as_mut(&mut self) -> &mut T {
        self.service
    }
}

impl<TKey, T: ?Sized> Deref for Keyed<TKey, &T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.service
    }
}

impl<TKey, T: ?Sized> Deref for Keyed<TKey, &mut T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        self.service
    }
}

impl<TKey, T: ?Sized> DerefMut for Keyed<TKey, &mut T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.service
    }
}
