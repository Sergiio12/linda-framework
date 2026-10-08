//! A `parking_lot` stand-in built on `std::sync`.
//!
//! The core reaches for `parking_lot::RwLock` because it is faster and has no
//! poisoning; the offline check cannot download it, so this crate keeps the
//! *semantics* that matter to the code — `new`, `read`, `write`, and guards that
//! dereference to the value — and drops the rest.
//!
//! One deliberate difference from `std`: a lock that was poisoned by a panicking
//! thread still hands out its guard, because `parking_lot` has no poisoning at
//! all. Recovering the inner value is the closest thing `std` offers, and it means
//! a panic in one test cannot turn every following lock into an error.

use std::fmt;
use std::sync::{LockResult, PoisonError};

/// A reader-writer lock with `parking_lot`'s surface.
pub struct RwLock<T: ?Sized>(std::sync::RwLock<T>);

impl<T> RwLock<T> {
    /// Creates a lock guarding `value`.
    pub fn new(value: T) -> Self {
        Self(std::sync::RwLock::new(value))
    }

    /// Consumes the lock and returns the value.
    pub fn into_inner(self) -> T {
        self.0.into_inner().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: ?Sized> RwLock<T> {
    /// Acquires a shared lock.
    pub fn read(&self) -> std::sync::RwLockReadGuard<'_, T> {
        recover(self.0.read())
    }

    /// Acquires an exclusive lock.
    pub fn write(&self) -> std::sync::RwLockWriteGuard<'_, T> {
        recover(self.0.write())
    }
}

impl<T: fmt::Debug> fmt::Debug for RwLock<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.try_read() {
            Ok(guard) => formatter.debug_tuple("RwLock").field(&*guard).finish(),
            Err(_) => formatter
                .debug_struct("RwLock")
                .field("locked", &true)
                .finish(),
        }
    }
}

impl<T: Default> Default for RwLock<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

/// A mutex with `parking_lot`'s surface.
pub struct Mutex<T: ?Sized>(std::sync::Mutex<T>);

impl<T> Mutex<T> {
    /// Creates a mutex guarding `value`.
    pub fn new(value: T) -> Self {
        Self(std::sync::Mutex::new(value))
    }

    /// Consumes the mutex and returns the value.
    pub fn into_inner(self) -> T {
        self.0.into_inner().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: ?Sized> Mutex<T> {
    /// Acquires the lock.
    pub fn lock(&self) -> std::sync::MutexGuard<'_, T> {
        recover(self.0.lock())
    }
}

impl<T: fmt::Debug> fmt::Debug for Mutex<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0.try_lock() {
            Ok(guard) => formatter.debug_tuple("Mutex").field(&*guard).finish(),
            Err(_) => formatter
                .debug_struct("Mutex")
                .field("locked", &true)
                .finish(),
        }
    }
}

impl<T: Default> Default for Mutex<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

/// Returns the guard even when the lock is poisoned, like `parking_lot`.
fn recover<T>(result: LockResult<T>) -> T {
    result.unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn readers_and_writers_share_the_value() {
        let lock = RwLock::new(vec![1, 2]);
        assert_eq!(lock.read().len(), 2);
        lock.write().push(3);
        assert_eq!(*lock.read(), vec![1, 2, 3]);
        assert_eq!(lock.into_inner(), vec![1, 2, 3]);

        let mutex = Mutex::new(41);
        *mutex.lock() += 1;
        assert_eq!(mutex.into_inner(), 42);
    }

    #[test]
    fn a_poisoned_lock_still_hands_out_its_guard() {
        let lock = Arc::new(RwLock::new(0));
        let writer = Arc::clone(&lock);
        let _ = std::thread::spawn(move || {
            let mut guard = writer.write();
            *guard = 1;
            panic!("leave the lock poisoned");
        })
        .join();

        // parking_lot has no poisoning, so recovering the guard is the faithful
        // behaviour: the value is there and the next writer can use it.
        assert_eq!(*lock.read(), 1);
        *lock.write() = 2;
        assert_eq!(*lock.read(), 2);
    }
}
