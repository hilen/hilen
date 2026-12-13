//! The names and the groups of the built in methods of arrays and texts.

use super::{ArrayOp, TextOp};

impl ArrayOp {
    /// The methods a program calls with no `()`.
    pub const MEMBERS: [Self; 4] = [Self::Sorted, Self::Reversed, Self::First, Self::Last];
    /// The methods a program calls with `()`.
    pub const METHODS: [Self; 16] = [
        Self::Remove,
        Self::Insert,
        Self::Pop,
        Self::Reserve,
        Self::ShrinkToFit,
        Self::Contains,
        Self::IndexOf,
        Self::Slice,
        Self::Map,
        Self::Filter,
        Self::SortedBy,
        Self::Find,
        Self::Any,
        Self::All,
        Self::Fold,
        Self::Join,
    ];

    /// The method a name means among `ops`.
    pub fn named(ops: &[Self], name: &str) -> Option<Self> {
        ops.iter().copied().find(|op| op.name() == name)
    }

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Remove => "remove",
            Self::Insert => "insert",
            Self::Pop => "pop",
            Self::Contains => "contains",
            Self::IndexOf => "index_of",
            Self::Slice => "slice",
            Self::Sorted => "sorted",
            Self::Reversed => "reversed",
            Self::First => "first",
            Self::Last => "last",
            Self::Map => "map",
            Self::Filter => "filter",
            Self::SortedBy => "sorted_by",
            Self::Find => "find",
            Self::Any => "any",
            Self::All => "all",
            Self::Fold => "fold",
            Self::Join => "join",
            Self::Reserve => "reserve",
            Self::ShrinkToFit => "shrink_to_fit",
        }
    }
}

impl TextOp {
    /// The methods a program calls with no `()`.
    pub const MEMBERS: [Self; 7] = [
        Self::Count,
        Self::Empty,
        Self::Number,
        Self::Lines,
        Self::Words,
        Self::Trim,
        Self::Size,
    ];
    /// The methods that take places of bytes in `()`.
    pub const PLACES: [Self; 2] = [Self::Byte, Self::Part];
    /// The methods that take 1 text in `()`.
    pub const METHODS: [Self; 4] = [
        Self::Split,
        Self::Contains,
        Self::StartsWith,
        Self::EndsWith,
    ];

    /// The name a program calls it by.
    pub fn name(self) -> &'static str {
        match self {
            Self::Count => "count",
            Self::Empty => "is_empty",
            Self::Number => "number",
            Self::Lines => "lines",
            Self::Words => "words",
            Self::Trim => "trim",
            Self::Split => "split",
            Self::Contains => "contains",
            Self::StartsWith => "starts_with",
            Self::EndsWith => "ends_with",
            Self::Join => "+",
            Self::Size => "size",
            Self::Byte => "byte",
            Self::Part => "part",
            Self::Letter => "letter",
            Self::Append => "+=",
        }
    }
}
