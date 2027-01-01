use puck_dial::{
    menu::{
        Request::{Open, Press},
        Session,
    },
    model::{Controls, DisplaySave, Face, Key, Playback, Power, Screen, Settings, View},
};

#[test]
fn playback_delays_sleep_and_a_wake_press_has_no_side_effect() {
    let cfg = Settings::default();
    let mut power = Power::default();
    power.update(59_999, false, &cfg);
    assert_eq!(power.screen, Screen::Awake);
    power.update(60_000, false, &cfg);
    assert_eq!(power.screen, Screen::Dark);
    assert!(!power.accept(60_001, Key::Play, false));
    assert_eq!(power.screen, Screen::Awake);
    power.update(15_000_000, true, &cfg);
    assert_eq!(power.screen, Screen::Dark);
    power.update(29_400_000, false, &cfg);
    assert_eq!(power.screen, Screen::Asleep);
    assert!(!power.accept(29_400_001, Key::Motion, false));
    assert!(!power.accept(29_400_002, Key::None, true));
    assert_eq!(power.screen, Screen::Asleep);
    let wake = 29_400_003;
    power.accept(wake, Key::Power, false);
    assert_eq!(power.screen, Screen::Awake);
    power.allow_sleep = false;
    power.update(wake + cfg.sleep_after, false, &cfg);
    assert_eq!(power.screen, Screen::Dark);
    assert!(!power.accept(wake + cfg.sleep_after + 1, Key::Wake, false));
    assert_eq!(power.screen, Screen::Awake);
}

#[test]
fn visible_actions_need_both_capability_and_assignment() {
    use Key::*;
    let mut face = Face::default();
    assert_eq!(face.enabled_key(Settings), Settings);
    for key in [Play, Mute, NavHome, PlayerKeypad] {
        assert_eq!(face.enabled_key(key), None);
    }
    face.controls = Controls {
        volume: true,
        navigation: true,
        playback: true,
    };
    face.player_filter.block(NavBack);
    face.player_filter.block(PlayOnly);
    face.handsets[1] = true;
    face.scene_tiles[2].label = "Music".into();
    face.pages_mut().home.labels[3] = "Menu".into();
    face.equipment_block[2] = Option::None;
    for key in [
        Mute,
        NavHome,
        PlayerKeypad,
        PauseOnly,
        TvHandset,
        FullRemote,
        Scene3,
        IrLeft,
        EquipmentBottom,
    ] {
        assert_eq!(face.enabled_key(key), key);
    }
    for key in [NavBack, PlayOnly, DiscHandset, Scene4, EquipmentRight] {
        assert_eq!(face.enabled_key(key), None);
    }
    face.view = View::Favorites;
    assert_eq!(face.enabled_key(IrLeft), None);
}

#[test]
fn seek_pause_end_and_live_stream() {
    let mut face = Face::default();
    let mut sample = Playback {
        position: 2000,
        duration: 236_000,
        sampled_at: 100,
        playing: true,
    };
    face.show_playback(sample, 1100);
    assert_eq!(
        (face.playing, face.time(), face.percentage()),
        (true, "-3:53", Some(1))
    );
    face.settings.elapsed = true;
    face.refresh_time();
    assert_eq!((face.time(), face.percentage()), ("0:03", Some(1)));
    face.settings.elapsed = false;
    sample.toggle(1100);
    face.show_playback(sample, 12_000);
    assert!(!face.playing);
    assert_eq!(face.time(), "-3:53");
    sample = Playback {
        position: 118_000,
        sampled_at: 13_000,
        playing: true,
        ..sample
    };
    face.show_playback(sample, 13_000);
    assert_eq!((face.time(), face.percentage()), ("-1:58", Some(50)));
    face.show_playback(sample, 140_000);
    assert_eq!(
        (face.playing, face.time(), face.percentage()),
        (false, "-0:00", Some(100))
    );
    sample.toggle(140_000);
    assert!(sample.playing);
    assert_eq!(sample.position_at(140_500), 500);
    face.show_playback(
        Playback {
            position: 0,
            duration: 0,
            sampled_at: 0,
            playing: true,
        },
        200_000,
    );
    assert_eq!(
        (face.playing, face.time(), face.percentage()),
        (true, "", None)
    );
}

