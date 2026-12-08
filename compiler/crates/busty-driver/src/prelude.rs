//! The standard library surface this build compiles into every crate.
//!
//! There is no sysroot here: `core`, `alloc` and `std` are rustc's, they are read
//! out of `.rmeta` this build does not decode, and their objects are linked by a
//! link step this build does not drive for a crate it compiles from source. So the
//! handful of standard items a measured crate needs are *written here*, in the
//! subset this compiler accepts, and parsed as a root module named `std` beside the
//! crate's own items. `use std::sync::atomic::AtomicUsize;` then resolves like any
//! other path, and every later phase sees ordinary declarations.
//!
//! The parts a source-level standard library cannot express are the *primitives*:
//! a load that has to be atomic in the emitted code, an allocation, a reference
//! count. Those are declared at the bottom of each module with a `__busty_` name
//! and a body of `loop {}` — a body no program reaches, because the backend
//! recognises the name and emits the instruction instead of a call. That is the
//! whole intrinsic mechanism: a call, matched by the name the resolver already
//! keeps for it.
//!
//! What this build does *not* implement is named in `compiler/corpus/README.md`
//! beside the corpus that pins it: there are no threads, so nothing here excludes
//! anything; `Mutex` is a heap cell a `lock` hands out and a guard drops; and a
//! value is released when a program drops it, never at the end of a scope.

/// The prelude, as the compiler parses it. One `mod std` item, so a program's
/// `use std::…` walks the same module tree its own `mod` items do.
pub const SOURCE: &str = r#"
pub mod std {
    pub use crate::core::fmt;

    pub mod mem {
        pub fn drop<T>(value: T) {
            __busty_release(value)
        }

        fn __busty_release<T>(value: T) {
            loop {}
        }
    }

    pub mod option {
        pub enum Option<T> {
            Some(T),
            None,
        }

        impl<T> Option<T> {
            pub fn is_some(&self) -> bool {
                match self {
                    Option::Some(_) => true,
                    Option::None => false,
                }
            }

            pub fn is_none(&self) -> bool {
                match self {
                    Option::Some(_) => false,
                    Option::None => true,
                }
            }

            pub fn unwrap(self) -> T {
                match self {
                    Option::Some(value) => value,
                    Option::None => __busty_panic(),
                }
            }
        }

        fn __busty_panic<T>() -> T {
            loop {}
        }
    }

    pub mod result {
        pub enum Result<T, E> {
            Ok(T),
            Err(E),
        }

        impl<T, E> Result<T, E> {
            pub fn is_ok(&self) -> bool {
                match self {
                    Result::Ok(_) => true,
                    Result::Err(_) => false,
                }
            }

            pub fn is_err(&self) -> bool {
                match self {
                    Result::Ok(_) => false,
                    Result::Err(_) => true,
                }
            }

            pub fn unwrap(self) -> T {
                match self {
                    Result::Ok(value) => value,
                    Result::Err(_) => __busty_panic(),
                }
            }
        }

        fn __busty_panic<T>() -> T {
            loop {}
        }
    }

    pub mod sync {
        pub mod atomic {
            pub use crate::std::result::Result;

            pub enum Ordering {
                Relaxed,
                Acquire,
                Release,
                AcqRel,
                SeqCst,
            }

            pub struct AtomicBool {
                v: bool,
            }

            impl AtomicBool {
                pub fn new(value: bool) -> AtomicBool {
                    AtomicBool { v: value }
                }

                pub fn load(&self, order: Ordering) -> bool {
                    __busty_atomic_load_bool(self, order)
                }

                pub fn store(&self, value: bool, order: Ordering) {
                    __busty_atomic_store_bool(self, value, order)
                }

                pub fn compare_exchange(
                    &self,
                    current: bool,
                    new: bool,
                    success: Ordering,
                    failure: Ordering,
                ) -> Result<bool, bool> {
                    let observed = __busty_atomic_compare_exchange_bool(self, current, new, success);
                    if observed == current {
                        Result::Ok(observed)
                    } else {
                        Result::Err(observed)
                    }
                }
            }

            pub struct AtomicUsize {
                v: usize,
            }

            impl AtomicUsize {
                pub fn new(value: usize) -> AtomicUsize {
                    AtomicUsize { v: value }
                }

                pub fn load(&self, order: Ordering) -> usize {
                    __busty_atomic_load_usize(self, order)
                }

                pub fn store(&self, value: usize, order: Ordering) {
                    __busty_atomic_store_usize(self, value, order)
                }

                pub fn fetch_add(&self, value: usize, order: Ordering) -> usize {
                    __busty_atomic_add_usize(self, value, order)
                }

                pub fn compare_exchange(
                    &self,
                    current: usize,
                    new: usize,
                    success: Ordering,
                    failure: Ordering,
                ) -> Result<usize, usize> {
                    let observed = __busty_atomic_compare_exchange_usize(self, current, new, success);
                    if observed == current {
                        Result::Ok(observed)
                    } else {
                        Result::Err(observed)
                    }
                }
            }

            pub struct AtomicU64 {
                v: u64,
            }

            impl AtomicU64 {
                pub fn new(value: u64) -> AtomicU64 {
                    AtomicU64 { v: value }
                }

                pub fn load(&self, order: Ordering) -> u64 {
                    __busty_atomic_load_u64(self, order)
                }

                pub fn store(&self, value: u64, order: Ordering) {
                    __busty_atomic_store_u64(self, value, order)
                }

                pub fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
                    __busty_atomic_add_u64(self, value, order)
                }

