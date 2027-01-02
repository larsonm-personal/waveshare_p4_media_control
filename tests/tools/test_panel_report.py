"""Single-boot serial captures without a panel, private log or SDK."""

import unittest

from tools.panel_report import compare, summarize

HEADER = "PUCK-GFX mode=4 rows=96 ppa=1 reporting=1"
GFX = (
    "PUCK-GFX us=5000000 frames=200 bands=300 px=11000 refresh=2400000 max=40000 "
    "flush=9000 wait=654 dma=1/123 fill=2/90 blend=0/0 errors=0 internal=70000 "
    "psram=600000 over60=20 over30=3 median=11000 p95=20000 free=130000 psfree=1200000 "
    "locks=150 lock_wait=2000 lock_held=5409 max_wait=101 max_held=234 "
    "cpu0=1000000/5000000 cpu1=4500000/5000000 "
    "manager0=40 manager1=60 draw0=300 draw1=900"
)
PRESS = "PUCK-PRESS us=5000000 down=1 paired=0 skipped=0 queue=0 prepare=0 refresh=0 max=0 median=- p95=-"
NEXT = (
    "PUCK-PRESS us=5000000 down=0 paired=1 skipped=0 queue=110 prepare=440 refresh=4000 "
    "max=4550 median=4550 p95=4550"
)
INPUT = (
    "PUCK-INPUT us=5000000 cw=2 cw_close=1 cw_min_us=90 ccw=1 ccw_close=0 "
    "ccw_min_us=- pwr=0 pwr_close=0 pwr_min_us=- dropped=0"
)


class PanelReport(unittest.TestCase):
    def test_weights_by_frame_and_elapsed_time_and_keeps_window_percentiles(self):
        slower = (
            GFX.replace("us=5000000", "us=7000000")
            .replace("frames=200", "frames=100")
            .replace("p95=20000", "p95=23000")
            .replace("internal=70000", "internal=40000")
            .replace("max_wait=101", "max_wait=409")
        )
        text, check = summarize(["ignored private data", HEADER, GFX, slower, INPUT, INPUT])
        self.assertFalse(check)
        self.assertNotIn("private", text)
        for value in (
            "300 refreshes",
            "25.00/s",
            "mean=16000.0",
            "p95=20000",
            "p95=23000",
            "over30=6",
            "fill=4/180",
            "internal=130000/40000",
            "max wait=409",
            "cw=4   close=2   min_us=90",
            "ccw=2   close=0   min_us=-",
        ):
            self.assertIn(value, text)
        self.assertNotIn("21500", text)

    def test_core_load_is_weighted_by_its_own_sample_time(self):
        second = GFX.replace("1000000/5000000", "3000000/3000000").replace("4500000/5000000", "0/4000000")
        report, check = summarize([HEADER, GFX, second])
        self.assertFalse(check)
        self.assertIn("cpu0=20.0%   cpu1=90.0%", report)
        self.assertIn("cpu0=100.0%   cpu1=0.0%", report)
        self.assertIn("Non-idle across graphics windows   cpu0=50.0%   cpu1=50.0%", report)

    def test_manager_frames_and_worker_tasks_are_separate_counts(self):
        second = GFX.replace("manager0=40 manager1=60", "manager0=0 manager1=200").replace(
            "draw0=300 draw1=900", "draw0=0 draw1=0"
        )
        report, check = summarize([HEADER, GFX, second])
        self.assertFalse(check)
        self.assertIn("lvgl=40/60   other refreshes=100   swdraw=300/900", report)
        self.assertIn("lvgl=0/200   other refreshes=0   swdraw=0/0", report)
        self.assertIn("lvgl=40/260   other refreshes=100   swdraw=300/900", report)
        comparison, check = compare([HEADER, GFX], [HEADER, GFX, second])
        self.assertFalse(check)
        rows = " ".join(comparison.split())
        self.assertIn("lvgl core 1 (% of refreshes) 30.000 65.000 +35.000", rows)
        self.assertIn("swdraw core 1 tasks/refresh 4.500 2.250 -2.250", rows)

    def test_missing_core_sample_does_not_become_idle_or_a_partial_average(self):
        missing = GFX.replace("1000000/5000000", "0/0")
        report, check = summarize([HEADER, GFX, missing])
        self.assertTrue(check)
        self.assertIn("CHECK   GFX window 2 missing cpu0 sample", report)
        self.assertIn("Non-idle across graphics windows   cpu0=-   cpu1=90.0%", report)
        self.assertIn("400 refreshes", report)

    def test_presses_can_cross_a_window_without_losing_their_delays(self):
        report, check = summarize([HEADER, PRESS, NEXT])
        self.assertFalse(check)
        self.assertIn("p95=4550", report)
        self.assertIn("queue=110.0   prepare=440.0   refresh=4000.0", report)
        self.assertTrue(summarize([HEADER, PRESS])[1])
        self.assertTrue(summarize([HEADER, PRESS.replace("skipped=0", "skipped=1")])[1])

    def test_no_lost_edges_or_rejected_calls_silently_accepted(self):
        self.assertFalse(summarize([HEADER, INPUT])[1])
        overflow = (
            GFX.replace("frames=200", "frames=550")
            .replace("bands=300", "bands=700")
            .replace("median=11000 p95=20000", "median=- p95=-")
        )
        for line in (INPUT.replace("dropped=0", "dropped=1"), GFX.replace("errors=0", "errors=1"), overflow):
            text, check = summarize([HEADER, line])
            self.assertTrue(check)
            self.assertIn("CHECK", text)

    def test_malformed_or_mixed_trials_do_not_disclose_text(self):
        for lines in (
            [GFX],
            [HEADER],
            [HEADER, GFX, HEADER],
            [HEADER.replace("reporting=1", "reporting=0"), GFX],
            [HEADER.replace("mode=4", "mode=2"), GFX],
            [HEADER.replace("mode=4", "mode=3"), GFX],
            [HEADER.replace("rows=96", "rows=466"), GFX],
            [HEADER, GFX, "PUCK-GFX"],
            [HEADER, GFX.replace("manager0=40", "manager0=141")],
            [HEADER, GFX.replace(" draw1=900", "")],
            [HEADER, GFX + " secret"],
            [HEADER, GFX.replace("max=40000", "max=secret")],
            [HEADER, PRESS.replace("median=-", "median=99")],
            [HEADER, GFX.replace("over30=3", "over30=34")],
            [HEADER, GFX.replace("us=5000000", "us=0")],
            [HEADER, GFX.replace("1000000/5000000", "6/5")],
            [HEADER, GFX.replace("1000000/5000000", "secret/5")],
            [HEADER, GFX.replace("1000000/5000000", "5")],
        ):
            with self.assertRaises(ValueError) as error:
                summarize(lines)
            self.assertNotIn("secret", str(error.exception))


