import unittest

from desktop.room_pc.emulator.scene_history import SceneHistory


class SceneHistoryTests(unittest.TestCase):
    def test_frames_do_not_duplicate_events_or_export_private_labels(self):
        history = SceneHistory()
        scene = {"run": 1, "state": "pending", "slot": 3, "label": "Private scene"}
        result = {"scene": scene, "output": ["Private log"], "scene_action": {"target": "Private role"}}
        history.observe(None, result)
        history.observe(scene, result)
        blocked = {**scene, "state": "blocked", "reason": "Private reason"}
        history.observe(scene, {"scene": blocked})
        history.observe(blocked, {"scene": blocked})
        report = history.report()
        self.assertEqual([e["event"] for e in report["events"]], ["selected", "blocked"])
        self.assertNotIn("Private", str(report))

    def test_bounded_history_counts_discarded_events_across_wheel_reloads(self):
        history = SceneHistory()
        selection = {"scene": {"run": 1, "state": "pending", "slot": 1}}
        for _ in range(260):
            history.observe(None, selection)
            history.observe(selection["scene"], {})
        report = history.report()
        self.assertEqual(len(report["events"]), 256)
        self.assertEqual(report["dropped"], 520 - 256)
        self.assertEqual(report["events"][-1]["run"], 260)
        self.assertEqual(report["events"][-1]["event"], "cancelled")
