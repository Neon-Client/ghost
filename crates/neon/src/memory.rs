use std::{
    alloc::{GlobalAlloc, Layout},
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, AtomicPtr, Ordering, compiler_fence},
};

#[repr(C)]
struct Allocation {
    next: *mut Allocation,
    previous: *mut Allocation,
    size: usize,
}

pub(crate) const ALLOCATION_SIZE_OFFSET: usize = std::mem::offset_of!(Allocation, size);

#[repr(C)]
pub(crate) struct State {
    head: *mut Allocation,
    locked: AtomicBool,
}

pub(crate) struct WipingAllocator {
    state: AtomicPtr<State>,
}

impl WipingAllocator {
    pub(crate) const fn new() -> Self {
        Self {
            state: AtomicPtr::new(ptr::null_mut()),
        }
    }

    pub(crate) fn state(&self) -> *mut State {
        self.state.load(Ordering::Acquire)
    }

    fn initialize(&self) -> *mut State {
        let existing = self.state();

        if !existing.is_null() {
            return existing;
        }

        let state = unsafe { allocate(size_of::<State>()).cast::<State>() };

        if state.is_null() {
            return state;
        }

        unsafe {
            state.write(State {
                head: ptr::null_mut(),
                locked: AtomicBool::new(false),
            });
        }

        match self.state.compare_exchange(
            ptr::null_mut(),
            state,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => state,

            Err(existing) => {
                unsafe { erase_and_release(state.cast(), size_of::<State>()) };
                existing
            }
        }
    }
}

unsafe impl GlobalAlloc for WipingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let alignment = layout.align().max(align_of::<Allocation>());
        let Some(size) = size_of::<Allocation>()
            .checked_add(size_of::<*mut Allocation>())
            .and_then(|size| size.checked_add(alignment - 1))
            .and_then(|size| size.checked_add(layout.size()))
            .filter(|&size| size <= isize::MAX as usize)
        else {
            return ptr::null_mut();
        };

        let state = self.initialize();

        if state.is_null() {
            return ptr::null_mut();
        }

        let allocation = unsafe { allocate(size).cast::<Allocation>() };

        if allocation.is_null() {
            return ptr::null_mut();
        }

        let address = allocation as usize + size_of::<Allocation>() + size_of::<*mut Allocation>();
        let aligned = (address + alignment - 1) & !(alignment - 1);
        let data = unsafe { allocation.cast::<u8>().add(aligned - allocation as usize) };

        unsafe {
            data.cast::<*mut Allocation>().sub(1).write(allocation);
            lock(state);
            allocation.write(Allocation {
                next: (*state).head,
                previous: ptr::null_mut(),
                size,
            });

            if !(*state).head.is_null() {
                (*(*state).head).previous = allocation;
            }

            (*state).head = allocation;
            unlock(state);
        }

        data
    }

    unsafe fn dealloc(&self, data: *mut u8, _layout: Layout) {
        let allocation = unsafe { data.cast::<*mut Allocation>().sub(1).read() };
        let state = self.state();

        unsafe {
            lock(state);

            if (*allocation).previous.is_null() {
                (*state).head = (*allocation).next;
            } else {
                (*(*allocation).previous).next = (*allocation).next;
            }

            if !(*allocation).next.is_null() {
                (*(*allocation).next).previous = (*allocation).previous;
            }

            unlock(state);
            erase_and_release(allocation.cast(), (*allocation).size);
        }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let data = unsafe { self.alloc(layout) };

        if !data.is_null() {
            unsafe { ptr::write_bytes(data, 0, layout.size()) };
        }

        data
    }

    unsafe fn realloc(&self, data: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let Ok(replacement_layout) = Layout::from_size_align(size, layout.align()) else {
            return ptr::null_mut();
        };
        let replacement = unsafe { self.alloc(replacement_layout) };

        if !replacement.is_null() {
            unsafe {
                ptr::copy_nonoverlapping(data, replacement, layout.size().min(size));
                self.dealloc(data, layout);
            }
        }

        replacement
    }
}

unsafe fn lock(state: *mut State) {
    while unsafe { &*ptr::addr_of!((*state).locked) }
        .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        std::hint::spin_loop();
    }
}

unsafe fn unlock(state: *mut State) {
    unsafe { &*ptr::addr_of!((*state).locked) }.store(false, Ordering::Release);
}

pub(crate) unsafe fn erase(data: *mut u8, size: usize) {
    let prefix = data.align_offset(align_of::<usize>()).min(size);
    let words = (size - prefix) / size_of::<usize>();
    let aligned = unsafe { data.add(prefix).cast::<usize>() };

    for offset in 0..prefix {
        unsafe { data.add(offset).write_volatile(0) };
    }

    for offset in 0..words {
        unsafe { aligned.add(offset).write_volatile(0) };
    }

    for offset in prefix + words * size_of::<usize>()..size {
        unsafe { data.add(offset).write_volatile(0) };
    }

    compiler_fence(Ordering::SeqCst);
}

unsafe fn erase_and_release(data: *mut c_void, size: usize) {
    unsafe {
        erase(data.cast(), size);
        release(data);
    }
}

#[cfg(target_os = "linux")]
unsafe fn allocate(size: usize) -> *mut c_void {
    unsafe { libc::malloc(size) }
}

#[cfg(target_os = "linux")]
unsafe fn release(data: *mut c_void) {
    unsafe { libc::free(data) };
}

#[cfg(target_os = "windows")]
unsafe fn allocate(size: usize) -> *mut c_void {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapAlloc};

    unsafe { HeapAlloc(GetProcessHeap(), 0, size) }
}

#[cfg(target_os = "windows")]
unsafe fn release(data: *mut c_void) {
    use windows_sys::Win32::System::Memory::{GetProcessHeap, HeapFree};

    unsafe { HeapFree(GetProcessHeap(), 0, data) };
}
