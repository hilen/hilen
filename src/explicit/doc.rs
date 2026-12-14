//! The layout of explicit code: a document of texts, breaks and groups,
//! and how it goes onto lines. A group stands on 1 line when it fits, and
//! each of its breaks starts a new line when it does not. The widths are
//! the ones of rustfmt.

/// How long a line can be.
pub const WIDTH: usize = 100;
/// How long a call can be on 1 line.
pub const CALL: usize = 60;
/// How long a struct value can be on 1 line.
pub const STRUCT: usize = 18;

/// 1 step of the indent.
const INDENT: &str = "    ";

pub enum Doc {
    Text(String),
    /// A space on 1 line, else a new line.
    Line,
    /// Nothing on 1 line, else a new line.
    Soft,
    /// Always a new line.
    Hard,
    /// The new lines inside it are indented 1 step more.
    Nest(Vec<Doc>),
    /// On 1 line when it fits the line, and the limit when it has one.
    Group(Option<usize>, Vec<Doc>),
    /// No text: the code that follows comes from this line of the source.
    Mark(usize),
}

pub fn text(text: impl Into<String>) -> Doc {
    Doc::Text(text.into())
}

/// How long the document is on 1 line. None when it has a new line it
/// cannot leave out.
fn flat(doc: &Doc) -> Option<usize> {
    match doc {
        Doc::Text(text) => Some(text.chars().count()),
        Doc::Line => Some(1),
        Doc::Soft | Doc::Mark(_) => Some(0),
        Doc::Hard => None,
        Doc::Nest(docs) | Doc::Group(_, docs) => {
            docs.iter().try_fold(0, |sum, doc| Some(sum + flat(doc)?))
        }
    }
}

/// The text of a document, with the line of the text each mark lands on,
/// by the line of the source the mark names.
pub fn lay(doc: &Doc) -> (String, Vec<(usize, usize)>) {
    let mut out = Out::default();
    out.doc(doc, 0, false);
    (out.text, out.marks)
}

#[derive(Default)]
struct Out {
    text: String,
    column: usize,
    line: usize,
    marks: Vec<(usize, usize)>,
}

impl Out {
    fn doc(&mut self, doc: &Doc, indent: usize, one_line: bool) {
        match doc {
            Doc::Text(text) => {
                self.text.push_str(text);
                // A text can hold new lines, like a raw text.
                match text.rfind('\n') {
                    Some(at) => {
                        self.line += text.matches('\n').count();
                        self.column = text[at + 1..].chars().count();
                    }
                    None => self.column += text.chars().count(),
                }
            }
            Doc::Line if one_line => self.push(" "),
            Doc::Soft if one_line => {}
            Doc::Line | Doc::Soft | Doc::Hard => self.new_line(indent),
            Doc::Mark(source) => self.marks.push((*source, self.line)),
            Doc::Nest(docs) => {
                for doc in docs {
                    self.doc(doc, indent + 1, one_line);
                }
            }
            Doc::Group(limit, docs) => {
                let fits = one_line
                    || flat(doc).is_some_and(|width| {
                        width <= limit.unwrap_or(WIDTH) && self.column + width <= WIDTH
                    });
                for doc in docs {
                    self.doc(doc, indent, fits);
                }
            }
        }
    }

    fn push(&mut self, text: &str) {
        self.text.push_str(text);
        self.column += text.len();
    }

    fn new_line(&mut self, indent: usize) {
        // A line keeps no spaces at its end.
        let kept = self.text.trim_end_matches(' ').len();
        self.text.truncate(kept);
        self.text.push('\n');
        self.line += 1;
        self.column = 0;
        self.push(&INDENT.repeat(indent));
    }
}

#[cfg(test)]
mod tests {
    use super::{Doc, lay, text};

    #[test]
    fn a_group_breaks_only_when_it_does_not_fit() {
        let call = |args: &[&str], limit| {
            let mut inside = vec![Doc::Soft];
            for (at, arg) in args.iter().enumerate() {
                if at > 0 {
                    inside.push(text(","));
                    inside.push(Doc::Line);
                }
                inside.push(text(*arg));
            }
            let doc = Doc::Group(
                Some(limit),
                vec![text("f("), Doc::Nest(inside), Doc::Soft, text(")")],
            );
            lay(&doc).0
        };
        assert_eq!(call(&["a", "b"], 60), "f(a, b)");
        assert_eq!(
            call(&["first", "second"], 10),
            "f(\n    first,\n    second\n)"
        );
    }

    #[test]
    fn a_mark_tells_the_line_it_lands_on() {
        let doc = Doc::Group(
            Some(0),
            vec![
                Doc::Mark(1),
                text("a"),
                Doc::Hard,
                Doc::Mark(3),
                text("b"),
                Doc::Hard,
                text("c"),
            ],
        );
        assert_eq!(lay(&doc), ("a\nb\nc".to_string(), vec![(1, 0), (3, 1)]));
    }
}
