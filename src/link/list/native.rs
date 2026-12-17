use std::{
    ffi::{CString, c_void},
    path::PathBuf,
    slice::from_raw_parts,
};

use crate::{check::slots::Slots, error::Error};

type Texts = Slots<Slots<u8>>;
type Receive = unsafe extern "C" fn(*mut c_void, *const u8, usize);

unsafe extern "C" {
    fn hl_link_symbols(objects: Texts, context: *mut c_void, receive: Receive) -> bool;
    fn hl_list_text(
        target: *const u8,
        length: usize,
        names: Texts,
        context: *mut c_void,
        receive: Receive,
    );
}

unsafe extern "C" fn receive(context: *mut c_void, data: *const u8, length: usize) {
    let output = unsafe { &mut *context.cast::<Vec<String>>() };
    let bytes = if length == 0 { &[] } else { unsafe { from_raw_parts(data, length) } };
    output.push(String::from_utf8_lossy(bytes).into_owned());
}

pub(super) fn needed(objects: &[PathBuf]) -> Result<Vec<String>, Error> {
    // The file runtime checks the byte after each path for a terminator.
    let paths = objects
        .iter()
        .map(|path| CString::new(path.as_os_str().as_encoded_bytes()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(Error::backend)?;
    let views: Vec<_> = paths.iter().map(|path| Slots::view(path.as_bytes())).collect();
    let mut names = Vec::new();
    let ok = unsafe { hl_link_symbols(Slots::view(&views), (&raw mut names).cast(), receive) };
    if ok {
        Ok(names)
    } else {
        Err(Error::new(names.pop().expect("Hilen object reader error")))
    }
}

pub(super) fn text(target: &str, names: &[String]) -> String {
    let views: Vec<_> = names.iter().map(|name| Slots::view(name.as_bytes())).collect();
    let mut output = Vec::new();
    unsafe {
        hl_list_text(
            target.as_ptr(),
            target.len(),
            Slots::view(&views),
            (&raw mut output).cast(),
            receive,
        );
    }
    output.pop().expect("Hilen linker list")
}
