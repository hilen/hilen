use super::{Block, Foreign};

pub enum Body {
    Code(Block),
    Foreign(Foreign),
    Hidden { changes: bool, takes: Vec<String> },
    ImportC,
}

impl Body {
    pub fn code(&self) -> Option<&Block> {
        match self {
            Self::Code(block) => Some(block),
            Self::Foreign(_) | Self::Hidden { .. } | Self::ImportC => None,
        }
    }

    pub fn hidden(changes: bool, takes: &[String]) -> String {
        let assignment = if changes { "self = " } else { "" };
        let mut body = format!(" {{ {assignment}..");
        for name in takes {
            body.push(' ');
            body.push_str(name);
        }
        body.push_str(" }");
        body
    }
}
