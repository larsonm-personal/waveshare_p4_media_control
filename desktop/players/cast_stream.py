"""Serve one status sample per request using the isolated Cast environment."""

import json
import sys
from contextlib import closing

from cast_view import ROOT, samples


def stream(reader, host, requests, output):
    # Reuse one connection. Leave polling and cancellation to the room watch.
    with closing(samples(host, False, reader)) as reports:
        for request in requests:
            if request.strip() != "read":
                break
            sample = next(reports, None)
            if sample is None:
                break
            print(json.dumps(sample), file=output, flush=True)


if __name__ == "__main__":
    sys.path.insert(0, str(ROOT / "modules" / "cast_status"))
    import cast_status

    stream(cast_status, sys.argv[1], sys.stdin, sys.stdout)
