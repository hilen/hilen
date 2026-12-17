use std::{
    env::current_dir,
    fs::read_to_string,
    io::Write,
    path::Path,
    process::{Child, Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

use super::{compiler_path, folder, hilen, run};
use tempfile::tempdir;

#[test]
fn asynchronous_tcp() {
    assert_eq!(
        run(include_str!("../sources/network/socket.hl")),
        "hello\nworld\n"
    );
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        if self.0.try_wait().unwrap().is_some() {
            return;
        }
        if let Err(error) = self.0.kill() {
            eprintln!("server stop failed: {error}");
        }
        self.0.wait().unwrap();
    }
}

fn connect(folder: &Path, port: u16) -> Child {
    Command::new("openssl")
        .current_dir(folder)
        .args([
            "s_client",
            "-quiet",
            "-verify_return_error",
            "-verify_hostname",
            "localhost",
        ])
        .args([
            "-CAfile",
            "cert.pem",
            "-connect",
            &format!("127.0.0.1:{port}"),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

fn finish(mut client: Child, request: &str, status: u16, expected: &str) {
    client
        .stdin
        .take()
        .unwrap()
        .write_all(request.as_bytes())
        .unwrap();
    let result = client.wait_with_output().unwrap();
    assert!(
        result.status.success(),
        "{request:?} {:?} {}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    let response = String::from_utf8(result.stdout).unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(
        headers.starts_with(&format!("HTTP/1.1 {status} ")),
        "{response}"
    );
    assert!(headers.contains("Content-Type: application/json"));
    assert!(headers.contains(&format!("Content-Length: {}", body.len())));
    assert_eq!(body, expected);
}

fn build_tls() {
    let build = Command::new(env!("CARGO"))
        .args(["build", "--locked", "-p", "hilen_tls"])
        .status()
        .unwrap();
    assert!(build.success());
}

fn certificate(path: &Path) {
    let cert = Command::new("openssl")
        .current_dir(path)
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        ])
        .args([
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=DNS:localhost",
        ])
        .args(["-addext", "basicConstraints=critical,CA:FALSE"])
        .args(["-out", "cert.pem", "-keyout", "key.pem"])
        .output()
        .unwrap();
    assert!(
        cert.status.success(),
        "{}",
        String::from_utf8_lossy(&cert.stderr)
    );
}

#[test]
fn typed_https() {
    build_tls();
    let root = current_dir().unwrap();
    let native = root.join("libraries/tls/native");
    let manifest = |text: &str| {
        text.replace(
            "../../../libraries",
            &root.join("libraries").to_string_lossy(),
        )
    };
    let dir = folder(&[
        ("app/main.hl", include_str!("../sources/https/main.hl")),
        (
            "app/hilen.toml",
            &manifest(include_str!("../sources/https/hilen.toml")),
        ),
        (
            "client/main.hl",
            include_str!("../sources/https_client/main.hl"),
        ),
        (
            "client/hilen.toml",
            &manifest(include_str!("../sources/https_client/hilen.toml")),
        ),
    ]);
    for app in ["app", "client"] {
        let output = hilen(
            &dir,
            &[
                &format!("-I{}", native.display()),
                &format!("-L{}", root.join("target/debug").display()),
                app,
            ],
        );
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let path = dir.path();
    certificate(path);
    let mut server = Server(
        Command::new(path.join("app/target/server"))
            .env("HILEN_WORKERS", "1")
            .current_dir(path)
            .spawn()
            .unwrap(),
    );
    let end = Instant::now() + Duration::from_secs(5);
    let port = loop {
        if let Ok(value) = read_to_string(path.join("port"))
            && let Ok(port) = value.parse::<u16>()
        {
            break port;
        }
        assert!(server.0.try_wait().unwrap().is_none());
        assert!(Instant::now() < end);
        sleep(Duration::from_millis(10));
    };
    let client = Command::new(path.join("client/target/client"))
        .current_dir(path)
        .env("HILEN_WORKERS", "1")
        .output()
        .unwrap();
    assert!(
        client.status.success(),
        "{}",
        String::from_utf8_lossy(&client.stderr)
    );
    let out = String::from_utf8(client.stdout).unwrap();
    assert!(
        out.starts_with("200 ready\n201 Labas, Žeme\ntrue\n"),
        "{out}"
    );
    assert!(out.contains("UnknownIssuer"), "{out}");
    assert!(out.contains("not valid for name"), "{out}");
    let mut split = connect(path, port);
    let message = r#"{"text":"Labas, Žeme"}"#;
    let header = format!(
        "POST /echo HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\ncontent-length: {}\r\n",
        message.len()
    );
    split
        .stdin
        .as_mut()
        .unwrap()
        .write_all(header.as_bytes())
        .unwrap();
    finish(
        connect(path, port),
        "GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        200,
        r#"{"text":"ready"}"#,
    );
    finish(
        split,
        &format!("\r\n{message}"),
        201,
        r#"{"received":"Labas, Žeme"}"#,
    );
    let post = "POST /echo HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n";
    for (rest, status, error) in [
        (
            "Content-Length: 1\r\n\r\n{",
            400,
            r#"{"error":"invalid JSON"}"#,
        ),
        (
            "Content-Length: 1048577\r\n\r\n",
            413,
            r#"{"error":"invalid request"}"#,
        ),
        (
            "Content-Length: 0\r\nContent-Length: 1\r\n\r\n",
            400,
            r#"{"error":"invalid request"}"#,
        ),
        (
            "Transfer-Encoding: chunked\r\n\r\n",
            400,
            r#"{"error":"invalid request"}"#,
        ),
    ] {
        finish(connect(path, port), &format!("{post}{rest}"), status, error);
    }
    let mut session = connect(path, port);
    let first = "GET /names/%C5%BDeme?suffix=+hello%21 HTTP/1.1\r\nHost: localhost\r\n\r\n";
    let second = "GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    session
        .stdin
        .take()
        .unwrap()
        .write_all(format!("{first}{second}").as_bytes())
        .unwrap();
    let responses = session.wait_with_output().unwrap();
    assert!(
        responses.status.success(),
        "{}",
        String::from_utf8_lossy(&responses.stderr)
    );
    let text = String::from_utf8(responses.stdout).unwrap();
    assert_eq!(text.matches("HTTP/1.1 200 ").count(), 2, "{text}");
    assert!(text.contains("Connection: keep-alive"));
    assert!(text.contains(r#"{"text":"Žeme hello!"}"#), "{text}");
    assert!(text.ends_with(r#"{"text":"ready"}"#));

    let mut cancelled = connect(path, port);
    cancelled
        .stdin
        .take()
        .unwrap()
        .write_all(b"GET /cancel HTTP/1.1\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let result = cancelled.wait_with_output().unwrap();
    assert!(result.stdout.is_empty());

    let mut draining = connect(path, port);
    let input = draining.stdin.as_mut().unwrap();
    input
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\n")
        .unwrap();
    sleep(Duration::from_millis(100));
    finish(
        connect(path, port),
        "GET /stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        200,
        r#"{"text":"stopping"}"#,
    );
    finish(
        draining,
        "Connection: close\r\n\r\n",
        200,
        r#"{"text":"ready"}"#,
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while server.0.try_wait().unwrap().is_none() {
        assert!(Instant::now() < deadline, "server did not stop");
        sleep(Duration::from_millis(10));
    }
    assert!(server.0.wait().unwrap().success());
}

#[test]
fn https_example() {
    build_tls();
    let dir = tempdir().unwrap();
    let path = dir.path();
    certificate(path);
    for supplied in [false, true] {
        let mut command = Command::new(compiler_path());
        command.args(["run", "examples/network/https/main.hl"]);
        if supplied {
            command
                .arg("--")
                .arg(path.join("cert.pem"))
                .arg(path.join("key.pem"))
                .args(["--port", "0"]);
        }
        let mut demo = command
            .env("HILEN_WORKERS", "1")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let end = Instant::now() + Duration::from_secs(20);
        while demo.try_wait().unwrap().is_none() {
            if Instant::now() >= end {
                demo.kill().unwrap();
                demo.wait().unwrap();
                panic!("the HTTPS example did not exit");
            }
            sleep(Duration::from_millis(10));
        }
        let output = demo.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            String::from_utf8(output.stdout).unwrap(),
            r#"/health {"message":"ready"}
/hello {"message":"Hello, Sam!"}
/missing {"error":"unknown path"}
"#
        );
    }
}
