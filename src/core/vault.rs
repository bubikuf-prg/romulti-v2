//! DPAPI-шифрование хранилища аккаунтов.
//!
//! `CryptProtectData` / `CryptUnprotectData` вызываются напрямую через FFI
//! (линкуемся с `crypt32.dll`), чтобы не тянуть тяжёлые фичи `windows`.
//! Ключ привязан к текущему пользователю Windows (CurrentUser scope) —
//! файл можно расшифровать только на том же ПК и под тем же пользователем.

use std::ffi::c_void;

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(
        data_in: *const DataBlob,
        sz_data_descr: *const u16,
        optional_entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt_struct: *const c_void,
        dw_flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;

    fn CryptUnprotectData(
        data_in: *const DataBlob,
        sz_data_descr: *mut *mut u16,
        optional_entropy: *const DataBlob,
        reserved: *mut c_void,
        prompt_struct: *const c_void,
        dw_flags: u32,
        data_out: *mut DataBlob,
    ) -> i32;

    fn LocalFree(hmem: *mut c_void) -> *mut c_void;
}

const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

/// Зашифровать данные (DPAPI, CurrentUser).
pub fn encrypt(plain: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        let input = DataBlob {
            cb_data: plain.len() as u32,
            pb_data: plain.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        );
        if ok == 0 {
            return Err("CryptProtectData failed".to_string());
        }
        let result = std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec();
        LocalFree(output.pb_data as *mut c_void);
        Ok(result)
    }
}

/// Расшифровать данные (DPAPI, CurrentUser).
pub fn decrypt(cipher: &[u8]) -> Result<Vec<u8>, String> {
    unsafe {
        let input = DataBlob {
            cb_data: cipher.len() as u32,
            pb_data: cipher.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        );
        if ok == 0 {
            return Err("CryptUnprotectData failed".to_string());
        }
        let result = std::slice::from_raw_parts(output.pb_data, output.cb_data as usize).to_vec();
        LocalFree(output.pb_data as *mut c_void);
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let data = b"hello romulti";
        let enc = encrypt(data).unwrap();
        assert_ne!(enc, data);
        let dec = decrypt(&enc).unwrap();
        assert_eq!(dec, data);
    }

    #[test]
    fn decrypt_garbage_fails() {
        assert!(decrypt(b"not encrypted at all").is_err());
    }
}
