use super::{Constant, TypeName};
use crate::error::Pos;

#[derive(Clone)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub struct Binding {
    pub name: String,
    pub pos: Pos,
    pub ty: TypeName,
    pub mutable: bool,
    pub lent: bool,
    pub unnamed: bool,
    pub details: Option<Box<FieldDetails>>,
}

#[derive(Clone, Default)]
#[cfg_attr(test, derive(Debug, PartialEq))]
pub struct FieldDetails {
    pub description: String,
    pub default: Option<Constant>,
    pub spelling: String,
    pub named: bool,
    pub flag: bool,
}
