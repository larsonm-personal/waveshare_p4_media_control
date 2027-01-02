// Local front-panel actions. No board, Webmin session or controller is
// available here. Clients see these through subscriptions and normal reads.
export function controls({ denon, tv, remote, cast, heos, music, channels }, clock) {
    const avr = denon.state;
    const stream = cast.control;
    function level(step) {
        avr.db = Math.max(-80, Math.min(18, avr.db + step));
    }
    function playMusic(state) {
        music.state = state;
        heos.state(state);
    }
    const buttons = {
        denon: {
            power() {
                avr.on = !avr.on;
            },
            mute() {
                avr.mute = !avr.mute;
            },
            louder() {
                level(0.5);
            },
            softer() {
                level(-0.5);
            },
            disc() {
                avr.input = "BD";
            },
            player() {
                avr.input = "MPLAY";
            },
            phone() {
                avr.input = "BT";
            },
            returnAudio() {
                avr.input = "TV";
            },
            cable() {
                avr.input = "SAT/CBL";
            },
            audio() {
                avr.codec = avr.codec === "DTS" ? "PCM" : "DTS";
            },
        },
        tv: {
            power() {
                tv.reportPower(tv.state.power !== "Active");
            },
            hdmi1() {
                tv.reportApp("com.webos.app.hdmi1");
            },
            hdmi2() {
                tv.reportApp("com.webos.app.hdmi2");
            },
            home() {
                tv.reportApp("com.webos.app.home");
            },
        },
        shield: {
            power() {
                remote.reportPower(!remote.state.on);
            },
            app() {
                remote.state.original = !remote.state.original;
                remote.changeApp(remote.state.original);
            },
        },
        cast: {
            play() {
                if (stream.position >= stream.duration) stream.position = 0;
                stream.state = "PLAYING";
            },
            pause() {
                stream.state = "PAUSED";
            },
            back() {
                stream.position = Math.max(0, stream.position - 10);
            },
        },
        heos: {
            play() {
                if (music.position >= 10240) music.position = 0;
                playMusic("play");
            },
            pause() {
                playMusic("pause");
            },
            back() {
                music.position = 0;
                heos.progress(0);
            },
        },
        assistant: Object.fromEntries(
            Object.keys(channels).map((id) => [
                id,
                () => {
                    channels[id] = channels[id] === "on" ? "off" : "on";
                },
            ]),
        ),
    };
    // Advance playback independently of monitor tabs or the guest's poll rate.
    const time = clock ?? (() => performance.now());
    let last = time();
    function tick(notify = true) {
        const now = time();
        const elapsed = Math.round(now - last);
        last = now;
        if (stream.state === "PLAYING") {
            stream.position = Math.min(stream.duration, stream.position + elapsed / 1000);
            if (stream.position >= stream.duration) stream.state = "PAUSED";
        }
        if (music.state === "play") {
            music.position = Math.min(10240, music.position + elapsed);
            if (notify) heos.progress(music.position);
            if (music.position >= 10240) playMusic("pause");
        }
    }
    const timer = clock ? undefined : setInterval(tick, 1000);
    timer?.unref();
    return {
        settle() {
            tick(false);
        },
        advance() {
            if (time() - last >= 1000) tick();
        },
        close() {
            clearInterval(timer);
        },
        press(name, key) {
            if (
                typeof name !== "string" ||
                typeof key !== "string" ||
                !Object.hasOwn(buttons, name) ||
                !Object.hasOwn(buttons[name], key)
            )
                return false;
            if (name === "cast" || name === "heos") tick(false);
            buttons[name][key]();
            return true;
        },
    };
}
