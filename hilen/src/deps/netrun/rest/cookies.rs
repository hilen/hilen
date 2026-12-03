//! The cookies of the native clients of the engine, kept only when the app
//! asks for them.

use log::debug;
#[cfg(not_wasm)]
use parking_lot::RwLock;
#[cfg(not_wasm)]
use reqwest::{
    Url,
    cookie::{CookieStore, Jar},
    header::HeaderValue,
};

/// The kept cookies, `None` while the switch is off. The switch and the
/// cookies sit under 1 lock, so an answer that comes while the switch turns
/// off cannot put a cookie back.
#[cfg(not_wasm)]
static JAR: RwLock<Option<Jar>> = RwLock::new(None);

/// Keeps the cookies that servers set and sends them back on every later
/// request to the same host, from every client of the engine. Off by
/// default. A login that answers a 302 with a session cookie needs it: the
/// cookie reaches the request that follows the redirect and every request
/// after it. Call it once at launch, in `before_launch`.
///
/// The store is on the client from the start, so the switch also works
/// after the first request. While it is off, the store keeps and sends
/// nothing. Turning it off drops every cookie it kept.
///
/// A browser keeps its own cookies, there this call changes nothing.
pub fn keep_cookies(on: bool) {
    #[cfg(not_wasm)]
    {
        let mut jar = JAR.write();
        if jar.is_some() == on {
            return;
        }
        *jar = on.then(Jar::default);
    }

    if on {
        debug!("net keeps cookies and sends them back");
    } else {
        debug!("net keeps no cookies, the kept ones are dropped");
    }
}

/// The cookie store every native client of the engine carries. It reads
/// the switch on each request.
#[cfg(not_wasm)]
pub(crate) struct EngineCookies;

#[cfg(not_wasm)]
impl CookieStore for EngineCookies {
    fn set_cookies(&self, cookie_headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        if let Some(jar) = JAR.read().as_ref() {
            jar.set_cookies(cookie_headers, url);
        }
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        JAR.read().as_ref()?.cookies(url)
    }
}

#[cfg(all(test, not_wasm))]
mod tests {
    use anyhow::Result;
    use serial_test::serial;

    use super::keep_cookies;
    use crate::deps::netrun::{
        rest::Call,
        test_server::{SESSION_COOKIE, start_test_server},
    };

    /// The switch turned on for a test. It turns off when dropped, also when
    /// the test fails.
    struct Switch;

    impl Switch {
        fn on() -> Self {
            keep_cookies(true);
            Self
        }
    }

    impl Drop for Switch {
        fn drop(&mut self) {
            keep_cookies(false);
        }
    }

    /// The other tests of the process dial `127.0.0.1`, also while a test
    /// here has the switch on. A cookie kept for `localhost` never goes to
    /// them.
    async fn server() -> String {
        start_test_server().await.replace("127.0.0.1", "localhost")
    }

    /// The login form of IBM DOORS Web Access: a form POST that answers a
    /// 302 with the session cookie. The client follows the redirect to
    /// `/header/cookie`, which gives back the `Cookie` header it got.
    async fn log_in(base_url: &str) -> Result<Option<String>> {
        Ok(Call::post(format!("{base_url}/login"))
            .header("content-type", "application/x-www-form-urlencoded")
            .bytes(b"j_username=ann&j_password=secret".to_vec())
            .send()
            .await?)
    }

    async fn sent_cookie(base_url: &str) -> Result<Option<String>> {
        Ok(Call::get(format!("{base_url}/header/cookie")).send().await?)
    }

    #[tokio::test]
    #[serial(keep_cookies)]
    async fn the_default_keeps_and_sends_no_cookie() -> Result<()> {
        let base_url = server().await;

        assert_eq!(log_in(&base_url).await?, None);
        assert_eq!(sent_cookie(&base_url).await?, None);

        // Nothing was kept while the switch was off, so it has nothing to
        // send after it turns on.
        let switch = Switch::on();
        assert_eq!(sent_cookie(&base_url).await?, None);
        drop(switch);

        Ok(())
    }

    #[tokio::test]
    #[serial(keep_cookies)]
    async fn a_cookie_of_a_redirect_is_kept_until_the_switch_turns_off() -> Result<()> {
        let base_url = server().await;
        // The client exists before the switch turns on.
        assert_eq!(sent_cookie(&base_url).await?, None);

        let switch = Switch::on();
        assert_eq!(log_in(&base_url).await?.as_deref(), Some(SESSION_COOKIE));
        assert_eq!(sent_cookie(&base_url).await?.as_deref(), Some(SESSION_COOKIE));
        assert_eq!(sent_cookie(&base_url).await?.as_deref(), Some(SESSION_COOKIE));
        drop(switch);

        assert_eq!(sent_cookie(&base_url).await?, None);

        let switch = Switch::on();
        assert_eq!(sent_cookie(&base_url).await?, None);
        drop(switch);

        Ok(())
    }
}
