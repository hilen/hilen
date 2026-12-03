#![cfg(all(test, not_wasm))]

//! A local stand in for the public JSON API and the file host the netrun
//! tests used to dial. It answers the same shapes on a random loopback
//! port, so the tests run offline and nothing can change under them.

use axum::{
    Json, Router,
    body::Bytes,
    extract::Path,
    http::{
        HeaderMap, HeaderName, StatusCode,
        header::{LOCATION, SET_COOKIE},
    },
    routing::{get, patch, post},
};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct User {
    pub id:       u32,
    pub username: String,
    pub email:    String,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct NewPost {
    pub title:   String,
    #[serde(rename = "userId")]
    pub user_id: u32,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct PostPatch {
    pub title: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct Post {
    pub id:      u32,
    pub title:   String,
    #[serde(rename = "userId", skip_serializing_if = "Option::is_none")]
    pub user_id: Option<u32>,
}

/// What a delete answers with, an object with no fields.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Empty {}

pub(crate) const FILE_SIZE: usize = 97_126;

/// The session cookie `/login` sets, as a later request sends it back.
pub(crate) const SESSION_COOKIE: &str = "JSESSIONID=4F2A9C";

/// Binds a free loopback port and returns the base url, no trailing slash.
pub(crate) async fn start_test_server() -> String {
    let app = Router::new()
        .route("/users", get(users))
        .route("/posts", post(create_post))
        .route(
            "/posts/{id}",
            patch(patch_post).put(patch_post).delete(delete_post),
        )
        .route("/header/{name}", get(header))
        .route("/status/{code}", get(status))
        .route("/empty", post(empty))
        .route("/bytes", post(bytes))
        .route("/file", get(file))
        .route("/secret", get(secret))
        .route("/login", post(login));

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("Failed to bind the test server");
    let address = listener.local_addr().expect("Failed to read the test server address");

    tokio::spawn(async move {
        axum::serve(listener, app).await.expect("The test server died");
    });

    format!("http://{address}")
}

async fn users() -> Json<Vec<User>> {
    Json(
        (1..=10)
            .map(|id| User {
                id,
                username: format!("user{id}"),
                email: format!("user{id}@example.com"),
            })
            .collect(),
    )
}

/// 201 like the public API did, which proves every 2xx is accepted, not
/// only 200.
async fn create_post(Json(new): Json<NewPost>) -> (StatusCode, Json<Post>) {
    let post = Post {
        id:      101,
        title:   new.title,
        user_id: Some(new.user_id),
    };

    (StatusCode::CREATED, Json(post))
}

async fn patch_post(Path(id): Path<u32>, Json(patch): Json<PostPatch>) -> Json<Post> {
    Json(Post {
        id,
        title: patch.title,
        user_id: None,
    })
}

async fn delete_post() -> Json<Empty> {
    Json(Empty {})
}

async fn file() -> Vec<u8> {
    vec![0x5A; FILE_SIZE]
}

/// The bytes a file behind a login holds, every byte value and no text.
pub(crate) fn secret_bytes() -> Vec<u8> {
    (0..=255).chain([0, 255, 0x89, 0xC3, 0x28]).collect()
}

/// The bytes of `secret_bytes` for the token `abc`, a 401 for any other.
async fn secret(headers: HeaderMap) -> Result<Vec<u8>, StatusCode> {
    match headers.get("authorization").and_then(|value| value.to_str().ok()) {
        Some("Bearer abc") => Ok(secret_bytes()),
        _ => Err(StatusCode::UNAUTHORIZED),
    }
}

/// The login form of IBM DOORS Web Access: a 302 that sets the session
/// cookie and leads to the page that gives back the `Cookie` header.
async fn login() -> (StatusCode, [(HeaderName, String); 2]) {
    (
        StatusCode::FOUND,
        [
            (LOCATION, "/header/cookie".to_owned()),
            (SET_COOKIE, format!("{SESSION_COOKIE}; Path=/; HttpOnly")),
        ],
    )
}

/// The value of one request header as the server got it.
async fn header(Path(name): Path<String>, headers: HeaderMap) -> Json<Option<String>> {
    Json(headers.get(name).and_then(|value| value.to_str().ok()).map(str::to_owned))
}

async fn status(Path(code): Path<u16>) -> (StatusCode, String) {
    let status = StatusCode::from_u16(code).expect("The test asked for a status that does not exist");

    (status, format!("status {code}"))
}

/// 200 with no body at all.
async fn empty() {}

/// How many bytes the body had, their sum, and the content type it came
/// with.
async fn bytes(headers: HeaderMap, body: Bytes) -> Json<(usize, u64, Option<String>)> {
    let content_type = headers
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let sum = body.iter().map(|byte| u64::from(*byte)).sum();

    Json((body.len(), sum, content_type))
}
