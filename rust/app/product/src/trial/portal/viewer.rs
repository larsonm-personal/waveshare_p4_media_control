use super::*;
use crate::{
    admin::sdk::Request,
    display::{Point, vectors},
    lvgl::Metrics,
};
use puck_policy::{gestures::UNITS, model::Face};
use std::time::Duration;

#[derive(Default)]
pub(super) struct Frame {
    pub control: bool,
    pub revision: u32,
    version: u32,
    body: Arc<String>,
}
pub(super) struct Input {
    version: String,
    gesture: String,
    reply: mpsc::SyncSender<(u16, u32)>,
}
impl Ui {
    pub fn publish(&self, face: &Face, invalidate: bool) {
        let Some(shared) = self.shared.as_ref() else {
            return;
        };
        let Ok(commands) = vectors(face, &Metrics) else {
            return;
        };
        let body = commands.to_string();
        let mut f = shared.frame.lock().unwrap();
        if *f.body == body && !(f.control && invalidate) {
            return;
        }
        f.body = Arc::new(body);
        f.revision += 1;
        if f.control && invalidate {
            f.version = f.revision;
        }
    }
    pub fn input(
        &self,
        session: &Session,
        dial: &mut sim::Dial,
        screen: &mut Display,
        time: u64,
    ) -> bool {
        let Some(input) = self.keys.as_ref().and_then(|rx| rx.try_recv().ok()) else {
            return false;
        };
        let shared = self.shared.as_ref().unwrap();
        let _lock = DisplayLock::take();
        let status = (|| {
            let frame = shared.frame.lock().unwrap();
            if !frame.control || session.cancelled() || !shared.gate.connected() {
                return 403;
            }
            if screen.widget.touching()
                || controls::pending()
                || frame.version.to_string() != input.version
            {
                return 409;
            }
            drop(frame);
            let parts = input.gesture.split(' ').collect::<Vec<_>>();
            if parts.iter().any(|s| s.starts_with('+')) {
                return 400;
            }
            match parts.as_slice() {
                ["turn", steps] => {
                    let Ok(n) = steps.parse::<i32>() else {
                        return 400;
                    };
                    if !(1..=6).contains(&n.unsigned_abs()) {
                        return 400;
                    }
                    dial.turn(n, time);
                }
                ["touch", a, b, c, d] => {
                    let [Ok(x), Ok(y), Ok(ex), Ok(ey)] = [a, b, c, d].map(|s| s.parse::<i32>())
                    else {
                        return 400;
                    };
                    if [x, y, ex, ey].iter().any(|n| !(0..466).contains(n)) {
                        return 400;
                    }
                    let motion = screen
                        .surface
                        .browser(Point { x, y }, Point { x: ex, y: ey });
                    if !motion.accepted {
                        return 403;
                    }
                    if motion.key != puck_policy::model::Key::None {
                        dial.press(motion.key, time);
                    }
                    let scroll = motion.pixels - motion.rows * UNITS;
                    if scroll != 0 {
                        dial.scroll(scroll, time);
                    }
                }
                _ => return 400,
            }
            screen.show(&dial.face);
            self.publish(&dial.face, true);
            204
        })();
        let version = shared.frame.lock().unwrap().version;
        let _ = input.reply.send((status, version));
        status == 204
    }
}
pub(super) fn serve(shared: &Shared, r: &mut Request<'_>) -> bool {
    if r.post {
        let version = r.header(c"X-Puck-Input");
        if version.is_empty() || r.len != 0 {
            return r.json(400, &Json::object());
        }
        if shared.session.screen() != Screen::Live || !shared.frame.lock().unwrap().control {
            return r.json(403, &Json::object());
        }
        let (reply, rx) = mpsc::sync_channel(1);
        let input = Input {
            version,
            gesture: r.header(c"X-Puck-Gesture"),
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
    if f.revision == 0 {
        return r.send(204, c"application/json", &[]);
    }
    let tag = format!("\"{}\"", f.revision);
    let version = f.version;
    let body = f.body.clone();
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
