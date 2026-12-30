use super::*;
use crate::admin::sdk::Request;
use crate::lvgl::Metrics;
use puck_controller::view::EncodedCommands;
use puck_panel::Point;
use puck_policy::dial::browser::{Gesture, header_gesture, version};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Frame {
    pub control: bool,
    pub revision: u32,
    version: u32,
    body: Option<Arc<EncodedCommands>>,
}
pub(super) struct Input {
    version: Option<u32>,
    gesture: Option<Gesture>,
    reply: mpsc::SyncSender<(u16, u32)>,
}
impl Ui {
    /// Reuse the fitted face and touch map from this precise display turn.
    /// Only the immutable, public picture crosses the display lock.
    pub fn publish(&self, screen: &mut Display, lock: DisplayLock, invalidate: bool) {
        let Some(shared) = self.shared.as_ref() else {
            return;
        };
        screen.presenter.prepare_viewer(&Metrics);
        drop(lock);
        let Some(snapshot) = screen.presenter.capture_viewer() else {
            return;
        };
        let body = EncodedCommands::new(&snapshot);
        let mut frame = shared.frame.lock().unwrap();
        let new_controls = frame.control && invalidate;
        if !new_controls && frame.body.as_deref() == Some(&body) {
            return;
        }
        frame.body = Some(Arc::new(body));
        frame.revision = frame.revision.wrapping_add(1).max(1);
        if new_controls {
            frame.version = frame.revision;
        }
    }
    pub fn input(
        &self,
        session: &Session,
        dial: &mut sim::Dial,
        screen: &mut Display,
        refresh: &Refresh,
        time: u64,
    ) -> bool {
        let Some(input) = self.keys.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return false;
        };
        let shared = self.shared.as_ref().unwrap();
        let display_lock = DisplayLock::take();
        let status = (|| {
            let frame = shared.frame.lock().unwrap();
            if !frame.control || session.cancelled() || !shared.gate.connected() {
                return 403;
            }
            if screen.widget.touching()
                || controls::pending()
                || Some(frame.version) != input.version
            {
                return 409;
            }
            drop(frame);
            match input.gesture {
                None => return 400,
                Some(Gesture::Turn(steps)) => {
                    dial.turn(steps, time);
                }
                Some(Gesture::Tap([x, y, end_x, end_y])) => {
                    let end = Point { x: end_x, y: end_y };
                    if !screen.browser(dial, Point { x, y }, end, time) {
                        return 403;
                    }
                }
            }
            204
        })();
        if status == 204 {
            screen.show(&dial.face);
            refresh.ready(&display_lock);
            self.publish(screen, display_lock, true);
        } else {
            drop(display_lock);
        }
        let version = shared.frame.lock().unwrap().version;
        let _ = input.reply.send((status, version));
        status == 204
    }
}
pub(super) fn serve(shared: &Shared, r: &mut Request<'_>) -> bool {
    if r.post {
        let tag = r.header(c"X-Puck-Input");
        if tag.is_empty() || r.len != 0 {
            return r.json(400, &Json::object());
        }
        if shared.session.screen() != Screen::Live || !shared.frame.lock().unwrap().control {
            return r.json(403, &Json::object());
        }
        let (reply, rx) = mpsc::sync_channel(1);
        let input = Input {
            // Keep malformed input distinguishable from a stale version.
            // The owner checks permission and pending local contact first.
            version: version(&tag),
            gesture: header_gesture(&r.header(c"X-Puck-Gesture")).ok(),
            reply,
        };
        if shared.gestures.try_send(input).is_err() {
            return r.json(409, &Json::object());
        }
        Doorbell.signal();
        let (status, version) = rx.recv_timeout(Duration::from_secs(2)).unwrap_or((409, 0));
        if status == 204 {
            r.value(c"X-Puck-Input", version.to_string());
            return r.send(204, c"application/json", &[]);
        }
        return r.json(status, &Json::object());
    }
    let f = shared.frame.lock().unwrap();
    let Some(body) = f.body.clone() else {
        return r.send(204, c"application/json", &[]);
    };
    let tag = format!("\"{}\"", f.revision);
    let version = f.version;
    drop(f);
    let same = tag == r.header(c"If-None-Match");
    r.value(c"ETag", tag);
    if version > 0 {
        r.value(c"X-Puck-Input", version.to_string());
    }
    if same {
        r.send(304, c"application/json", &[])
    } else {
        r.send(200, c"application/json", body.as_bytes())
    }
}
