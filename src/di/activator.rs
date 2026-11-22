use crate::{Mut, Ref, RefMut, ServiceFactory, ServiceProvider, Type};
use std::any::Any;

macro_rules! new {
    ($($traits:tt)+) => {
        /// Creates a new activator using the specified factory methods to instantiate the service.
        ///
        /// # Arguments
        ///
        /// * `factory` - The factory method used to create a service instance
        /// * `factory_mut` - The factory method used to create a mutable service instance
        pub fn new<TSvc: ?Sized + $($traits)+, TImpl: 'static>(
            factory: fn(&ServiceProvider) -> Ref<TSvc>,
            factory_mut: fn(&ServiceProvider) -> RefMut<TSvc>,
        ) -> Self {
            Self {
                service_type: Type::of::<TSvc>(),
                service_type_mut: Type::of::<Mut<TSvc>>(),
                implementation_type: Type::of::<TImpl>(),
                factory: Ref::new(move |sp| Ref::new(factory(sp))),
                factory_mut: Ref::new(move |sp| Ref::new(factory_mut(sp))),
                mutable: false,
            }
        }

        /// Creates a new activator using the specified constructor to instantiate the service.
        ///
        /// # Arguments
        ///
        /// * `constructor` - The function used to construct the service implementation
        /// * `into_ref` - The function used to convert the implementation into a service reference
        /// * `into_ref_mut` - The function used to convert the implementation into a mutable service reference
        ///
        /// # Remarks
        ///
        /// The service implementation is only constructed in one place. The conversion functions are required because
        /// coercing an implementation into a trait object (e.g. `Ref<TImpl>` into `Ref<dyn TSvc>`) is only possible
        /// where the implementation type is known.
        pub fn from_constructor<TSvc: ?Sized + $($traits)+, TImpl: 'static>(
            constructor: fn(&ServiceProvider) -> TImpl,
            into_ref: fn(TImpl) -> Ref<TSvc>,
            into_ref_mut: fn(TImpl) -> RefMut<TSvc>,
        ) -> Self {
            Self {
                service_type: Type::of::<TSvc>(),
                service_type_mut: Type::of::<Mut<TSvc>>(),
                implementation_type: Type::of::<TImpl>(),
                factory: Ref::new(move |sp| Ref::new(into_ref(constructor(sp)))),
                factory_mut: Ref::new(move |sp| Ref::new(into_ref_mut(constructor(sp)))),
                mutable: false,
            }
        }
    };
}

/// Represents an activator for a service instance.
pub struct Activator {
    service_type: Type,
    service_type_mut: Type,
    implementation_type: Type,
    factory: Ref<ServiceFactory>,
    factory_mut: Ref<ServiceFactory>,
    mutable: bool,
}

impl Activator {
    /// Gets the [service type](Type) associated with the service descriptor.
    pub fn service_type(&self) -> &Type {
        if self.mutable {
            &self.service_type_mut
        } else {
            &self.service_type
        }
    }

    /// Gets the [implementation type](Type) associated with the service descriptor.
    #[inline]
    pub fn implementation_type(&self) -> &Type {
        &self.implementation_type
    }

    /// Sets a value indicating whether the activated instance should be mutable.
    #[inline]
    pub fn as_mut(&mut self) {
        self.mutable = true;
    }

    /// Gets the [factory](ServiceFactory) method the activator represents.
    pub fn factory(&self) -> Ref<ServiceFactory> {
        if self.mutable {
            self.factory_mut.clone()
        } else {
            self.factory.clone()
        }
    }

    cfg_if::cfg_if! {
        if #[cfg(feature = "async")] {
            new!(Any + Send + Sync);
        } else {
            new!(Any);
        }
    }
}
