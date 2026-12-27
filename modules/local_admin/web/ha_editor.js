/* global deviceChoice */
/* exported haFields */

// Only the explicit device lookup carries a credential from the form.
function haFields(root, data, say, readSection) {
    const trial = data.simulation;
    root.innerHTML = `
        <div id="haSaved" hidden>
            <button type="button" id="checkHa" aria-controls="haStates">Check saved links</button>
            <div class="haGuide" id="haStates" role="status"></div>
        </div>
        <div class="haSearch">
            <button type="button" id="findHa" aria-controls="haChoices">Find Home Assistant</button>
        </div>
        <div id="haChoices" aria-live="polite"></div>
        <div class="pageGrid haGrid">
            <label>HTTPS server<input type="url" required spellcheck="false" autocomplete="off" placeholder="https://homeassistant.local:8123"></label>
            <label>Long-lived token<input type="password" title="Paste the complete token, up to 1024 characters." autocomplete="off" spellcheck="false"></label>
        </div>
        <p class="haGuide"></p>
        <div class="pageGrid haLinks"></div>
        <button type="button" id="forgetHa">Forget on puck</button>`;
    const address = root.querySelector("input[type=url]");
    let token = root.querySelector("input[type=password]");
    const links = root.querySelector(".haLinks"),
        forget = root.querySelector("#forgetHa");
    const review = root.form.querySelector(".primary");
    const check = root.form.querySelector("#previewDraft");
    address.value = data.origin;
    const saved = data.enrolled && !data.invalid;
    if (trial) {
        address.placeholder = "https://192.0.2.163:8444";
        const choices = document.createElement("select");
        if (saved) choices.add(new Option("Reuse saved token", ""));
        choices.add(
            new Option(
                "Valid test token",
                "offline-ha-test-only.0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij0123456789abcdefghij",
            ),
        );
        choices.add(new Option("Rejected test token", "rejected"));
        token.replaceWith(choices);
        token = choices;
    } else {
        token.placeholder = saved ? "Blank reuses saved token" : "Paste once from Profile > Security";
    }
    const guide = root.querySelector(".haGuide");
    guide.textContent = trial
        ? "Offline test. Choose Cinema or enter https://192.0.2.163:8444 manually. Only test tokens are available."
        : "Use a dedicated local HA user. The token has that user's access to other entities too.";
    const lighting = data.roles.filter((role) => role.lighting);
    check.textContent = lighting.length ? "Find switches, lights and scenes" : "Find switches and lights";
    forget.hidden = !data.enrolled;
    review.disabled = true;
    let disconnect = false;
    const picks = new Map();
    const invalidate = () => {
        picks.clear();
        links.replaceChildren();
        disconnect = false;
        review.disabled = true;
        review.formNoValidate = false;
        address.required = true;
        say("Find devices to verify this connection.");
    };
    address.oninput = token.oninput = invalidate;
    const savedSwitches = data.roles.filter((role) => !role.lighting && role.entity_id);
    const inspect = root.querySelector("#checkHa");
    const states = root.querySelector("#haStates");
    root.querySelector("#haSaved").hidden = !saved || !savedSwitches.length;
    states.textContent = "Read switches and lights from the saved server without changing anything.";
    inspect.onclick = async () => {
        inspect.disabled = true;
        states.textContent = "Reading saved links...";
        try {
            const result = await readSection("ha-check");
            if (!root.contains(inspect)) return;
            if (result.error) {
                states.textContent = result.error;
                return;
            }
            states.textContent = "Snapshot from " + data.origin;
            for (const role of savedSwitches) {
                const line = document.createElement("div");
                line.textContent = role.label + " (" + role.entity_id + ") - " + result.states[role.id];
                states.append(line);
            }
        } catch {
            states.textContent = "Could not read saved links. Check the connection and try again.";
        } finally {
            inspect.disabled = false;
        }
    };
    const find = root.querySelector("#findHa");
    const results = root.querySelector("#haChoices");
    find.onclick = async () => {
        find.disabled = true;
        results.textContent = "Searching on the puck's Wi-Fi...";
        try {
            const { servers, failed } = await readSection("ha-search");
            if (!root.contains(find)) return; // Closed or reopened during this search.
            if (failed) throw Error();
            results.textContent = servers.length ? "" : "No server replied. Retry or enter an HTTPS address.";
            for (const server of servers) {
                const https = server.origin.startsWith("https://");
                const item = { ...server, saved: saved && server.origin === data.origin };
                results.append(
                    deviceChoice(
                        item,
                        () => {
                            if (address.value !== server.origin) {
                                if (!trial) token.value = "";
                                address.value = server.origin;
                                invalidate();
                            }
                            address.focus();
                        },
                        https ? "" : "HTTP only. HTTPS required.",
                    ),
                );
            }
        } catch {
            if (root.contains(find))
                results.textContent = "Search failed. Check Wi-Fi or enter an HTTPS address.";
        } finally {
            find.disabled = false;
        }
    };
    forget.onclick = () => {
        invalidate();
        token.value = "";
        disconnect = true;
        address.required = false;
        review.disabled = false;
        review.formNoValidate = true;
        say("Review removal on the puck. Revoke this token separately in Home Assistant.");
    };
    function show(result) {
        invalidate();
        if (result.error) {
            say(result.error + ". Check the server or replace the token.", true);
            return;
        }
        for (const role of data.roles) {
            const label = document.createElement("label"),
                select = document.createElement("select");
            select.add(new Option("Unlinked", ""));
            const current = address.value.replace(/\/$/, "") === data.origin ? role.entity_id : "";
            for (const item of result.switches) {
                if (Boolean(role.lighting) !== item.entity_id.startsWith("scene.")) continue;
                if (role.guarded && item.entity_id.startsWith("light.")) continue;
                const name = item.name ? item.name + " | " : "";
                const option = new Option(name + item.entity_id + " | " + item.state, item.entity_id);
                option.disabled = item.state === "unavailable" && item.entity_id !== current;
                select.add(option);
                if (item.entity_id === current && !option.disabled) select.value = current;
            }
            label.append(
                (role.lighting ? "Lighting scene | " : "") + role.label + " (" + role.id + ")",
                select,
            );
            if (current && !select.value)
                select.add(new Option("Keep unavailable | " + current, current, false, true));
            links.append(label);
            picks.set(role.id, select);
        }
        function changed() {
            const ids = [...picks.values()].map((p) => p.value).filter(Boolean);
            review.disabled = new Set(ids).size !== ids.length;
            say(
                review.disabled
                    ? "Choose a different entity for each role."
                    : lighting.length
                      ? "Choose only lighting scenes you have reviewed in Home Assistant. Each tap runs all the scene's actions."
                      : "Connected. Review assignments on the dial.",
                review.disabled,
            );
        }
        for (const select of picks.values()) select.onchange = changed;
        changed();
    }
    return {
        show,
        request(preview) {
            if (preview) {
                invalidate();
                if (!address.value.trim().startsWith("https://")) {
                    say("Enter an HTTPS address. No token was sent.", true);
                    return null;
                }
                const value = { origin: address.value.trim(), token: token.value };
                if (!trial) token.value = "";
                return value;
            }
            if (review.disabled) return null;
            if (disconnect) return { disconnect: true };
            const links = (roles) =>
                Object.fromEntries(
                    roles
                        .filter((r) => picks.get(r.id).value)
                        .map((r) => [r.id, { entity_id: picks.get(r.id).value }]),
                );
            const result = { switches: links(data.roles.filter((r) => !r.lighting)) };
            if (lighting.length) result.lighting_scenes = links(lighting);
            return result;
        },
        problem() {
            return "Check the HTTPS server, token and switch assignments. Saved links are unchanged.";
        },
    };
}
