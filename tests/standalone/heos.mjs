import assert from "node:assert/strict";
import { once } from "node:events";
import { createServer } from "node:net";

export async function player(host) {
    const server = createServer((socket) => {
        socket.on("error", () => {});
        let buffer = "";
        function send(command, message, payload) {
            socket.write(JSON.stringify({ heos: { command, message, result: "success" }, payload }) + "\r\n");
        }
        socket.on("data", (data) => {
            buffer += data;
            while (buffer.includes("\r\n")) {
                const index = buffer.indexOf("\r\n");
                const line = buffer.slice(0, index);
                buffer = buffer.slice(index + 2);
                assert.ok(line.startsWith("heos://"));
                const [command, query] = line.slice(7).split("?");
                switch (command) {
                    case "player/get_players":
                        send(command, "", [
                            { ip: "192.0.2.100", pid: 9 },
                            { ip: host, pid: -21 },
                        ]);
                        break;
                    case "system/register_for_change_events":
                        assert.equal(query, "enable=on");
                        send(command, query);
                        break;
                    case "player/get_play_state":
                        assert.equal(query, "pid=-21");
                        send(command, query + "&state=pause");
                        break;
                    case "player/get_now_playing_media":
                        assert.equal(query, "pid=-21");
                        send(command, query, { sid: 17, song: "private-title" });
                        send("event/player_now_playing_progress", "pid=-21&cur_pos=500&duration=10240");
                        send("event/player_now_playing_progress", "pid=9&cur_pos=1234&duration=44444");
                        break;
                    default:
                        assert.fail("Unexpected HEOS request");
                }
            }
        });
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return { host: "127.0.0.1", port: server.address().port };
}
