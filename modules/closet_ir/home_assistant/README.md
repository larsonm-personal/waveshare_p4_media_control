# Named IR commands for Home Assistant emitters

The [Home Assistant infrared integration](https://www.home-assistant.io/integrations/infrared/) exposes an ESPHome transmitter as an `infrared.*` emitter. It is a building block for device integrations. This optional [adapter](custom_components/puck_ir/__init__.py) gives it one action, `puck_ir.send_command`. The action accepts an emitter ID, device name and command name. The waveform comes from a file you install on Home Assistant. The puck uses its existing Home Assistant login.

If your hub already supports [remote.send_command](https://www.home-assistant.io/integrations/broadlink/#sending-commands) with named keys, skip this adapter. Select that `remote.*` entity in [Remote layouts](../../../docs/full-remotes.md#control-method).

## Install an ESPHome emitter

1. Pair the existing ESPHome node in Home Assistant and find its infrared **emitter** entity ID. Confirm which physical puck it represents. A receiver reports captures and cannot transmit. The Athom configuration in this repo already declares an emitter.
2. Use [observed trials](../README.md#test-one-saved-button-and-keep-the-result) from one node. Run the following example from the repo root, substituting your own successful trial IDs.

   ```powershell
   python -B -m modules.closet_ir.ir_pack 12 15 --home-assistant modules/closet_ir/closet.local.json
   ```

   The export uses the same checks as a private manual pack. A changed frame or an unconfirmed trial fails the export. A command named `disc.play` becomes device `disc` and key `play`. Keep these files private.

3. Copy [custom_components/puck_ir](custom_components/puck_ir/) into the Home Assistant configuration folder under `custom_components/puck_ir/`. Place `closet.local.json` beside `configuration.yaml`. Add the following to `configuration.yaml`, replacing the example ID. For another emitter, add another ID with its own file.

   ```yaml
   puck_ir:
     infrared.closet: !include closet.local.json
   ```

4. Check the Home Assistant configuration and restart Home Assistant. In **Remote layouts**, choose the handset, IR mode, the same emitter, device and key. **Save layouts** stores the names in `room.jsonc`. Use **Full remotes** for a live press.

The [adapter tests](../tests/test_ha_emitter.py) use a recording implementation of the [infrared component API](https://contributors.home-assistant.io/core/entities/infrared/). Verify the integration on your Home Assistant version, confirm the mapping to the correct physical transmitter and check line of sight before using it. A successful submission says nothing about the target's reaction.
