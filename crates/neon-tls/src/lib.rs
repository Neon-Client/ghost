#[cfg(windows)]
pub use windows_sys::Win32::System::Threading::FLS_OUT_OF_INDEXES;
#[cfg(windows)]
pub use windows_tls::Local;

#[cfg(windows)]
mod windows_tls {
    use core::{
        cell::{Cell, RefCell},
        ffi::c_void,
        sync::atomic::{AtomicU32, Ordering},
    };

    use windows_sys::Win32::{
        Foundation::{GetLastError, SetLastError},
        System::Threading::{FLS_OUT_OF_INDEXES, FlsAlloc, FlsFree, FlsGetValue, FlsSetValue},
    };

    pub struct Local<T: 'static> {
        slot: &'static AtomicU32,
        init: fn() -> T,
    }

    impl<T: 'static> Local<T> {
        pub const fn new(slot: &'static AtomicU32, init: fn() -> T) -> Self {
            Self { slot, init }
        }

        fn index(&self) -> u32 {
            let current = self.slot.load(Ordering::Acquire);

            if current != FLS_OUT_OF_INDEXES {
                return current;
            }

            let index = unsafe { FlsAlloc(Some(destroy::<T>)) };

            if index == FLS_OUT_OF_INDEXES {
                std::process::abort();
            }

            match self.slot.compare_exchange(
                FLS_OUT_OF_INDEXES,
                index,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => index,

                Err(winner) => {
                    unsafe { FlsFree(index) };
                    winner
                }
            }
        }

        fn pointer(&self) -> *mut T {
            let error = unsafe { GetLastError() };
            let index = self.index();
            let existing = unsafe { FlsGetValue(index) }.cast::<T>();

            let pointer = if existing.is_null() {
                let created = Box::into_raw(Box::new((self.init)()));

                unsafe { FlsSetValue(index, created.cast()) };
                created
            } else {
                existing
            };

            unsafe { SetLastError(error) };
            pointer
        }

        pub fn with<R>(&self, action: impl FnOnce(&T) -> R) -> R {
            action(unsafe { &*self.pointer() })
        }
    }

    impl<T: Copy> Local<Cell<T>> {
        pub fn get(&self) -> T {
            self.with(Cell::get)
        }
    }

    impl<T> Local<Cell<T>> {
        pub fn set(&self, value: T) {
            self.with(|cell| cell.set(value));
        }

        pub fn replace(&self, value: T) -> T {
            self.with(|cell| cell.replace(value))
        }
    }

    impl<T: Default> Local<Cell<T>> {
        pub fn take(&self) -> T {
            self.with(Cell::take)
        }
    }

    impl<T> Local<RefCell<T>> {
        pub fn with_borrow<R>(&self, action: impl FnOnce(&T) -> R) -> R {
            self.with(|cell| action(&cell.borrow()))
        }

        pub fn with_borrow_mut<R>(&self, action: impl FnOnce(&mut T) -> R) -> R {
            self.with(|cell| action(&mut cell.borrow_mut()))
        }
    }

    impl<T: Default> Local<RefCell<T>> {
        pub fn take(&self) -> T {
            self.with(RefCell::take)
        }
    }

    unsafe extern "system" fn destroy<T>(value: *const c_void) {
        if !value.is_null() {
            drop(unsafe { Box::from_raw(value.cast_mut().cast::<T>()) });
        }
    }
}

#[macro_export]
macro_rules! local {
    ($(static $name:ident: $ty:ty = $init:expr;)*) => {
        $(
            #[cfg(windows)]
            static $name: $crate::Local<$ty> = {
                static SLOT: ::core::sync::atomic::AtomicU32 =
                    ::core::sync::atomic::AtomicU32::new($crate::FLS_OUT_OF_INDEXES);

                fn init() -> $ty {
                    $init
                }

                $crate::Local::new(&SLOT, init)
            };

            #[cfg(not(windows))]
            ::std::thread_local! {
                static $name: $ty = $init;
            }
        )*
    };
}
