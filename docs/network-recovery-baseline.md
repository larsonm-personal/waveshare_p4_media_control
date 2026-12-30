# Network recovery before the fixes

> Historical results from the first Rust firmware study. These failures,
> timings and temporary test instructions describe that version. For
> current behavior, test commands and board checks, see
> [When the network goes away](network-recovery.md).

The puck can recover most paired devices when a server restarts on the
same address. It can miss an entire room after a longer Wi-Fi outage.
Three cases deserve attention first. Keep trying to rejoin Wi-Fi. Check
that the TV is still responding before sending a key. A [simulated TV](#a-silent-connection-and-a-delayed-tv-key)
received a buffered Up more than four seconds after the user pressed it.
Recheck which receiver answered. After an orderly close the puck displayed
[another Denon's volume](#a-different-receiver-at-the-saved-address)
without checking its model. A fresh turn still rejected that model.
Keep the existing rule that a reconnection never replays an old key,
volume step or scene command.

When a lease did return, [all four paired services](#all-six-clients-during-two-lease-interruptions)
came back together. Webmin required a new login. The two optional
observers required a fresh HEOS comparison and an explicit Cast Start.

This is a study of the live Rust firmware. It does not change its retry
policy. The intervals below come from isolated tests. The external radio and
the equipment in the room may take different amounts of time.

## What a user will see

| Connection | If it stops | When it comes back | Evidence |
| --- | --- | --- | --- |
| Wi-Fi station | Usable lease disappears. Webmin and live subscriptions close. | A short outage can heal. Once the puck has tried to connect five times without a usable lease, it can remain offline. Restarting after the router is up starts a fresh attempt sequence. | Board Rust with simulated driver events. Real radio still needed. |
| Webmin | Loss of the station ends the HTTPS session and setup authority. Losing a browser alone is a different event. | Open the address now on the dial, sign in again and reopen setup only if needed. A failed listener start left Webmin down through 15 more polls on a valid lease. | [Room network code](../rust/app/product/src/board/network.rs) and the lease exercise below. |
| Denon main zone | Webmin reports receiver unavailable and power unknown. | After an error the receiver is identified again. A clean HTTP close can leave the previous model check in force. A fresh turn does its own preflight. | [Receiver replacement](#a-different-receiver-at-the-saved-address), loopback HTTP. |
| Home Assistant | In the restart test both switches became unavailable. | The client read the changed state automatically. Credential or session failures can instead stop polling. | Actual firmware, local HTTP. Rejection and invalid replies tested separately. TLS inspected in code. |
| LG webOS | A closed control socket made the TV unavailable. A stalled input channel accepted an Up that reached the simulated TV late. | A server restart with the same key restored both sockets. Temporary key rejection stopped automatic reconnect. Refresh worked after the TV accepted the saved key again. | Actual firmware, TLS WebSocket fixture. |
| Shield / Android TV | Loss of the remote removes current app and key evidence. Cast monitoring stops as well. | Ordinary and silent disconnects recovered. It rejected a changed certificate. [Return after that rejection](#saved-tv-and-shield-identities) needs a board check. | Actual firmware, TLS fixture. |
| Cast | A failed status request drops the optional monitor. | Select Start again after the active player and app are available. | Actual firmware, TLS fixture. |
| HEOS | A disconnect reports `UNAVAILABLE`. Silence can leave an old `PLAYING` event visible. Denon recording continues. | Refresh did not reconnect. Finish or discard the recording and start a new comparison. No new pairing is required. | Actual firmware, TCP fixture. |

HEOS and Cast are optional diagnostic observers. Losing either one should
never make the main room unusable. The HEOS client in this table is
[on the puck](../rust/clients/players/src/heos.rs). The optional Python
tool in [the HEOS folder](../modules/heos/) is a separate experiment.

## Six independent server failures

The [restart check](../tests/standalone/check_recovery.mjs) and
[Shield check](../tests/standalone/check_shield.mjs) use the live P4 image,
virtual flash and local peers. [The fault helper](../tests/standalone/outage.mjs)
closes the listener and all accepted sockets, then reopens the same port.
All credentials are temporary. No application data is translated in the
network bridge. The guest sees the connection close. This does not cover
every TCP failure mode.

- **HEOS.** After the first progress report, stop only port 1255. The
  observation became unavailable. Nine seconds after restoring service
  there were zero new HEOS connections. The receiver sample count grew.
  Refresh and another 1.5 seconds left it unavailable. A new comparison
  received the expected progress event. The [driver](../rust/app/equipment/src/drivers/players.rs)
  opens on subscription and allows five seconds to match a player.
  A match is enough for an `UNKNOWN` report. It removes its client on an error. An empty client returns a zero
  period, which [parks the worker](../rust/app/product/src/board/equipment/mod.rs).
  The [recorder](../rust/app/product/src/board/capture.rs) issues the
  subscription with the first sample of a recording. It has a separate
  link outside the ordinary equipment list. Refresh does not resubscribe it.
  After a valid event the stream has no application deadline for another
  event. Silence on a paused player is also legitimate.
- **Denon, TV and Home Assistant.** Pause both TV streams for 24 seconds.
  Webmin still showed the TV model and no new control session appeared.
  [webOS](../rust/clients/players/src/webos.rs) sends pings about every
  ten seconds. The [socket adapter](../rust/clients/players/src/sdk.rs)
  consumes pong frames without exposing a last-reply time. A successful
  local write is weak evidence that the peer is still responsive.
  Then stop all three servers for nine seconds. All showed an error or
  unavailable state. Change the fixture volume from -45 to -49 dB and
  a switch from off to on. Restart all three. Read-only state requests
  showed both new values, the TV model, a resumed LG session and a new
  input stream. No manual refresh, new TV approval, receiver write,
  Home Assistant write or TV key was needed.
- **Cast.** Interrupt port 8009 after a real playback response. The
  monitor became inactive and its old playback report disappeared.
  Restoring the server did not create a new connection in five seconds.
  Start produced a new report. [Route validation](../rust/app/product/src/board/observations.rs)
  also stops playback observation on an input, scene or app change.
  That protects against showing a different program after reconnect.
- **Shield.** Interrupt port 6466 while monitoring Cast. Wait 5.5 seconds,
  restore service and check for a new paired handshake, heartbeat and
  current app. A single fresh press produced one key. The fixture then
  withheld further messages on an open socket. A new greeting was observed
  without another key. The [client](../rust/clients/players/src/android.rs)
  closes after 30 seconds without an inbound message.

### HEOS startup, stale progress and a changed player

In the [HEOS startup checks](../tests/standalone/check_heos.mjs) one
Denon kept reporting its zone at the saved address. Only the service
on port 1255 changed. Read the last HEOS event together with the event
time. A connected socket is insufficient evidence of a live player.

| What the local service did | What Webmin showed |
| --- | --- |
| Started listening after the comparison had already failed | `UNAVAILABLE`. In nine seconds **after service returned**, the fixture accepted zero new connections. |
| Accepted TCP but never answered the player list | `UNAVAILABLE` after the initial discovery wait. |
| Listed players at other addresses | `NO_MATCH`. The puck asked only for the player list. |
| Listed one matching address, then ignored the state and media requests | `UNKNOWN` after 12 seconds, with no position. The five-second discovery timer no longer applied. |
| Reported playback at 500 ms into a 10,240 ms item, then went silent for 24 seconds | The last event still said `PLAYING` at 500 ms. There were no new connections. The Denon sample count grew. |
| Closed in the middle of the next progress message | `UNAVAILABLE`. A new comparison discarded the partial frame, selected player 72 in place of -21 at the same address and showed the new paused position of 8,200 ms. |

[Player selection](../rust/libs/player-wire/src/heos.rs) changes from
discovering to unknown as soon as it finds one matching address.
[Polling](../rust/app/equipment/src/drivers/players.rs) can return the
same player data again on an empty read. [Recording](../rust/app/product/src/board/capture.rs)
keeps the original change time for an identical event, so that event
describes what was last seen. It cannot establish present playback.
A successful repeat of the same reading should count as evidence of
liveness only if it came from the network. A periodic read-only status
request with a bounded wait would distinguish a legitimately paused
player from an unresponsive server. Never advance a position by guessing
across a gap. All six captures kept their receiver data and excluded the
fixture's track title. No receiver writes were needed.

### A silent connection and a delayed TV key

[The silence test](../tests/standalone/silence.mjs) kept the network
and saved identities unchanged. After a successful poll the Denon and
Home Assistant servers accepted requests but stopped answering them.
We waited 16 guest seconds from the first pair of unanswered reads.

| Service | During the interruption | When responses resumed |
| --- | --- | --- |
| Denon | Four zone reads. Webmin reported receiver unavailable and power unknown. | A new -43 dB reading appeared automatically. |
| Home Assistant | Two attempts on the first switch. Its previous state was no longer available. | The new switch state appeared automatically. |
| HEOS | The independently paused player legitimately sent no new event. Its last progress was 500 ms. | An event at 1,300 ms appeared in the same recording. No restart was needed for simple silence. |
| Cast | In a [separate run](../tests/standalone/check_shield.mjs) the receiver accepted a status request without answering. The monitor stopped and its old playback disappeared. | Start restored playback. No Shield key was sent. |

We also paused the two LG WebSockets separately, allowing the other
channel to keep working. After 24 seconds on each channel the TV model
was still visible and the server had seen no new control or input
connection. With the input channel paused, we submitted **one Up**
through Webmin. It returned HTTP 200. The TV fixture saw zero keys over
the next 4.5 guest seconds. It saw exactly one Up after it resumed
reading. There were no Denon or switch writes or new TV approvals.

This is a delayed delivery on the original connection. It is possible
even if the client never replays a command. HTTP 200 means the puck
accepted the request. It does not confirm the TV acted. The experiment
paused the receiving application. TCP could still buffer bytes. It
does not establish how a particular TV behaves during standby or a
link failure.

The [driver](../rust/app/equipment/src/drivers/players.rs) checks the
request deadline and cancellation before sending.
[The client](../rust/clients/players/src/webos.rs) checks the last
reported power state and the open input socket. Sending a complete frame
is enough for a submitted result. Neither check establishes that the TV
is still reading. Track recent inbound evidence **on the input channel**
before submitting a key. Control traffic alone is insufficient. If a
frame is already in flight, mark delivery uncertain and let the user
decide whether to act again. Closing a connection cannot guarantee
withdrawal of bytes already delivered to its peer.

### A working Home Assistant server with one failing switch

[The response check](../tests/standalone/switch_replies.mjs) kept the
server listening and changed the states of two switches. Only the first
returned errors. After its first failed read we waited 11 guest seconds
and queried Webmin. We counted requests on the server, independently of
the display. The numbers describe this run.

| First switch response | Failed reads | Reads of healthy second switch | Webmin during the fault | When normal replies returned |
| --- | ---: | ---: | --- | --- |
| HTTP 429 or 503 | 2 each | 0 | Both unavailable | Both recovered automatically |
| HTTP 200 with an HTML maintenance page | 2 | 0 | Both unavailable | Both recovered automatically |
| HTTP 404 | 5 | 5 | First unavailable, second showed its changed state | Both recovered automatically |
| HTTP 401 or 403 | 1 each | 0 | Account marked stale | No automatic reads over the next 10.5 s. Refresh recovered both |

A retryable error ends the [pass](../rust/app/equipment/src/drivers/assistant.rs)
at the failing switch. Repeating the same failure early in the list
can starve every later switch. Treat the missing second reading as
unknown. Its server may be healthy. A 404 lets the pass continue. The
next pass visits the missing switch again. A rejected session stops
the timer. The test reinstated the original token at the fixture. If
access is still revoked, Refresh cannot repair it.

Denon showed six successive volume changes and LG remained available.
No writes, TV keys or additional approvals were observed. This exercise
used local HTTP. It did not change the URL, DNS, trust store or clock.

The [setup test](../tests/standalone/check_assistant.mjs) also failed a
read of the *list* of entities during link preview. After a 503 the
account was still unassigned. Retrying with the same setup window worked
without another token entry. Closing setup during a subsequent assignment
made its ticket unusable (HTTP 409). Restoring service could not apply that
late answer. A fresh setup and discovery worked. These results held before
and after moving enrollment requests into the equipment library.

### Retry policies in the code

These intervals start after the particular attempt or observation.
A blocking read, a queued action or a new subscription can change the
time a user waits. Actual recovery also depends on the server.

| Owner | Ordinary behavior | Failure and exception |
| --- | --- | --- |
| [Receiver](../rust/app/equipment/src/receiver.rs) | Normally polls every 2 s. It can refresh diagnostics sooner after a zone-only result. | A missing reading schedules another poll after 4 s. [A failed reused connection](../rust/clients/denon/src/lib.rs) allows a fresh identification and read. A failed write is uncertain. |
| [HA driver](../rust/app/equipment/src/drivers/assistant.rs) | Next pass 2.5 s after a complete pass. | Waits 8 s after a retryable read. A failed early entity can postpone later ones. Timeouts, truncated responses, HTTP 408, 429 and 5xx are retryable. Session rejection such as 401/403 stops the normal timer. HTTP 404 is scoped to the entity. See [response policy](../rust/libs/home-observer/src/lib.rs) and [transport mapping](../rust/clients/assistant/src/reading.rs). |
| [LG driver](../rust/app/equipment/src/drivers/players.rs) | Reopens a lost input connection separately while the TV is on. | A failed active poll waits 3 s. A failed connection waits 5 s. Explicit registration rejection stops automatic attempts. |
| [Android TV driver](../rust/app/equipment/src/drivers/players.rs) | Checks the live session frequently. | Reopens on a poll after a 3.5 s delay. The saved client identity and server pin still apply. |
| [Cast and HEOS drivers](../rust/app/equipment/src/drivers/players.rs) | While active, Cast reads every 2 s and HEOS polls its event stream every 100 ms. | Each can park until explicitly started again. HEOS also stops when the player list has no matching host. |

A request can disappear after the server has applied it. The
[receiver checks](../tests/standalone/check_receiver.mjs) distinguish
a lost reply from a rejected command. [HTTP](../rust/clients/transport/src/http.rs)
discards failed sessions. On a changed subscription the
[queue](../rust/app/equipment/src/queue.rs) drops queued work and rejects
old completions. A reconnect cannot undo an already transmitted command.
Deliberate retries of a desired outlet state are a separate decision in
[scene policy](../rust/app/policy/src/scene/retry.rs). They must still
use fresh evidence, the right binding and the original deadline.

## Losing the Wi-Fi lease

There are three different tests here. A server restart leaves the puck's
lease alone. A lost lease ends every session. A radio outage must first
get through the association and DHCP process before clients can recover.

### Radio and lease acquisition

[The board radio](../rust/app/product/src/board/wireless.rs) starts
with saved credentials. A [scheduler](../rust/app/policy/src/network/association.rs)
decides when to observe the station or join. It supplies the room's next
wake time. [Lease validation](../rust/app/policy/src/network.rs) is shared
by Webmin and equipment setup. The [SDK adapter](../rust/bridge/station.c)
subscribes to station disconnects. A callback sets a flag and wakes the
room. The next check can run early. Otherwise the room reads station
state about every two seconds. It accepts a usable lease on the configured
network, clears the retry counter and publishes signal strength.

The limit is on calls made by the application. A disconnect schedules
another attempt. An immediate call error sets a three-second retry time.
The next poll might be later. After five calls without a valid lease the
counter stops new calls. A successful return from the API clears the
pending retry even if no usable IPv4 lease follows. A subsequent disconnect
will rearm it only within that budget. No timer handles a join that stalls
without a disconnect. A failure to initialize the driver also leaves the
poller inactive.

The board uses [esp-extconn 0.3.3](https://components.espressif.com/components/espressif/esp-extconn/versions/0.3.3/readme)
with the ESP-IDF Wi-Fi interface. Espressif documents a single association
attempt by default in [the 6.1 Wi-Fi API](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32/api-reference/network/esp_wifi.html)
and describes [application handling of disconnects](https://docs.espressif.com/projects/esp-idf/en/v6.1/esp32/api-guides/wifi-driver/overview.html).
The adapter initializes the station configuration to zero and supplies
the credentials. Exact external-radio behavior and event ordering still
need board verification.

The original host harness compiled the board's Rust startup and poll code
with fake settings, station observations, driver calls and wake notifications.
The [checked-in traces](../rust/app/policy/src/network/tests.rs) now call the
same scheduler as the board. All seven original traces agree on every join
time, change of state and final status. The driver supplies the next lease
when available. Poll every 100 ms for ten simulated minutes. For ordinary failures request
a disconnect callback 500 ms after an accepted join. These are synthetic
inputs to make the branch behavior reproducible. They are not assumptions
about how long a physical association takes.

| Driver scenario | Attempt times in seconds from boot | End state |
| --- | --- | --- |
| Router available at boot | 2 | Online |
| Router up after 7 s | 2, 4.5, 7 | Online |
| Router up after 60 s | 2, 4.5, 7, 9.5, 12 | Still offline at 600 s |
| API immediately returns an error until 60 s | 2, 6, 10, 14, 18 | Still offline at 600 s |
| API accepts, no address and no callback | 2 | Still offline at 600 s |
| Connected at boot, outage from 6 to 66 s | 2, 8, 10.5, 13, 15.5, 18 | Still offline at 600 s |
| Two short outages starting at 6 and 26 s | 2, 8, 10.5, 28, 30.5 | Both recovered |

A further test interrupted the connection for four seconds six times,
starting at 6 s and then every 20 s. It recovered six times, last at
112.5 s, after 13 total joins including startup. The budget applies to
consecutive unsuccessful attempts. The test reports prolonged outages
without requiring them to stay broken.

### What the room does when a lease changes

[The room](../rust/app/product/src/board/network.rs) compares interface,
SSID, address and mask. A bars-only change updates the display. A lease
change retires the request queue before joining the server task, closes
setup, cancels pending pairing, discards the recording and returns control
to the dial. On loss it takes workers offline. With an accepted lease it
[rebinds subscriptions](../rust/app/product/src/board/equipment/links.rs)
and starts Webmin. A failed Webmin start returns no server. A subsequent
poll with an identical lease just updates signal strength and does not
retry the listener.

The [request queue](../rust/app/webmin/src/inbox.rs) closes before
the server joins the HTTPS task. In the [host check](../rust/app/webmin/tests/inbox.rs)
a handler waiting for an unprocessed edit received a 503 result before
the simulated server finished shutting down. A new listener saw no
old edit. This covers the internal reply path. If Wi-Fi is already
down, the browser might never receive the status.

A separate, temporary ESP-EMU image exercised this physical-board handler
twice. It substituted a six-second absence and the original station for
the radio observations, leaving the guest TCP stack running. Each cycle
started during a HEOS comparison with setup unlocked. The second also
held an outstanding receiver poll until the lease was lost. After both
returns the old Webmin session got HTTP 401, setup was locked, the
recording was gone, new Denon and Home Assistant values arrived and
webOS resumed without a new approval. No device writes were observed.
The injection code is outside the product. This is evidence about
application cleanup and rebind. Actual Wi-Fi and DHCP were simulated.

### All six clients during two lease interruptions

A separate run kept the four paired services, a HEOS recording and a
Cast monitor active together. The temporary image called the same
[lease-change handler](../rust/app/product/src/board/network.rs).
Four seconds after starting a comparison, it substituted an empty
station for six seconds, then restored the original station.
The loopback servers stayed up. This isolates the controller's reaction
to losing an address from the servers' reaction to a broken socket.

| Check | First return | Second return |
| --- | --- | --- |
| Denon and Home Assistant | -48 dB and switch on | -49 dB and switch off |
| Shield app and new remote connections | `org.new`, one | `org.app`, one |
| LG session | One resumption | One resumption |
| Webmin and setup | Previous cookie 401, setup closed | Previous cookie 401, setup closed |
| HEOS comparison | Recording discarded | Recording discarded |
| Cast | Inactive, old playback cleared | Inactive, old playback cleared |

We changed the app name and readings on the servers during each
outage. The puck received them on reconnect. No new approval was needed. In the 5.3 seconds after all
four live clients returned, neither optional service opened another
connection. Start restored Cast playback. Starting another comparison
subscribed to HEOS again. A fresh Shield Up after the second interruption
delivered one key. The old press never repeated. The receiver, TV and
switch fixtures recorded no writes.

### Changing the lease without going offline

Two runs exercised the handler without an intervening disconnect.
One used Denon, LG, HEOS and Home Assistant through a forced listener
failure. The other repeated the first four changes with Shield and Cast
also active. The fixture supplied new station observations to the room.
The transport and the browser's TCP destination did not move. The browser
sent the host and origin for the indicated address.

| Change within a boot | Result |
| --- | --- |
| Signal strength alone | Same listener and login. Setup, the HEOS comparison and Cast continued. |
| Puck from `192.0.2.2` to `.3` on /24 | Old host rejected with HTTP 403. Old session at the new host rejected with 401. Setup closed and both observers stopped. A fresh login showed changed Denon and HA values, a new Shield app and a resumed TV. |
| Mask from /24 to /29, still on `.3` | All four addresses fell outside the local network in the combined run. Denon, Shield, Home Assistant and LG showed disconnected, readings were empty, and both observers stopped again. |
| Back to /24, still on `.3` | All four came back with new evidence. The two observers stayed off until explicitly started. |
| Puck to `.4`, fail one [Webmin start](../rust/app/product/src/board/inbox.rs) | No second attempt during 15 consecutive polls two seconds apart. The listener stayed down. Changing back to `.2` restarted it. |

In the combined run, we restarted the two observers after the address
change and again after the original mask was restored. Each new monitor
produced fresh data. We issued one Shield Up before the changes and
one after. Each arrived once. There were no additional commands or
new TV approvals. The separate listener failure test used no controls.
The injected error returned before the listener was allocated. The test covers how the room
responds to a startup error. A real port conflict, a server task dying
later, DHCP routing and physical Wi-Fi roaming remain separate cases.

### New addresses

- **Puck address changes.** In a cold boot test the same saved flash was
  loaded under a different IPv4 subnet. The firmware excluded the three
  old local addresses. With a new puck IP on the original subnet, all
  three returned. Use the address shown on the dial. The test did not
  exercise a live change of DHCP server.
- **Equipment address changes.** [Saved equipment](../rust/app/profiles/src/subscription.rs)
  uses an explicit local address. A device moving to another IP is
  different from a restart at the saved address. Use discovery and approved replacement.
  The puck does not scan for a substitute on reconnect. A DHCP reservation
  is useful for local gear. The TV and Shield check saved identities.
  A Denon model match alone does not uniquely identify a receiver.
- **Home Assistant.** [A saved plaintext origin](../rust/app/product/src/board/assistant.rs)
  must still be local. Local subnet membership cannot identify a server.
  [Account requests](../rust/clients/transport/src/http/idf.rs) carry a
  bearer token. With approved plain HTTP, reusing the address for a
  different host risks sending that token to it. This follows from
  the code. No account was used to test a reassigned HA address. Prefer
  HTTPS with a verified hostname. A different DNS answer, replacement certificate, incorrect
  clock and real token rotation still need qualification. The separate
  response test covers temporary denials and a maintenance page.
- **Different Wi-Fi or password.** The board requests the configured
  network. Correct the saved settings if credentials change. Discovery
  does not grant access to a different room.

### A different receiver at the saved address

The [replacement check](../tests/standalone/check_identity.mjs) uses
three independent loopback servers. The guest still sees one IPv4
address and port. The first receiver identified itself as AVR-X3900H,
the second as AVR-X2800H and the third as another AVR-X3900H.
The fixtures count identity, zone and write requests separately.

| Change | Observed result |
| --- | --- |
| Make the second receiver reachable before breaking an open connection | The puck asked for the model, read zero zones from the replacement and showed unavailable. Restoring the original receiver restored its new volume. |
| Leave a visible gap before the second receiver appears | Again the model check prevented zone reads. The third receiver, advertising the expected model, supplied -52 dB. |
| Finish an ordinary response with `Connection: close` at -53 dB. Let the second receiver answer subsequent connections. | In 8.5 seconds one run counted **eight zone reads, zero model checks** and Webmin showed -61 dB, the other model's level. |
| Turn the simulated dial down once while -61 dB is visible | The volume preflight requested the model. No change reached the different receiver. Restoring the matching one caused no delayed write. |
| Turn down again with the third receiver at -53 dB | Exactly one request reached the second unit of the saved model. It changed to -53.5 dB. |

[The receiver client](../rust/clients/denon/src/lib.rs) remembers that
it identified the model. A failed read clears that flag. The
[ESP-IDF HTTP adapter](../rust/clients/transport/src/http/idf.rs)
also discards a nonpersistent connection after a *successful* response.
That path leaves the flag set. The next read can open a different
connection without repeating identification. A guarded volume change
starts with a reset and a fresh preflight, explaining the different
result. This check does not prove continuity through a change of host
in the middle of a command.

Treat readings after a reconnect as unverified until the receiver has
been checked again. Account for receivers that close after *every*
reply. A device might never support a single persistent connection for
both checks. Separately, an address and model cannot distinguish two
units of the same model. Reserve the intended address in DHCP. Check
which receivers offer a stable unit identifier, require explicit approval
for a changed unit, and show the limitation where only the model is
available. The experiment did not rely on any real equipment or accounts.

### Saved TV and Shield identities

The [LG test](../tests/standalone/check_identity.mjs) separated two cases.

- When the original TV rejected its saved registration key, Webmin said
  `Pair the TV again.` The fixture then accepted that key. There were no
  automatic connections in the next 12 seconds. Webmin Refresh brought
  back the original TV with no new approval. A permanently revoked key
  still requires deliberate pairing.
- A different TLS certificate at the same address produced a failed
  handshake. The new server received no control WebSocket, registration,
  approval or key. Booting from the same saved flash with the original
  TV restored that pairing. Trying to restore the original in the same
  session hit an assertion in the host `tcpip` WebAssembly relay. The
  test therefore uses a fresh emulator boot at that point. Live return
  **after a certificate mismatch** remains unverified. Ordinary restarts
  with the same certificate recovered in the original boot.

The [Shield test](../tests/standalone/check_shield.mjs) replaced only
the remote server certificate. The handshake failed. There was no new
heartbeat or key. In a separate run the original certificate worked
again in the same boot and a new press delivered one key. A repeat
hit the same host relay assertion after rejection. The repeatable
check restores the original server after an ordinary failure, verifies
a fresh press and a silent connection, then ends at the refused
handshake. Confirm return from a certificate mismatch on the board.

The [identity check](../rust/clients/players/src/sdk/identity.rs) compares
the saved leaf fingerprint when establishing a paired connection.
[Cast](../rust/clients/players/src/cast.rs) is a separate read-only
monitor. A Shield pairing does not establish the identity of every
service reachable at that address.

## Webmin and the PC viewers

### Browser connected to the puck

[Webmin](../modules/local_admin/room/room.js) has two polling loops.
When a fetch fails, the state page reports that it is waiting and tries
again in four seconds. The [dial](../modules/local_admin/room/dial_feed.js)
drops its cached validator and retries after 1.5 seconds. These delays
start **after the fetch fails**. Neither loop sets its own network
deadline. A stalled fetch can wait on the browser. Hiding the tab cancels
the reads. Returning to it starts a fresh state request. A failed
[input](../modules/local_admin/room/live.js) asks for state, without
repeating the key.

At the same URL a 401 on an active dashboard read causes a reload and
a new sign-in. A rejected setup password stays on the current page.
No polling rule discovers a new puck address. If the IP has moved, use
the address on the dial. [The browser test](../modules/local_admin/tests/check_feed.mjs)
uses a controlled clock to check a failed read, a retry without a validator,
a cancelled read and a late response from before a reboot. It does not
measure browser or OS network timeouts.

### Optional desktop tools

The PC viewers have different owners and lifetimes. These findings are
from code review. The restart exercise above runs the puck clients.

| Desktop mode | What to expect after an interruption |
| --- | --- |
| [Denon monitor](../rust/desktop/src/device/monitor.rs) | A lost sample clears the old zone. [Polling](../rust/app/monitor/src/poll.rs) resumes after five seconds. A closed external player pipe can leave Denon working. |
| [HA observer](../rust/desktop/src/observation.rs) | [Per-entity timers](../rust/libs/home-observer/src/lib.rs) wait two then four seconds. Three transient failures stop that entity until Retry reads. A permanent entity failure stays stopped. A session failure halts all sources. Fix access and reopen the observer. |
| [HEOS viewer](../desktop/players/heos_view.py) | One connection. The [Python reader](../modules/heos/heos_status.py) refreshes after two quiet seconds and checks the player identity. A terminal error ends the feed. Reopen it. |
| [LG viewer](../desktop/players/tv_view.py) | Three connection attempts over the entire window lifetime. A timeout or connection error can lead to another attempt after two seconds. Reopen after exhaustion. |
| [Shield remote](../desktop/players/shield_remote.py) | The [session callback](../modules/android_tv/android_tv.py) disconnects on the first loss. Restart the viewer with its saved pairing. |
| [Cast](../desktop/players/cast_view.py) and [Panasonic disc](../modules/panasonic_bluray/disc_status.py) | Three consecutive failures end the reader. A success resets the counter. In [Room Watch](../desktop/players/room_watch.py) a stopped reader waits for a new selection. The puck's disc remote sends IR through HA. This PC status reader is a separate path. |

## Repeating the checks

From the repository root, run the station traces on a host with Rust.
They use a simulated clock, no wall-clock sleeps and no network access.
The trace columns give the join times and observed lease changes in
milliseconds, then the online status at 600 seconds.

~~~powershell
cargo test --manifest-path rust/Cargo.toml --locked -p puck-policy --lib network:: -- --nocapture --test-threads=1
~~~

For the firmware cases, use the ESP-IDF Python environment, an existing
live emulator build and the configured emulator directory.

~~~powershell
python -B -m desktop.firmware.tests.standalone $env:ESP_EMU_DIR .\hardware\build-live\board-merged.bin --outages
~~~

This exercises restarts, start order, changed responders, switch failures,
silent connections and boot-time address changes. It uses temporary flash
and loopback equipment. The receiver check tries a downward step on the
substitute if its reading becomes visible, then a fresh step on a matching
model. The Shield check includes deliberate key presses. The last LG case
sends one synthetic Up to a stalled input socket. Tests count unintended
writes and report the current failure modes so fixes can improve them.

The live lease changes and listener failure used temporary builds outside
this command. Only the observations returned to the controller and the
single listener startup were substituted. The emulator's TCP interface
stayed up throughout. Both unmodified firmware profiles linked after the
experiments. No injected station code is in the product.

The browser timer check runs with
`node modules/local_admin/tests/check_feed.mjs` from the repository root.

## Suggested order

1. Continue station retries with an upper bound on delay. Distinguish
   waiting for an address from a failed join, bound both waits and avoid
   retrying an intentional shutdown. Retry a failed listener independently.
2. For LG, track positive evidence on each channel. Mark an unresponsive
   one stale before offering a key. Repeat the check immediately before submission.
   Reconnect with the saved identity.
   A send error never justifies replaying an uncertain key.
3. On a successful nonpersistent HTTP response, retire the Denon
   identification associated with that connection. Verify the model
   before publishing fresh data and investigate unit identity. Keep the
   independent command check.
4. For HEOS, allow a small number of fresh subscriptions within the same
   active recording. Rediscover by host and read current state. Mark gaps
   and stop at the existing deadline, ownership change or cancellation.
5. Keep Cast opt-in. On HA, preserve the difference between a session
   rejection and a failed read. Do not let one entity monopolize the
   polling budget or turn a 429 into a burst of requests.
6. Test each recovery on a physical puck and verify the
   [follow-up cases](backlog.md#network-recovery), including DHCP delay,
   credential rejection, changed addresses and a stalled peer while the
   user is controlling another device.
