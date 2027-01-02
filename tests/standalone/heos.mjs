import { once } from "node:events";
import { createServer } from "node:net";

export async function player(host, setup = {}, observe) {
    const requests = [];
    let subscribed;
    const server = createServer((socket) => {
        // Configuration is latched per connection to model a restarted server.
        const { pid = -21, ip = host, hold, state = "pause", position = 500 } = setup;
        socket.on("error", () => {});
        let buffer = "";
        function send(command, message, payload) {
            socket.write(JSON.stringify({ heos: { command, message, result: "success" }, payload }) + "\r\n");
        }
        socket.on("data", (data) => {
            buffer += data;
            if (buffer.length > 16384) {
                socket.destroy();
                return;
            }
            while (buffer.includes("\r\n")) {
                const index = buffer.indexOf("\r\n");
                const line = buffer.slice(0, index);
                buffer = buffer.slice(index + 2);
                if (!line.startsWith("heos://")) {
                    socket.destroy();
                    return;
                }
                const [command, query] = line.slice(7).split("?");
                if (!observe) requests.push(command);
                switch (command) {
                    case "player/get_players":
                        if (hold === "list") break;
                        send(command, "", [
                            { ip: "192.0.2.100", pid: 9 },
                            { ip, pid },
                        ]);
                        break;
                    case "system/register_for_change_events":
                        if (query !== "enable=on") {
                            socket.destroy();
                            return;
                        }
                        send(command, query);
                        break;
                    case "player/get_play_state":
                        if (query !== "pid=" + pid) {
                            socket.destroy();
                            return;
                        }
                        if (hold === "state" || setup.silent) break;
                        send(command, query + "&state=" + (observe ? setup.state : state));
                        break;
                    case "player/get_now_playing_media":
                        if (query !== "pid=" + pid) {
                            socket.destroy();
                            return;
                        }
                        // Progress alone cannot satisfy a missing first state.
                        subscribed = { socket, send, pid };
                        if (setup.holdMedia) break;
                        send(command, query, { sid: 17, song: "private-title" });
                        send(
                            "event/player_now_playing_progress",
                            `pid=${pid}&cur_pos=${observe ? setup.position : position}&duration=10240`,
                        );
                        send("event/player_now_playing_progress", "pid=9&cur_pos=1234&duration=44444");
                        break;
                    default:
                        socket.destroy();
                        return;
                }
                observe?.(command);
            }
        });
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return {
        server,
        requests,
        target: { host: "127.0.0.1", port: server.address().port },
        interruptProgress() {
            // Leave the last frame incomplete when the server disappears.
            const prefix = '{"heos":{"command":"event/player_now_playing_progress","message":"pid=';
            subscribed.socket.end(prefix + subscribed.pid);
        },
        state(state) {
            if (!subscribed || subscribed.socket.destroyed) return;
            subscribed.send("event/player_state_changed", "pid=" + subscribed.pid + "&state=" + state);
        },
        change() {
            subscribed.send("event/player_now_playing_changed", "pid=" + subscribed.pid);
        },
        media(sid) {
            subscribed.send("player/get_now_playing_media", "pid=" + subscribed.pid, { sid });
        },
        progress(position, duration = 10240) {
            if (!subscribed || subscribed.socket.destroyed) return false;
            const progress = `pid=${subscribed.pid}&cur_pos=${position}&duration=${duration}`;
            subscribed.send("event/player_now_playing_progress", progress);
            return true;
        },
    };
}
