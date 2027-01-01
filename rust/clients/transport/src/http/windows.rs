//! Synchronous WinHTTP transport. A request borrows the connection for
//! one round trip. Close its handle first, then the connection and session.
use super::*;
use std::{
    ffi::c_void,
    ptr::{NonNull, null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{Foundation::GetLastError, Networking::WinHttp::*};
use zeroize::Zeroizing;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn failure() -> Error {
    // SAFETY: Called on the thread which made the failed WinHTTP call.
    match unsafe { GetLastError() } {
        ERROR_WINHTTP_TIMEOUT => Error::Timeout,
        ERROR_WINHTTP_SECURE_FAILURE => Error::Certificate,
        _ => Error::Offline,
    }
}

struct Handle(NonNull<c_void>);
impl Handle {
    fn new(raw: *mut c_void) -> Result<Self> {
        NonNull::new(raw).map(Self).ok_or_else(failure)
    }
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: All handles in this module are owned, non-null and synchronous.
        unsafe {
            WinHttpCloseHandle(self.raw());
        }
    }
}

struct Connection {
    socket: Handle,
    _session: Handle,
}

impl Connection {
    fn new(server: &Server, assistant: bool, form_agent: Option<&std::ffi::CStr>) -> Result<Self> {
        let agent = wide(if let Some(agent) = form_agent {
            agent.to_str().map_err(|_| Error::Invalid)?
        } else if assistant {
            "MediaPuck/0.1"
        } else {
            "Denon/1.0"
        });
        let host = wide(&server.host);
        let (open, read) = if assistant {
            (2500, 3500)
        } else {
            (1500, 2000)
        };
        // SAFETY: Both strings have trailing NULs. The session outlives its
        // connection even if initialization stops halfway through.
        unsafe {
            let session = Handle::new(WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_NO_PROXY,
                null(),
                null(),
                0,
            ))?;
            if WinHttpSetTimeouts(session.raw(), open, open, open, read) == 0 {
                return Err(failure());
            }
            let socket = Handle::new(WinHttpConnect(session.raw(), host.as_ptr(), server.port, 0))?;
            Ok(Self {
                socket,
                _session: session,
            })
        }
    }

    fn open(&self, path: &str, post: bool, tls: bool) -> Result<Handle> {
        let method = wide(if post { "POST" } else { "GET" });
        let path = wide(path);
        let flags = if tls { WINHTTP_FLAG_SECURE } else { 0 };
        let disabled =
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
        // SAFETY: WinHTTP copies the method, path and DWORD option. The
        // returned handle stays inside the caller's connection borrow.
        unsafe {
            let request = Handle::new(WinHttpOpenRequest(
                self.socket.raw(),
                method.as_ptr(),
                path.as_ptr(),
                null(),
                null(),
                null(),
                flags,
            ))?;
            if WinHttpSetOption(
                request.raw(),
                WINHTTP_OPTION_DISABLE_FEATURE,
                (&raw const disabled).cast(),
                std::mem::size_of_val(&disabled) as u32,
            ) == 0
            {
                return Err(failure());
            }
            Ok(request)
        }
    }
}

fn send(
    handle: &Handle,
    request: &Request<'_>,
    form: bool,
    allowed: &dyn Fn() -> bool,
) -> Result<()> {
    let post = !request.body.is_empty();
    let text = Zeroizing::new(match request.token {
        Some(token) => format!(
            "Authorization: Bearer {token}\r\n{}",
            if post {
                "Content-Type: application/json\r\n"
            } else {
                ""
            }
        ),
        None if form => "Content-Type: application/x-www-form-urlencoded\r\n".into(),
        None => "Content-Type: text/xml; charset=\"utf-8\"\r\n".into(),
    });
    let headers = Zeroizing::new(wide(&text));
    let count = u32::try_from(headers.len() - 1).map_err(|_| Error::Large)?;
    let n = u32::try_from(request.body.len()).map_err(|_| Error::Large)?;
    // Start the connection and send headers first. The server expects
    // exactly n bytes. A veto drops the handle without completing the POST.
    // SAFETY: count excludes the UTF-16 terminator. No initial body.
    if unsafe { WinHttpSendRequest(handle.raw(), headers.as_ptr(), count, null(), 0, n, 0) } == 0 {
        return Err(failure());
    }
    if post {
        if !allowed() {
            return Err(Error::Cancelled);
        }
        let mut written = 0;
        // SAFETY: the borrowed buffer and count remain live through this
        // synchronous write. A short write must never be replayed.
        if unsafe { WinHttpWriteData(handle.raw(), request.body.as_ptr().cast(), n, &mut written) }
            == 0
        {
            return Err(failure());
        }
        if written != n {
            return Err(Error::Truncated);
        }
    }
    Ok(())
}

