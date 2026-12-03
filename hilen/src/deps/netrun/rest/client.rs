#[cfg(not_wasm)]
use std::sync::Arc;
use std::sync::LazyLock;

use reqwest::Client;

#[cfg(not_wasm)]
use crate::deps::netrun::rest::cookies::EngineCookies;
#[cfg(android)]
use crate::deps::netrun::tls::client_config;
#[cfg(not_wasm)]
use crate::deps::netrun::tls::install_provider;

/// A client whose TLS verifier works on every platform.
///
/// Reqwest's rustls setup verifies certificates through the OS. On android
/// that path calls into the JVM and needs a Kotlin component the app does not
/// carry, so the first request panics inside rustls-platform-verifier.
/// The shared config with bundled webpki roots skips the JVM entirely.
#[cfg(android)]
pub(crate) fn client() -> Client {
    install_provider();
    Client::builder()
        .use_preconfigured_tls(client_config())
        .cookie_provider(Arc::new(EngineCookies))
        .build()
        .expect("Failed to build the android TLS client")
}

#[cfg(all(not_wasm, not(android)))]
pub(crate) fn client() -> Client {
    install_provider();
    Client::builder()
        .cookie_provider(Arc::new(EngineCookies))
        .build()
        .expect("Failed to build the HTTP client")
}

#[cfg(wasm)]
pub(crate) fn client() -> Client {
    Client::new()
}

/// One client for the requests of `Call`, so they share their connections.
pub(crate) fn shared_client() -> &'static Client {
    static CLIENT: LazyLock<Client> = LazyLock::new(client);
    &CLIENT
}
