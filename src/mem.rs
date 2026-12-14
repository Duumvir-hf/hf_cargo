//! Reading the game's own state from the two hooks.
//!
//! Every dereference is proved readable before it happens, and every walk is bounded, because the
//! objects involved are the game's own and a stale or null pointer is otherwise a crash.

use std::mem::{size_of, MaybeUninit};

use windows_sys::Win32::System::Memory::{
    VirtualQuery, MEMORY_BASIC_INFORMATION, MEM_COMMIT, PAGE_GUARD, PAGE_NOACCESS,
};

/// True when `size` bytes at `address` are committed, readable and guard-free.
pub(crate) fn readable(address: usize, size: usize) -> bool {
    if address < 0x1_0000 {
        return false;
    }

    let mut information = MaybeUninit::<MEMORY_BASIC_INFORMATION>::uninit();
    // SAFETY: VirtualQuery only inspects an address; the buffer is sized and aligned for the struct.
    let queried = unsafe {
        VirtualQuery(
            address as *const _,
            information.as_mut_ptr(),
            size_of::<MEMORY_BASIC_INFORMATION>(),
        )
    };

    if queried != size_of::<MEMORY_BASIC_INFORMATION>() {
        return false;
    }

    // SAFETY: VirtualQuery returned a complete structure.
    let information = unsafe { information.assume_init() };
    if information.State != MEM_COMMIT
        || information.Protect == PAGE_NOACCESS
        || information.Protect & PAGE_GUARD != 0
    {
        return false;
    }

    let region_offset = address.saturating_sub(information.BaseAddress as usize);
    size <= information.RegionSize.saturating_sub(region_offset)
}

/// Reads a `Copy` value out of the game's memory.
///
/// # Safety
///
/// `address` must be readable for `size_of::<T>()` bytes.
pub(crate) unsafe fn read<T: Copy>(address: usize) -> T {
    // SAFETY: the caller guarantees readability; unaligned because the game's fields are packed.
    unsafe { std::ptr::read_unaligned(address as *const T) }
}

/// Writes a `Copy` value into the game's memory.
///
/// # Safety
///
/// `address` must be writable for `size_of::<T>()` bytes.
pub(crate) unsafe fn write<T: Copy>(address: usize, value: T) {
    // SAFETY: the caller guarantees writability; unaligned because the game's fields are packed.
    unsafe { std::ptr::write_unaligned(address as *mut T, value) }
}

/// Reads a pointer-sized field, or `0` when it is not readable.
pub(crate) fn pointer(address: usize) -> usize {
    if !readable(address, size_of::<usize>()) {
        return 0;
    }

    // SAFETY: just proved readable.
    unsafe { read::<usize>(address) }
}

/// Reads a pointer field and returns `0` when it is null or unreadable.
pub(crate) fn live_pointer(address: usize) -> usize {
    let value = pointer(address);
    if value != 0 && readable(value, 8) {
        value
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_null_or_tiny_address_is_never_readable() {
        assert!(!readable(0, 4));
        assert!(!readable(0x1000, 4));
    }

    #[test]
    fn an_unreadable_pointer_field_reads_as_zero() {
        assert_eq!(pointer(0), 0);
        assert_eq!(live_pointer(0), 0);
    }
}
