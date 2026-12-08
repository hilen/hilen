//! How a name is written says what it names. A struct starts with a capital
//! letter and a function with a small one. A constant outside every
//! function stands in capitals, and a local, a parameter and a field in
//! small letters.

/// The name starts with a capital letter, like `Point`. Such a name is a
/// struct, any other name is a function.
pub fn starts_capital(name: &str) -> bool {
    name.chars()
        .next()
        .is_some_and(|first| first.is_ascii_uppercase())
}

/// Capitals, digits and `_` behind a capital letter, like `TAU` or `MAX_2`.
pub fn is_capital_case(name: &str) -> bool {
    starts_capital(name)
        && name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

/// Small letters, digits and `_`, like `move_by`.
pub fn is_small_case(name: &str) -> bool {
    !starts_capital(name)
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The name in small letters, with a `_` where a capital letter started a
/// new word: `myValue` gives `my_value`, and `HALF` gives `half`.
pub fn small_case(name: &str) -> String {
    let mut small = String::with_capacity(name.len() + 2);
    let mut before = '_';
    for c in name.chars() {
        if c.is_ascii_uppercase() && (before.is_ascii_lowercase() || before.is_ascii_digit()) {
            small.push('_');
        }
        small.push(c.to_ascii_lowercase());
        before = c;
    }
    small
}

/// The name in capitals: `tau` gives `TAU`, and `myValue` gives `MY_VALUE`.
pub fn capital_case(name: &str) -> String {
    small_case(name).to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_letter_tells_a_struct_from_a_function() {
        assert!(starts_capital("Point"));
        assert!(starts_capital("C"));
        assert!(!starts_capital("main"));
        assert!(!starts_capital("_tool"));
    }

    #[test]
    fn a_constant_stands_in_capitals_and_a_local_in_small_letters() {
        for name in ["PI", "I", "MAX_2", "A_B"] {
            assert!(is_capital_case(name), "{name}");
            assert!(!is_small_case(name), "{name}");
        }
        for name in ["x", "move_by", "x2", "_rest"] {
            assert!(is_small_case(name), "{name}");
            assert!(!is_capital_case(name), "{name}");
        }
        // A mix is neither.
        for name in ["Point", "myValue", "Tau"] {
            assert!(!is_capital_case(name) && !is_small_case(name), "{name}");
        }
    }

    #[test]
    fn a_wrong_name_gets_its_right_form() {
        assert_eq!(small_case("HALF"), "half");
        assert_eq!(small_case("myValue"), "my_value");
        assert_eq!(small_case("Half2X"), "half2_x");
        assert_eq!(capital_case("tau"), "TAU");
        assert_eq!(capital_case("myValue"), "MY_VALUE");
    }
}
