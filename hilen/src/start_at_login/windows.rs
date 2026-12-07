use std::{env::current_exe, iter::once, ptr::null_mut};

use anyhow::{Result, anyhow, bail};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
};

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(once(0)).collect()
}

// The value in the Run key is named after the exe.
fn name() -> Result<String> {
    let exe = current_exe()?;
    let stem = exe
        .file_stem()
        .ok_or_else(|| anyhow!("the exe {} has no name", exe.display()))?;
    Ok(stem.to_string_lossy().into_owned())
}

pub(super) fn is_on() -> bool {
    let Ok(name) = name() else {
        return false;
    };
    let (key, name) = (wide(RUN), wide(&name));
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            null_mut(),
            null_mut(),
        )
    };
    status == ERROR_SUCCESS
}

pub(super) fn set(on: bool) -> Result<()> {
    let (key, name) = (wide(RUN), wide(&name()?));
    let status = if on {
        let command = wide(&format!("\"{}\"", current_exe()?.display()));
        let bytes = u32::try_from(command.len() * 2)?;
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                command.as_ptr().cast(),
                bytes,
            )
        }
    } else {
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            status => status,
        }
    };
    if status != ERROR_SUCCESS {
        bail!("the Run key of the registry answered {status}");
    }
    Ok(())
}