                pub fn compare_exchange(
                    &self,
                    current: u64,
                    new: u64,
                    success: Ordering,
                    failure: Ordering,
                ) -> Result<u64, u64> {
                    let observed = __busty_atomic_compare_exchange_u64(self, current, new, success);
                    if observed == current {
                        Result::Ok(observed)
                    } else {
                        Result::Err(observed)
                    }
                }
            }

            fn __busty_atomic_load_bool(a: &AtomicBool, order: Ordering) -> bool {
                loop {}
            }

            fn __busty_atomic_store_bool(a: &AtomicBool, value: bool, order: Ordering) {
                loop {}
            }

            fn __busty_atomic_compare_exchange_bool(
                a: &AtomicBool,
                current: bool,
                new: bool,
                order: Ordering,
            ) -> bool {
                loop {}
            }

            fn __busty_atomic_load_usize(a: &AtomicUsize, order: Ordering) -> usize {
                loop {}
            }

            fn __busty_atomic_store_usize(a: &AtomicUsize, value: usize, order: Ordering) {
                loop {}
            }

            fn __busty_atomic_add_usize(a: &AtomicUsize, value: usize, order: Ordering) -> usize {
                loop {}
            }

            fn __busty_atomic_compare_exchange_usize(
                a: &AtomicUsize,
                current: usize,
                new: usize,
                order: Ordering,
            ) -> usize {
                loop {}
            }

            fn __busty_atomic_load_u64(a: &AtomicU64, order: Ordering) -> u64 {
                loop {}
            }

            fn __busty_atomic_store_u64(a: &AtomicU64, value: u64, order: Ordering) {
                loop {}
            }

            fn __busty_atomic_add_u64(a: &AtomicU64, value: u64, order: Ordering) -> u64 {
                loop {}
            }

            fn __busty_atomic_compare_exchange_u64(
                a: &AtomicU64,
                current: u64,
                new: u64,
                order: Ordering,
            ) -> u64 {
                loop {}
            }
        }

        pub use crate::std::option::Option;
        pub use crate::std::result::Result;

        pub struct PoisonError {
            code: i32,
        }

        pub struct Arc<T> {
            p: __ptr<T>,
        }

        impl<T> Arc<T> {
            pub fn new(value: T) -> Self {
                __busty_arc_new(value)
            }

            pub fn clone(this: &Arc<T>) -> Self {
                __busty_arc_clone(this)
            }

            pub fn strong_count(this: &Arc<T>) -> usize {
                __busty_arc_strong_count(this)
            }

            pub fn ptr_eq(a: &Arc<T>, b: &Arc<T>) -> bool {
                __busty_arc_ptr_eq(a, b)
            }
        }

        pub struct Mutex<T> {
            p: __ptr<T>,
        }

        impl<T> Mutex<T> {
            pub fn new(value: T) -> Self {
                __busty_mutex_new(value)
            }

            pub fn lock(&self) -> Result<MutexGuard<T>, PoisonError> {
                __busty_mutex_lock(self)
            }
        }

        pub struct MutexGuard<T> {
            p: __ptr<T>,
        }

        pub struct OnceLock<T> {
            p: __ptr<T>,
            ready: bool,
        }

        impl<T> OnceLock<T> {
            pub fn new() -> Self {
                __busty_once_lock_new()
            }

            pub fn get(&self) -> Option<__ptr<T>> {
                if __busty_once_lock_ready(self) {
                    Option::Some(__busty_once_lock_ptr(self))
                } else {
                    Option::None
                }
            }

            pub fn set(&self, value: T) -> Result<(), T> {
                if __busty_once_lock_ready(self) {
                    Result::Err(value)
                } else {
                    __busty_once_lock_store(self, value);
                    Result::Ok(unit_value())
                }
            }

            // One call returns the address, and it is the same address whether the
            // value was there already or the closure just wrote it: a body whose two
            // arms return two separate allocations would be two pointer types in one
            // template.
            pub fn get_or_init(&self, f: fn() -> T) -> __ptr<T> {
                if !__busty_once_lock_ready(self) {
                    __busty_once_lock_store(self, f());
                }
                __busty_once_lock_ptr(self)
            }
        }

        fn __busty_arc_new<T>(value: T) -> Arc<T> {
            loop {}
        }

        fn __busty_arc_clone<T>(this: &Arc<T>) -> Arc<T> {
            loop {}
        }

        fn __busty_arc_strong_count<T>(this: &Arc<T>) -> usize {
            loop {}
        }

        fn __busty_arc_ptr_eq<T>(a: &Arc<T>, b: &Arc<T>) -> bool {
            loop {}
        }

        fn __busty_mutex_new<T>(value: T) -> Mutex<T> {
            loop {}
        }

        fn __busty_mutex_lock<T>(this: &Mutex<T>) -> Result<MutexGuard<T>, PoisonError> {
            loop {}
        }

        // `()` is a value this build cannot write as an expression, and
        // `Result<(), T>::Ok` needs one. A call is the one expression whose value
        // can be it.
        fn unit_value() {}

        fn __busty_once_lock_new<T>() -> OnceLock<T> {
            loop {}
        }

        fn __busty_once_lock_ready<T>(this: &OnceLock<T>) -> bool {
            loop {}
        }

        fn __busty_once_lock_ptr<T>(this: &OnceLock<T>) -> __ptr<T> {
            loop {}
        }

        fn __busty_once_lock_store<T>(this: &OnceLock<T>, value: T) {
            loop {}
        }

        fn __busty_once_lock_init<T>(this: &OnceLock<T>, value: T) -> __ptr<T> {
            loop {}
        }

        fn __busty_panic<T>() -> T {
            loop {}
        }
    }
}
"#;
