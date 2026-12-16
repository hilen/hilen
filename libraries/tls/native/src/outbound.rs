use std::{
    ffi::{CStr, c_char},
    io::{Error, ErrorKind, Read, Result, Write},
    mem::take,
    net::{IpAddr, Ipv4Addr, TcpStream, ToSocketAddrs},
    os::fd::BorrowedFd,
    os::unix::net::UnixStream,
    ptr::null_mut,
    str::from_utf8,
    sync::{
        Arc, LazyLock, Mutex,
        mpsc::{Receiver, SyncSender, TryRecvError, sync_channel},
    },
    thread::Builder,
    time::{Duration, Instant},
};

use rustls::{
    ClientConfig, ClientConnection, RootCertStore,
    crypto::ring::default_provider,
    pki_types::{CertificateDer, ServerName, pem::PemObject},
};
use webpki_roots::TLS_SERVER_ROOTS;

use super::{attempt, owned, wait};

struct Lookup {
    answers: Receiver<Result<Ipv4Addr>>,
    wake: UnixStream,
}
type Query = (String, SyncSender<Result<Ipv4Addr>>, UnixStream);

// The system resolver can block. Keep it off the Hilen task pool.
static RESOLVER: LazyLock<Result<SyncSender<Query>>> = LazyLock::new(|| {
    let (send, receive) = sync_channel::<Query>(128);
    Builder::new().name("hilen-dns".into()).spawn(move || {
        for (host, reply, wake) in receive {
            let result = resolve(&host);
            if reply.send(result).is_ok() {
                drop(wake);
            }
        }
    })?;
    Ok(send)
});

fn resolve(host: &str) -> Result<Ipv4Addr> {
    (host, 0)
        .to_socket_addrs()?
        .find_map(|address| match address.ip() {
            IpAddr::V4(ip) => Some(ip),
            IpAddr::V6(_) => None,
        })
        .ok_or_else(|| Error::other("no IPv4 address for host"))
}

