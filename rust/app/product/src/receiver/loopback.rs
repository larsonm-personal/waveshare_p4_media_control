//! Only the P4 exercises use this synthetic receiver and its independent
//! HTTP worker. The server never binds a non-loopback interface.
use crate::{platform::task, prelude::*};
use denon_client::{
    Receiver,
    reply::{DIAGNOSTICS, IDENTITY, MAIN_ZONE, Query},
    sample,
};
use std::{
    net::TcpListener,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};

#[cfg(any(feature = "loopback", feature = "ram-receiver"))]
pub(crate) mod monitor;
const HOST: &str = "127.0.0.1";
const PORT: u16 = 8080;
#[derive(Clone, Copy)]
pub(crate) enum Request {
    Model,
    Main,
    Details,
    #[cfg(feature = "step")]
    Volume,
}
pub(crate) type Response = Option<(u16, Vec<u8>)>;
const REQUESTS: &[(Query, Request)] = &[
    (IDENTITY, Request::Model),
    (MAIN_ZONE, Request::Main),
    (DIAGNOSTICS, Request::Details),
    #[cfg(feature = "step")]
    (sample::http::STEP_DOWN, Request::Volume),
];
pub(crate) struct Loopback<State, Job, Done> {
    pub server: Arc<Mutex<State>>,
    pub send: mpsc::SyncSender<Job>,
    pub receive: mpsc::Receiver<Done>,
}
impl<S: Send + Default + 'static, J: Send + 'static, D: Send + 'static> Loopback<S, J, D> {
    pub fn open(
        serve: fn(&mut S, Request) -> Response,
        run: impl Fn(&mut Receiver, J) -> D + Send + 'static,
        wake: fn(),
    ) -> Result<Self> {
        unsafe extern "C" {
            fn esp_netif_init() -> i32;
            fn esp_event_loop_create_default() -> i32;
        }
        // SAFETY: the loopback demo initializes networking once at boot.
        if unsafe { esp_netif_init() } != 0 {
            return Err("Cannot start loopback network".into());
        }
        // SAFETY: create the default event loop before opening any sockets.
        if unsafe { esp_event_loop_create_default() } != 0 {
            return Err("Cannot start loopback network".into());
        }
        let listener = TcpListener::bind((HOST, PORT)).map_err(|e| e.to_string())?;
        let server = Arc::new(Mutex::new(S::default()));
        let fixture = server.clone();
        task::start("avr-model", 12288, 3, move || {
            for connection in listener.incoming() {
                let Ok(mut stream) = connection else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                let Some(query) = sample::http::receive(&mut stream, REQUESTS) else {
                    continue;
                };
                let response = serve(&mut fixture.lock().unwrap(), query);
                if let Some((status, data)) = response {
                    let _ = sample::http::reply(&mut stream, status, &data);
                }
            }
        })?;
        let (send, jobs) = mpsc::sync_channel(1);
        let (responses, receive) = mpsc::sync_channel(1);
        task::start("avr-http", 24576, 2, move || {
            let mut client = Receiver::new(HOST, "AVR-X3900H", PORT);
            while let Ok(job) = jobs.recv() {
                if responses.send(run(&mut client, job)).is_err() {
                    break;
                }
                wake();
            }
        })?;
        Ok(Self {
            server,
            send,
            receive,
        })
    }
}
