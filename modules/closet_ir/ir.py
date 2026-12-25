"""Query the closet AR01V3 directly and manage named infrared commands."""
import argparse
import asyncio
import getpass
import json
import os

import ir_library

DEFAULT_NODE = "iotorero-ir-rf"


class Puck:
    def __init__(self, host, key, expected_name=DEFAULT_NODE):
        from aioesphomeapi import APIClient
        if not key:
            raise ValueError("An ESPHome encryption key is required")
        if not expected_name.strip():
            raise ValueError("An expected ESPHome node name is required")
        self.client = APIClient(host or f"{expected_name}.local", 6053,
                                noise_psk=key, expected_name=expected_name)

    async def __aenter__(self):
        from aioesphomeapi import BadNameAPIError
        try:
            await self.client.connect(login=True)
        except BadNameAPIError as error:
            raise RuntimeError("Unexpected ESPHome node. Check --host and --expected-name.") from error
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
        first = (await self.call('latest') if capture_id is None else
                 await self.call('get', capture_id=capture_id, offset=0))
        if 'error' in first:
            return first
        length = first.get('length')
        if type(length) is not int or not 1 <= length <= 7168:
            raise RuntimeError('Invalid capture length')
        if 'boot' not in first or 'id' not in first:
            raise RuntimeError('Missing capture identity')
        timings = []
        page = first
        while True:
            if page.get('boot') != first['boot'] or page.get('id') != first['id']:
                raise RuntimeError('Capture expired during read')
            part = page.get('timings_us')
            if page.get('length') != length or not isinstance(part, list) or not part:
                raise RuntimeError('Incomplete timing page')
            timings.extend(part)
            offset = page.get('next_offset')
            if offset == -1 and len(timings) == length:
                return {**first, 'timings_us': timings, 'next_offset': -1}
            if offset != len(timings) or offset >= length:
                raise RuntimeError('Invalid timing page')
            page = await self.call('get', capture_id=first['id'], offset=len(timings))
            if 'error' in page:
                raise RuntimeError(f"Capture read failed: {page['error']}")

    def require_transmitter(self):
        from aioesphomeapi.model import InfraredCapability, InfraredInfo
        outputs = [e for e in self.entities if isinstance(e, InfraredInfo)
                   and e.capabilities & InfraredCapability.TRANSMITTER]
        if len(outputs) != 1:
            raise RuntimeError("Expected exactly one infrared transmitter")
        return outputs[0]

    def transmit(self, signal):
        signal = ir_library.checked_signal(signal)
        tx = self.require_transmitter()
        self.client.infrared_rf_transmit_raw_timings(
            key=tx.key, device_id=tx.device_id, carrier_frequency=signal["carrier_hz"],
            timings=signal["timings_us"], repeat_count=1)


def parse_args(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--expected-name', default=DEFAULT_NODE,
                        help='Required ESPHome node identity (default: %(default)s)')
    parser.add_argument('--host', help='IP address or hostname (default: <expected-name>.local)')
    commands = parser.add_subparsers(dest='action', required=True)
    commands.add_parser('latest')
    commands.add_parser('history').add_argument('--limit', type=int, default=8, choices=range(1,9))
    commands.add_parser('since').add_argument('after_id', type=int)
    commands.add_parser('get').add_argument('capture_id', type=int)
    commands.add_parser('clear', help='Erase RAM history for this boot').add_argument('boot_id', type=int)
    replay = commands.add_parser('replay', allow_abbrev=False, help='Preview a capture from device RAM')
    save = commands.add_parser('save', help='Save a specific capture under a local name')
    save.add_argument('name')
    for cmd in (replay, save):
        cmd.add_argument('boot_id', type=int)
        cmd.add_argument('capture_id', type=int)
        cmd.add_argument('--carrier-hz', type=int, default=38000)
    commands.add_parser('list', help='List saved buttons offline')
    send = commands.add_parser('send', allow_abbrev=False, help='Preview a saved button offline')
    send.add_argument('name')
    for cmd in (send, replay):
        cmd.add_argument('--transmit', action='store_true', help='Physically send one frame')
    return vars(parser.parse_args(argv))


def summary(signal, **source):
    return {**source, "carrier_hz": signal["carrier_hz"], "timing_count": len(signal["timings_us"])}


async def run(argv=None, path=ir_library.DEFAULT_PATH):
    args = parse_args(argv)
    action = args.pop('action')
    if action == 'list':
        return sorted(ir_library.load(path))
    if action == 'send':
        signal = ir_library.lookup(args['name'], path)
        preview = summary(signal, name=args['name'])
        if not args['transmit']:
            return {**preview, "status": "preview only"}

    key = os.environ.get('ESPHOME_IR_KEY') or getpass.getpass('ESPHome API encryption key: ')
    node = Puck(args.pop('host'), key.strip(), args.pop('expected_name'))
    async with asyncio.timeout(15), node as puck:
        if action == 'send':
            puck.transmit(signal)
            return {**preview, "status": "submitted, appliance state unconfirmed"}
        if action in ('save', 'replay'):
            frame = await puck.frame(args['capture_id'])
            if action == 'save':
                ir_library.save(frame=frame, path=path, **args)
                return {"saved": args["name"], "library": str(path)}
            transmit = args.pop('transmit')
            signal = ir_library.checked_capture(frame, **args)
            if not transmit:
                return summary(signal, boot_id=args['boot_id'], capture_id=args['capture_id'],
                               status="preview only")
            puck.require_transmitter()
            # The node checks boot and capture ID again at the instant of replay.
            return await puck.call('replay', **args)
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
