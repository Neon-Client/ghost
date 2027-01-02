#[cfg(windows)]
pub use windows_sys::Win32::System::Threading::FLS_OUT_OF_INDEXES;
#[cfg(windows)]
pub use windows_tls::{Local, release};

#[cfg(windows)]
mod windows_tls {
    use core::{
        cell::{Cell, RefCell},
        ffi::c_void,
        ptr,
        sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering},
    };

    use windows_sys::Win32::{
        Foundation::{GetLastError, SetLastError},
        System::Threading::{FLS_OUT_OF_INDEXES, FlsAlloc, FlsFree, FlsGetValue, FlsSetValue},
    };

    static ALLOCATED: [AtomicPtr<AtomicU32>; 64] = [const { AtomicPtr::new(ptr::null_mut()) }; 64];
    static RELEASING: AtomicBool = AtomicBool::new(false);

    fn remember(slot: &'static AtomicU32) {
        let slot = ptr::from_ref(slot).cast_mut();

        for entry in &ALLOCATED {
            if entry
                .compare_exchange(ptr::null_mut(), slot, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
            {
                return;
            }
        }

        std::process::abort();
    }

    pub fn release() {
        RELEASING.store(true, Ordering::Release);

        for entry in &ALLOCATED {
            let slot = entry.swap(ptr::null_mut(), Ordering::AcqRel);

            if slot.is_null() {
                continue;
            }

            let index = unsafe { &*slot }.swap(FLS_OUT_OF_INDEXES, Ordering::AcqRel);

            if index != FLS_OUT_OF_INDEXES {
                unsafe { FlsFree(index) };
            }
        }

        RELEASING.store(false, Ordering::Release);
    }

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
                Ok(_) => {
                    remember(self.slot);
                    index
                }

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
        if !value.is_null() && !RELEASING.load(Ordering::Acquire) {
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