class PanelComparison(unittest.TestCase):
    def test_supported_layouts_and_single_ppa_change(self):
        for mode, rows, name in (
            (4, 50, "50"),
            (4, 96, "96"),
            (4, 128, "128"),
            (3, 466, "direct"),
            (1, 466, "full"),
        ):
            with self.subTest(layout=name):
                header = f"PUCK-GFX mode={mode} rows={rows} ppa=0 reporting=1"
                baseline = GFX.replace("fill=2/90", "fill=0/0")
                report, check = compare([header, baseline], [header.replace("ppa=0", "ppa=1"), GFX])
                self.assertFalse(check)
                self.assertIn(f"Reference {name}   Candidate {name}-ppa   Change PPA", report)
                self.assertIn("fill pixels/refresh 0.000 0.450 +0.450", " ".join(report.split()))

    def test_weighted_rates_signed_deltas_and_worst_window_percentiles(self):
        slower = (
            GFX.replace("us=5000000", "us=7000000")
            .replace("frames=200", "frames=100")
            .replace("p95=20000", "p95=23000")
            .replace("internal=70000", "internal=40000")
            .replace("1000000/5000000", "3000000/3000000")
        )
        report, check = compare(
            ["private secret", HEADER, GFX, PRESS, NEXT],
            [HEADER.replace("rows=96", "rows=128"), GFX, slower, PRESS, NEXT],
        )
        self.assertFalse(check)
        self.assertNotIn("secret", report)
        rows = " ".join(report.split())
        for expected in (
            "Change layout",
            "Refreshes/s 40.000 25.000 -15.000",
            "Mean refresh us 12000.000 16000.000 +4000.000",
            "Highest window p95 us 20000 23000 +3000",
            "Over 16,666 us (%) 10.000 13.333 +3.333",
            "bands/refresh 1.500 2.000 +0.500",
            "flush us/refresh 45.000 60.000 +15.000",
            "cpu0 non-idle (%) 20.000 50.000 +30.000",
            "Internal min largest block 70000 40000 -30000",
            "Mean press us 4550.000 4550.000 +0.000",
        ):
            self.assertIn(expected, rows)

    def test_repeat_and_no_ppa_traffic(self):
        run = [HEADER, GFX.replace("fill=2/90", "fill=0/0")]
        report, check = compare(run, run)
        self.assertFalse(check)
        self.assertIn("Change repeat", report)
        self.assertIn("Candidate requested PPA but recorded no successful fills or blends", report)
        self.assertNotIn("Mean press", report)

    def test_movement_keeps_refresh_comparison_without_claiming_press_timings(self):
        motion = [HEADER, GFX, PRESS.replace("skipped=0", "skipped=1")]
        taps = [HEADER, GFX, PRESS, NEXT]
        for reference, candidate in ((motion, motion), (motion, taps), (taps, motion)):
            report, check = compare(reference, candidate)
            self.assertTrue(check)
            self.assertIn("Mean refresh us", report)
            self.assertIn("CHECK   Unpaired presses", report)
            self.assertNotIn("Mean press us", report)

    def test_no_delta_for_mixed_settings_or_bad_samples(self):
        run = [HEADER, GFX]
        with self.assertRaisesRegex(ValueError, "separately"):
            compare(run, ["PUCK-GFX mode=1 rows=466 ppa=0 reporting=1", GFX])
        for candidate, issue in (
            ([HEADER, INPUT], "no refreshes"),
            ([HEADER, GFX, INPUT], "edge counts"),
            ([HEADER, GFX, PRESS, NEXT], "press counts"),
            ([HEADER, GFX.replace("1000000/5000000", "0/0")], "missing cpu0"),
            ([HEADER, GFX.replace("errors=0", "errors=2")], "rejected driver"),
            ([HEADER, GFX, PRESS], "capture boundary"),
        ):
            for a, b in ((run, candidate), (candidate, run)):
                report, check = compare(a, b)
                self.assertTrue(check)
                self.assertIn(issue, report)
                self.assertNotIn("Delta", report)
