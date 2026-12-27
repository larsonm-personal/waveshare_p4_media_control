"""Exercise the compiled scene editor using only temporary files and mock values."""

import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

tool, plan, example = sys.argv[1:]
template = Path(example).read_text(encoding="utf-8")


def run(*args, ok=True):
    result = subprocess.run([tool, *args], check=False, cwd=folder, capture_output=True, text=True, timeout=5)
    if (result.returncode == 0) != ok:
        raise AssertionError((args, result.stdout, result.stderr))
    assert "private-" not in result.stdout + result.stderr
    return result.stdout


with TemporaryDirectory() as tmp:
    folder = Path(tmp)
    active = folder / "config.local.json"
    previous = folder / "config.previous.local.json"
    proposed = folder / "new.json"
    # Defaults are linked into both tools. No checkout or example is required.
    factory = json.loads(run("defaults"))
    sources = Path(example).parent / "src" / "defaults"
    expected = json.loads((sources / "room.json").read_bytes())
    for section in ("scenes", "display"):
        expected[section] = json.loads((sources / f"{section}.json").read_bytes())
    pages = {p.stem: json.loads(p.read_bytes()) for p in (sources / "pages").glob("*.json")}
    pages["menus"] = [pages.pop("menu_" + row["source"]) for row in factory["pages"]["menus"]]
    expected["pages"] = pages
    assert factory == expected
    # The example adds connection placeholders to the shipped wheel.
    example_wheel = json.loads(template)
    assert {key: example_wheel[key] for key in factory} == factory
    assert json.loads(run("export")) == factory
    keypad = Path(example).parent / "docs" / "examples" / "shield-keypad.json"
    compiled = run("compile-dial", keypad)
    assert 'home.ring[0] = puck::namedAction("player keypad")' in compiled
    for slot, action in ((0, "previous"), (2, "next"), (6, "player.back"), (8, "player.home")):
        assert f'keypad.keys[{slot}] = puck::namedAction("{action}")' in compiled
    assert "No scene changes" in run("restore-defaults", "--save")
    assert not active.exists() and not previous.exists()
    (folder / "config.example.json").write_text("not JSON", encoding="utf-8")
    run("check")
    subprocess.run([plan], cwd=folder, capture_output=True, check=True, timeout=5)
    # An observer can start with a connection and no demo section at all.
    connection = {"denon": {"host": "private-denon", "model": "AVR-X3900H"}}
    active.write_text(json.dumps(connection), encoding="utf-8")
    assert json.loads(run("export")) == factory
    assert "No scene changes" in run("restore-defaults", "--save")
    assert json.loads(active.read_bytes()) == connection and not previous.exists()
    partial = {
        **connection,
        "display": {"elapsed_time": not factory["display"]["elapsed_time"]},
        "extra": {"optional": None},
    }
    active.write_text(json.dumps(partial), encoding="utf-8")
    run("restore-defaults", "--save")
    reset = json.loads(active.read_bytes())
    assert reset["display"] == factory["display"] and reset["extra"] == partial["extra"]
    run("restore", "--save")
    assert json.loads(active.read_bytes())["display"]["elapsed_time"] == partial["display"]["elapsed_time"]
    previous.unlink()
    active.write_text(json.dumps(connection), encoding="utf-8")
    proposed.write_text(template, encoding="utf-8")
    run("apply", proposed, "--save")
    initialized = json.loads(active.read_bytes())
    assert initialized["denon"] == connection["denon"] and "demo" in initialized
    assert "home_assistant" not in initialized and not previous.exists()
    run("restore", "--save", ok=False)

    original = json.loads(template)
    original["denon"]["host"] = "private-denon"
    original["home_assistant"]["origin"] = "https://private-server"
    original["webmin"] = {"password": "private-admin"}
    original["wifi"] = {"password": "private-wifi"}
    original["display"]["note"] = "private-note"
    for item in original["scenes"][:2]:
        item["input"] = "private-input"
    original["scenes"][3]["input"] = "private-phone"
    active.write_text(json.dumps(original), encoding="utf-8")
    start = active.read_bytes()
    run("check")

    # Preserve a shared route in the exported file without exposing its name.
    public = json.loads(run("export"))
    assert not {"home_assistant", "denon", "wifi", "webmin"}.intersection(public)
    assert public["scenes"][0]["input"] == public["scenes"][1]["input"]
    public["pages"]["home"]["regions"]["right"] = {"radius": [150, 204], "angle": [50, 130]}
    layouts = public["pages"]
    layouts["scenes"]["regions"]["top_right"]["angle"] = [10, 80]
    layouts["scenes"]["regions"]["bottom"]["size"] = [160, 50]
    layouts["scenes"]["retry"] = "none"
    layouts["scenes"]["cancel"] = "none"
    layouts["receiver"].update(left="screen off", bottom="quieter")
    layouts["remote"].update(right="previous", left="next")
    layouts["step"]["arm"] = layouts["observer"]["bottom"] = "none"
    proposed.write_text(json.dumps(public), encoding="utf-8")
    compiled = run("compile-dial", proposed)
    assert "home.regions.sectors[1] = {150, 204, 50, 130};" in compiled
    assert "scenes.regions.sectors[1] = {76, 233, 10, 80};" in compiled
    assert "scenes.bottomBar = {0, 178, 160, 50};" in compiled
    assert 'receiver.ring[3] = puck::namedAction("screen off")' in compiled
    assert 'remote.right = puck::namedAction("previous")' in compiled
    for slot in ["scenes.retry", "scenes.cancel", "step.arm", "observer.bottom"]:
        assert f'{slot} = puck::namedAction("none")' in compiled
    subprocess.run(
        [plan, "--config", proposed, "off", "shield", "off"],
        cwd=folder,
        timeout=5,
        check=True,
        capture_output=True,
    )

    changes = json.loads(template)
    changes["denon"]["host"] = "private-other"
    changes["enabled"] = True
    changes["roku_ir"] = {
        "destination": "remote.closet",
        "device": "Streaming box",
        "commands": {"up": "Up", "select": "OK"},
    }
    changes["remotes"]["tv"]["overrides"] = {
        "heart": {"action": {"action": "receiver.compression", "value": "medium"}},
        "ai": {"action": {"action": "receiver.input", "value": "BD"}},
    }
    changes["remotes"]["shield"]["overrides"] = {
        "menu": {"action": {"action": "tv.input", "value": "HDMI_2"}}
    }
    changes["display"]["remote_min_button_px"] = 64
    changes["display"]["dark_after_seconds"] = 80
    changes["display"].update(elapsed_time=True, volume_ring=False, show_audio=False, show_video=False)
    theme = changes["display"]["theme"]
    theme["colors"].update(
        accent="#FFB44C",
        background="#000000",
        button="#111820",
        highlight="#43251A",
        track="#5A392D",
        on_accent="#1D1010",
        border="#885F44",
    )
    theme["fonts"].update(label=20, scene=24, readout=36)
    theme.update(button_radius=0, progress_height=9)
    pages = changes["pages"]
    heart = {"action": "handset.press", "role": "tv", "button": "heart"}
    pages["shortcuts"] = [
        {
            "mods": ["ctrl"],
            "key": "1",
            "bind": {"device": "denon", "action": "compression", "value": "medium"},
        },
        {"mods": ["alt", "shift"], "key": "comma", "bind": "play/pause"},
        {"mods": ["ctrl"], "key": "2", "bind": {"action": "scene.select", "scene": "roku"}},
        {"mods": ["alt"], "key": "left", "bind": {"action": "page.back"}},
        {"mods": ["ctrl"], "key": "h", "bind": heart},
    ]
    pages["home"].update(
        top=pages["home"]["bottom"],
        right=heart,
        bottom="pause",
        left={"action": "scene.select", "scene": "roku"},
        by_scene={"roku": {"right": "none", "center": "play", "full_remote": "none"}},
    )
    pages["settings"] = {
        **pages["settings"],
        "bottom": {"action": "page.back"},
        "rows": ["video format", "screen timeout"],
        "screen_seconds": [30, 90, 300],
        "sleep_minutes": [5, 25],
        "sections": ["pairing.open", "display.rows", "defaults.review"],
    }
    pages["menus"][0].update(row="none", back="menu.close")
    pages["menus"][0]["list"].update(height=56, exit_label="Done")
    pages["playback"]["readouts"].update(source=[10, -77, 265], time=False)
    pages["playback"]["captions"]["status"] = "Monitor"
    pages["keypad"].update(
        keyboard="off", top_left="next", bottom_right={"action": "player.back"}, top_right="none"
    )
    pages["scenes"].update(
        top_left="select scene 2",
        top_right={"action": "scene.select", "scene": "roku"},
        bottom_left={"action": "scene.select", "scene": "phone"},
        bottom_right="none",
    )
    disc, shield, roku, phone = changes["scenes"]
    changes["scenes"] = [roku, {**disc, "id": "cinema", "label": "Movie"}, phone]
    changes["demo"]["initial_scene"] = "cinema"
    changes["demo"]["volume"] = {"min_db": -65, "max_db": -35.5}
    del phone["audio"]
    proposed.write_text(json.dumps(changes), encoding="utf-8")
    preview = run("apply", proposed)
    assert "/display/dark_after_seconds" in preview
    assert "/display/theme/colors/accent" in preview and "/display/theme/fonts/label" in preview
    for field in ("elapsed_time", "volume_ring", "show_audio", "show_video"):
        assert "/display/" + field in preview
    assert "/scenes/0/id" in preview and "/pages/home/top" in preview
    assert "/pages/keypad/top_left" in preview
    assert "/demo/volume/max_db" in preview
    assert active.read_bytes() == start and not previous.exists()

    # An interrupted write cannot replace the active file or the recovery copy.
    blocked = folder / "config.local.json.tmp"
    blocked.mkdir()
    run("apply", proposed, "--save", ok=False)
    assert active.read_bytes() == start and not previous.exists()
    blocked.rmdir()
    if sys.platform == "win32":
        # An open handle allows reads but blocks the last rename on Windows.
        with active.open("rb"):
            run("apply", proposed, "--save", ok=False)
            assert active.read_bytes() == start and not previous.exists()
            public["display"]["dark_after_seconds"] = 30
            prior = json.dumps(public).encode()
            previous.write_bytes(prior)
            run("apply", proposed, "--save", ok=False)
            assert active.read_bytes() == start and previous.read_bytes() == prior
            assert not list(folder.glob("*.tmp"))
    run("apply", proposed, "--save")
    saved = json.loads(active.read_bytes())
    assert "enabled" not in saved
    recovery = json.loads(previous.read_bytes())
    for private in ("denon", "home_assistant", "wifi", "webmin"):
        assert saved[private] == original[private] and private not in recovery
    assert saved["display"] == {**changes["display"], "note": "private-note"}
    exported = json.loads(run("export"))
    assert exported["display"] == changes["display"]
    assert saved["remotes"] == exported["remotes"] == changes["remotes"]
    assert saved["roku_ir"] == changes["roku_ir"] and "roku_ir" not in exported
    assert saved["pages"] == exported["pages"] == pages
    wheel = folder / "wheel.json"
    wheel.write_text(json.dumps({**factory, "pages": pages}), encoding="ascii")
    compiled = run("compile-dial", wheel)
    assert "content->playback.source = {10, -77, 265}" in compiled
    assert "content->playback.time = {0, 0, 0}" in compiled
    assert 'content->playback.status = "Monitor"' in compiled
    assert 'content->menus[0].exitLabel = "Done"' in compiled
    assert compiled.count("d.shortcuts.push_back(") == 5
    assert compiled.count('page_config::HandsetPress{"tv", "heart"}') == 2
    assert 'd.setHomeButton(1, page_config::HandsetPress{"tv", "heart"})' in compiled
    assert 'd.byScene["roku"]' in compiled
    assert 'home.center = puck::namedAction("play")' in compiled
    assert 'home.fullRemote = puck::namedAction("none")' in compiled
    assert 'page_config::SceneLink{"roku", puck::namedAction("select scene 3")' in compiled
    assert 'home.ring[3] = puck::namedAction("select scene 3")' in compiled
    assert 'scenes.tiles[1] = puck::namedAction("select scene 3")' in compiled
    assert 'scenes.tiles[2] = puck::namedAction("select scene 4")' in compiled
    assert 'settings.bottom = puck::namedAction("page.back")' in compiled
    assert "settings.screenSeconds = {30, 90, 300," in compiled
    assert "settings.sleepMinutes = {5, 25," in compiled
    assert 'settings.sections[0] = puck::namedAction("pairing.open")' in compiled
    assert "menus[0] = {false, puck::Key::closeMenu}" in compiled
    assert 'puck::namedAction("play/pause")' in compiled
    assert saved["demo"]["volume"] == exported["demo"]["volume"] == changes["demo"]["volume"]
    assert saved["scenes"] == exported["scenes"] == changes["scenes"]
    assert "audio" not in saved["scenes"][2]
    assert saved["demo"]["initial_scene"] == "cinema"
    backup = previous.read_bytes()
    assert "denon" not in json.loads(backup) and "home_assistant" not in json.loads(backup)
    assert "No scene changes" in run("apply", proposed, "--save")
    assert previous.read_bytes() == backup

    # A shorter list replaces all tiles. Restoring a longer one must hide custom inputs.
    added = run("restore")
    assert "/scenes/3" in added and '"id":"phone"' in added and "(custom input)" in added
    assert "/scenes/-" not in added
    assert '/pages/settings/rows/5   (unset) -> "video format"' in added
    for bad in (
        {"destination": "switch.outlet"},
        {"commands": {"power": "Power"}},
        {"commands": {"up": ""}},
        {"commands": {"select": {"service": "anything"}}},
    ):
        invalid = {**changes, "roku_ir": {**changes["roku_ir"], **bad}}
        proposed.write_text(json.dumps(invalid), encoding="utf-8")
        run("apply", proposed, "--save", ok=False)
        assert json.loads(active.read_bytes()) == saved and previous.read_bytes() == backup

    for scenes in (
        [],
        changes["scenes"] * 2,
        [disc, disc],
        [{**disc, "id": "off"}],
        [{**disc, "id": "two words"}],
        [{**disc, "label": "  "}],
        [{**disc, "receiver": "off"}],
        [{**disc, "playback": "typo"}],
    ):
        invalid = json.loads(template)
        invalid["demo"]["initial_scene"] = "off"
        invalid["scenes"] = scenes
        proposed.write_text(json.dumps(invalid), encoding="utf-8")
        run("apply", proposed, "--save", ok=False)
        assert json.loads(active.read_bytes()) == saved and previous.read_bytes() == backup

    # Reject mixed formats, ambiguous layouts and invalid dial limits.
    for section, key, value in [
        ("display", "scene_buttons", {}),
        ("demo", "initial_scene", "missing"),
        ("display", "player_buttons", {"top": "mute"}),
        ("pages", "home", {"right": "private-typo"}),
        ("pages", "home", {"top": "all off"}),
        ("pages", "home", {"bottom": "none"}),
        ("pages", "home", {"top": 1}),
        ("pages", "home", {"private-wrong-slot": "mute"}),
        ("pages", "scenes", {"bottom_right": "select scene 5"}),
        ("pages", "scenes", {"bottom_right": "select scene 1"}),
        ("pages", "scenes", {"bottom": "home"}),
        ("pages", "keypad", {"keyboard": "yes"}),
        ("pages", "keypad", {"top_left": "next"}),
        ("pages", "keypad", {"top_right": "all off"}),
        ("pages", "keypad", {"center": "pause"}),
        ("pages", "home", {"center": "player keypad"}),
        ("pages", "settings", {"rows": ["volume ring", "volume ring"]}),
        ("pages", "settings", {"rows": ["play"]}),
        ("pages", "settings", {"rows": []}),
        ("pages", "private-unknown", {}),
        ("display", "elapsed_time", "false"),
        ("display", "volume_ring", 1),
        ("display", "show_audio", None),
        ("display", "show_video", "private-invalid"),
        ("display", "theme", []),
        ("display", "theme", {"private-typo": False}),
        ("display", "theme", {"colors": {"private-invalid": "#ABCDEF"}}),
        ("display", "theme", {"colors": {"accent": "private-invalid"}}),
        ("display", "theme", {"colors": {"warning": "#FFFFFG"}}),
        ("display", "theme", {"colors": {"text": 0}}),
        ("display", "theme", {"colors": {"background": "#000"}}),
        ("display", "theme", {"fonts": {"label": 17}}),
        ("display", "theme", {"fonts": {"scene": 20.5}}),
        ("display", "theme", {"fonts": {"readout": "48"}}),
        ("display", "theme", {"button_radius": -1}),
        ("display", "theme", {"progress_height": 11}),
        ("demo", "volume", {"min_db": -40, "max_db": -40}),
        ("demo", "volume", {"max_db": -40.25}),
        ("demo", "volume", {"max_db": 1}),
        ("demo", "volume", {"max_db": "private-value"}),
    ]:
        bad = json.loads(template)
        bad[section][key] = value
        proposed.write_text(json.dumps(bad), encoding="utf-8")
        run("apply", proposed, "--save", ok=False)
        assert json.loads(active.read_bytes()) == saved and previous.read_bytes() == backup

    changes["scene_worker"]["timeout_ms"] = 0
    proposed.write_text(json.dumps(changes), encoding="utf-8")
    run("apply", proposed, "--save", ok=False)
    assert json.loads(active.read_bytes()) == saved and previous.read_bytes() == backup

    # Repair a bad manual edit while retaining a later observer configuration.
    saved["home_assistant"]["lg"] = "media_player.private-later"
    saved["scene_worker"]["timeout_ms"] = 0
    saved["pages"]["home"]["extra"] = "private-invalid"
    active.write_text(json.dumps(saved), encoding="utf-8")
    run("restore")
    assert json.loads(active.read_bytes()) == saved
    run("restore", "--save")
    restored = json.loads(active.read_bytes())
    assert restored["home_assistant"] == saved["home_assistant"]
    assert restored["display"] == original["display"]
    assert restored["scenes"] == original["scenes"]
    assert restored["remotes"] == original["remotes"]
    assert "roku_ir" not in restored
    assert restored["pages"] == original["pages"]
    assert restored["demo"] == original["demo"] and restored["scene_worker"] == original["scene_worker"]

    # A partial palette resets previous overrides. A config without a theme
    # renders with the original defaults and can restore the customized palette.
    sparse = json.loads(template)
    defaults = sparse["display"].pop("theme")
    proposed.write_text(json.dumps(sparse), encoding="utf-8")
    assert json.loads(run("export", proposed))["display"]["theme"] == defaults
    sparse["display"]["theme"] = {"colors": {"accent": "#00aaff"}}
    active.write_text(json.dumps(sparse), encoding="utf-8")
    exported_theme = json.loads(run("export"))["display"]["theme"]
    assert exported_theme == {**defaults, "colors": {**defaults["colors"], "accent": "#00AAFF"}}
    run("apply", proposed, "--save")
    assert json.loads(active.read_bytes())["display"]["theme"] == defaults
    run("restore", "--save")
    assert json.loads(active.read_bytes())["display"]["theme"] == exported_theme

    def old_room(version):
        doc = json.loads(template)
        doc["version"] = version
        for section in ("switches", "subscenes", "all_off", "receiver_guard", "new_scene_defaults"):
            del doc[section]
        doc["subwoofers"] = {"on_delay_ms": 3000, "off_lead_ms": 3000}
        for scene in doc["scenes"]:
            scene["sound"] = bool(scene.pop("after_route"))
        return doc

    # A v3 Night scene keeps the receiver on while turning both switches off.
    # Merely loading, exporting or previewing it must not rewrite the old file.
    v3 = old_room(3)
    v3["subwoofers"] = {"on_delay_ms": 825, "off_lead_ms": 1475}
    v3["scenes"][0]["sound"] = False
    active.write_text(json.dumps(v3), encoding="utf-8")
    run("check")
    converted = json.loads(run("export"))
    assert converted["version"] == 4 and "subwoofers" not in converted
    assert converted["subscenes"]["audio_on"]["receiver_on_ms"] == 825
    assert converted["receiver_guard"]["off_lead_ms"] == 1475
    assert converted["scenes"][0]["before"] == ["audio_off"]
    assert "after_route" not in converted["scenes"][0]
    assert converted["scenes"][1]["after_route"] == ["audio_on"]
    assert all("sound" not in scene for scene in converted["scenes"])
    assert "/version" in run("apply", active)
    assert json.loads(active.read_bytes()) == v3

    def timeline():
        return subprocess.run(
            [plan, "--config", active, "shield", "disc", "phone", "off"],
            cwd=folder,
            timeout=5,
            capture_output=True,
            check=True,
        ).stdout

    before = timeline()
    run("apply", active, "--save")
    assert timeline() == before
    assert json.loads(run("export")) == converted
    assert "subwoofers" not in json.loads(active.read_bytes())

    old = old_room(1)
    del old["pages"], old["scenes"]
    del old["display"]["theme"]
    for field in ("elapsed_time", "volume_ring", "show_audio", "show_video"):
        del old["display"][field]
    old.pop("scene_worker")
    old["demo"] = {
        "initial_scene": "phone",
        "inputs": {"disc": "BD", "shield": "MPLAY", "phone": "BT", "roku": "SAT/CBL"},
    }
    active.write_text(json.dumps(old), encoding="utf-8")
    assert "/version" in run("apply", active)
    run("apply", active, "--save")
    upgraded = json.loads(active.read_bytes())
    assert upgraded["version"] == 4 and "inputs" not in upgraded["demo"]
    assert upgraded["scenes"][3]["tv"] == "off"
    assert upgraded["scenes"][1]["input"] == "Media Player"
    assert upgraded["scene_worker"]["max_attempts"] == 3
    defaults = json.loads(template)
    assert upgraded["display"] == defaults["display"]
    assert upgraded["pages"] == defaults["pages"]
    assert upgraded["demo"]["volume"] == defaults["demo"]["volume"]

    # Version 2 used a separate tile order, and sometimes play on the ring.
    legacy = old_room(2)
    legacy["demo"]["targets"] = {
        item["id"]: {k: v for k, v in item.items() if k not in ("id", "label")}
        for item in legacy.pop("scenes")
    }
    legacy["demo"]["targets"]["off"] = {"receiver": "off", "tv": "off", "playback": "none", "sound": False}
    legacy.pop("pages")
    legacy["display"]["player_buttons"] = {
        "top": "play",
        "right": "mute",
        "bottom": "next",
        "left": "previous",
    }
    legacy["display"]["scene_buttons"] = {
        "top_left": "roku",
        "top_right": "disc",
        "bottom_left": "phone",
        "bottom_right": "shield",
    }
    active.write_text(json.dumps(legacy), encoding="utf-8")
    converted = json.loads(run("export"))
    assert converted["display"] == upgraded["display"]
    assert converted["pages"]["home"] == {
        **defaults["pages"]["home"],
        "top": {"action": "page.open", "page": "scenes"},
        "right": "mute",
        "bottom": "next",
        "left": "previous",
        "center": "play/pause",
    }
    assert converted["scenes"] == [defaults["scenes"][i] for i in (2, 0, 3, 1)]
    run("apply", active, "--save")
    migrated = json.loads(active.read_bytes())
    assert migrated["version"] == 4 and migrated["scenes"] == converted["scenes"]
    assert "targets" not in migrated["demo"] and "scene_buttons" not in migrated["display"]
    assert "player_buttons" not in migrated["display"]
    for bad in ("roku", "private-route"):
        legacy["display"]["scene_buttons"]["top_right"] = bad
        proposed.write_text(json.dumps(legacy), encoding="utf-8")
        run("check", proposed, ok=False)

    # Omitting optional fields resets a customized dial.
    changes["scene_worker"] = defaults["scene_worker"]
    active.write_text(json.dumps(changes), encoding="utf-8")
    del defaults["pages"]
    for field in ("elapsed_time", "volume_ring", "show_audio", "show_video"):
        del defaults["display"][field]
    del defaults["demo"]["volume"]
    proposed.write_text(json.dumps(defaults), encoding="utf-8")
    run("apply", proposed, "--save")
    reset = json.loads(active.read_bytes())
    assert reset["display"] == upgraded["display"]
    assert reset["pages"] == upgraded["pages"]
    assert reset["demo"]["volume"] == upgraded["demo"]["volume"]
    run("restore", "--save")
    recovered = json.loads(active.read_bytes())
    assert recovered["display"] == changes["display"]
    assert recovered["pages"] == changes["pages"]
    assert recovered["demo"]["volume"] == changes["demo"]["volume"]

    # Exact catalog keys survive export. Private captures only travel via apply/restore.
    ref = {"database": "OpenInfrared", "revision": "a" * 40, "profile": "DVD/Example/A", "button": "Menu"}
    frame = {"carrier_hz": 38123, "timings_us": [671, -591, 711]}
    layout = json.loads(template)
    home = layout["pages"]["home"]
    home.update(left={"label": "Menu", "ir": ref}, right={"label": "private-key", "ir": frame})
    home["by_scene"] = {"shield": {"top": {"label": "hidden", "ir": frame}}}
    proposed.write_text(json.dumps(layout), encoding="utf-8")
    active.write_text(json.dumps(connection), encoding="utf-8")
    assert "new private IR" in run("apply", proposed)
    active.write_text(json.dumps(recovered), encoding="utf-8")
    preview = run("apply", proposed, "--save")
    assert "private IR" in preview and "38123" not in preview
    linked = json.loads(active.read_bytes())
    assert linked["pages"]["home"] == home
    public = json.loads(run("export"))
    assert public["pages"]["home"]["left"] == home["left"]
    assert public["pages"]["home"]["right"] == "none"
    assert public["pages"]["home"]["by_scene"] == {"shield": {"top": "none"}}
    home["right"]["ir"] = dict(frame, timings_us=[671, -599, 711])
    proposed.write_text(json.dumps(layout), encoding="utf-8")
    assert "private IR" in run("apply", proposed, "--save")
    assert "599" not in run("restore", "--save")
    assert json.loads(active.read_bytes()) == linked
    for bad in (
        dict(ref, revision="short"),
        dict(ref, database="Other"),
        dict(ref, **frame),
        dict(ref, button=""),
        dict(frame, carrier_hz=200),
        dict(frame, timings_us=[1, 1, 1]),
        dict(frame, timings_us=[1, -1, 0]),
        dict(frame, timings_us=[1, -1, True]),
        dict(frame, timings_us=[100000, -100000] * 5 + [1]),
        dict(frame, host="private-extra"),
    ):
        home["right"]["ir"] = bad
        proposed.write_text(json.dumps(layout), encoding="utf-8")
        run("apply", proposed, "--save", ok=False)
        assert json.loads(active.read_bytes()) == linked
    proposed.write_text(template, encoding="utf-8")
    run("apply", proposed, "--save")
    assert json.loads(active.read_bytes())["pages"] == json.loads(template)["pages"]
    run("restore", "--save")
    assert json.loads(active.read_bytes())["pages"] == linked["pages"]

    # Factory recovery and undo are independent. Keep connections, including
    # unrelated sections, and keep private IR frames out of the preview.
    customized = json.loads(active.read_bytes())
    customized["extra"] = {"opaque": "private-other"}
    customized["display"]["theme"] = {"colors": {"accent": "#112233"}}
    customized["scene_worker"]["max_attempts"] = 1
    customized["volume_ceiling_db"] = -43.5
    customized["demo"]["initial_scene"] = "off"
    active.write_text(json.dumps(customized), encoding="utf-8")
    backup = previous.read_bytes()
    preview = run("restore-defaults")
    assert "Preview only" in preview and "private IR" in preview and "38123" not in preview
    assert json.loads(active.read_bytes()) == customized and previous.read_bytes() == backup
    run("restore-defaults", "--save")
    reset = json.loads(active.read_bytes())
    assert all(reset[k] == v for k, v in factory.items())
    assert reset["volume_ceiling_db"] is None
    assert reset["denon"] == customized["denon"] and reset["extra"] == customized["extra"]
    backup = previous.read_bytes()
    assert "denon" not in json.loads(backup) and "extra" not in json.loads(backup)
    run("restore-defaults", "--save")
    assert previous.read_bytes() == backup
    run("restore", "--save")
    assert json.loads(active.read_bytes())["pages"] == customized["pages"]
    # Neither the backup nor recovery after reset can silently re-arm the receiver.
    assert json.loads(backup)["volume_ceiling_db"] is None
    assert json.loads(active.read_bytes())["volume_ceiling_db"] is None
    assert json.loads(run("export"))["volume_ceiling_db"] is None
    # Even a layout or old recovery file with a higher limit cannot replace a local choice.
    active.write_text(json.dumps(customized), encoding="utf-8")
    assert json.loads(run("export"))["volume_ceiling_db"] is None
    imported = {**factory, "volume_ceiling_db": -10}
    proposed.write_text(json.dumps(imported), encoding="utf-8")
    assert "Ignoring" in run("apply", proposed, "--save")
    assert json.loads(active.read_bytes())["volume_ceiling_db"] == -43.5
    previous.write_text(json.dumps({**json.loads(backup), "volume_ceiling_db": -5}), encoding="utf-8")
    run("restore", "--save")
    assert json.loads(active.read_bytes())["volume_ceiling_db"] == -43.5
    previous.write_bytes(backup)
    customized["pages"]["home"]["bottom"] = "invalid"
    active.write_text(json.dumps(customized), encoding="utf-8")
    run("restore-defaults", "--save")
    assert json.loads(active.read_bytes())["pages"] == factory["pages"]
    assert previous.read_bytes() == backup
    active.write_text("not JSON", encoding="utf-8")
    run("restore-defaults", "--save", ok=False)
    assert active.read_text() == "not JSON" and previous.read_bytes() == backup
