use super::*;
use crate::receiver::fixture;
use std::sync::atomic::{AtomicBool, Ordering};
static RELEASE: AtomicBool = AtomicBool::new(false);
pub(crate) static HELD: AtomicBool = AtomicBool::new(false);

#[derive(Default, Copy, Clone, PartialEq, Eq)]
pub(crate) enum Scene {
    #[default]
    Disc,
    Large,
    Player,
    Standby,
    Hold,
    Slow,
    SlowSignal,
    Change,
    Lost,
    Timeout,
}
impl Scene {
    pub fn parse(line: &str) -> Option<Self> {
        Some(match line {
            "disc" => Self::Disc,
            "large" => Self::Large,
            "player" => Self::Player,
            "standby" => Self::Standby,
            "hold" => Self::Hold,
            "slow" => Self::Slow,
            "signal" => Self::SlowSignal,
            "change" => Self::Change,
            "lost" => Self::Lost,
            "timeout" => Self::Timeout,
            _ => return None,
        })
    }
}
fn hold(ms: u32) {
    HELD.store(true, Ordering::Release);
    task::pause(ms);
}
#[cfg(feature = "ram-receiver")]
pub(crate) fn release() {
    RELEASE.store(true, Ordering::Release);
}

pub(crate) fn serve(s: &mut Scene, request: Request) -> Response {
    let bytes = match request {
        Request::Model => sample::MODEL,
        Request::Details => {
            match s {
                Scene::SlowSignal => {
                    hold(1500);
                    *s = Scene::Disc;
                }
                Scene::Change => *s = Scene::Player,
                Scene::Large => {
                    let bytes = fixture::large();
                    println!("Diagnostics bytes={}", bytes.len());
                    return Some((200, bytes));
                }
                Scene::Disc => (),
                _ => return Some((404, b"No diagnostics".to_vec())),
            }
            sample::INFO
        }
        Request::Main => match s {
            Scene::Timeout => {
                *s = Scene::Lost;
                task::pause(2400);
                sample::DISC
            }
            Scene::Slow => {
                hold(1500);
                *s = Scene::Player;
                sample::PLAYER
            }
            Scene::Hold => {
                // Signal the pause only after an HTTP request reaches this socket.
                RELEASE.store(false, Ordering::Release);
                HELD.store(true, Ordering::Release);
                let until = now() + 1800;
                while !RELEASE.load(Ordering::Acquire) && now() < until {
                    task::pause(10);
                }
                if !RELEASE.load(Ordering::Acquire) {
                    *s = Scene::Lost;
                    return Some((503, b"Main zone unavailable".to_vec()));
                }
                *s = Scene::Player;
                sample::PLAYER
            }
            Scene::Lost => return Some((503, b"Main zone unavailable".to_vec())),
            Scene::Standby => sample::STANDBY,
            Scene::Player => sample::PLAYER,
            _ => sample::DISC,
        },
    };
    Some((200, bytes.to_vec()))
}
