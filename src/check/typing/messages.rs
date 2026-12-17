use super::TypeProblem;
use crate::error::{Error, Pos};

impl TypeProblem {
    pub(in crate::check) fn at(self, pos: Pos, name: &str, expected: &str, found: &str) -> Error {
        #[cfg(any(test, bootstrap))]
        let reference = match self {
            Self::VoidCall => format!("this call gives no value, but {expected} is needed here"),
            Self::WrongType => format!("{expected} is needed here, but this is {found}"),
            Self::Declaration => format!("`{name}` is declared as {expected}, but this is {found}"),
            Self::ReturnConflict => format!("this `return` gives {found}, but the one before it gives {expected}"),
            Self::TailConflict => format!("`{name}` ends with {found}, but a `return` above gives {expected}"),
            Self::MissingTail => format!("`{name}` must give a `{expected}`, but its body ends without a value"),
            Self::WrongTail => format!("`{name}` must give a `{expected}`, but this is {found}"),
            Self::VoidTail => format!("`{name}` must give a `{expected}`, but this {found} gives no value"),
            Self::ArmConflict => format!("this arm gives {found}, but the arm before it gives {expected}"),
        };
        #[cfg(bootstrap)]
        return Error::at(pos, reference);
        #[cfg(not(bootstrap))]
        {
            let text = native::describe(self, name, expected, found);
            #[cfg(test)]
            assert_eq!(text, reference);
            Error::at(pos, text)
        }
    }
}

#[cfg(not(bootstrap))]
pub(in crate::check) use native::case_problem;

#[cfg(not(bootstrap))]
mod native {
    use super::TypeProblem;

    #[repr(C)]
    struct View {
        bytes: *const u8,
        length: i64,
    }

    fn view(text: &str) -> View {
        View { bytes: text.as_ptr(), length: text.len() as i64 }
    }

    #[repr(C)]
    struct Text {
        view: View,
        capacity: i64,
    }

    #[repr(C)]
    struct Message {
        problem: TypeProblem,
        name: Text,
        expected: Text,
        found: Text,
    }

    unsafe extern "C" {
        fn hilen_fn_compiler_compiler_TypeMessage_describe(message: &Message) -> Text;
        fn hilen_fn_compiler_case_problem(name: View, holds: i64, given: i64, arm: bool) -> Text;
        fn Text_drop(text: Text);
    }

    pub(super) fn describe(problem: TypeProblem, name: &str, expected: &str, found: &str) -> String {
        let borrowed = |value| Text { view: view(value), capacity: 0 };
        let message = Message {
            problem, name: borrowed(name), expected: borrowed(expected), found: borrowed(found),
        };
        let text = unsafe { hilen_fn_compiler_compiler_TypeMessage_describe(&message) };
        take_text(text)
    }

    pub(in crate::check) fn case_problem(name: &str, holds: usize, given: Option<usize>, arm: bool) -> String {
        let given = given.map_or(-1, |count| count as i64);
        take_text(unsafe { hilen_fn_compiler_case_problem(view(name), holds as i64, given, arm) })
    }

    fn take_text(text: Text) -> String {
        let bytes = if text.view.length == 0 {
            Vec::new()
        } else {
            unsafe { std::slice::from_raw_parts(text.view.bytes, text.view.length as usize) }.to_vec()
        };
        unsafe { Text_drop(text) }
        String::from_utf8(bytes).expect("Hilen diagnostic must be UTF-8")
    }
}

#[cfg(all(test, not(bootstrap)))]
#[test]
fn body_errors_keep_the_wording_and_position() {
    use crate::error::Origin;
    use TypeProblem::*;
    let pos = Pos { origin: Origin::File(4), line: 12, column: 7 };
    for problem in [
        VoidCall, WrongType, Declaration, ReturnConflict, TailConflict,
        MissingTail, WrongTail, VoidTail, ArmConflict,
    ] {
        let error = problem.at(pos, "read", "a `Text`", "a `Bool`");
        assert_eq!(error.pos(), Some(pos));
    }
}
