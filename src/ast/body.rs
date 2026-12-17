use super::{Block, Foreign};

#[cfg_attr(test, derive(Debug, PartialEq))]
pub enum Body {
    Code(Block),
    Foreign(Foreign),
    Hidden {
        changes: bool,
        takes: Vec<String>,
        mutates: Vec<String>,
    },
    ImportC,
}

impl Body {
    pub fn code(&self) -> Option<&Block> {
        match self {
            Self::Code(block) => Some(block),
            Self::Foreign(_) | Self::Hidden { .. } | Self::ImportC => None,
        }
    }

    pub fn hidden(changes: bool, takes: &[String], mutates: &[String]) -> String {
        let assignment = if changes { "self = " } else { "" };
        let mut body = format!(" {{ {assignment}..");
        for name in takes {
            body.push(' ');
            body.push_str(name);
        }
        for name in mutates {
            body.push_str(" mut ");
            body.push_str(name);
        }
        body.push_str(" }");
        body
    }
}
