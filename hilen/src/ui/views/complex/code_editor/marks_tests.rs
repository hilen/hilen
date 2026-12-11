use super::marks::message_lines;

#[test]
fn a_message_wraps_at_a_space_into_its_room() {
    let message = "this link closes a cycle through `parent`";
    assert_eq!(message_lines(message, 100), [message]);
    assert_eq!(
        message_lines(message, 20),
        ["this link closes a", "cycle through", "`parent`"]
    );
    // A word longer than the room breaks at the char that does not fit.
    assert_eq!(message_lines("abcdefgh ij", 3), ["abc", "def", "gh", "ij"]);
    // A line break of the message stays, an empty line too.
    assert_eq!(
        message_lines("mismatched types\n\n  expected `R`", 40),
        ["mismatched types", "", "  expected `R`"]
    );
    // A wide char takes 2 columns, and 1 wider than the room still fits
    // on a line of its own.
    assert_eq!(message_lines("日本語", 4), ["日本", "語"]);
    assert_eq!(message_lines("日本", 1), ["日", "本"]);
    assert_eq!(message_lines("", 10), [""]);
}
