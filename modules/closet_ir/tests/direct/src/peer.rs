use crate::responder::Server;
use crate::{
    client::FRAME,
    link::{MAC, NAME},
    responder::{Node, listen},
};
use esphome_client::{API_VERSION, types::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Case {
    Ready,
    WrongVersion,
    DifferentNode,
    DifferentDevice,
    ReceiveOnly,
    Ambiguous,
    Cancel,
    Dropped,
    Stalled,
}

fn serve(mut node: Node, case: Case) -> std::io::Result<()> {
    assert!(matches!(node.receive()?, EspHomeMessage::HelloRequest(_)));
    node.send(HelloResponse {
        api_version_major: API_VERSION.0,
        api_version_minor: if case == Case::WrongVersion {
            API_VERSION.1 + 1
        } else {
            API_VERSION.1
        },
        name: if case == Case::DifferentNode {
            "other"
        } else {
            NAME
        }
        .into(),
        ..Default::default()
    })?;
    if matches!(case, Case::DifferentNode | Case::WrongVersion) {
        return node.closed();
    }
    assert!(matches!(
        node.receive()?,
        EspHomeMessage::DeviceInfoRequest(_)
    ));
    node.send(DeviceInfoResponse {
        name: NAME.into(),
        mac_address: if case == Case::DifferentDevice {
            "02:00:00:00:00:02"
        } else {
            MAC
        }
        .into(),
        ..Default::default()
    })?;
    if case == Case::DifferentDevice {
        return node.closed();
    }
    assert!(matches!(
        node.receive()?,
        EspHomeMessage::ListEntitiesRequest(_)
    ));
    if case == Case::Dropped {
        return Ok(());
    }
    let ir = |key, capabilities| ListEntitiesInfraredResponse {
        device_id: 9,
        key,
        capabilities,
        ..Default::default()
    };
    node.send(ir(66, 2))?;
    if case != Case::ReceiveOnly {
        node.send(ir(77, 3))?;
    }
    if case == Case::Ambiguous {
        node.send(ir(88, 1))?;
        return node.closed();
    }
    if case == Case::Stalled {
        // Do not finish the list. Only the client's deadline can
        // release the waiting server. A partial list cannot authorize.
        return node.closed();
    }
    if case == Case::Ready {
        node.send(InfraredRfReceiveEvent {
            device_id: 9,
            key: 77,
            timings: FRAME.to_vec(),
        })?;
    }
    node.send(ListEntitiesDoneResponse {})?;
    if case == Case::Ready {
        let EspHomeMessage::InfraredRfTransmitRawTimingsRequest(frame) = node.receive()? else {
            panic!("Expected one IR command")
        };
        assert_eq!((frame.device_id, frame.key), (9, 77));
        assert_eq!(
            (
                frame.carrier_frequency,
                frame.repeat_count,
                frame.modulation
            ),
            (38000, 1, 0)
        );
        assert_eq!(frame.timings, FRAME);
    }
    node.closed()
}

pub fn start(cases: &'static [(Case, crate::client::Delivery)]) -> Server {
    let mut cases = cases.iter();
    listen(cases.len(), move |node| {
        serve(node, cases.next().unwrap().0)
    })
}
