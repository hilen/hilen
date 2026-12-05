#![cfg(any(target_arch = "wasm32", test))]

//! Which records of earlier visits a page sends when it starts, see
//! `web_visit.rs`. Every tab keeps a record of its own, so a record can
//! belong to a tab that is still open. Plain code, so the tests run on every
//! target.

/// The start of the key of the record of 1 visit, the id of the visit follows.
pub(crate) const KEY_PREFIX: &str = "hilen_visit:";

/// The 1 key that every tab shared before each visit got a key of its own.
/// A tab of that version can still be open and write it.
const OLD_KEY: &str = "hilen_visit";

/// A tab that is open writes its record at every heartbeat, and a browser
/// can slow the timers of a tab in the background to 1 a minute.
const STALE_MS: f64 = 180_000.0;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum LastVisit {
    /// `pagehide` came or the panic was sent, there is nothing to send.
    Ended,
    /// Written lately, its tab is still open.
    Running,
    /// Not written for a while and never ended, its tab froze or died.
    Unfinished,
}

pub(crate) fn is_record_key(key: &str) -> bool {
    key == OLD_KEY || key.starts_with(KEY_PREFIX)
}

/// `written` and `now` are Unix times in milliseconds, `written` the last
/// write of the record.
pub(crate) fn last_visit(closed: bool, written: f64, now: f64) -> LastVisit {
    if closed {
        LastVisit::Ended
    } else if now - written < STALE_MS {
        LastVisit::Running
    } else {
        LastVisit::Unfinished
    }
}

#[cfg(test)]
mod test {
    use super::{LastVisit, is_record_key, last_visit};

    const NOW: f64 = 1_796_472_239_573.0;
    const SECOND: f64 = 1000.0;

    #[test]
    fn a_record_that_ended_is_never_sent() {
        assert_eq!(last_visit(true, NOW - 3600.0 * SECOND, NOW), LastVisit::Ended);
        assert_eq!(last_visit(true, NOW, NOW), LastVisit::Ended);
    }

    #[test]
    fn a_record_of_an_open_tab_is_left_alone() {
        assert_eq!(last_visit(false, NOW - 5.0 * SECOND, NOW), LastVisit::Running);
        // A tab in the background with its timers at 1 a minute.
        assert_eq!(last_visit(false, NOW - 65.0 * SECOND, NOW), LastVisit::Running);
    }

    #[test]
    fn a_record_no_tab_writes_any_more_is_sent() {
        assert_eq!(
            last_visit(false, NOW - 240.0 * SECOND, NOW),
            LastVisit::Unfinished
        );
    }

    #[test]
    fn only_the_keys_of_visit_records_count() {
        assert!(is_record_key("hilen_visit"));
        assert!(is_record_key("hilen_visit:1796472239573-2733650154234195"));
        assert!(!is_record_key("hilen_visits"));
        assert!(!is_record_key("hilen_theme"));
    }
}
