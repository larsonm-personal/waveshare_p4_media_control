"""Protected board checks use synthetic flags, never key data or a serial port."""

import unittest

from hardware.release.storage import board_profile, check_storage, check_summary


class StorageTests(unittest.TestCase):
    def test_each_slot_has_its_own_ota_profile(self):
        self.assertEqual(board_profile(None), "board")
        self.assertEqual(len({board_profile(i) for i in range(6)}), 6)
        for slot in (-1, 6, "1", False):
            with self.subTest(slot=slot), self.assertRaises(ValueError):
                board_profile(slot)

    def test_encrypted_build_is_explicit_and_bound_to_one_slot(self):
        base = {"IDF_TARGET": "esp32p4", "NVS_ENCRYPTION": False}
        check_storage(base, None)
        protected = base | {
            "NVS_ENCRYPTION": True,
            "NVS_SEC_KEY_PROTECT_USING_HMAC": True,
            "NVS_SEC_HMAC_EFUSE_KEY_ID": 0,
        }
        check_storage(protected, 0)
        for config, slot in [
            (base, 0),
            (protected, None),
            (protected, 1),
            (protected | {"NVS_SEC_HMAC_EFUSE_KEY_ID": False}, 0),
            (protected | {"NVS_SEC_KEY_PROTECT_USING_HMAC": False}, 0),
            (protected | {"IDF_TARGET": "esp32c6"}, 0),
        ]:
            with self.subTest(config=config, slot=slot), self.assertRaises(ValueError):
                check_storage(config, slot)

    def test_protection_and_purpose_must_all_match(self):
        summary = {
            "KEY_PURPOSE_0": {"value": "HMAC_UP", "readable": True, "writeable": False},
            "BLOCK_KEY0": {"readable": False, "writeable": False},
        }
        check_summary(summary, 0)
        for name, change in [
            ("BLOCK_KEY0", {"readable": True}),
            ("BLOCK_KEY0", {"writeable": True}),
            ("KEY_PURPOSE_0", {"value": "USER"}),
            ("KEY_PURPOSE_0", {"value": "HMAC_DOWN_ALL"}),
            ("KEY_PURPOSE_0", {"writeable": True}),
            ("KEY_PURPOSE_0", {"readable": False}),
        ]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                check_summary(summary | {name: summary[name] | change}, 0)
        with self.assertRaises(ValueError):
            check_summary(summary, 1)
        with self.assertRaises(ValueError):
            check_summary({}, 0)
