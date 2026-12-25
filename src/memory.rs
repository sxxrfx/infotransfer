//! Big blocks come straight from macOS and go straight back.
//!
//! The usual allocator keeps freed memory for later. After a long reading that
//! was 67 MB for nothing, and asking it to let go changed little.

use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::AtomicU32;

/// Smaller blocks are not worth a call to the kernel.
const BIG: usize = 16 * 1024;

unsafe extern "C" {
    fn mmap(at: *mut c_void, size: usize, access: i32, flags: i32, file: i32, offset: i64) -> *mut c_void;
    fn munmap(at: *mut c_void, size: usize) -> i32;
}

pub struct Memory;

// SAFETY: a block's layout decides alone who serves it, so it is always freed
// where it came from. Fresh pages are zero and lie on a page border.
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if layout.size() < BIG {
            return unsafe { System.alloc(layout) };
        }
        const READ_WRITE: i32 = 1 | 2;
        const PRIVATE_ANONYMOUS: i32 = 0x2 | 0x1000;
        let at = unsafe { mmap(null_mut(), layout.size(), READ_WRITE, PRIVATE_ANONYMOUS, -1, 0) };
        if at as isize == -1 { null_mut() } else { at.cast() }
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if layout.size() < BIG { unsafe { System.alloc_zeroed(layout) } } else { unsafe { self.alloc(layout) } }
    }
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        if layout.size() < BIG {
            return unsafe { System.dealloc(block, layout) };
        }
        unsafe { munmap(block.cast(), layout.size()) };
    }
}

/// Gives the memory of a big block back without giving up the block. All of it
/// is zero afterwards.
pub fn empty(block: &[AtomicU32]) {
    const PRIVATE_ANONYMOUS_HERE: i32 = 0x2 | 0x1000 | 0x10;
    assert!(size_of_val(block) >= BIG, "small blocks share their pages with others");
    // SAFETY: a big block has its pages for itself, and any value is a good number.
    unsafe {
        mmap(block.as_ptr().cast_mut().cast(), size_of_val(block), 1 | 2, PRIVATE_ANONYMOUS_HERE, -1, 0);
    }
}
