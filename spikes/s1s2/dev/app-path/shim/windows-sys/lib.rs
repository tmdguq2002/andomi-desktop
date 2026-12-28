//! DPAPI stand-in: XOR, so the test can seed and inspect chatgpt.dpapi.
#![allow(non_snake_case, clippy::missing_safety_doc)]
pub mod Win32 {
    pub mod Foundation {
        pub unsafe fn LocalFree(p: *mut core::ffi::c_void) -> *mut core::ffi::c_void {
            free(p);
            core::ptr::null_mut()
        }
        extern "C" {
            fn free(p: *mut core::ffi::c_void);
        }
    }
    pub mod Security {
        pub mod Cryptography {
            use core::ffi::c_void;
            #[repr(C)]
            pub struct CRYPT_INTEGER_BLOB {
                pub cbData: u32,
                pub pbData: *mut u8,
            }
            pub const CRYPTPROTECT_UI_FORBIDDEN: u32 = 1;
            extern "C" {
                fn malloc(n: usize) -> *mut c_void;
            }
            unsafe fn xor(i: *const CRYPT_INTEGER_BLOB, o: *mut CRYPT_INTEGER_BLOB) -> i32 {
                let n = (*i).cbData as usize;
                let p = malloc(n.max(1)).cast::<u8>();
                for k in 0..n {
                    *p.add(k) = *(*i).pbData.add(k) ^ 0x5a;
                }
                (*o).cbData = n as u32;
                (*o).pbData = p;
                1
            }
            pub unsafe fn CryptProtectData(
                i: *const CRYPT_INTEGER_BLOB,
                _: *const u16,
                _: *const CRYPT_INTEGER_BLOB,
                _: *const c_void,
                _: *const c_void,
                _: u32,
                o: *mut CRYPT_INTEGER_BLOB,
            ) -> i32 {
                xor(i, o)
            }
            pub unsafe fn CryptUnprotectData(
                i: *const CRYPT_INTEGER_BLOB,
                _: *mut *mut u16,
                _: *const CRYPT_INTEGER_BLOB,
                _: *const c_void,
                _: *const c_void,
                _: u32,
                o: *mut CRYPT_INTEGER_BLOB,
            ) -> i32 {
                xor(i, o)
            }
        }
    }
}
