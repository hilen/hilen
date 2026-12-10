use std::{env::current_exe, iter::once, ptr::null_mut};

use anyhow::{Result, anyhow, bail};
use log::{debug, warn};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    },
};

use super::run_command::{run_command, starts};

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
    let (Ok(name), Ok(exe)) = (name(), current_exe()) else {
        return false;
    };
    let Some(value) = read_value(&name) else {
        return false;
    };
    let on = starts(&value, &exe.display().to_string());
    if !on {
        debug!(
            "The Run value {name} is {value}, another program than {}, start at login counts as off",
            exe.display()
        );
    }
    on
}

/// The text of the value `name` in the Run key, `None` when there is none.
fn read_value(name: &str) -> Option<String> {
    let (key, wide_name) = (wide(RUN), wide(name));
    let read = |text: *mut u16, bytes: &mut u32| unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            wide_name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.cast(),
            bytes,
        )
    };
    let mut bytes = 0;
    let status = read(null_mut(), &mut bytes);
    if status != ERROR_SUCCESS {
        if status != ERROR_FILE_NOT_FOUND {
            warn!("The Run value {name} did not read, the registry answered {status}");
        }
        return None;
    }
    let mut text = vec![0_u16; usize::try_from(bytes).ok()?.div_ceil(2)];
    let status = read(text.as_mut_ptr(), &mut bytes);
    if status != ERROR_SUCCESS {
        warn!("The Run value {name} did not read, the registry answered {status}");
        return None;
    }
    let end = text.iter().position(|unit| *unit == 0).unwrap_or(text.len());
    Some(String::from_utf16_lossy(&text[..end]))
}

pub(super) fn set(on: bool) -> Result<()> {
    let (key, name) = (wide(RUN), wide(&name()?));
    let status = if on {
        let command = wide(&run_command(&current_exe()?.display().to_string()));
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
