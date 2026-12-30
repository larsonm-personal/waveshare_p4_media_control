use super::*;
use puck_config::files::factory;
use std::cell::Cell;

#[derive(Default)]
struct Remotes(Cell<usize>);
impl Handsets for Remotes {
    fn menu(&self) -> HandsetMenu {
        self.0.set(self.0.get() + 1);
        HandsetMenu::from([(
            "tv".into(),
            vec![
                HandsetChoice {
                    id: "up".into(),
                    label: "Up".into(),
                    assignment: "LG".into(),
                },
                HandsetChoice {
                    id: "previous".into(),
                    label: "Channel back".into(),
                    assignment: "IR".into(),
                },
            ],
        )])
    }
}

fn example() -> Config {
    let mut config = (*factory().model).clone();
    config.pages.shortcuts = Arc::new([Shortcut {
        trigger: Trigger::new(4, KeyModifiers::Ctrl).unwrap(),
        bind: Button::Key(Key::Home),
    }]);
    config
}

#[test]
fn loading_settings_and_ordinary_input_skip_the_action_catalog() {
    let config = example();
    let mut keyboard = Shortcuts::default();
    let mut face = Face::default();
    let remote = Remotes::default();
    keyboard.configure(&mut face, &config, Storage::Deferred { dirty: false });
    let mut menu = ShortcutEditor {
        config: &config,
        keyboard: &mut keyboard,
        face: &mut face,
        remotes: Some(&remote),
    };
    assert!(!menu.tick(400));
    assert!(!menu.press(Key::Mute, 401));
    assert!(!menu.capture(config.pages.shortcuts[0].trigger));
    assert!(menu.keyboard.catalog.is_none());
    assert_eq!(remote.0.get(), 0);
    menu.guide(true);
    assert_eq!(menu.face.view, View::Shortcuts);
    assert_eq!(remote.0.get(), 1);
    menu.close();
    menu.face.view = View::Settings;
    assert!(menu.press(Key::Shortcuts, 500));
    assert!(menu.press(Key::Row2, 501));
    assert!(menu.press(Key::Row2, 502));
    assert_eq!(menu.keyboard.editor.stage(), Stage::Device);
    let last = menu.face.choices.rows.len() - 1;
    menu.input(Input::Select(last), 503);
    assert_eq!(menu.face.choices.rows[0].title, "Up");
    assert_eq!(remote.0.get(), 1);
    menu.close();
    assert!(menu.keyboard.take_edits().is_none());
    menu.keyboard
        .configure(menu.face, &config, Storage::Deferred { dirty: false });
    assert!(menu.keyboard.catalog.is_none());
    assert!(menu.press(Key::Shortcuts, 600));
    assert_eq!(remote.0.get(), 2);
}

#[test]
fn deferred_edits_share_the_new_bindings_and_failed_local_edits_preserve_the_old_ones() {
    let config = example();
    for deferred in [true, false] {
        let mut keyboard = Shortcuts::default();
        let mut face = Face {
            view: View::Settings,
            ..Default::default()
        };
        let storage = if deferred {
            Storage::Deferred { dirty: false }
        } else {
            Storage::Local(Box::new(|next| {
                assert!(next.is_empty());
                false
            }))
        };
        keyboard.configure(&mut face, &config, storage);
        assert!(Arc::ptr_eq(&config.pages.shortcuts, &keyboard.bindings));
        let mut editor = ShortcutEditor {
            keyboard: &mut keyboard,
            face: &mut face,
            config: &config,
            remotes: None,
        };
        for key in [Key::Shortcuts, Key::Row2, Key::Row4] {
            assert!(editor.press(key, 1));
        }
        assert_eq!(editor.keyboard.editor.stage(), Stage::Remove);
        assert!(editor.keyboard.take_edits().is_none());
        assert!(editor.press(Key::Row3, 2));
        if deferred {
            let changed = keyboard.take_edits().unwrap();
            assert!(Arc::ptr_eq(&changed, &keyboard.bindings));
            assert!(changed.is_empty());
            assert_eq!(keyboard.editor.stage(), Stage::List);
        } else {
            assert_eq!(face.choices.title, "Save failed");
            assert!(Arc::ptr_eq(&config.pages.shortcuts, &keyboard.bindings));
        }
        assert_eq!(config.pages.shortcuts.len(), 1);
        assert!(keyboard.take_edits().is_none());
    }
}
#[test]
fn choosing_a_handset_row_saves_its_id_and_keeps_the_display_label() {
    let config = example();
    let mut keyboard = Shortcuts::default();
    let mut face = Face {
        view: View::Settings,
        ..Default::default()
    };
    let remotes = Remotes::default();
    keyboard.configure(&mut face, &config, Storage::Deferred { dirty: false });
    let mut menu = ShortcutEditor {
        config: &config,
        keyboard: &mut keyboard,
        face: &mut face,
        remotes: Some(&remotes),
    };
    for key in [Key::Shortcuts, Key::Row2, Key::Row2] {
        assert!(menu.press(key, 1));
    }
    let last = menu.face.choices.rows.len() - 1;
    menu.input(Input::Select(last), 2);
    assert_eq!(menu.face.choices.rows[1].title, "Channel back");
    assert!(menu.press(Key::Row2, 3));
    assert_eq!(menu.keyboard.editor.stage(), Stage::Review);
    assert!(menu.press(Key::Row3, 4));
    let saved = menu.keyboard.take_edits().unwrap();
    assert!(
        matches!(&saved[0].bind, Button::Handset { role: "tv", button } if button == "previous")
    );
    assert_eq!(remotes.0.get(), 1);
}