unsafe fn string(text: *const c_char) -> Result<String> {
    unsafe { CStr::from_ptr(text) }
        .to_str()
        .map(str::to_owned)
        .map_err(Error::other)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_lookup(host: *const c_char) -> *mut Lookup {
    attempt(null_mut(), || {
        let host = unsafe { string(host) }?;
        ServerName::try_from(host.as_str()).map_err(Error::other)?;
        let (send, receive) = sync_channel(1);
        let (wake, notify) = UnixStream::pair()?;
        if let Ok(ip) = host.parse::<Ipv4Addr>() {
            send.send(Ok(ip)).map_err(Error::other)?;
        } else {
            RESOLVER
                .as_ref()
                .map_err(|error| Error::other(error.to_string()))?
                .try_send((host, send, notify))
                .map_err(|_| Error::other("resolver unavailable"))?;
        }
        Ok(Box::into_raw(Box::new(Lookup {
            answers: receive,
            wake,
        })))
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_lookup_poll(handle: *mut Lookup) -> *mut c_char {
    attempt(null_mut(), || {
        match unsafe { &*handle }.answers.try_recv() {
            Ok(address) => owned(address?.to_string().into_bytes()),
            Err(TryRecvError::Empty) => {
                wait(&unsafe { &*handle }.wake, false, 5.0)?;
                owned(Vec::new())
            }
            Err(TryRecvError::Disconnected) => Err(Error::other("resolver stopped")),
        }
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_lookup_drop(handle: *mut Lookup) {
    drop(unsafe { Box::from_raw(handle) });
}

struct Outbound {
    host: String,
    port: u16,
    trust: Vec<u8>,
    reusable: bool,
    socket: TcpStream,
    tls: ClientConnection,
    request: Vec<u8>,
    sent: usize,
    partial: Vec<u8>,
    eof: bool,
}

fn config(pem: &[u8]) -> Result<ClientConfig> {
    let mut roots = RootCertStore::empty();
    if pem.is_empty() {
        roots.extend(TLS_SERVER_ROOTS.iter().cloned());
    } else {
        for cert in CertificateDer::pem_slice_iter(pem) {
            roots
                .add(cert.map_err(Error::other)?)
                .map_err(Error::other)?;
        }
        if roots.is_empty() {
            return Err(Error::other("missing trusted certificate"));
        }
    }
    let mut config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .map_err(Error::other)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(config)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_outbound(
    fd: i32,
    host: *const c_char,
    trust: *const c_char,
    request: *const c_char,
) -> *mut Outbound {
    attempt(null_mut(), || {
        let host = unsafe { string(host) }?;
        let server = ServerName::try_from(host.clone()).map_err(Error::other)?;
        let trust = unsafe { CStr::from_ptr(trust) }.to_bytes().to_vec();
        let config = config(&trust)?;
        let tls = ClientConnection::new(Arc::new(config), server).map_err(Error::other)?;
        let socket = TcpStream::from(unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned()?);
        let request = unsafe { CStr::from_ptr(request) }.to_bytes().to_vec();
        Ok(Box::into_raw(Box::new(Outbound {
            host,
            port: socket.peer_addr()?.port(),
            trust,
            reusable: false,
            socket,
            tls,
            request,
            sent: 0,
            partial: Vec::new(),
            eof: false,
        })))
    })
}

impl Outbound {
    fn advance(&mut self) -> Result<Vec<u8>> {
        for _ in 0..16 {
            if self.tls.wants_write() {
                if self.tls.write_tls(&mut self.socket)? == 0 {
                    return Err(ErrorKind::WriteZero.into());
                }
                continue;
            }
            if !self.tls.is_handshaking() && self.sent < self.request.len() {
                let count = self.tls.writer().write(&self.request[self.sent..])?;
                if count == 0 {
                    return Err(ErrorKind::WriteZero.into());
                }
                self.sent += count;
                continue;
            }
            let mut chunk = [0; 16384];
            match self.tls.reader().read(&mut chunk) {
                Ok(0) => {
                    if !self.partial.is_empty() {
                        return Err(ErrorKind::UnexpectedEof.into());
                    }
                    self.eof = true;
                    return Ok(Vec::new());
                }
                Ok(count) => {
                    let mut data = take(&mut self.partial);
                    data.extend_from_slice(&chunk[..count]);
                    if let Err(error) = from_utf8(&data) {
                        if error.error_len().is_some() {
                            return Err(Error::other(error));
                        }
                        self.partial = data.split_off(error.valid_up_to());
                    }
                    return Ok(data);
                }
                Err(error) if error.kind() == ErrorKind::WouldBlock => {
                    self.tls.read_tls(&mut self.socket)?;
                    self.tls.process_new_packets().map_err(Error::other)?;
                }
                Err(error) => return Err(error),
            }
        }
        Ok(Vec::new())
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_outbound_poll(handle: *mut Outbound, seconds: f64) -> *mut c_char {
    let client = unsafe { &mut *handle };
    attempt(null_mut(), || match client.advance() {
        Err(error) if error.kind() == ErrorKind::WouldBlock => {
            wait(&client.socket, client.tls.wants_write(), seconds)?;
            owned(Vec::new())
        }
        result => owned(result?),
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_outbound_eof(handle: *const Outbound) -> bool {
    unsafe { (*handle).eof }
}

struct Idle {
    since: Instant,
    stream: Box<Outbound>,
}

static IDLE: Mutex<Vec<Idle>> = Mutex::new(Vec::new());

impl Outbound {
    fn matches(&self, host: &[u8], port: i64, trust: &[u8]) -> bool {
        self.host.as_bytes() == host && i64::from(self.port) == port && self.trust == trust
    }

    fn clean(&mut self) -> bool {
        let mut byte = [0];
        !self.eof
            && self.partial.is_empty()
            && self.sent == self.request.len()
            && !self.tls.wants_write()
            && self
                .tls
                .reader()
                .read(&mut byte)
                .is_err_and(|e| e.kind() == ErrorKind::WouldBlock)
            && self
                .socket
                .peek(&mut byte)
                .is_err_and(|e| e.kind() == ErrorKind::WouldBlock)
    }
}

impl Drop for Outbound {
    fn drop(&mut self) {
        self.tls.send_close_notify();
        if let Err(error) = self.tls.write_tls(&mut self.socket)
            && !matches!(
                error.kind(),
                ErrorKind::WouldBlock | ErrorKind::BrokenPipe | ErrorKind::ConnectionReset
            )
        {
            eprintln!("TLS shutdown failed: {error}");
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_reuse(
    host: *const c_char,
    port: i64,
    trust: *const c_char,
    request: *const c_char,
) -> *mut Outbound {
    let host = unsafe { CStr::from_ptr(host) }.to_bytes();
    let trust = unsafe { CStr::from_ptr(trust) }.to_bytes();
    let mut pool = IDLE.lock().unwrap_or_else(|e| e.into_inner());
    pool.retain(|entry| entry.since.elapsed() < Duration::from_secs(8));
    while let Some(index) = pool
        .iter()
        .rposition(|entry| entry.stream.matches(host, port, trust))
    {
        let mut stream = pool.swap_remove(index).stream;
        if stream.clean() {
            drop(pool);
            stream.request = unsafe { CStr::from_ptr(request) }.to_bytes().to_vec();
            stream.reusable = false;
            return Box::into_raw(stream);
        }
    }
    null_mut()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_close_idle(host: *const c_char, port: i64, trust: *const c_char) {
    let host = unsafe { CStr::from_ptr(host) }.to_bytes();
    let trust = unsafe { CStr::from_ptr(trust) }.to_bytes();
    let mut pool = IDLE.lock().unwrap_or_else(|e| e.into_inner());
    pool.retain(|entry| !entry.stream.matches(host, port, trust));
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_recycle(handle: *mut Outbound) {
    unsafe { (*handle).reusable = true };
}

#[unsafe(no_mangle)]
unsafe extern "C" fn hl_outbound_drop(handle: *mut Outbound) {
    let mut stream = unsafe { Box::from_raw(handle) };
    if stream.reusable && stream.clean() {
        stream.request = Vec::new();
        stream.sent = 0;
        let mut pool = IDLE.lock().unwrap_or_else(|e| e.into_inner());
        if pool.len() == 16 {
            pool.remove(0);
        }
        pool.push(Idle {
            since: Instant::now(),
            stream,
        });
    }
}
