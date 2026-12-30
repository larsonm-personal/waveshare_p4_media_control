# Enrolling a Home Assistant account

[Try it on the signed simulator](../../desktop/firmware/README.md#enroll-home-assistant). The P4 talks HTTPS to a [loopback fixture](../../rust/app/product/src/trial/assistant/peer.rs). Only the test server is reachable. Never put a household credential in the simulator. Its flash, test certificates and keys are inspectable.

## Ownership

- Home Assistant keeps the existing [ESPHome integration](https://www.home-assistant.io/integrations/esphome/) and outlet keys. A puck needs access to the HA server. The outlets need no changes.
- The room defines logical switches and named groups. A [scene](../../docs/switch-subscenes.md#switch-definitions-and-worker-behavior) uses those groups in `before` and `after_route`. A [standalone accessory](../../docs/button-actions.md#bind-a-lamp) needs no group. A role can also appear in many groups. Its order, label and use in a scene never determine its physical outlet.
- The device keeps the server origin, sealed token and explicit role-to-entity map in one private NVS record. The [resolver](../../rust/app/profiles/src/devices.rs) is shared with Windows. A role without a binding stays unlinked. An old ID absent from the room is ignored. Reassign roles explicitly after repurposing an ID.
- The saved links supply status in the signed simulator's Switches menu. [Test HA links](../../desktop/firmware/README.md#run-scenes-with-the-saved-ha-links) opts the current room into HTTPS actions against the test server until reboot. No account or binding enables live writes. Webmin login and Home Assistant authorization are separate.

## Shared account settings

Webmin and the [USB files](../../rust/app/profiles/src/account.rs) read the same [account](../../rust/app/profiles/src/account.rs). Both verify the server and new assignments before submitting the same proposal to the dial. Only **Apply** updates `ha_cfg/account_v1`. The stored JSON contains `origin`, assigned `switches`, optional `lighting_scenes` and the device-encrypted `sealed` credential. The portable wheel files contain no account data.

| USB file | Purpose |
| --- | --- |
| `home_assistant.jsonc` | Current HTTPS origin and one `entity_id` per active room role. Blank IDs are unlinked. Anyone with drive access can see the server and assignments. |
| `home_assistant.template.jsonc` | Read-only starter with the current role names and blank values. Copy it to the live filename and fill in the [fields](../../docs/examples/home_assistant.example.jsonc). Leaving all fields blank requests **Forget** on eject. |
| `home_assistant_token_entry.json` | [Blank form](home_assistant_token_entry.template.json) for a new or replacement token. Keep `version` at 1. A blank token can reuse the saved credential only on its approved origin. HTTP also needs the original Wi-Fi name and subnet. |

Save the account files together and eject. Edit room roles or Wi-Fi in a separate drive session. The [entry helper](../../rust/app/profiles/src/lib.rs) restores both credential forms before validation and clears interrupted edits before sharing the drive again. No readback includes the token or its encrypted value. As with [Wi-Fi](../wifi_settings/README.md), the entered text is visible on the volume until eject. Rewriting a file cannot guarantee erasure of old flash sectors or backups on the PC.

## Webmin enrollment

Only a signed-in Webmin client during a locally opened LAN administration window can use these endpoints. Live screen sharing closes editing. The browser [form](../local_admin/web/ha_editor.js) keeps the token out of the JSON editor.

| Request | Effect |
| --- | --- |
| `GET /api/ha` | Show the current origin, role IDs, labels and assignments. Never return the token or sealed record. |
| `GET /api/ha-check` | Use the saved account to read `GET /api/states/<entity_id>` once per linked switch or light. Return states by role ID. Skip unlinked roles and lighting scenes. Leave the draft, approval grant and scene feedback untouched. |
| `POST /api/preview/ha` | Check an HTTPS origin and long-lived token. An empty token reuses a saved credential only for the same origin. Send a bearer-authenticated [GET to /api/states](https://contributors.home-assistant.io/core/internals/rest-api/) and return names, IDs and states for switches, lights and scenes. A failed lookup invalidates the candidate. |
| `POST /api/ha` | Stage `switches` and optional `lighting_scenes` maps for that lookup or `{"disconnect":true}`. Validate active roles, domains, unique IDs and availability. Unassigned roles are omitted. Consume the single edit grant. |
| Local Apply or Forget | Commit the reviewed proposal after HTTPS closes. Cancel, timeout or restart before approval preserves the previous record. Forget removes this puck's local record. Revoke the token in HA separately. |

The [HTTPS client](../../rust/clients/assistant/src/lib.rs) uses ESP-IDF certificate verification and does not follow redirects. The response is limited to 2 MiB and 128 switches, lights and scenes combined. The [token payload](../../rust/app/profiles/src/account.rs) must contain 1 to 1024 ASCII letters, digits or characters from `._~-`. Webmin and USB validate the entire entry after removing an optional `plain:` prefix. The [same test cases](../ha_client/tests/token_cases.json) run on the PC and emulated P4. An unavailable entity can stay assigned to its existing role on the same server. New switch and light choices need an observed On or Off. Protected roles require `switch.*`. A `light.*` entity uses the light service for explicit power changes. Discovery reads the account's states once and retains only the filtered choices for enrollment. A read proves neither write permission nor the physical load.

## Lighting presets

[Lighting roles](../../docs/button-actions.md#bind-a-lighting-scene) use a separate map, for example `"lighting_scenes": {"movie_lights": {"entity_id": "scene.movie_lights"}}` in `home_assistant.jsonc`. Only link a preset whose effects you have reviewed. An entity reporting a timestamp or `unknown` can be selected. New links to an unavailable entity are rejected.

The [button controller](../../rust/app/room/src/outlets.rs) requests one `POST /api/services/scene/turn_on` with that entity ID on a separate connection. A missing response is uncertain. No replay, power read, inferred Off or outlet guard confirmation follows. The P4 trial uses the loopback server and the live PC adapter uses the configured account.

## From the saved account to a scene

The [signed trial](../../rust/app/product/src/trial/assistant.rs) loads the approved origin, sealed credential and role map together and accepts only its fixed loopback origin. The [ESP-IDF switch client](../../rust/app/equipment/src/drivers/assistant.rs) checks membership in that map before unsealing the credential for a request. It reuses one TLS connection to that origin. A failed exchange closes the connection and hands the outcome to the [switch adapter](../../rust/desktop/src/device/assistant.rs).

Each request addresses one assigned switch or light. A successful service call and a lost reply both require a fresh `GET /api/states/<entity_id>` before the scene proceeds. If either the lighting or switch service rejects authorization, the dial stops both, clears the readings and ignores late replies. Reopen Home Assistant setup after restart to replace the token. Readings from discovery, **Check saved links** and the ordinary switch model cannot satisfy the power guard.

On the emulated P4, a fresh TLS handshake per request took about 1.25 s. This caused repeated shutdown delays as one observation expired during the other outlet's recheck. Reusing the connection allowed both rechecks within the original five-second sample lifetime. Test physical timing with actual server certificates and network latency.

## Physical deployment still pending

Use a dedicated [local-access-only user](https://www.home-assistant.io/docs/configuration/user-configuration/) without administrator rights. Sign in as that user and create a [long-lived access token](https://contributors.home-assistant.io/core/internals/auth-api/#long-lived-access-tokens) under **Profile > Security**. A normal user's token can control other entities under [HA's standard permissions](https://contributors.home-assistant.io/core/internals/permissions/). The assignment list limits the puck's intended targets. It cannot restrict a stolen token on HA.

The live board uses the system certificate bundle. Verify DNS, trusted
network time, the installed certificate chain and protected NVS on the
actual board. The [sealing helper](../../rust/app/profiles/src/lib.rs)
uses an independent key namespace for HA. It requires protected NVS on
hardware. Never install simulator credentials or trust roots on a puck.

HTTPS tokens are bound to their origin. If you explicitly allow plain
HTTP in the live room, the approved SSID, subnet and mask must also
match to unlock the token. Enter a new token once for a previous HTTP
account. This cannot protect the token from a different responder on the
same network. Prefer a verified HTTPS hostname. See [recovery and
clock setup](../../docs/network-recovery.md#home-assistant-access).

Keep live switch control a separate opt-in step. Resolve links by role, request explicit on/off through the existing switch adapter and use fresh state reads for confirmation. Never feed enrollment snapshots into a receiver guard. See [HA-02 in the backlog](../../docs/backlog.md).
