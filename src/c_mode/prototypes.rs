//! A function of C is declared in front of the code only when a line above
//! its code names it. The C is written with a prototype of each function,
//! and the ones no line needs go out after. The headers of C go in last,
//! when the C knows them all.

use std::collections::HashSet;

use super::Region;

/// A prototype in the C.
pub(super) struct Prototype {
    /// The line it stands on, from 0.
    pub(super) line: usize,
    /// The C name of its function.
    pub(super) name: String,
    /// The line the code of its function starts on, None when the C has
    /// no code of it.
    pub(super) code: Option<usize>,
}

/// The C without the prototypes no line above the code of their function
/// needs, and with no 2 empty lines in a row. The marks, the lines apart
/// and the regions move with their lines.
pub(super) fn trimmed(
    text: &str,
    prototypes: &[Prototype],
    (marks, apart): (&mut [(usize, usize)], &mut [usize]),
    regions: &mut [Region],
) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let mut gone = vec![false; lines.len()];
    for prototype in prototypes {
        let Some(code) = prototype.code else {
            continue;
        };
        let needed = lines[..code.min(lines.len())]
            .iter()
            .enumerate()
            .any(|(at, line)| at != prototype.line && names(line, &prototype.name));
        gone[prototype.line] = !needed;
    }
    let marked: HashSet<usize> = marks.iter().map(|&(_, line)| line).collect();
    let mut above_empty = false;
    for (at, line) in lines.iter().enumerate() {
        if gone[at] {
            continue;
        }
        let empty = line.is_empty();
        // The last line is the empty one behind the last `\n`.
        if empty && above_empty && !marked.contains(&at) && at + 1 < lines.len() {
            gone[at] = true;
            continue;
        }
        above_empty = empty;
    }
    // How many lines above each line went.
    let mut moved = Vec::with_capacity(lines.len() + 1);
    let mut count = 0;
    for went in &gone {
        moved.push(count);
        count += usize::from(*went);
    }
    moved.push(count);
    for (_, line) in marks.iter_mut() {
        *line -= moved[*line];
    }
    for line in apart.iter_mut() {
        *line -= moved[*line];
    }
    for region in regions {
        let (start, end) = (region.lines.start, region.lines.end);
        region.lines = start - moved[start]..end - moved[end];
    }
    lines
        .iter()
        .zip(&gone)
        .filter(|(_, went)| !**went)
        .map(|(line, _)| *line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// The C with `added` behind its first line, the `#include` of `std.h`.
/// The marks, the lines apart and the regions move with their lines.
pub(super) fn inserted(
    text: &str,
    added: &[String],
    (marks, apart): (&mut [(usize, usize)], &mut [usize]),
    regions: &mut [Region],
) -> String {
    if added.is_empty() {
        return text.to_string();
    }
    let count = added.len();
    let moved = |line: usize| if line >= 1 { line + count } else { line };
    for (_, line) in marks.iter_mut() {
        *line = moved(*line);
    }
    for line in apart.iter_mut() {
        *line = moved(*line);
    }
    for region in regions {
        region.lines = moved(region.lines.start)..moved(region.lines.end);
    }
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    format!("{first}\n{}\n{rest}", added.join("\n"))
}

/// The line has `name` as a word of its own.
fn names(line: &str, name: &str) -> bool {
    let letter = |letter: char| letter.is_alphanumeric() || letter == '_';
    line.match_indices(name).any(|(at, _)| {
        let before = line[..at].chars().next_back();
        let after = line[at + name.len()..].chars().next();
        !before.is_some_and(letter) && !after.is_some_and(letter)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_function_named_above_its_code_keeps_its_prototype() {
        let text = "#include \"std.h\"\n\nstatic void late();\nstatic void early();\nstatic void late_2();\n\nstatic void early() {\n    late();\n}\n\nstatic void late() {\n}\n\nstatic void late_2() {\n}\n";
        let prototypes = [
            Prototype {
                line: 2,
                name: "late".to_string(),
                code: Some(10),
            },
            Prototype {
                line: 3,
                name: "early".to_string(),
                code: Some(6),
            },
            Prototype {
                line: 4,
                name: "late_2".to_string(),
                code: Some(13),
            },
        ];
        let mut marks = [(1, 6), (2, 7), (4, 10)];
        let mut regions = [Region {
            first: 4,
            last: 5,
            lines: 10..12,
        }];
        let kept = trimmed(text, &prototypes, (&mut marks, &mut []), &mut regions);
        assert_eq!(
            kept,
            "#include \"std.h\"\n\nstatic void late();\n\nstatic void early() {\n    late();\n}\n\nstatic void late() {\n}\n\nstatic void late_2() {\n}\n"
        );
        assert_eq!(marks, [(1, 4), (2, 5), (4, 8)]);
        assert_eq!(regions[0].lines, 8..10);
    }

    #[test]
    fn a_name_is_a_whole_word() {
        assert!(names("    late();", "late"));
        assert!(!names("    late_2();", "late"));
        assert!(!names("    my_late();", "late"));
    }
}
