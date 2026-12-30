//! What the standard library does elsewhere: memory and panics.

use core::{
    alloc::{GlobalAlloc, Layout},
    cell::UnsafeCell,
    panic::PanicInfo,
    ptr::{self, NonNull},
};

use linked_list_allocator::Heap;

/// Heap in the memory that the firmware gives.
struct FirmwareHeap(UnsafeCell<Heap>);

/// The only heap.
#[global_allocator]
static HEAP: FirmwareHeap = FirmwareHeap(UnsafeCell::new(Heap::empty()));

#[expect(unsafe_code, reason = "the C functions are for one thread only")]
// SAFETY: Only the C functions allocate, and their callers must use one thread.
unsafe impl Sync for FirmwareHeap {}

#[expect(unsafe_code, reason = "allocators are unsafe")]
// SAFETY: The heap upholds the contract, and one thread at a time uses it.
unsafe impl GlobalAlloc for FirmwareHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: Nothing else has access during the call.
        let heap = unsafe { &mut *self.0.get() };
        heap.allocate_first_fit(layout)
            .map_or(ptr::null_mut(), NonNull::as_ptr)
    }

    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        if let Some(at) = NonNull::new(at) {
            // SAFETY: Nothing else has access during the call, and the memory is of this heap.
            unsafe { (*self.0.get()).deallocate(at, layout) };
        }
    }
}

/// Starts the heap over, empty.
///
/// # Safety
///
/// Nothing may use memory of the heap, and the memory must be for the heap only.
#[expect(unsafe_code, reason = "the memory comes from C")]
pub(crate) unsafe fn start_heap(memory: *mut u8, size: usize) {
    // SAFETY: As for this function.
    unsafe {
        let heap = &mut *HEAP.0.get();
        *heap = Heap::empty();
        heap.init(memory, size);
    }
}

#[expect(unsafe_code, reason = "defined by the firmware")]
unsafe extern "C" {
    /// Handles an error that the engine cannot go on from, such as a full heap, and never returns.
    fn qlover_panic() -> !;
}

/// Leaves a panic to the firmware.
#[expect(unsafe_code, reason = "calls the firmware")]
#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    // SAFETY: The firmware defines it as declared.
    unsafe { qlover_panic() }
}
