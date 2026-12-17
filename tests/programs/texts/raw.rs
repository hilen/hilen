use super::{error, freed};

#[test]
fn a_raw_text_in_backticks_holds_every_letter_as_typed() {
    let source = r#"main {
    print(`{"x": \n {y}}`)
    text = `{
      "x": 1,

      "y": [1, 2]
    }`
    print(text)
    print(`a
    b`.size + 1)
    print(`` == "")
}
"#;
    let expected = r#"{"x": \n {y}}
{
  "x": 1,

  "y": [1, 2]
}
4
true
"#;
    assert_eq!(freed(source), expected);
}

#[test]
fn raw_text_can_hold_the_delimiters_of_another_raw_text() {
    let source = r#"main {
    print(#`print(`hello`)`#)
    print(##`#`one`#
        {two}
    `##.size)
    print(#``# == "")
}
"#;
    let expected = r#"print(`hello`)
18
true
"#;
    assert_eq!(freed(source), expected);
    let broken = r#"main {
    print(##`open`#)
}
"#;
    assert_eq!(
        error(broken),
        "main.hl:2:11: expected `## at the end of the raw text"
    );
}

#[test]
fn a_raw_text_needs_its_end_and_the_indent_of_its_last_line() {
    let short = r"main {
    text = `a
  b
    c`
}
";
    assert_eq!(
        error(short),
        "main.hl:3:1: this line of a raw text has less in front of it than the line of its closing backtick"
    );
    let open = r"main {
    print(`a)
}
";
    assert_eq!(
        error(open),
        "main.hl:2:11: this raw text has no backtick at its end"
    );
}
