//! Which lines of the C stand for which lines of the source. The C is cut
//! into pieces, each a run of lines of the source and the run of lines of
//! the C it became. A piece with no lines of the source is C that math
//! writes on its own, like the `#include` or the `main` of C. A piece with
//! no lines of the C is source that makes no C there: empty lines,
//! comments, and code whose C stands out of the order of the source.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use super::CCode;

/// A function, a constant or a struct of the source in the C.
pub struct Region {
    /// The line it starts on in the source, from 1.
    pub first: usize,
    /// The line it ends on in the source, from 1.
    pub last: usize,
    /// Its lines in the C, from 0.
    pub lines: Range<usize>,
}

impl CCode {
    /// Where each piece starts: a line of the source and a line of the C,
    /// both from 0, in their order. Each piece runs to the start of the
    /// next one, the last one to the ends of both texts. 2 starts on the
    /// same line of the source hold C with no source, 2 on the same line
    /// of the C hold source with no C. `source` is the text of the file.
    pub fn starts(&self, source: &str) -> Vec<(usize, usize)> {
        let source: Vec<&str> = source.split('\n').collect();
        let c: Vec<&str> = self.text.split('\n').collect();
        let mut map = Map {
            source: &source,
            c: &c,
            pieces: Vec::new(),
        };
        let mut marked = HashMap::new();
        for &(line, at) in &self.marks {
            marked.entry(at).or_insert(line.saturating_sub(1));
        }
        let apart: HashSet<usize> = self.apart.iter().copied().collect();
        let (mut line, mut at) = (0, 0);
        let groups = self.regions.chunk_by(|a, b| {
            a.first == b.first && a.last == b.last && a.lines.end <= b.lines.start
        });
        for group in groups {
            let region = &group[0];
            let first = region.first.saturating_sub(1);
            let lines = region.lines.start..group[group.len() - 1].lines.end;
            if first < line || lines.start < at {
                continue;
            }
            map.between(line..first, at..lines.start);
            let end = region.last.max(region.first);
            if group.len() == 1 {
                map.region(first..end, lines.clone(), (&marked, &apart));
            } else {
                // A funnel cannot go back to the first source line for each instance.
                map.pieces.push((first..end, lines.clone()));
            }
            (line, at) = (end, lines.end);
        }
        map.between(line..source.len(), at..c.len());
        map.pieces
            .iter()
            .filter(|(source, c)| !source.is_empty() || !c.is_empty())
            .map(|(source, c)| (source.start, c.start))
            .collect()
    }
}

struct Map<'a> {
    source: &'a [&'a str],
    c: &'a [&'a str],
    /// The lines of the source and the lines of the C of each piece.
    pieces: Vec<(Range<usize>, Range<usize>)>,
}

impl Map<'_> {
    /// The pieces of a region. `lines` has the line of the source from 0
    /// that each marked line of the C stands for, `apart` the lines of the
    /// C that stand for none. A line of the C that stands for a later line
    /// of the source than the ones before starts a piece. A line for an
    /// earlier line, or an unmarked one like the `}` of a block, goes with
    /// the piece above. A run of lines apart is a piece with no source in
    /// front of the piece behind it.
    fn region(
        &mut self,
        source: Range<usize>,
        c: Range<usize>,
        (lines, apart): (&HashMap<usize, usize>, &HashSet<usize>),
    ) {
        // The line of the source of each start, None for a run apart.
        let mut starts: Vec<(Option<usize>, usize)> = vec![(Some(source.start), c.start)];
        let mut last = source.start;
        for at in c.start + 1..c.end {
            let in_apart = starts.last().is_some_and(|(line, _)| line.is_none());
            if apart.contains(&at) {
                if !in_apart {
                    starts.push((None, at));
                }
                continue;
            }
            if let Some(&line) = lines.get(&at)
                && line > last
                && line < source.end
            {
                starts.push((Some(line), at));
                last = line;
            }
        }
        let mut next = source.end;
        let mut placed = vec![(0, 0, true); starts.len()];
        for (index, &(line, at)) in starts.iter().enumerate().rev() {
            if let Some(line) = line {
                next = line;
            }
            placed[index] = (next, at, line.is_some());
        }
        let ends = placed
            .iter()
            .skip(1)
            .map(|&(line, at, _)| (line, at))
            .chain([(source.end, c.end)]);
        for (&(line, at, sourced), (end, at_end)) in placed.iter().zip(ends) {
            if !sourced {
                self.pieces.push((line..line, at..at_end));
                continue;
            }
            // The empty lines and comments behind the code of a piece
            // make no C.
            let mut code_end = end;
            while code_end > line + 1
                && self
                    .source
                    .get(code_end - 1)
                    .is_some_and(|text| no_code(text))
            {
                code_end -= 1;
            }
            self.pieces.push((line..code_end, at..at_end));
            self.pieces.push((code_end..end, at_end..at_end));
        }
    }

    /// The pieces between 2 regions. The empty lines and comments right
    /// behind a region meet the empty lines on the other side, 1 to 1.
    /// Then the C comes, since math writes its own lines in front of the
    /// code that needs them, and then the rest of the source, which makes
    /// no C there.
    fn between(&mut self, source: Range<usize>, c: Range<usize>) {
        let leading = |lines: &[&str], range: &Range<usize>| {
            lines
                .get(range.clone())
                .unwrap_or_default()
                .iter()
                .take_while(|text| no_code(text))
                .count()
        };
        let paired = leading(self.source, &source).min(leading(self.c, &c));
        let (line, at) = (source.start + paired, c.start + paired);
        self.pieces.push((source.start..line, c.start..at));
        self.pieces.push((line..line, at..c.end));
        self.pieces.push((line..source.end, c.end..c.end));
    }
}

