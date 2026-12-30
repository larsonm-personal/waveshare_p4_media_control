//! One synchronous request per call. Redirects and automatic credential
//! negotiation are disabled. A failed write is never repeated here.
#[cfg(target_os = "espidf")]
mod idf;
#[cfg(target_os = "espidf")]
use idf as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Offline,
    Timeout,
    Certificate,
    Large,
    Truncated,
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Default)]
pub struct Response {
    pub status: u32,
    pub body: Vec<u8>,
}

#[derive(Clone, Debug)]
pub struct Server {
    pub host: String,
    pub port: u16,
    pub tls: bool,
    #[cfg(target_os = "espidf")]
    pub ca: Option<&'static std::ffi::CStr>,
}

impl Server {
    pub fn new(host: &str, port: u16, tls: bool) -> Self {
        Self {
            host: host.to_owned(),
            port,
            tls,
            #[cfg(target_os = "espidf")]
            ca: None,
        }
    }
    pub fn origin(&self) -> String {
        format!(
            "{}://{}:{}",
            if self.tls { "https" } else { "http" },
            self.host,
            self.port
        )
    }
}

pub fn valid_token(value: &str) -> bool {
    (1..=1024).contains(&value.len())
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.~-".contains(&b))
}

pub struct Request<'a> {
    pub path: &'a str,
    pub token: Option<&'a str>,
    pub body: &'a str,
    pub limit: usize,
}

pub struct Client {
    server: Server,
    session: platform::Session,
}

impl Client {
    pub fn new(server: Server) -> Self {
        Self {
            server,
            session: Default::default(),
        }
    }
    pub fn reset(&mut self) {
        self.session = Default::default();
    }
    pub fn connected(&self) -> bool {
        self.session.connected()
    }
    pub fn request(&mut self, r: Request<'_>, sent: impl FnOnce()) -> Result<Response> {
        if !r.path.starts_with('/')
            || r.path.starts_with("//")
            || r.path.contains(['\0', '\r', '\n'])
            || self.server.host.is_empty()
            || self.server.port == 0
            || r.token.is_some_and(|t| !valid_token(t))
        {
            return Err(Error::Invalid);
        }
        let reply = self.session.request(&self.server, r, sent);
        if !matches!(&reply, Ok(response) if response.status == 200) {
            self.reset();
        }
        reply
    }
}
