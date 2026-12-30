//! Exercise cross-crate interactions without adding rendering to either model.
use puck_config::files::factory;
use puck_dial::model::{Face, Key, View};
use puck_panel::{Fonts, PageProbe, Presenter, TouchSurface};

struct Mono;
impl Fonts for Mono {
    fn width(&self, _: u32, _: i32, s: &std::ffi::CStr) -> i32 {
        s.to_bytes().len() as i32 * 8
    }
    fn supports(&self, _: u32, _: char) -> bool {
        true
    }
    fn height(&self, font: u32) -> i32 {
        font as i32 + 2
    }
}
#[test]
fn factory_plans() {
    let source = factory();
    let mut f = Face::default();
    source.model.pages.install(&mut f, "shield");
    let mut presenter = Presenter::default();
    let mut touch = TouchSurface::default();
    for view in [
        View::Home,
        View::Favorites,
        View::Settings,
        View::Scenes,
        View::Browser,
        View::Keypad,
        View::Remote,
        View::Step,
        View::Shortcuts,
        View::Pairing,
    ] {
        f.view = view;
        let probe = PageProbe::new(&f).unwrap();
        presenter.record(&f, Some(&mut touch), &Mono).unwrap();
        for (x, y) in [
            (233, 233),
            (233, 44),
            (233, 415),
            (58, 233),
            (420, 233),
            (0, 0),
        ] {
            assert_eq!(touch.at(x, y), probe.at(x, y));
        }
        presenter.prepare_viewer(&Mono);
        assert!(presenter.capture_viewer().is_some());
        assert!(presenter.reuse_viewer());
        assert!(!presenter.record(&f, Some(&mut touch), &Mono).unwrap());
    }
    assert_eq!(touch.at(0, 0), Key::None);
}
