use std::{env::var_os, path::PathBuf};

pub(super) fn compiler() -> PathBuf {
    let path = var_os("HILEN_TEST_COMPILER").unwrap_or_else(|| env!("CARGO_BIN_EXE_hl").into());
    PathBuf::from(path).canonicalize().expect("invalid compiler path")
}
