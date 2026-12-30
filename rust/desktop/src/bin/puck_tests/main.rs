//! Exercise the actual simulator surface. Capture mode writes portable
//! RGB files without needing a window manager, hardware or a live server.
use puck_desktop::{
    PlayerKind, Tap, Tool,
    panel::{CX, CY, Display, HEIGHT, WIDTH},
    views::*,
};
use puck_policy::model::*;
use puck_product::{config::Config, desktop::dashboard::*, lvgl::Runtime, prelude::*, sim::Dial};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};
mod bindings;
mod bluetooth;
mod infrared;
mod observer;
mod output;
mod pages;
mod players;
mod receiver;
mod scenes;

fn starting_at(cfg: &Config, scene: usize) -> Arc<Config> {
    let mut copy = cfg.clone();
    copy.initial = scene;
    Arc::new(copy)
}

struct Rig<'a> {
    display: Display<'a>,
    out: Option<PathBuf>,
    frames: usize,
}
impl<'a> Rig<'a> {
    fn new(runtime: &'a Runtime, out: Option<PathBuf>) -> Self {
        if let Some(dir) = &out {
            fs::create_dir_all(dir).expect("cannot create capture folder");
        }
        Self {
            display: Display::new(runtime),
            out,
            frames: 0,
        }
    }
    fn capture(&mut self, d: &Dashboard, name: &str) {
        self.display.hover(0, 0);
        let pixels = self.display.render(d.clone(), 0);
        let center = (CY * WIDTH + CX) as usize * 4;
        assert_ne!(
            &pixels[center..center + 3],
            &[0; 3],
            "{name} has a blank center"
        );
        self.frames += 1;
        if let Some(out) = &self.out {
            let mut file = format!("P6\n{WIDTH} {HEIGHT}\n255\n").into_bytes();
            file.reserve((WIDTH * HEIGHT * 3) as usize);
            let (pixels, tail) = pixels.as_chunks::<4>();
            assert!(tail.is_empty());
            for &[b, g, r, _] in pixels {
                file.extend_from_slice(&[r, g, b]);
            }
            fs::write(out.join(format!("{name}.ppm")), file).expect("write capture");
        }
    }
    fn render(&mut self, d: &Dashboard) {
        drop(self.display.render(d.clone(), 0));
    }
    fn tap(&mut self, x: i32, y: i32) -> Tap {
        self.display.tap(x, y)
    }
    fn key(&mut self, x: i32, y: i32) -> Key {
        self.tap(x, y).key
    }
    fn tool(&mut self, x: i32, y: i32) -> Tool {
        self.tap(x, y).tool
    }
}
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn scratch(name: &str) -> Scratch {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("puck-{name}-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    Scratch(dir)
}
fn probe(face: &Face) -> puck_product::display::PageProbe {
    puck_product::display::PageProbe::new(face).unwrap()
}
fn demo(cfg: &Arc<Config>) -> Dial {
    Dial::create(cfg.clone(), 0, Default::default(), None)
}
fn dial(doc: &Json) -> Dial {
    demo(&Arc::new(
        puck_product::desktop::settings::parse(doc).unwrap(),
    ))
}
fn run(args: &[String]) -> Result<()> {
    let mut args = args.iter().map(String::as_str).collect::<Vec<_>>();
    let out = if args.first() == Some(&"--capture") {
        args.remove(0);
        Some(
            std::env::var_os("PUCK_CAPTURE_DIR")
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(".")),
        )
    } else {
        None
    };
    #[cfg(windows)]
    if let [port] = args.as_slice()
        && let Ok(port) = port.parse::<u16>()
        && port != 0
    {
        return observer::peer(port);
    }
    let runtime = Runtime::init();
    let mut rig = Rig::new(&runtime, out);
    match args.as_slice() {
        ["--heos-samples"] => {
            players::samples::heos(&mut rig);
            return Ok(());
        }
        ["--disc-samples"] => {
            players::samples::disc(&mut rig);
            return Ok(());
        }
        ["--cast-samples"] => {
            players::samples::cast(&mut rig);
            return Ok(());
        }
        _ => (),
    }
    let example =
        Json::parse(include_bytes!("../../../../../config.example.json")).ok_or("Bad example")?;
    let cfg = Arc::new(Config::parse(&example)?);
    output::check();
    bindings::check(&mut rig, &example);
    scenes::check(&mut rig, &cfg, &example);
    pages::check(&mut rig, &cfg, &example);
    infrared::check(&mut rig, &cfg, &args)?;
    bluetooth::check(&mut rig);
    players::check(&mut rig);
    observer::check(&mut rig);
    receiver::check(&mut rig, &cfg);
    let mut room = Dial::new(cfg, 0);
    rig.capture(&room.snapshot(0), "playing");
    room.press(Key::Scenes, 1);
    rig.capture(&room.snapshot(1), "scenes");
    println!("Desktop checks passed, {} rendered examples.", rig.frames);
    Ok(())
}
fn main() -> Result<()> {
    run(&std::env::args().skip(1).collect::<Vec<_>>())
}
#[test]
fn offline() {
    run(&[]).unwrap();
}
