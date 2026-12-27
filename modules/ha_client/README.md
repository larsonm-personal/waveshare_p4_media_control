# Home Assistant client for another remote

Use this Python package to list switches, lights and scenes, read selected entities or send one explicit command. It uses `aiohttp` and has no dependency on the puck, Webmin or Windows. Home Assistant continues to own the ESPHome outlets.

Put `ha_client` in your application's import path. From its parent directory, use Python 3.11+ and run the offline tests against a local server.

```sh
python -m pip install -r ha_client/requirements.txt
python -B -m unittest discover -s ha_client/tests
```

## Read and control an entity

Pass an authorized origin such as `https://ha.example.test:8123` and its long-lived token. The application decides which servers and entities are allowed, stores the credentials and maps roles to entity IDs. A different scheme, host or port needs a separate authorization. The client checks syntax and never follows redirects. Only supply an HTTP origin if the user has explicitly allowed sending the token in clear text.

```python
from ha_client import read_entities, set_power


async def turn_on_lamp(origin, token):
    entity = "light.reading"
    delivery = await set_power(origin, token, entity, "on")
    readings = await read_entities(origin, token, [entity])
    confirmed = readings.get(entity, {}).get("state") == "on"
    return delivery, confirmed
```

- `read_entities(origin, token)` returns a dictionary keyed by entity ID. Each value contains `label` and `state`. Pass a list of IDs to read only those entities. Missing IDs are omitted. A scene reports `ready` or `unavailable`.
- For independent status indicators, use `read_entities(origin, token, ids, allow_partial=True, request_timeout=3)`. Treat omitted IDs as unknown. This keeps successful readings when another request fails. If every request fails, the client raises `Error`. A 401 or 403 rejects the whole batch with `AccessDenied`. By default, reads are strict and the timeout is nine seconds per request.
- `set_power` accepts `on` or `off` for a switch or light. A service request returns `sent` for an accepted command or `uncertain` if the result is unclear. Use a fresh reading to confirm power before deciding whether to retry.
- `await activate_scene(origin, token, "scene.movie")` issues one request with the same delivery results. Never replay an uncertain activation. A scene has no power state to confirm.
- `read_remotes(origin, token)` lists remote candidates and infrared emitters separately from outlet enrollment.
- `await read_ir_commands(origin, token, "infrared.closet")` asks the [puck_ir adapter](../closet_ir/home_assistant/README.md) for approved names on one emitter. Look up `result["devices"]["disc"]` for that device's command names. The client checks the emitter ID and drops unrelated state changes from the [REST response](https://contributors.home-assistant.io/core/internals/rest-api/).
- `send_ir(origin, token, entity, device, command)` submits one named key. `remote.*` uses the standard named command action. `infrared.*` uses `puck_ir`. Both use the same saved origin and token.
- Catch `AccessDenied` to stop using a rejected account. Catch its base class `Error` for invalid inputs, failed reads and other refused requests.

Pass the token payload alone. It must contain 1 to 1024 ASCII letters, digits or characters from `._~-`. The [shared examples](tests/token_cases.json) also run against the PC and P4 enrollment paths. An empty form field can request reuse of a saved credential in the calling application.
