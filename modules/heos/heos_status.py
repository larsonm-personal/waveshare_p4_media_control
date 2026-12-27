"""Read playback from a single HEOS player through a known LAN host."""

import argparse
import asyncio
import json
import sys
import time
from contextlib import asynccontextmanager
from dataclasses import asdict, dataclass, replace

from pyheos import Heos, HeosError, HeosOptions, HeosPlayer, PlayState
from pyheos.const import EVENT_PLAYER_NOW_PLAYING_CHANGED


@dataclass(frozen=True)
class Reading:
    model: str
    state: str
    media_type: str | None = None
    source_id: int | None = None
    position_ms: int | None = None
    duration_ms: int | None = None
    title: str | None = None
    artist: str | None = None
    media_revision: int = 0


class PlayerSelectionError(ValueError):
    """The requested player could not be selected unambiguously."""


@asynccontextmanager
async def connected(host: str):
    """One local session. The caller chooses which player to observe."""
    client = Heos(HeosOptions(host, timeout=3, heart_beat=False, events=True))
    try:
        async with asyncio.timeout(10):
            await client.connect()
            await client.get_players()
        yield client
    finally:
        await client.disconnect()


def select(client: Heos, player_id: int | None = None, *, host: str | None = None) -> HeosPlayer:
    players = [p for p in client.players.values() if p.available]
    if host is not None:
        players = [p for p in players if p.ip_address == host]
        if len(players) != 1:
            raise PlayerSelectionError("No unique HEOS player at the requested address.")
    if player_id is not None:
        players = [p for p in players if p.player_id == player_id]
    if len(players) != 1:
        raise PlayerSelectionError("Run heos_status.py HOST --list and choose one available --player-id.")
    return players[0]


def snapshot(player: HeosPlayer, *, include_title: bool = False) -> Reading:
    """Expose only the active media. HEOS progress is reported in milliseconds."""
    if not player.available:
        raise HeosError("Player disconnected")
    if player.state not in (PlayState.PLAY, PlayState.PAUSE):
        return Reading(player.model, "STOPPED" if player.state == PlayState.STOP else "UNKNOWN")

    media = player.now_playing_media
    playing = player.state == PlayState.PLAY
    position, duration = media.current_position, media.duration
    # pyheos timestamps progress events in local time. Do not keep a stopped
    # clock alive with unrelated state or level updates.
    updated = media.current_position_updated
    if playing and (updated is None or not 0 <= time.time() - updated.timestamp() < 6):
        position = duration = None
    if position is None or position < 0:
        position = duration = None
    elif not duration or duration < position:
        duration = None

    return Reading(
        player.model,
        "PLAYING" if playing else "PAUSED",
        media.type,
        media.source_id,
        position,
        duration,
        (media.song or media.station) if include_title else None,
        media.artist if include_title else None,
    )


async def observe(client: Heos, player: HeosPlayer, *, include_title: bool = False):
    """Follow player events and verify the state during quiet periods."""
    selected = player.player_id, player.ip_address
    changed = asyncio.Event()
    revision = 0

    # pyheos dispatches synchronous callbacks on a worker thread.
    async def wake(event=None):
        # A Play event alone can retain the previous input's source ID.
        # Count actual media notifications, even if both tracks look identical.
        nonlocal revision
        if event == EVENT_PLAYER_NOW_PLAYING_CHANGED:
            revision += 1
        changed.set()

    remove_player = player.add_on_player_event(wake)
    remove_disconnect = client.add_on_disconnected(wake)
    try:
        while True:
            changed.clear()
            if (player.player_id, player.ip_address) != selected:
                raise HeosError("Player identity changed")
            reading = snapshot(player, include_title=include_title)
            yield replace(reading, media_revision=revision)
            try:
                await asyncio.wait_for(changed.wait(), timeout=2)
            except TimeoutError:
                await player.refresh_state()
    finally:
        remove_player()
        remove_disconnect()


async def run(args):
    async with connected(args.host) as client:
        if args.list:
            for player in client.players.values():
                if player.available:
                    print(
                        json.dumps(
                            {"player_id": player.player_id, "model": player.model, "name": player.name}
                        )
                    )
            return
        player = select(client, args.player_id, host=args.host if args.host_player else None)
        previous = None
        async for report in observe(client, player, include_title=args.title):
            if report != previous:
                print(json.dumps(asdict(report)), flush=True)
                previous = report
            if not args.watch:
                return


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("host", help="One known HEOS host")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--list", action="store_true", help="List player IDs, names and models")
    mode.add_argument("--watch", action="store_true", help="Follow changes until disconnected")
    choice = parser.add_mutually_exclusive_group()
    choice.add_argument("--player-id", type=int, help="Select one known player")
    choice.add_argument("--host-player", action="store_true", help="Match exactly one player at the host IP")
    parser.add_argument("--title", action="store_true", help="Include track or station name and artist")
    try:
        asyncio.run(run(parser.parse_args()))
    except KeyboardInterrupt:
        sys.exit(130)
    except PlayerSelectionError as error:
        print(error, file=sys.stderr)
        sys.exit(2)
    except (HeosError, OSError, KeyError, ValueError):
        sys.exit("HEOS unavailable. Check the player and its network connection.")


if __name__ == "__main__":
    main()
