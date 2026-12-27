"""Measure the USB update reserve on an in-memory ESP-IDF FAT image."""

import json
import os
import sys
import unittest
from pathlib import Path, PurePosixPath
from unittest.mock import patch

from hardware.release.build import BOARD, OUT
from hardware.release.bundle import serial_parts
from hardware.release.verify import SLOT

ROOT = BOARD.parent
SECTOR = 4096
VOLUME = 8 * 1024 * 1024
PAIR = {"profile.jsonc": 64 * 1024, "face.svg": 128 * 1024}


class DriveTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        serial_parts(OUT)  # Check both slot sizes and the update partition in the built table.
        sdk = str(Path(os.environ["IDF_PATH"]) / "components/fatfs")
        cls.enterClassContext(patch.object(sys, "path", [sdk, *sys.path]))

    def setUp(self):
        from wl_fatfsgen import WLFATFS

        config = json.loads((OUT / "config/sdkconfig.json").read_bytes())
        self.assertEqual(config["WL_SECTOR_SIZE"], SECTOR)
        self.assertTrue(config["FATFS_SECTOR_4096"] and config["FATFS_LFN_HEAP"])
        # volume.cpp requests 4096-byte allocation units. IDF 6.1 f_mkfs uses
        # two FATs and a 512-entry root on this size of wear-levelled volume.
        self.media = WLFATFS(
            size=VOLUME,
            sector_size=SECTOR,
            sectors_per_cluster=1,
            fat_tables_cnt=2,
            root_entry_count=512,
            long_names_enabled=True,
        )
        self.fs = self.media.plain_fatfs
        self.dirs = {PurePosixPath(".")}

    def free(self):
        return SECTOR * sum(cluster.is_empty for cluster in self.fs.fat.clusters[2:])

    def put(self, name, data):
        # Match IDF's generator, including the uppercase short names.
        path = PurePosixPath(name.upper())
        for folder in reversed(path.parents):
            if folder not in self.dirs:
                self.fs.create_directory(folder.name, list(folder.parent.parts))
                self.dirs.add(folder)
        self.fs.create_file(path.stem, path.suffix[1:], list(path.parent.parts))
        self.fs.write_content(list(path.parts), data)

    def populate(self, expanded):
        # Use only filenames from the public defaults. Budget wheel_files::maxFile
        # for every document, including setup, HA and the read-only templates.
        defaults = ROOT / "src/defaults"
        documents = [p.relative_to(defaults).with_suffix("") for p in defaults.rglob("*.json")]
        self.assertIn(Path("room"), documents)
        for name in [*documents, Path("home_assistant")]:
            for suffix in (".jsonc", ".template.jsonc"):
                self.put(name.as_posix() + suffix, bytes(8192))
        self.put("wifi_password_entry.json", bytes(1024))
        self.put("home_assistant_token_entry.json", bytes(2048))

        profiles = ROOT / "modules/image_remote/profiles"
        stock = sorted(p for p in profiles.iterdir() if p.is_dir())
        self.assertTrue(stock)
        for folder in stock:
            for name, size in PAIR.items():
                data = (folder / name).read_bytes()
                prefix = f"remotes/{folder.name}/"
                self.put(prefix + name.replace(".", ".template."), data)
                self.put(prefix + name, data.ljust(size) if expanded else data)
        # Private additions have no factory templates. Hold a replacement
        # separately so that the original pair need not be deleted to fit it.
        extra = ("receiver", "tv", "disc", "shield") if expanded else ("receiver",)
        for folder in (*extra, "staging"):
            for name, size in PAIR.items():
                self.put(f"remotes/private-{folder}/{name}", bytes(size))

    def check_update(self):
        from wl_fatfsgen import remove_wl

        before = self.free()
        self.assertGreaterEqual(before, SLOT)
        image = b"".join(i.to_bytes(4, "little") * (SECTOR // 4) for i in range(SLOT // SECTOR))
        self.put("update.bin", image)
        self.assertEqual(self.free(), before - SLOT)
        app = self.fs.root_directory.lookup_entity("UPDATE", "BIN")
        self.assertEqual(self.fs.fat.get_chained_content(app.first_cluster.id), image)
        self.media.init_wl()
        self.assertEqual(len(self.media.fatfs_binary_image), VOLUME)
        self.assertEqual(remove_wl(self.media.fatfs_binary_image), self.fs.state.binary_image)

    def test_stock_and_private_pair(self):
        self.populate(expanded=False)
        self.check_update()

    def test_expanded_and_four_private_pairs(self):
        self.populate(expanded=True)
        self.check_update()

    def test_exact_fit(self):
        self.populate(expanded=True)
        self.put("extra.dat", bytes(self.free() - SLOT))
        self.check_update()
        self.assertEqual(self.free(), 0)

    def test_one_cluster_short(self):
        from fatfs_utils.exceptions import NoFreeClusterException

        self.populate(expanded=True)
        self.put("extra.dat", bytes(self.free() - SLOT + SECTOR))
        self.assertEqual(self.free(), SLOT - SECTOR)
        with self.assertRaises(NoFreeClusterException):
            self.put("update.bin", bytes(SLOT))
