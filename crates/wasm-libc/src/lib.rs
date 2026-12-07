//! What Luau's C++ (built with wasi-sdk for the browser) asks libc for.
//! Only does anything on wasm32; elsewhere this crate is empty.
//!
//! wasi-libc's `malloc` and Rust's allocator would each think the memory past the
//! stack is theirs, so every C allocation goes to Rust's allocator here.
#![cfg(target_arch = "wasm32")]
#![allow(clippy::missing_safety_doc)]

use std::alloc::{Layout, alloc, alloc_zeroed, dealloc};

#[repr(C)]
pub struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

fn now_ms() -> f64 {
    js_sys::Date::now()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn clock_gettime(_id: i32, ts: *mut Timespec) -> i32 {
    let ms = now_ms();
    unsafe {
        (*ts).tv_sec = (ms / 1000.0) as i64;
        (*ts).tv_nsec = ((ms % 1000.0) * 1e6) as i64;
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn clock() -> i64 {
    (now_ms() * 1000.0) as i64
}

/// Room kept before each block for its size and alignment.
const HDR: usize = 32;

unsafe fn big(n: usize, a: usize, zero: bool) -> *mut u8 {
    let a = a.max(16);
    let h = a.max(HDR);
    let Some(total) = n.checked_add(h) else { return std::ptr::null_mut() };
    let Ok(lay) = Layout::from_size_align(total, a) else { return std::ptr::null_mut() };
    unsafe {
        let b = if zero { alloc_zeroed(lay) } else { alloc(lay) };
        if b.is_null() {
            return b;
        }
        let p = b.add(h);
        let m = p.sub(24) as *mut usize;
        *m = total;
        *m.add(1) = a;
        *m.add(2) = h;
        p
    }
}

unsafe fn meta(p: *mut u8) -> (usize, usize, usize) {
    unsafe {
        let m = p.sub(24) as *const usize;
        (*m, *m.add(1), *m.add(2))
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn malloc(n: usize) -> *mut u8 {
    unsafe { big(n, 16, false) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn calloc(c: usize, n: usize) -> *mut u8 {
    match c.checked_mul(n) {
        Some(t) => unsafe { big(t, 16, true) },
        None => std::ptr::null_mut(),
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn aligned_alloc(a: usize, n: usize) -> *mut u8 {
    unsafe { big(n, a, false) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn memalign(a: usize, n: usize) -> *mut u8 {
    unsafe { big(n, a, false) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn posix_memalign(out: *mut *mut u8, a: usize, n: usize) -> i32 {
    let p = unsafe { big(n, a, false) };
    if p.is_null() {
        return 12;
    }
    unsafe { *out = p };
    0
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn free(p: *mut u8) {
    if p.is_null() {
        return;
    }
    unsafe {
        let (total, a, h) = meta(p);
        dealloc(p.sub(h), Layout::from_size_align_unchecked(total, a));
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn realloc(p: *mut u8, n: usize) -> *mut u8 {
    unsafe {
        if p.is_null() {
            return big(n, 16, false);
        }
        if n == 0 {
            free(p);
            return std::ptr::null_mut();
        }
        let (total, a, h) = meta(p);
        let old = total - h;
        let q = big(n, a, false);
        if q.is_null() {
            return q;
        }
        std::ptr::copy_nonoverlapping(p, q, old.min(n));
        free(p);
        q
    }
}

unsafe extern "C" {
    /// lld's: runs the C++ static constructors (Luau's flags). With crt1-reactor.o linked
    /// nothing runs them for us, and running them twice loops forever, so once, first thing.
    fn __wasm_call_ctors();
}

/// Run the C++ static constructors. Call once, before anything else.
pub fn init() {
    unsafe { __wasm_call_ctors() }
}
