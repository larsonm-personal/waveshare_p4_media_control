//! Decide what the current public assignment permits. Entity IDs, credentials
//! and transport requests stay with the authenticated native worker.
use crate::scene::{MAX_AGE, PORTS, Power};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Binding {
    Absent,
    Switch,
    Light,
    Scene,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Check(u32),
    Set(u32, bool),
    Activate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Permit {
    Refuse,
    Read,
    Write,
    Unchanged,
}

#[derive(Clone, Copy)]
pub struct Observation {
    pub source: u64,
    pub slot: u32,
    pub started: u64,
    pub received: u64,
    pub power: Power,
}

impl Observation {
    pub fn current(self, source: u64, now: u64) -> Power {
        if source != 0
            && self.source == source
            && self.started <= self.received
            && self.received <= now
            && now - self.started < MAX_AGE
        {
            self.power
        } else {
            Power::Unknown
        }
    }
}

pub struct Request {
    pub binding: Binding,
    pub intent: Intent,
    pub source: u64,
    pub expires: u64,
    /// A scene needs a separate targeted read after selection. Direct goals
    /// already completed their Check phase before asking for Set.
    pub check_since: Option<u64>,
}

impl Request {
    pub fn permit(&self, now: u64, expected: Option<Intent>, seen: Option<Observation>) -> Permit {
        use Binding::*;
        use Intent::*;
        use Permit::*;
        if self.source == 0 || self.expires <= now || expected != Some(self.intent) {
            return Refuse;
        }
        match (self.binding, self.intent) {
            (Scene, Activate) if self.check_since.is_none() && seen.is_none() => Write,
            (Switch | Light, Check(slot))
                if slot < PORTS as u32 && seen.is_none() && self.check_since.is_none() =>
            {
                Read
            }
            (Switch | Light, Set(slot, on)) if slot < PORTS as u32 => {
                let Some(sample) = seen else {
                    return if self.check_since.is_some_and(|t| t <= now) {
                        Read
                    } else {
                        Refuse
                    };
                };
                if sample.slot != slot || self.check_since.is_some_and(|t| t > sample.started) {
                    return Refuse;
                }
                match sample.current(self.source, now) {
                    Power::Unknown => Refuse,
                    Power::On if on => Unchanged,
                    Power::Off if !on => Unchanged,
                    _ => Write,
                }
            }
            _ => Refuse,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Binding::*;
    use Intent::*;
    use Permit::*;

    fn request(binding: Binding, intent: Intent) -> Request {
        Request {
            binding,
            intent,
            source: 3,
            expires: 2100,
            check_since: None,
        }
    }

    const SAMPLE: Observation = Observation {
        source: 3,
        slot: 4,
        started: 100,
        received: 120,
        power: Power::Off,
    };

    #[test]
    fn only_the_current_assignment_can_request_a_service() {
        for binding in [Switch, Light] {
            let read = request(binding, Check(4));
            assert_eq!(read.permit(100, Some(Check(4)), None), Read);
            let turn = request(binding, Set(4, true));
            let ask = |expected, sample| turn.permit(121, expected, sample);
            assert_eq!(ask(None, Some(SAMPLE)), Refuse);
            assert_eq!(ask(Some(Check(4)), Some(SAMPLE)), Refuse);
            assert_eq!(ask(Some(Set(5, true)), Some(SAMPLE)), Refuse);
            assert_eq!(ask(Some(Set(4, false)), Some(SAMPLE)), Refuse);
            let intent = Some(turn.intent);
            assert_eq!(ask(intent, None), Refuse);
            assert_eq!(ask(intent, Some(SAMPLE)), Write);
            assert_eq!(
                ask(
                    intent,
                    Some(Observation {
                        power: Power::On,
                        ..SAMPLE
                    })
                ),
                Unchanged
            );
            for sample in [
                Observation {
                    source: 4,
                    ..SAMPLE
                },
                Observation { slot: 5, ..SAMPLE },
                Observation {
                    power: Power::Unknown,
                    ..SAMPLE
                },
                Observation {
                    started: 121,
                    ..SAMPLE
                },
                Observation {
                    received: 122,
                    ..SAMPLE
                },
            ] {
                assert_eq!(ask(intent, Some(sample)), Refuse);
            }
            assert_eq!(turn.permit(2100, intent, Some(SAMPLE)), Refuse);
            assert_eq!(SAMPLE.current(3, 100 + MAX_AGE), Power::Unknown);
            assert_eq!(SAMPLE.current(3, 99 + MAX_AGE), Power::Off);
        }
    }

    #[test]
    fn scene_read_is_targeted_and_does_not_renew_its_deadline() {
        let mut r = request(Switch, Set(4, true));
        let expected = Some(r.intent);
        r.check_since = Some(100);
        assert_eq!(r.permit(100, expected, None), Read);
        assert_eq!(
            r.permit(
                121,
                expected,
                Some(Observation {
                    started: 99,
                    ..SAMPLE
                })
            ),
            Refuse
        );
        assert_eq!(r.permit(121, expected, Some(SAMPLE)), Write);
        assert_eq!(r.permit(2100, expected, Some(SAMPLE)), Refuse);
        assert_eq!(r.permit(121, None, Some(SAMPLE)), Refuse);
    }

    #[test]
    fn an_activation_is_a_one_shot_without_a_power_observation() {
        for binding in [Absent, Switch, Light, Scene] {
            let r = request(binding, Activate);
            assert_eq!(
                r.permit(100, Some(Activate), None),
                if binding == Scene { Write } else { Refuse }
            );
            assert_eq!(r.permit(100, Some(Activate), Some(SAMPLE)), Refuse);
            if matches!(binding, Absent | Scene) {
                assert_eq!(
                    request(binding, Set(4, true)).permit(121, Some(Set(4, true)), Some(SAMPLE)),
                    Refuse
                );
            }
        }
    }
}
