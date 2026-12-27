"""Follow the Denon main-zone input with read-only Cast and Blu-ray reports."""

import argparse
import subprocess
import sys
from contextlib import closing
from itertools import chain
from threading import Condition, Thread

import cast_view
import disc_view
from player_pipe import ROOT, executable, send


def follow(window, readers):
    # A slow status read must not delay switching to the other player. Each
    # reader sleeps until selected and owns at most one connection at a time.
    changed = Condition()
    selected = ("none", 0)

    def worker(name, make_samples):
        handled = None
        while True:
            with changed:
                changed.wait_for(
                    lambda previous=handled: (
                        selected is None or (selected[0] == name and selected != previous)
                    )
                )
                if selected is None:
                    return
                handled = selected

            with closing(make_samples()) as samples:
                # An exhausted reader has used up its retries. Stay idle until reselected.
                for sample in chain(samples, [{"stopped": True}]):
                    with changed:
                        if selected != handled:
                            break
                        try:
                            send(window, dict(sample, session=handled[1]))
                        except BrokenPipeError:
                            return
                        if changed.wait_for(lambda active=handled: selected != active, timeout=2):
                            break

    workers = [Thread(target=worker, args=(name, factory)) for name, factory in readers.items()]
    for thread in workers:
        thread.start()
    try:
        for line in window.stdout:
            name, session = line.decode("ascii").split()
            with changed:
                selected = (name, int(session))
                changed.notify_all()
    finally:
        with changed:
            selected = None
            changed.notify_all()
        for thread in workers:
            thread.join()


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    for player in ("cast", "disc"):
        cli.add_argument(f"--{player}-host", required=True, help=f"Known {player} player address")
        cli.add_argument(f"--{player}-input", required=True, help="Exact Denon input label")
    cli.add_argument("--title", action="store_true", help="Include reported Cast titles")
    args = cli.parse_args()
    if not args.cast_input.strip() or not args.disc_input.strip() or args.cast_input == args.disc_input:
        cli.error("Choose two distinct, nonempty Denon input labels.")

    sys.path.insert(0, str(ROOT / "modules" / "cast_status"))
    sys.path.insert(0, str(ROOT / "modules" / "panasonic_bluray"))
    try:
        import cast_status
        import disc_status
    except ModuleNotFoundError:
        cli.error("Install both the Cast and Panasonic requirements in this Python environment.")
    readers = {
        "cast": lambda: cast_view.samples(args.cast_host, args.title, cast_status),
        "disc": lambda: disc_view.samples(disc_status.readings(args.disc_host)),
    }
    flags = ["--room-watch", args.cast_input, args.disc_input]
    with subprocess.Popen(
        [executable(), *flags], stdin=subprocess.PIPE, stdout=subprocess.PIPE, bufsize=0
    ) as window:
        try:
            follow(window, readers)
        except KeyboardInterrupt:
            window.terminate()


if __name__ == "__main__":
    main()
