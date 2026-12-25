"""Query the closet AR01V3 directly and manage named infrared commands."""
import argparse
import asyncio
import getpass
import json
import os

import ir_library


class Puck:
    def __init__(self, host, key):
        from aioesphomeapi import APIClient
        if not key:
            raise ValueError("An ESPHome encryption key is required")
        self.client = APIClient(host, 6053, noise_psk=key, expected_name="iotorero-ir-rf")

    async def __aenter__(self):
        await self.client.connect(login=True)
        try:
            self.entities, services = await self.client.list_entities_services()
            self.services = {s.name: s for s in services}
            return self
        except BaseException:
            await self.client.disconnect()
            raise

    async def __aexit__(self, *args):
        await self.client.disconnect()

    async def call(self, name, **args):
        service = self.services.get('ir_' + name)
        if not service:
            raise RuntimeError(f"Missing ir_{name}. Check the history package on this node.")
        reply = await self.client.execute_service(service, args, return_response=True)
        if not reply or not reply.success:
            raise RuntimeError(reply.error_message if reply else 'No reply')
        return json.loads(reply.response_data)

    async def frame(self, capture_id=None):
        result = (await self.call('latest') if capture_id is None else
                  await self.call('get', capture_id=capture_id, offset=0))
        if 'error' in result:
            return result
        if not 1 <= result['length'] <= 7168:
            raise RuntimeError('Invalid capture length')
        while result['next_offset'] != -1:
            offset = result['next_offset']
            if offset != len(result['timings_us']) or not 0 < offset < result['length']:
                raise RuntimeError('Invalid timing page')
            part = await self.call('get', capture_id=result['id'], offset=offset)
            if 'error' in part:
                raise RuntimeError(f"Capture read failed: {part['error']}")
            if part.get('boot') != result['boot'] or part.get('id') != result['id']:
                raise RuntimeError('Capture expired during read')
            if part.get('length') != result['length'] or not part.get('timings_us'):
                raise RuntimeError('Incomplete timing page')
            result['timings_us'].extend(part['timings_us'])
            result['next_offset'] = part['next_offset']
        if len(result['timings_us']) != result['length']:
            raise RuntimeError('Incomplete capture')
        return result

    def transmit(self, signal):
        from aioesphomeapi.model import InfraredCapability, InfraredInfo
        signal = ir_library.checked_signal(signal)
        outputs = [e for e in self.entities if isinstance(e, InfraredInfo)
                   and e.capabilities & InfraredCapability.TRANSMITTER]
        if len(outputs) != 1:
            raise RuntimeError("Expected exactly one infrared transmitter")
        tx = outputs[0]
        self.client.infrared_rf_transmit_raw_timings(
            key=tx.key, device_id=tx.device_id, carrier_frequency=signal["carrier_hz"],
            timings=signal["timings_us"], repeat_count=1)


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--host', default='iotorero-ir-rf.local')
    commands = parser.add_subparsers(dest='action', required=True)
    commands.add_parser('latest')
    commands.add_parser('history').add_argument('--limit', type=int, default=8, choices=range(1,9))
    commands.add_parser('since').add_argument('after_id', type=int)
    commands.add_parser('get').add_argument('capture_id', type=int)
    commands.add_parser('clear', help='Erase RAM history for this boot').add_argument('boot_id', type=int)
    replay = commands.add_parser('replay', help='Transmit a capture from device RAM immediately')
    save = commands.add_parser('save', help='Save a specific capture under a local name')
    save.add_argument('name')
    for cmd in (replay, save):
        cmd.add_argument('boot_id', type=int)
        cmd.add_argument('capture_id', type=int)
        cmd.add_argument('--carrier-hz', type=int, default=38000)
    commands.add_parser('list', help='List saved buttons offline')
    send = commands.add_parser('send', help='Preview a saved button offline by default')
    send.add_argument('name')
    send.add_argument('--transmit', action='store_true', help='Physically send one frame')
    return vars(parser.parse_args(argv))


async def run(argv=None, path=ir_library.DEFAULT_PATH):
    args = parse_args(argv)
    action = args.pop('action')
    if action == 'list':
        return sorted(ir_library.load(path))
    if action == 'send':
        signal = ir_library.lookup(args['name'], path)
        preview = {"name": args["name"], "carrier_hz": signal["carrier_hz"],
                   "timing_count": len(signal["timings_us"])}
        if not args['transmit']:
            return {**preview, "status": "preview only"}

    key = os.environ.get('ESPHOME_IR_KEY') or getpass.getpass('ESPHome API encryption key: ')
    async with asyncio.timeout(15), Puck(args.pop('host'), key.strip()) as puck:
        if action == 'send':
            puck.transmit(signal)
            return {**preview, "status": "submitted, appliance state unconfirmed"}
        if action == 'save':
            frame = await puck.frame(args['capture_id'])
            ir_library.save(frame=frame, path=path, **args)
            return {"saved": args["name"], "library": str(path)}
        if action in ('latest', 'get'):
            return await puck.frame(**args)
        return await puck.call(action, **args)


if __name__ == '__main__':
    try:
        result = asyncio.run(run())
    except TimeoutError:
        raise SystemExit("ESPHome timeout. Verify the appliance before retrying.")
    except (OSError, ValueError, RuntimeError) as error:
        raise SystemExit(str(error))
    print(json.dumps(result, indent=2))
    if isinstance(result, dict) and 'error' in result:
        raise SystemExit(1)
