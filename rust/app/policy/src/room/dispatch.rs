//! Select the worker, the evidence it may borrow and the permission to
//! recheck. The device adapter owns sockets, actual source pins and queues.
//! This is a pure projection of an already selected effect. Merely asking
//! about a worker cannot acquire a press or extend an existing grant.
use crate::level::session::Ticket;
use crate::{
    direct::{Direct, Effect, Target},
    level::{self, Command, Decision},
};
use crate::{routing::Lane, scene::Device};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Volume,
    Mute,
    Read,
    ReceiverInput,
    ReceiverMenu,
    ReceiverPower,
    Audio,
    Compression,
    TvPower,
    TvInput,
    TvKey,
    ShieldKey,
    ShieldPlayer,
    DiscPlayer,
    RokuPlayer,
    Infrared,
    Light,
    Outlet,
    Check,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grant {
    Press,
    Level(Ticket),
    Direct(u64),
    Light(u64),
    Scene { run: u64, ticket: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Evidence {
    None,
    Receiver,
    Shield,
    Route,
    RouteShield,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Worker {
    Denon,
    Tv,
    Shield,
    Assistant,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sources {
    pub receiver: bool,
    pub tv: bool,
    pub shield: bool,
    pub assistant: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub worker: Worker,
    pub grant: Grant,
    pub deadline: u64,
    pub sources: Sources,
    pub lane: Lane,
}

impl Plan {
    pub fn evidence(&self) -> Evidence {
        match (self.lane, self.worker) {
            (Lane::Player, Worker::Shield) => Evidence::RouteShield,
            (Lane::Player, _) => Evidence::Route,
            (_, Worker::Denon) => Evidence::Receiver,
            (_, Worker::Shield) => Evidence::Shield,
            _ => Evidence::None,
        }
    }
}

/// A pending absolute setting can be sent only until its original deadline.
#[derive(Default, Debug, Clone, Copy)]
pub struct Pending {
    pub operation: u64,
    pub deadline: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct SceneOrder {
    pub run: u64,
    pub ticket: u64,
    pub device: Device,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Context {
    pub now: u64,
    pub level: Option<(Work, Ticket)>,
    pub direct: Option<(Work, Pending)>,
    pub light: Pending,
    pub scene: Option<SceneOrder>,
}

impl super::Room {
    pub fn dispatchable(&self, selection: &crate::scene::Lifecycle) -> Option<SceneOrder> {
        let progress = selection.progress();
        (selection.pending() && self.accepts(progress.run, progress.ticket) && !self.busy()).then(
            || SceneOrder {
                run: progress.run,
                ticket: progress.ticket,
                device: selection.current().command.device(),
            },
        )
    }
}

impl Context {
    pub fn current(
        now: u64,
        level: &level::session::Session,
        direct: &Direct,
        scene: Option<SceneOrder>,
    ) -> Self {
        let (goal, light) = direct.operations();
        let control = direct.issuing().and_then(|(target, effect, until)| {
            let kind = match (target, effect) {
                (Target::Outlet { .. }, Effect::Check) => Work::Check,
                (Target::Outlet { .. }, Effect::Write) => Work::Outlet,
                (Target::Compression(_), Effect::Write) => Work::Compression,
                _ => return None,
            };
            Some((
                kind,
                Pending {
                    operation: goal,
                    deadline: until,
                },
            ))
        });
        let volume = level.issuing().and_then(|decision| {
            let kind = match decision {
                Decision::Write(Command::Volume(_)) => Work::Volume,
                Decision::Write(Command::Mute(_)) => Work::Mute,
                Decision::Read(_) => Work::Read,
                _ => return None,
            };
            Some((kind, level.ticket()?))
        });
        Self {
            now,
            level: volume,
            direct: control,
            light: Pending {
                operation: light,
                deadline: direct.light_deadline(),
            },
            scene,
        }
    }
}

impl Work {
    fn target(self) -> Worker {
        match self {
            Self::Volume
            | Self::Mute
            | Self::Read
            | Self::ReceiverInput
            | Self::ReceiverMenu
            | Self::ReceiverPower
            | Self::Audio
            | Self::Compression => Worker::Denon,
            Self::TvInput | Self::TvPower | Self::TvKey => Worker::Tv,
            Self::ShieldPlayer | Self::ShieldKey => Worker::Shield,
            Self::Light
            | Self::Check
            | Self::Outlet
            | Self::Infrared
            | Self::DiscPlayer
            | Self::RokuPlayer => Worker::Assistant,
        }
    }

    fn scene_device(self) -> Option<Device> {
        match self {
            Self::Outlet => Some(Device::Outlet),
            Self::ReceiverPower => Some(Device::Receiver),
            Self::TvPower => Some(Device::Tv),
            Self::ReceiverInput => Some(Device::Input),
            Self::Audio => Some(Device::Audio),
            _ => None,
        }
    }

    /// A handset targets one device even if a different player is active.
    /// Only a routed key needs the player and receiver preflight. Neither a
    /// device failure nor a changed source can switch the chosen transport.
    pub fn prepare(self, ctx: Context, run: u64, handset: bool) -> Option<Plan> {
        let worker = self.target();
        let mut plan = Plan {
            worker,
            grant: Grant::Press,
            deadline: ctx.now.saturating_add(2000),
            sources: Sources::default(),
            lane: if handset { Lane::Handset } else { Lane::Remote },
        };
        if run != 0 {
            let scene = ctx.scene?;
            if handset
                || plan.deadline <= ctx.now
                || run != scene.run
                || scene.ticket == 0
                || self.scene_device()? != scene.device
            {
                return None;
            }
            plan.grant = Grant::Scene {
                run,
                ticket: scene.ticket,
            };
            return Some(plan);
        }
        match self {
            Self::Volume | Self::Mute | Self::Read => {
                let (pending, ticket) = ctx.level?;
                if self != pending || ticket.operation == 0 {
                    return None;
                }
                plan.grant = Grant::Level(ticket);
                plan.deadline = plan.deadline.min(ticket.deadline);
                plan.sources.receiver = true;
            }
            Self::Compression | Self::Check | Self::Outlet => {
                if handset && self != Self::Compression {
                    return None;
                }
                let (pending, control) = ctx.direct?;
                if self != pending || control.operation == 0 {
                    return None;
                }
                plan.deadline = plan.deadline.min(control.deadline);
                plan.grant = Grant::Direct(control.operation);
                plan.sources.receiver = worker == Worker::Denon;
                plan.sources.assistant = worker == Worker::Assistant;
            }
            Self::Light if !handset && ctx.light.operation != 0 => {
                plan.grant = Grant::Light(ctx.light.operation);
                plan.deadline = plan.deadline.min(ctx.light.deadline);
            }
            Self::ShieldPlayer | Self::DiscPlayer | Self::RokuPlayer if !handset => {
                let shield = worker == Worker::Shield;
                plan.lane = Lane::Player;
                plan.sources = Sources {
                    receiver: true,
                    tv: true,
                    shield,
                    assistant: !shield,
                };
            }
            Self::TvKey => plan.sources.tv = true,
            Self::ShieldKey => plan.sources.shield = true,
            Self::TvInput if handset => plan.sources.tv = true,
            Self::ReceiverInput | Self::ReceiverMenu if handset => plan.sources.receiver = true,
            Self::Infrared if handset => plan.sources.assistant = true,
            // Power setters and arbitrary audio settings need a scene.
            _ => return None,
        }
        if plan.deadline <= ctx.now {
            return None;
        }
        Some(plan)
    }
}
