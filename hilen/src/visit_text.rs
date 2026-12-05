#![cfg(any(target_arch = "wasm32", test))]

//! What the visit record of a page leaves out, see `web_visit.rs`. The
//! record goes to the server of the app, so it must hold nothing a visitor
//! typed. Plain text code, so the tests run on every target.

/// The request code logs the address of every request, with a search word
/// or a name in it.
pub(crate) fn holds_requests(target: &str) -> bool {
    target.split("::").any(|part| part == "netrun")
}

/// `url` with no query and no fragment, a search word stands there.
pub(crate) fn without_query(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

/// The line of an error that no code caught, from the fields of its
/// `ErrorEvent`. The address of the script can carry a query too.
pub(crate) fn error_line(message: &str, file: &str, line: u32, column: u32) -> String {
    format!(
        "Uncaught JS error at {}:{line}:{column}: {message}",
        without_query(file)
    )
}

#[cfg(test)]
mod test {
    use super::{error_line, holds_requests, without_query};

    #[test]
    fn the_lines_of_requests_stay_out() {
        assert!(holds_requests("hilen::deps::netrun::rest::call"));
        assert!(!holds_requests("hilen::window::state"));
        assert!(!holds_requests("blackforge_web::ui::forum"));
        assert!(!holds_requests("netrunner::game"));
    }

    #[test]
    fn an_address_loses_its_query() {
        assert_eq!(
            without_query("https://a.example/feedback?q=my+secret#top"),
            "https://a.example/feedback"
        );
        assert_eq!(without_query("https://a.example/#x"), "https://a.example/");
        assert_eq!(
            without_query("https://a.example/thread/5"),
            "https://a.example/thread/5"
        );
    }

    #[test]
    fn an_error_line_names_the_place_with_no_query() {
        assert_eq!(
            error_line(
                "Error: performance.now threw",
                "https://a.example/app-1f2e.js?q=my+secret",
                1805,
                30
            ),
            "Uncaught JS error at https://a.example/app-1f2e.js:1805:30: Error: performance.now threw"
        );
    }
}
