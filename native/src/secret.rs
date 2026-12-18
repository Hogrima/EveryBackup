//! Archive passwords: Windows DPAPI (current user) protected blobs.
//! Plain text never goes to the DB, logs, manifests or command lines.
use anyhow::{bail, Result};

const ENTROPY: &[u8] = b"EveryBackup archive password v1";

/// Validates an archive password for the chosen format.
/// ZIP AES in 7-Zip accepts only ASCII passwords; newline/control characters would
/// break the stdin hand-off to 7-Zip.
pub fn validate(password: &str, format: &str) -> Result<()> {
    if password.is_empty() || password.chars().count() > 256 {
        bail!("비밀번호는 1~256자여야 합니다.")
    }
    if password.chars().any(|c| c.is_control()) {
        bail!("비밀번호에 줄바꿈·제어 문자를 사용할 수 없습니다.")
    }
    if format == "zip" && !password.chars().all(|c| c.is_ascii_graphic() || c == ' ') {
        bail!("ZIP 비밀번호는 영문·숫자·기호만 사용할 수 있습니다. 한글 비밀번호는 7z 형식을 선택하세요.")
    }
    if format == "none" {
        bail!("비밀번호는 ZIP 또는 7z 압축에서만 사용할 수 있습니다.")
    }
    Ok(())
}

#[cfg(windows)]
pub fn protect(plain: &str) -> Result<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::*;
    let input = CRYPT_INTEGER_BLOB {
        cbData: plain.len() as u32,
        pbData: plain.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: ENTROPY.len() as u32,
        pbData: ENTROPY.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    take(ok, out)
}

#[cfg(windows)]
pub fn unprotect(blob: &[u8]) -> Result<String> {
    use windows_sys::Win32::Security::Cryptography::*;
    let input = CRYPT_INTEGER_BLOB {
        cbData: blob.len() as u32,
        pbData: blob.as_ptr() as *mut u8,
    };
    let entropy = CRYPT_INTEGER_BLOB {
        cbData: ENTROPY.len() as u32,
        pbData: ENTROPY.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            &entropy,
            std::ptr::null(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
    };
    let bytes = take(ok, out)?;
    Ok(String::from_utf8(bytes)
        .map_err(|_| anyhow::anyhow!("저장된 비밀번호를 해독할 수 없습니다."))?)
}

#[cfg(windows)]
fn take(
    ok: i32,
    out: windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
) -> Result<Vec<u8>> {
    if ok == 0 {
        bail!(
            "Windows 자격 보호(DPAPI) 실패: {}. 다른 Windows 계정에서 저장한 비밀번호일 수 있습니다.",
            std::io::Error::last_os_error()
        )
    }
    let bytes = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe {
        windows_sys::Win32::Foundation::LocalFree(out.pbData as _);
    }
    Ok(bytes)
}

#[cfg(not(windows))]
pub fn protect(_plain: &str) -> Result<Vec<u8>> {
    bail!("비밀번호 보호는 Windows에서만 지원합니다.")
}
#[cfg(not(windows))]
pub fn unprotect(_blob: &[u8]) -> Result<String> {
    bail!("비밀번호 보호는 Windows에서만 지원합니다.")
}
