/* global byId */
/* exported bindRoomNetwork */

// Both timers and switch reads belong to the simulated P4.
function bindRoomNetwork(serial) {
    const message = byId("stationState"),
        join = byId("rejoin"),
        ha = byId("toggleHA");
    const name = {
        online: "Wi-Fi connected",
        joining: "Joining Wi-Fi...",
        noip: "No IP address",
        guest: "Guest Wi-Fi",
        subnet: "Different subnet",
    };
    const use = byId("tryLinks");
    const faults = {
        dropSwitch: "dropha",
        delaySwitch: "lagha",
        denyToken: "denyha",
    };
    let link, switches, linked;

    function status(online) {
        if (switches === "offline") return "offline";
        if (!online) return "unreachable";
        if (linked === "stopped") return "stopped | Restart to check account";
        if (linked === "active") return "linked | HTTPS test server";
        return "online";
    }

    function update(event, value) {
        if (event === "station") link = value;
        if (event === "switches") switches = value;
        if (event === "linked") linked = value;
        const online = link === "online" && switches === "online";
        use.hidden = linked !== "available";
        use.disabled = !online;
        for (const id of Object.keys(faults)) {
            byId(id).hidden = linked !== "active";
            byId(id).disabled = !online;
        }
        // The original switch fault selector belongs to the in-memory model.
        byId("switchTest").disabled = linked === "active" || linked === "stopped";
        if (byId("switchTest").disabled) byId("fault").hidden = true;
        join.disabled = link === "joining";
        ha.disabled = false;
        ha.textContent = switches === "online" ? "Disconnect HA" : "Restore HA";
        message.textContent = name[link] + " | HA " + status(online);
        message.dataset.offline = String(!online || linked === "stopped");
    }
    join.onclick = () => {
        join.disabled = true;
        serial("rejoin");
    };
    ha.onclick = () => {
        ha.disabled = true;
        serial("outlets");
    };
    use.onclick = () => {
        use.disabled = true;
        serial("tryha");
    };
    for (const [id, line] of Object.entries(faults)) {
        byId(id).onclick = () => serial(line);
    }
    return {
        update,
        reset() {
            linked = "";
            switches = "online";
            update("station", "online");
        },
        get guide() {
            if (linked === "available")
                return "Test HA links uses your saved assignments on the simulated server until restart.";
            if (linked === "active")
                return "Scenes use the HTTPS test outlets. Try Drop HA reply before switching scenes. Restart to leave this test.";
            if (linked === "stopped")
                return "HA requests stopped. Restart and choose LAN admin > Sign in > Home Assistant to check the account.";
            return "";
        },
    };
}
