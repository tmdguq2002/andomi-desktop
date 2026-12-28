//! Credential Manager stand-in: one file per target below $LOCALAPPDATA/credentials.
//! `<file>.deny-write` makes CredWriteW fail with ERROR_ACCESS_DENIED.
#![allow(non_snake_case, non_camel_case_types, clippy::missing_safety_doc)]
pub mod core {
    #[derive(Debug, Clone, Copy)]
    pub struct HRESULT(pub i32);
    #[derive(Debug)]
    pub struct Error(pub HRESULT);
    impl Error {
        pub fn code(&self) -> HRESULT {
            self.0
        }
    }
    pub type Result<T> = std::result::Result<T, Error>;
    #[derive(Clone, Copy)]
    pub struct PCWSTR(pub *const u16);
    #[derive(Clone, Copy)]
    pub struct PWSTR(pub *mut u16);
    impl Default for PWSTR {
        fn default() -> Self {
            Self(std::ptr::null_mut())
        }
    }
}
pub mod Win32 {
    pub mod Foundation {
        pub struct WIN32_ERROR(pub u32);
        pub const ERROR_NOT_FOUND: WIN32_ERROR = WIN32_ERROR(1168);
    }
    pub mod Security {
        pub mod Credentials {
            use crate::core::*;
            use std::path::PathBuf;
            #[derive(Clone, Copy, Default)]
            pub struct CRED_TYPE(pub u32);
            #[derive(Clone, Copy, Default)]
            pub struct CRED_PERSIST(pub u32);
            pub const CRED_TYPE_GENERIC: CRED_TYPE = CRED_TYPE(1);
            pub const CRED_PERSIST_LOCAL_MACHINE: CRED_PERSIST = CRED_PERSIST(2);
            pub struct CREDENTIALW {
                pub Type: CRED_TYPE,
                pub TargetName: PWSTR,
                pub CredentialBlobSize: u32,
                pub CredentialBlob: *mut u8,
                pub Persist: CRED_PERSIST,
                pub UserName: PWSTR,
                pub Flags: u32,
            }
            impl Default for CREDENTIALW {
                fn default() -> Self {
                    Self {
                        Type: CRED_TYPE(0),
                        TargetName: PWSTR::default(),
                        CredentialBlobSize: 0,
                        CredentialBlob: std::ptr::null_mut(),
                        Persist: CRED_PERSIST(0),
                        UserName: PWSTR::default(),
                        Flags: 0,
                    }
                }
            }
            fn error(code: u32) -> Error {
                Error(HRESULT((0x8007_0000 | code) as i32))
            }
            unsafe fn file(p: *const u16) -> PathBuf {
                let n = (0..).take_while(|i| *p.add(*i) != 0).count();
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
                PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
                    .join("credentials")
                    .join(name.replace('/', "_"))
            }
            pub unsafe fn CredReadW(
                t: PCWSTR,
                _: CRED_TYPE,
                _: Option<u32>,
                out: *mut *mut CREDENTIALW,
            ) -> Result<()> {
                let bytes = std::fs::read(file(t.0)).map_err(|_| error(1168))?;
                let blob: &'static mut [u8] = Box::leak(bytes.into_boxed_slice());
                *out = Box::into_raw(Box::new(CREDENTIALW {
                    CredentialBlobSize: blob.len() as u32,
                    CredentialBlob: blob.as_mut_ptr(),
                    ..Default::default()
                }));
                Ok(())
            }
            pub unsafe fn CredFree(p: *const std::ffi::c_void) {
                drop(Box::from_raw(p as *mut CREDENTIALW));
            }
            pub unsafe fn CredWriteW(c: *const CREDENTIALW, _: u32) -> Result<()> {
                let path = file((*c).TargetName.0);
                if path.with_extension("deny-write").exists() {
                    return Err(error(5));
                }
                let blob = std::slice::from_raw_parts(
                    (*c).CredentialBlob,
                    (*c).CredentialBlobSize as usize,
                );
                std::fs::create_dir_all(path.parent().unwrap())
                    .and_then(|_| std::fs::write(path, blob))
                    .map_err(|_| error(5))
            }
            pub unsafe fn CredDeleteW(t: PCWSTR, _: CRED_TYPE, _: Option<u32>) -> Result<()> {
                std::fs::remove_file(file(t.0)).map_err(|_| error(1168))
            }
        }
    }
}