/// The line makes no code: it is empty or a comment.
fn no_code(line: &str) -> bool {
    let line = line.trim();
    line.is_empty() || line.starts_with("//")
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeSet, fs, path::Path};

    use super::*;
    use crate::{
        build::{c_view::c_of_text, explicit::explicit_of_text},
        link::CLinks,
    };

    /// The lines of the source, from 1, of the piece that holds the first
    /// line of `text` that has `part`, and the lines of that piece in
    /// `text`. `starts` are the pairs of the 2 texts.
    fn piece_of(
        source: &str,
        text: &str,
        starts: &[(usize, usize)],
        part: &str,
    ) -> (Range<usize>, Vec<String>) {
        let source_lines = source.split('\n').count();
        let lines: Vec<&str> = text.split('\n').collect();
        let at = lines
            .iter()
            .position(|line| line.contains(part))
            .unwrap_or_else(|| panic!("no line has `{part}`:\n{text}"));
        let ends = starts
            .iter()
            .skip(1)
            .copied()
            .chain([(source_lines, lines.len())]);
        let (line, start, end, at_end) = starts
            .iter()
            .zip(ends)
            .map(|(&(line, start), (end, at_end))| (line, start, end, at_end))
            .filter(|&(_, start, _, at_end)| start <= at && at < at_end)
            .last()
            .unwrap_or_else(|| panic!("no piece holds `{part}`: {starts:?}"));
        let shown = lines[start..at_end]
            .iter()
            .map(ToString::to_string)
            .collect();
        (line + 1..end.max(line) + 1, shown)
    }

    fn source(name: &str) -> String {
        let file = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/sources")
            .join(name);
        fs::read_to_string(file).unwrap()
    }

    /// The functions of a C text, each as its head line from 0 and the
    /// number of lines of its body that do something. A line that only
    /// gives the address a helper gets its type, like `Node *value = ptr;`,
    /// does nothing.
    fn functions_of(text: &str) -> Vec<(usize, usize)> {
        let lines: Vec<&str> = text.lines().collect();
        let mut found = Vec::new();
        let mut at = 0;
        while at < lines.len() {
            let line = lines[at];
            if line.starts_with(|first: char| first.is_ascii_alphabetic()) && line.ends_with(") {")
            {
                let mut depth = 1;
                let mut body = 0;
                let mut end = at + 1;
                while end < lines.len() && depth > 0 {
                    let inside = lines[end].trim();
                    depth += inside.matches('{').count();
                    depth -= inside.matches('}').count();
                    let typed = ["ptr;", "first;", "second;"].iter().any(|given| {
                        inside.ends_with(&format!(" = {given}"))
                            || inside.ends_with(&format!(")){given}"))
                            || inside.ends_with(&format!("){given}"))
                    });
                    if depth > 0 && !inside.is_empty() && inside != "}" && !typed {
                        body += 1;
                    }
                    end += 1;
                }
                found.push((at, body));
                at = end;
            } else {
                at += 1;
            }
        }
        found
    }

    /// A drop keeps its own function even for a single field.
    #[test]
    fn math_writes_no_function_of_1_line() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut paths: Vec<_> = fs::read_dir(root.join("tests/sources"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        for entry in fs::read_dir(root.join("benchmarks")).unwrap() {
            let folder = entry.unwrap().path();
            let Some(name) = folder.file_name() else {
                continue;
            };
            let program = folder.join(name).with_extension("math");
            if program.is_file() {
                paths.push(program);
            }
        }
        paths.retain(|path| path.extension().is_some_and(|ending| ending == "math"));
        paths.sort();
        assert!(paths.len() > 10, "{paths:?}");
        for path in paths {
            let text = fs::read_to_string(&path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy();
            let Ok(made) = c_of_text(&text, &name) else {
                panic!("{name} has no C");
            };
            let lines: Vec<&str> = made.text.lines().collect();
            for (head, body) in functions_of(&made.text) {
                let own = made
                    .regions
                    .iter()
                    .any(|region| region.lines.contains(&head));
                let lifecycle = (lines[head].starts_with("static void drop_")
                    || lines[head].starts_with("static void clone_"))
                    && (lines[head].ends_with("*self) {")
                        || lines[head].ends_with("(void *ptr, const math_type *) {"));
                assert!(
                    own || body >= 2 || (lifecycle && body == 1),
                    "{name}: `{}` does 1 thing:\n{}",
                    lines[head],
                    made.text
                );
            }
        }
    }

    #[test]
    fn clone_and_drop_join_their_generated_functions() {
        let text = r#"Note {
    text: Text
}

Note {
    clone {
        print("clone {text}")
    }

    drop {
        print("drop {text}")
    }
}

main {
    note = Note { text: "hello" }
    copy = note.clone()
    print(copy.text)
}
"#;
        let Ok(made) = c_of_text(text, "main.math") else {
            panic!("main.math has no C");
        };
        let starts = made.starts(text);
        for (part, line) in [("clone %t", 7), ("drop %t", 11)] {
            let (lines, c) = piece_of(text, &made.text, &starts, part);
            assert_eq!(lines.start, line, "{c:?}");
        }
    }

    /// A funnel joins a line of the source only to the C it became: the
    /// head of a function to its head and not to the locals math declares
    /// under it, a loop to its head, the step of a loop to its `}`, a value
    /// to the `return` that gives it, and the names an arm of a match binds
    /// to that arm.
    #[test]
    fn each_line_of_the_c_joins_the_line_it_stands_for() {
        let at = |path: &str, part: &str| {
            let text = source(path);
            let Ok(made) = c_of_text(&text, path) else {
                panic!("{path} has no C");
            };
            piece_of(&text, &made.text, &made.starts(&text), part)
        };
        // `main {` stands on line 9, `x: R? = 5` on line 10 and `note` on
        // line 15. The local the C of the function value of `explicit.math`
        // declares at its top stands apart from every line.
        let (lines, c) = at("some.math", "static void math_main() {");
        assert_eq!((lines, c.len()), (9..10, 1), "{c:?}");
        let (lines, c) = at("explicit.math", "double step = 0.0;");
        assert!(lines.is_empty(), "{lines:?} {c:?}");
        let (lines, _) = at("some.math", "Option_R x = (Option_R)");
        assert_eq!(lines.start, 10);
        assert_eq!(at("some.math", "Note note = (Note)").0.start, 15);
        // The loop of line 4, its body ends with `d++` on line 8 and the
        // `}` on line 9, and line 10 gives `prime`.
        assert_eq!(at("loops.math", "while (1) {").0.start, 4);
        assert_eq!(at("loops.math", "return prime;").0, 10..11);
        assert_eq!(
            at("loops.math", "for (int64_t i = 1; i <= 10; i++)")
                .0
                .start,
            15
        );
        // The arms of `match shape` stand on lines 9 and 10.
        assert_eq!(
            at("explicit_match.math", "r = shape.as.Circle.value_0;")
                .0
                .start,
            9
        );
        assert_eq!(
            at("explicit_match.math", "w = shape.as.Rect.value_0;")
                .0
                .start,
            10
        );
    }

    #[test]
    fn a_range_uses_a_c_for_loop() {
        let source = "main {
    for i = 1..3 {
        print(i)
    }
    for j in 1..=3 {
        print(j)
    }
}
";
        let Ok(made) = c_of_text(source, "ranges.math") else {
            panic!("ranges.math has no C");
        };
        let c = made.text;
        assert!(c.contains("for (int64_t i = 1; i < 3; i++)"), "{c}");
        assert!(c.contains("for (int64_t j = 1; j <= 3; j++)"), "{c}");
        assert!(!c.contains("break;"), "{c}");
    }

    /// A function whose body is 1 value, like a match, joins the C of that
    /// value to its head, and the C of each arm to the arm.
    #[test]
    fn a_function_of_1_value_joins_its_c() {
        let path = "match.math";
        let text = source(path);
        let Ok(made) = c_of_text(&text, path) else {
            panic!("{path} has no C");
        };
        let starts = made.starts(&text);
        let at = |part: &str| piece_of(&text, &made.text, &starts, part).0;
        let told = format!(
            "starts {starts:?}\nmarks {:?}\napart {:?}",
            made.marks, made.apart
        );
        assert_eq!(at("switch (self.tag) {").start, 7, "{told}");
        assert_eq!(at("double r = self.as.Circle.value_0;").start, 8, "{told}");
        assert_eq!(at("double w = self.as.Rect.value_0;").start, 9, "{told}");
        assert_eq!(at("return chosen;").start, 9, "{told}");
    }

    /// A line of explicit code joins the line of the source it came from:
    /// the head of an arm of a match its arm, and the code behind a raw
    /// text of several lines its own line.
    #[test]
    fn each_line_of_the_explicit_code_joins_the_line_it_came_from() {
        let at = |path: &str, part: &str| {
            let text = source(path);
            let Ok(made) = explicit_of_text(&text, path) else {
                panic!("{path} has no explicit code");
            };
            piece_of(&text, &made.text, &made.starts, part)
        };
        assert_eq!(
            at("line_drops.math", "Option<File>.Some(held: File) => {")
                .0
                .start,
            33
        );
        assert_eq!(at("line_drops.math", "Option<File>.None => {").0.start, 34);
        assert_eq!(at("raw.math", "print(text)").0, 8..9);
    }

    fn code(text: &str, marks: Vec<(usize, usize)>, regions: Vec<Region>) -> CCode {
        CCode {
            text: text.to_string(),
            marks,
            apart: Vec::new(),
            regions,
            across: BTreeSet::new(),
            links: CLinks::default(),
            code: true,
            headers: Vec::new(),
        }
    }

    fn region(first: usize, last: usize, lines: Range<usize>) -> Region {
        Region { first, last, lines }
    }

    #[test]
    fn the_head_of_the_c_and_its_main_have_no_source() {
        let source = "A = 1\n\nmain {\n    print(A)\n}\n";
        let c = "#include \"std.h\"\n\nstatic const double A = 1.0;\n\nstatic void math_main() {\n    math_print_double_line(A);\n}\n\nint main() {\n}\n";
        let made = code(
            c,
            vec![(1, 2), (3, 4), (4, 5), (5, 6)],
            vec![region(1, 1, 2..3), region(3, 5, 4..7)],
        );
        // The empty lines behind the constant and behind `main` meet the
        // empty lines of the C.
        assert_eq!(
            made.starts(source),
            [
                (0, 0),
                (0, 2),
                (1, 3),
                (2, 4),
                (3, 5),
                (4, 6),
                (5, 7),
                (6, 8)
            ]
        );
    }

    #[test]
    fn source_with_no_c_is_a_piece_of_no_lines_of_the_c() {
        let source = "Point {\n    x: R\n}\nmain {\n    print(1)\n}";
        let c =
            "#include \"std.h\"\nstatic void math_main() {\n    math_print_double_line(1.0);\n}";
        let made = code(c, vec![(4, 1), (5, 2), (6, 3)], vec![region(4, 6, 1..4)]);
        assert_eq!(
            made.starts(source),
            [(0, 0), (0, 1), (3, 1), (4, 2), (5, 3)]
        );
    }

    #[test]
    fn one_funnel_covers_all_instances_of_a_template() {
        let source =
            "double T = a * 2\n\nmain {\n    print(double(5))\n    print(double(5.4))\n}\n";
        let Ok(made) = c_of_text(source, "functions.math") else {
            panic!("functions.math has no C");
        };
        let starts = made.starts(source);
        let piece = |part| piece_of(source, &made.text, &starts, part);
        let (lines, body) = piece("static int64_t double_Z(");
        assert_eq!(lines, 1..2);
        assert_eq!(piece("static double double_R("), (lines, body.clone()));
        assert_eq!(body.last().unwrap(), "}");
        assert_eq!(piece("static void math_main()").0, 3..4);
    }

    #[test]
    fn a_struct_joins_its_c_and_a_comment_makes_none() {
        let source = "Point {\n    x: R\n}\n\n// a note\nmain {\n    print(1)\n}";
        let c = "#include \"std.h\"\n\ntypedef struct Point {\n    double x;\n} Point;\n\nstatic const int table = 1;\n\nstatic void math_main() {\n    math_print_double_line(1.0);\n}";
        let made = code(
            c,
            vec![(6, 8), (7, 9), (8, 10)],
            vec![region(1, 3, 2..5), region(6, 8, 8..11)],
        );
        // The empty line meets the one of the C, the C of the table has no
        // source, and the comment has no C.
        assert_eq!(
            made.starts(source),
            [
                (0, 0),
                (0, 2),
                (3, 5),
                (4, 6),
                (4, 8),
                (5, 8),
                (6, 9),
                (7, 10)
            ]
        );
    }

    #[test]
    fn an_empty_line_in_a_function_makes_no_c() {
        let source = "main {\n    print(1)\n\n    print(2)\n}";
        let c = "static void math_main() {\n    a;\n    b;\n}";
        let made = code(
            c,
            vec![(1, 0), (2, 1), (4, 2), (5, 3)],
            vec![region(1, 5, 0..4)],
        );
        assert_eq!(
            made.starts(source),
            [(0, 0), (1, 1), (2, 2), (3, 2), (4, 3)]
        );
    }
}
