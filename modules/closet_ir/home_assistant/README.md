# Named IR commands for Home Assistant emitters

The [Home Assistant infrared integration](https://www.home-assistant.io/integrations/infrared/) exposes an ESPHome transmitter as an `infrared.*` emitter. This optional [adapter](custom_components/puck_ir/__init__.py) uses the puck's existing Home Assistant login and a file of approved keys on Home Assistant.

- `puck_ir.list_commands` checks the account's [control permission](https://contributors.home-assistant.io/core/internals/permissions/) for one emitter. This [response-only action](https://contributors.home-assistant.io/core/integrations/actions/#return-response-data) returns device and command names, the Home Assistant version and whether the emitter is unavailable. It sends no IR and keeps waveforms on Home Assistant.
- `puck_ir.send_command` takes an emitter ID, device name and command name. It checks that Home Assistant still lists the emitter and has a state for it after checking permission. A missing or unavailable emitter stops the command. Try a fresh press after recovery. A successful send still needs an independent check of the result.

If your hub already supports [remote.send_command](https://www.home-assistant.io/integrations/broadlink/#sending-commands) with named keys, skip this adapter. Select that `remote.*` entity in [Remote layouts](../../../docs/full-remotes.md#control-method).

## Install an ESPHome emitter

1. Pair the existing ESPHome node in Home Assistant and find its infrared **emitter** entity ID. Confirm which physical puck it represents. A receiver reports captures and cannot transmit. The Athom configuration in this repo already declares an emitter.
2. Use [observed trials](../README.md#test-one-saved-button-and-keep-the-result) from one node. Run the following example from the repo root, substituting your own successful trial IDs.

   ```powershell
   python -B -m modules.closet_ir.ir_pack 12 15 --home-assistant modules/closet_ir/closet.local.json
   ```

   The export uses the same checks as a private manual pack. A changed frame or an unconfirmed trial fails the export. A command named `disc.play` becomes device `disc` and key `play`. Keep these files private.

   Each export replaces the complete selection. Use a separate path from the command library or room settings. The exporter checks the format of an existing destination and writes the new contents to a temporary file in the same directory. A failed write or replacement leaves the previous selection intact. Check the resulting file with [ir_verify](../README.md#check-the-pack-without-an-ir-node) before installing it.

3. Copy [custom_components/puck_ir](custom_components/puck_ir/) into the Home Assistant configuration folder under `custom_components/puck_ir/`. Place `closet.local.json` beside `configuration.yaml`. Add the following to `configuration.yaml`, replacing the example ID. For another emitter, add another ID with its own file.

   ```yaml
   puck_ir:
     infrared.closet: !include closet.local.json
   ```

4. Check the Home Assistant configuration and restart Home Assistant. In Webmin, choose an IR mode and the same emitter under **Remote layouts**. Use [Read IR keys](../../../docs/full-remotes.md#read-installed-ir-keys) to check the names before saving. Use **Full remotes** for a live press.

## Upgrade from 0.1.0

Version 0.2.0 added key lookup. Version 0.2.1 rechecks the emitter immediately before a send.

Replace the files in `custom_components/puck_ir/` with [version 0.2.1](custom_components/puck_ir/) and restart Home Assistant. Keep your existing key files and YAML. This change runs on Home Assistant and requires no ESPHome firmware update. You can keep entering names by hand with the older adapter.

The [adapter tests](../tests/test_ha_emitter.py) use a recording implementation of the [infrared component API](https://contributors.home-assistant.io/core/entities/infrared/). Verify the integration on your Home Assistant version, confirm the mapping to the correct physical transmitter and check line of sight before using it. A successful submission says nothing about the target's reaction.