fn receive(handle: &Handle) -> Result<u32> {
    let mut status = 0u32;
    let mut size = std::mem::size_of_val(&status) as u32;
    // SAFETY: The numeric status query writes one DWORD.
    unsafe {
        if WinHttpReceiveResponse(handle.raw(), null_mut()) == 0
            || WinHttpQueryHeaders(
                handle.raw(),
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&raw mut status).cast(),
                &mut size,
                null_mut(),
            ) == 0
        {
            return Err(failure());
        }
    }
    Ok(status)
}

// A clean EOF can leave a completely parseable prefix. WinHTTP can
// return zero bytes without an error even if the declared body is short.
fn declared_length(handle: &Handle) -> Result<Option<usize>> {
    let mut length = 0u64;
    let mut size = std::mem::size_of_val(&length) as u32;
    // SAFETY: the numeric query writes one u64 into the supplied buffer.
    // Read the thread's last error immediately if the query failed.
    unsafe {
        if WinHttpQueryHeaders(
            handle.raw(),
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER64,
            null(),
            (&raw mut length).cast(),
            &mut size,
            null_mut(),
        ) == 0
        {
            return if GetLastError() == ERROR_WINHTTP_HEADER_NOT_FOUND {
                Ok(None)
            } else {
                Err(Error::Invalid)
            };
        }
    }
    usize::try_from(length).map(Some).map_err(|_| Error::Large)
}

#[derive(Default)]
pub(super) struct Session(Option<Connection>);

impl Session {
    pub fn connected(&self) -> bool {
        // WinHTTP retains an origin handle even when it silently selects
        // another TCP connection. Do not reuse a receiver model check.
        false
    }

    pub fn request(
        &mut self,
        server: &Server,
        form_agent: Option<&'static std::ffi::CStr>,
        request: Request<'_>,
        allowed: &dyn Fn() -> bool,
        sent: impl FnOnce(),
    ) -> Result<Response> {
        let started = Instant::now();
        let assistant = request.token.is_some();
        let post = !request.body.is_empty();
        let connection = match &mut self.0 {
            Some(c) => c,
            slot @ None => slot.insert(Connection::new(server, assistant, form_agent)?),
        };
        let handle = connection.open(request.path, post, server.tls)?;
        send(&handle, &request, form_agent.is_some(), allowed)?;
        sent();
        let status = receive(&handle)?;
        if status != 200 || (post && assistant) {
            return Ok(Response {
                status,
                body: Vec::new(),
            });
        }
        // The receiver budget includes connection setup. The Home
        // Assistant budget starts when the response has arrived.
        let (start, timeout) = if assistant {
            (Instant::now(), Duration::from_secs(4))
        } else {
            (started, Duration::from_secs(5))
        };
        let expected = declared_length(&handle)?;
        let body = read_body::<4096>(expected.unwrap_or_default(), request.limit, |block| {
            let mut count = 0;
            // SAFETY: Each synchronous read borrows just this output slice.
            if unsafe {
                WinHttpReadData(
                    handle.raw(),
                    block.as_mut_ptr().cast(),
                    block.len() as u32,
                    &mut count,
                )
            } == 0
            {
                return Err(failure());
            }
            if start.elapsed() > timeout {
                return Err(Error::Timeout);
            }
            Ok(count as usize)
        })?;
        if expected.is_some_and(|length| length != body.len()) {
            return Err(Error::Truncated);
        }
        Ok(Response { status, body })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    fn fetch(payload: &'static str) -> Result<Vec<u8>> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut client = Client::new(Server::new(
            "127.0.0.1",
            listener.local_addr().unwrap().port(),
            false,
        ));
        let task = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut lines = BufReader::new(&socket).lines();
            assert_eq!(lines.next().unwrap().unwrap(), "GET / HTTP/1.1");
            while !lines.next().unwrap().unwrap().is_empty() {}
            write!(socket, "HTTP/1.1 200 OK\r\nConnection: close\r\n{payload}").unwrap();
        });
        let request = Request {
            path: "/",
            token: None,
            body: "",
            limit: 4,
        };
        let result = client.request(request, || {}).map(|reply| reply.body);
        task.join().unwrap();
        result
    }

    #[test]
    fn complete_messages_with_or_without_a_length() {
        for payload in [
            "Content-Length: 4\r\n\r\ntrue",
            "Transfer-Encoding: chunked\r\n\r\n2\r\ntr\r\n2\r\nue\r\n0\r\n\r\n",
            "\r\ntrue",
        ] {
            assert_eq!(fetch(payload).unwrap(), b"true");
        }
        assert_eq!(fetch("Content-Length: 0\r\n\r\n").unwrap(), b"");
    }

    #[test]
    fn reject_parseable_prefixes_and_oversize_bodies() {
        assert_eq!(fetch("Content-Length: 4\r\n\r\n123"), Err(Error::Truncated));
        assert_eq!(fetch("Content-Length: 5\r\n\r\nfalse"), Err(Error::Large));
        assert_eq!(fetch("\r\nfalse"), Err(Error::Large));
    }
}
