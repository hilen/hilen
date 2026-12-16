mod outbound;

use std::{
    cell::RefCell,
    ffi::{CStr, CString, c_char},
    io::{Error, ErrorKind, Read, Result, Write},
    mem::take,
    net::TcpStream,
    os::fd::{AsRawFd, BorrowedFd},
    ptr::{null, null_mut},
    str::from_utf8,
    sync::Arc,
    time::{Duration, Instant},
};

use rustls::{
    ServerConfig, ServerConnection, StreamOwned,
    crypto::ring::default_provider,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
};

unsafe extern "C" {
    fn hilen_net_wait(fd: i32, writing: bool, seconds: f64) -> i32;
}

fn wait(socket: &impl AsRawFd, writing: bool, seconds: f64) -> Result<()> {
    match unsafe { hilen_net_wait(socket.as_raw_fd(), writing, seconds) } {
        1 => Ok(()),
        0 => Err(Error::new(ErrorKind::TimedOut, "socket timed out")),
        _ => Err(Error::other("socket wait cancelled")),
    }
}

thread_local! {
    static ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

fn attempt<T>(failure: T, run: impl FnOnce() -> Result<T>) -> T {
    run().unwrap_or_else(|error| {
        ERROR.with(|message| message.replace(error.to_string()));
        failure
    })
}

fn owned(bytes: Vec<u8>) -> Result<*mut c_char> {
    CString::new(bytes)
        .map(CString::into_raw)
        .map_err(Error::other)
}

#[unsafe(no_mangle)]
extern "C" fn hl_tls_error() -> *mut c_char {
    ERROR.with(|message| {
        owned(message.borrow().as_bytes().to_vec())
            .unwrap_or_else(|_| c"TLS error".to_owned().into_raw())
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_free(text: *mut c_char) {
    if !text.is_null() {
        drop(unsafe { CString::from_raw(text) });
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_load(cert: *const c_char, key: *const c_char) -> *const ServerConfig {
    attempt(null(), || {
        let cert = unsafe { CStr::from_ptr(cert) }.to_bytes();
        let key = unsafe { CStr::from_ptr(key) }.to_bytes();
        let chain = CertificateDer::pem_slice_iter(cert)
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(Error::other)?;
        let key = PrivateKeyDer::from_pem_slice(key).map_err(Error::other)?;
        let mut settings = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .map_err(Error::other)?
            .with_no_client_auth()
            .with_single_cert(chain, key)
            .map_err(Error::other)?;
        settings.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::into_raw(Arc::new(settings)))
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_retain(settings: *const ServerConfig) {
    unsafe { Arc::increment_strong_count(settings) };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_release(settings: *const ServerConfig) {
    unsafe { Arc::decrement_strong_count(settings) };
}

type Client = StreamOwned<ServerConnection, Transport>;

struct Transport {
    socket: TcpStream,
    end: Instant,
    partial: Vec<u8>,
}

impl Transport {
    fn retry<T>(
        &mut self,
        writing: bool,
        mut operation: impl FnMut(&mut TcpStream) -> Result<T>,
    ) -> Result<T> {
        while Instant::now() < self.end {
            match operation(&mut self.socket) {
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    wait(
                        &self.socket,
                        writing,
                        self.end
                            .saturating_duration_since(Instant::now())
                            .as_secs_f64(),
                    )?;
                }
                result => return result,
            }
        }
        Err(Error::new(ErrorKind::TimedOut, "TLS request timed out"))
    }
}

impl Read for Transport {
    fn read(&mut self, bytes: &mut [u8]) -> Result<usize> {
        self.retry(false, |socket| socket.read(bytes))
    }
}

impl Write for Transport {
    fn write(&mut self, bytes: &[u8]) -> Result<usize> {
        self.retry(true, |socket| socket.write(bytes))
    }

    fn flush(&mut self) -> Result<()> {
        self.socket.flush()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_accept(settings: *const ServerConfig, fd: i32) -> *mut Client {
    attempt(null_mut(), || {
        // The caller holds the socket through this call. The duplicate owns its lifetime.
        let socket = TcpStream::from(unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned()?);
        unsafe { hl_tls_retain(settings) };
        let config = unsafe { Arc::from_raw(settings) };
        let connection = ServerConnection::new(config).map_err(Error::other)?;
        let transport = Transport {
            socket,
            end: Instant::now() + Duration::from_secs(10),
            partial: Vec::new(),
        };
        Ok(Box::into_raw(Box::new(StreamOwned::new(
            connection, transport,
        ))))
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_begin(client: *mut Client) {
    unsafe { &mut *client }.sock.end = Instant::now() + Duration::from_secs(10);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_read(client: *mut Client) -> *mut c_char {
    attempt(null_mut(), || {
        let client = unsafe { &mut *client };
        let mut bytes = take(&mut client.sock.partial);
        loop {
            let start = bytes.len();
            bytes.resize(16384, 0);
            let count = client.read(&mut bytes[start..])?;
            bytes.truncate(start + count);
            match from_utf8(&bytes) {
                Ok(_) => return owned(bytes),
                Err(error) if error.error_len().is_none() && count > 0 => {
                    if error.valid_up_to() > 0 {
                        client.sock.partial = bytes.split_off(error.valid_up_to());
                        return owned(bytes);
                    }
                }
                Err(error) => return Err(Error::other(error)),
            }
        }
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_write(client: *mut Client, text: *const c_char) -> i32 {
    attempt(-1, || {
        let client = unsafe { &mut *client };
        let data = unsafe { CStr::from_ptr(text) }.to_bytes();
        client.write_all(data)?;
        client.flush()?;
        Ok(0)
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_tls_close(client: *mut Client) {
    let mut client = unsafe { Box::from_raw(client) };
    client.conn.send_close_notify();
    if let Err(error) = client.conn.write_tls(&mut client.sock)
        && error.kind() != ErrorKind::BrokenPipe
    {
        eprintln!("TLS shutdown failed: {error}");
    }
}
