"""Keep the last installed P4 remote partition across emulator restarts."""

import hashlib
import json

from desktop.remotes.pack import CAPACITY

from .profile import save

DIGEST_SIZE = hashlib.sha256().digest_size


def checksum(choices, image):
    # Include every override, IR route and profile revision. The same artwork
    # under a different room configuration must never authorize an old key.
    settings = json.dumps(choices, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(settings + image).digest()


class RemotePartition:
    def __init__(self, directory):
        self.file = directory / "remotes.local.bin"

    def _read(self):
        try:
            with self.file.open("rb") as source:
                return source.read(DIGEST_SIZE + CAPACITY + 1)
        except OSError:
            return b""

    def recover(self, choices):
        record = self._read()
        digest, image = record[:DIGEST_SIZE], record[DIGEST_SIZE:]
        if image.startswith(b"RMT2") and len(image) <= CAPACITY and checksum(choices, image) == digest:
            return image
        return b""

    def install(self, choices, image):
        # Replace one complete record. An empty selection retires the old one.
        record = checksum(choices, image) + image if image else b""
        if self._read() != record:
            save(self.file, record)