#[test]
fn settings_never_blank_after_sleep() {
    let mut face = Face::default();
    let mut menu = Session::default();
    face.edit(&mut menu, Open(View::Settings));
    face.edit(&mut menu, Press(Key::TimeDisplay));
    face.show_playback(
        Playback {
            position: 61_000,
            duration: 120_000,
            sampled_at: 1000,
            playing: false,
        },
        5000,
    );
    assert_eq!((face.time(), face.percentage()), ("1:01", Some(50)));
    face.edit(&mut menu, Press(Key::ScreenTimeout));
    assert_eq!(face.settings.dark_after, 120_000);
    face.edit(&mut menu, Press(Key::SleepTimeout));
    assert_eq!(face.settings.sleep_after, 28_800_000);
    face.settings.sleep_after = face.settings.dark_after;
    face.edit(&mut menu, Press(Key::ScreenTimeout));
    assert_eq!(face.settings.dark_after, 15_000);
    face.settings.dark_after = 3_600_000;
    face.settings.sleep_after = 28_800_000;
    face.edit(&mut menu, Press(Key::SleepTimeout));
    assert_eq!(face.settings.sleep_after, 3_600_000);
    face.list.scroll(20);
    assert_eq!(face.list.first, face.list.last());
    face.list.scroll(-20);
    assert_eq!(face.list.first, 0);
}

#[test]
fn custom_timeouts_keep_the_current_choice_until_leaving_the_page() {
    let mut face = Face::default();
    let choices = &mut face.pages_mut().layout.settings;
    choices.screen_seconds = vec![30, 90, 180];
    choices.sleep_minutes = vec![1, 2, 4];
    face.settings.dark_after = 75_000;
    face.settings.sleep_after = 120_000;
    let mut menu = Session::default();
    face.edit(&mut menu, Open(View::Settings));
    for seconds in [90, 30, 75, 90] {
        assert!(face.edit(&mut menu, Press(Key::ScreenTimeout)).consumed());
        assert_eq!(face.settings.dark_after, seconds * 1000);
    }
    assert!(face.edit(&mut menu, Press(Key::SleepTimeout)).consumed());
    assert_eq!(face.settings.sleep_after, 240_000);
    assert!(face.edit(&mut menu, Press(Key::ScreenTimeout)).consumed());
    assert_eq!(face.settings.dark_after, 180_000);
    face.display_save = DisplaySave::Saved;
    face.edit(&mut menu, Press(Key::SleepTimeout));
    assert_eq!(face.settings.sleep_after, 240_000);
    assert_eq!(face.display_save, DisplaySave::Saved);
    face.edit(&mut menu, Open(View::Scenes));
    face.edit(&mut menu, Open(View::Settings));
    for seconds in [30, 90] {
        face.edit(&mut menu, Press(Key::ScreenTimeout));
        assert_eq!(face.settings.dark_after, seconds * 1000);
    }
    face.edit(&mut menu, Press(Key::SleepTimeout));
    assert_eq!(face.settings.sleep_after, 120_000);
}

#[test]
fn clock_ticks_round_the_remaining_time_up_and_elapsed_time_down() {
    let mut face = Face::default();
    let sample = Playback {
        playing: true,
        duration: 121_100,
        ..Default::default()
    };
    face.settings.elapsed = false;
    face.show_playback(sample, 0);
    assert_eq!(face.clock_reading(), Some((0, 122)));
    assert_eq!(face.time(), "-2:02");
    face.show_playback(sample, 100);
    assert_eq!(face.clock_reading(), Some((0, 121)));
    assert_eq!(face.time(), "-2:01");
    face.settings.elapsed = true;
    face.refresh_time();
    assert_eq!((face.clock_reading(), face.time()), (Some((0, 0)), "0:00"));
    face.show_playback(sample, 1211);
    assert_eq!((face.clock_reading(), face.time()), (Some((1, 1)), "0:01"));
    face.show_playback(
        Playback {
            playing: true,
            ..Default::default()
        },
        1211,
    );
    assert!(face.playing && face.progress.is_none());
    assert_eq!((face.clock_reading(), face.time()), (None, ""));
}

#[test]
fn policy_time_dark_sleep_and_first_input() {
    let cfg = Settings::default();
    for (due, before, after) in [
        (cfg.dark_after, Screen::Awake, Screen::Dark),
        (cfg.sleep_after, Screen::Dark, Screen::Asleep),
    ] {
        for now in [due - 1, due, due + 1] {
            let mut power = Power::default();
            power.update(now, false, &cfg);
            assert_eq!(power.screen, if now < due { before } else { after });
        }
    }
    let day = 86_400_000;
    let mut power = Power::default();
    power.update(day, false, &cfg);
    assert_eq!(power.screen, Screen::Asleep);
    assert!(!power.accept(day, Key::Play, false));
    assert!(!power.accept(day, Key::Power, false));
    assert_eq!(power.screen, Screen::Awake);
    assert!(power.accept(day + 1, Key::Play, false));
}
