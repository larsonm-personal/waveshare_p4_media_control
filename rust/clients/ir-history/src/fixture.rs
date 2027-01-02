//! Synthetic ESPHome history peer shared with the protocol fault trials.
use crate::{
    link::{MAC, NAME},
    responder::Node,
};
use esphome_client::{API_VERSION, types::*};

pub fn call(node: &mut Node, seq: &mut u32, key: u32, args: &[i32]) -> std::io::Result<()> {
    let EspHomeMessage::ExecuteServiceRequest(req) = node.receive()? else {
        panic!("unexpected operation during capture")
    };
    *seq += 1;
    assert_eq!(
        (req.key, req.call_id, req.return_response),
        (key, *seq, true)
    );
    assert!(req.args.iter().map(|arg| arg.int).eq(args.iter().copied()));
    Ok(())
}

pub fn reply(node: &mut Node, call_id: u32, json: String) -> std::io::Result<()> {
    node.send(ExecuteServiceResponse {
        call_id,
        success: true,
        response_data: json.into_bytes(),
        ..Default::default()
    })
}

pub fn announce(node: &mut Node, collision: bool) -> std::io::Result<()> {
    assert!(matches!(node.receive()?, EspHomeMessage::HelloRequest(_)));
    node.send(HelloResponse {
        api_version_major: API_VERSION.0,
        api_version_minor: API_VERSION.1,
        name: NAME.into(),
        ..Default::default()
    })?;
    assert!(matches!(
        node.receive()?,
        EspHomeMessage::DeviceInfoRequest(_)
    ));
    node.send(DeviceInfoResponse {
        name: NAME.into(),
        mac_address: MAC.into(),
        ..Default::default()
    })?;
    assert!(matches!(
        node.receive()?,
        EspHomeMessage::ListEntitiesRequest(_)
    ));
    node.send(ListEntitiesInfraredResponse {
        device_id: 9,
        key: 77,
        capabilities: 3,
        ..Default::default()
    })?;
    for (key, name, args) in [
        (11, "ir_history", &["limit"][..]),
        (12, "ir_since", &["after_id"][..]),
        (13, "ir_get", &["capture_id", "offset"][..]),
        (
            if collision { 13 } else { 14 },
            "ir_replay",
            &["boot_id", "capture_id", "carrier_hz"][..],
        ),
    ] {
        node.send(ListEntitiesServicesResponse {
            key,
            name: name.into(),
            supports_response: 2,
            args: args
                .iter()
                .map(|n| ListEntitiesServicesArgument {
                    name: (*n).into(),
                    r#type: 1,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })?;
    }
    Ok(())
}

use crate::{
    receive::{Scope, Session, Stop},
    responder,
};
use ir_match::learning::Batch;
use tokio::time::{Duration, Instant};

fn serve(mut node: Node, goal: usize, unknown: bool, first: u32) -> std::io::Result<()> {
    announce(&mut node, false)?;
    node.send(ListEntitiesDoneResponse {})?;
    let mut seq = 0;
    for i in 0..goal {
        let id = (first + i as u32) as i32;
        let previous = id - 1;
        call(&mut node, &mut seq, 11, &[1])?;
        reply(
            &mut node,
            seq,
            format!(r#"{{"boot":7,"last_id":{previous},"items":[]}}"#),
        )?;
        call(&mut node, &mut seq, 12, &[previous])?;
        // A history read can legitimately have no new press yet.
        reply(
            &mut node,
            seq,
            format!(r#"{{"boot":7,"last_id":{previous},"items":[]}}"#),
        )?;
        call(&mut node, &mut seq, 12, &[previous])?;
        reply(
            &mut node,
            seq,
            format!(
                r#"{{"boot":7,"last_id":{id},"items":[{{"id":{id},"age_ms":0,"similar":false,"length":4}}]}}"#
            ),
        )?;
        call(&mut node, &mut seq, 13, &[id, 0])?;
        let space = match (unknown, i < 2) {
            (true, true) => 3600,
            (true, false) => 4800,
            (false, true) => 700,
            (false, false) => 1400,
        };
        let shift = if i.is_multiple_of(2) { -6 } else { 6 };
        let raw = [500 + shift, -space + shift, 500 + shift, -60000];
        reply(
            &mut node,
            seq,
            format!(
                r#"{{"boot":7,"id":{id},"length":4,"similar":false,"timings_us":{raw:?},"next_offset":-1}}"#
            ),
        )?;
    }
    node.closed()
}

/// Run on a dedicated worker. Only the responder generates presses.
/// Each listener has its own port so a cancelled visit cannot feed the next.
pub fn capture(
    goal: usize,
    unknown: bool,
    current: impl Fn() -> bool,
    mut progress: impl FnMut(usize),
) -> Result<Batch, Stop> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static NEXT: AtomicU32 = AtomicU32::new(41);
    if !current() {
        return Err(Stop::Cancelled);
    }
    if !matches!(goal, 1 | 4) {
        return Err(Stop::Invalid);
    }
    let first = NEXT.fetch_add(goal as u32, Ordering::Relaxed);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|_| Stop::Offline)?;
    let socket = std::net::TcpListener::bind("127.0.0.1:0").map_err(|_| Stop::Offline)?;
    let port = socket.local_addr().map_err(|_| Stop::Offline)?.port();
    let server = responder::start(socket, 1, move |node| serve(node, goal, unknown, first))
        .map_err(|_| Stop::Offline)?;
    let selected = Scope {
        peer: port.into(),
        network: 1,
        setup: first,
        expires: Instant::now() + Duration::from_secs(25),
    };
    let session = Session {
        selected,
        current: |_| current().then_some(selected),
        press_timeout: Duration::from_secs(4),
    };
    let result = runtime.block_on(session.collect(port, goal, |i, _, _| progress(i)));
    server.cancel();
    result
}
