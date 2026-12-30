//! The native host only sends commands for frames accepted by the window.
use super::*;

struct LocalPipe {
    report: &'static [u8],
    commands: Vec<String>,
}

impl Pipe for LocalPipe {
    fn read(&mut self, out: &mut [u8]) -> Option<usize> {
        let report = std::mem::take(&mut self.report);
        out[..report.len()].copy_from_slice(report);
        Some(report.len())
    }
    fn write(&mut self, line: &str) -> bool {
        self.commands.push(line.into());
        true
    }
}

fn app(flag: &str, report: &'static [u8]) -> App<LocalPipe> {
    let launch = Launch::parse(&[flag]).unwrap();
    let pipe = LocalPipe {
        report,
        commands: Vec::new(),
    };
    App::new(&launch, Path::new("unused.local.json"), pipe, 0).unwrap()
}

#[test]
fn a_new_frame_keeps_the_presented_snapshot_and_revision_independent() {
    let mut app = app(
        "--shield-feed",
        b"{\"revision\":1,\"is_on\":true,\"app_id\":\"first\"}\n",
    );
    let first = app.snapshot(0);
    assert!(Rc::ptr_eq(&first, &app.snapshot(1)));
    assert_eq!(first.shield_revision, Some(1));
    app.presented(&first);
    app.pipe.report = b"{\"revision\":2,\"is_on\":true,\"app_id\":\"second\"}\n";
    app.tick(10);
    let next = app.snapshot(10);
    assert_eq!(next.shield_revision, Some(2));
    assert_eq!(next.rows[2].1, "second");
    assert_eq!(first.rows[2].1, "first");
    app.tap(Tap::Key(Key::Play), 11);
    assert!(app.pipe.commands.is_empty());
    app.presented(&next);
    app.tap(Tap::Key(Key::Play), 12);
    assert_eq!(app.pipe.commands, ["2 toggle\n"]);
    assert_eq!(next.status, "Ready");
    assert_eq!(app.snapshot(12).status, "Waiting for client");
}

#[test]
fn cast_keeps_its_app_while_the_player_is_idle() {
    let viewer = app(
        "--cast-feed",
        b"{\"cast_app_id\":\"app\",\"playback\":null}\n",
    );
    let frame = viewer.snapshot(0);
    assert!(frame.connected && frame.face.read_only());
    assert_eq!(frame.status, "No media report");
    assert_eq!(frame.rows[0].1, "app");
    assert_eq!(frame.face.progress, None);
}

#[test]
fn invalid_elapsed_time_clears_a_standalone_track() {
    let mut viewer = app(
        "--disc-feed",
        b"{\"playback\":{\"state\":\"PLAYING\",\"duration_ms\":4000,\"position_ms\":2000}}\n",
    );
    assert_eq!(viewer.snapshot(0).face.percentage(), Some(50));
    viewer.pipe.report = b"{\"read_ms\":null,\"playback\":{\"state\":\"PLAYING\"}}\n";
    viewer.tick(1);
    let frame = viewer.snapshot(1);
    assert!(!frame.connected);
    assert_eq!(frame.status, "Disc unavailable");
    assert_eq!(frame.face.progress, None);
}
