//! Шифрование хранилища аккаунтов через Windows DPAPI (CryptProtectData).
//!
//! На Windows куки хранятся зашифрованными DPAPI в области CurrentUser:
//! расшифровать их может только тот же пользователь Windows на том же ПК.
//! Файл нельзя просто скопировать на другой компьютер.
//! Если DPAPI недоступен, мы возвращаем ошибку, а не пишем открытый текст.

/// Зашифровать данные (DPAPI, CurrentUser).
#[cfg(windows)]
pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::HLOCAL;
    use windows::Win32::Security::Cryptography::{CryptProtectData, DATA_BLOB};
    use windows::Win32::System::Memory::LocalFree;

    let in_blob = DATA_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out_blob = DATA_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let result = unsafe {
        CryptProtectData(
            &in_blob,
            None,
            None,
            None,
            None,
            0,
            &mut out_blob,
        )
    };
    result.map_err(|e| format!("DPAPI protect: {e}"))?;
    let out = unsafe {
        std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec()
    };
    unsafe {
        let _ = LocalFree(HLOCAL(out_blob.pbData as isize));
    }
    Ok(out)
}

/// Расшифровать данные (DPAPI, CurrentUser).
#[cfg(windows)]
pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    use windows::Win32::Foundation::HLOCAL;
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, DATA_BLOB};
    use windows::Win32::System::Memory::LocalFree;

    let in_blob = DATA_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out_blob = DATA_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let result = unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            None,
            None,
            None,
            0,
            &mut out_blob,
        )
    };
    result.map_err(|e| format!("DPAPI unprotect: {e}"))?;
    let out = unsafe {
        std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec()
    };
    unsafe {
        let _ = LocalFree(HLOCAL(out_blob.pbData as isize));
    }
    Ok(out)
}

#[cfg(not(windows))]
pub fn protect(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("DPAPI доступен только на Windows".to_string())
}

#[cfg(not(windows))]
pub fn unprotect(_data: &[u8]) -> Result<Vec<u8>, String> {
    Err("DPAPI доступен только на Windows".to_string())
}
