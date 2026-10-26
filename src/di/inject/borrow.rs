use crate::Mut;
use cfg_if::cfg_if;

// borrow_mut is exported through di::__private only for code generation in the proc macro. the macro can detect a
// mutable borrow (e.g. &mut T), but it doesn't know which type is behind Mut<T> because that is determined by the
// 'async' feature. it accepts Mut<T> so that it can borrow through RefMut<T> or KeyedRefMut<K, T>.

cfg_if! {
    if #[cfg(feature = "async")] {
        /// Mutably borrows the specified service.
        ///
        /// # Panics
        ///
        /// Panics if the underlying lock is poisoned.
        #[doc(hidden)]
        #[inline]
        pub fn borrow_mut<T: ?Sized>(service: &Mut<T>) -> std::sync::RwLockWriteGuard<'_, T> {
            service.write().unwrap()
        }
    } else {
        /// Mutably borrows the specified service.
        ///
        /// # Panics
        ///
        /// Panics if the service is currently borrowed.
        #[doc(hidden)]
        #[inline]
        pub fn borrow_mut<T: ?Sized>(service: &Mut<T>) -> std::cell::RefMut<'_, T> {
            service.borrow_mut()
        }
    }
}
