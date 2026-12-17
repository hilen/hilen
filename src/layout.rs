//! The parts of a value. A value is a row of parts, each a number: the
//! fields of a struct one after another, then its live mark when it has a
//! `drop`. An enum has its tag first, then the parts of each case, one case
//! after another. An `Option` whose value has a spare value, one it never
//! holds, has no tag: `None` is that spare value. Where the bytes of a
//! value lie is up to C.

#[cfg(any(test, bootstrap))]
mod bootstrap;
#[cfg(not(bootstrap))]
mod native;

#[cfg(bootstrap)]
pub use bootstrap::{case_parts, cases, count, live_part, tag_bits};
#[cfg(not(bootstrap))]
pub use native::{case_parts, cases, count, live_part, tag_bits};

/// How the case of a value of an enum shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cases {
    /// The first part is the number of the case.
    Tagged,
    /// An `Option` with no tag: the value is `None` when this part holds
    /// this value, else `Some`.
    Spare { part: usize, value: u64 },
}

#[cfg(test)]
mod tests;
