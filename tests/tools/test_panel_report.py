"""Single-boot serial captures without a panel, private log or SDK."""

import unittest

from tools.panel_report import summarize

HEADER = "PUCK-GFX mode=2 rows=96 ppa=1 reporting=1"
GFX = (
    "PUCK-GFX us=5000000 frames=200 bands=300 px=11000 refresh=2400000 max=40000 "
    "flush=9000 wait=654 dma=1/123 fill=2/90 blend=0/0 errors=0 internal=70000 "
    "psram=600000 over60=20 over30=3 median=11000 p95=20000 free=130000 psfree=1200000 "
    "locks=150 lock_wait=2000 lock_held=5409 max_wait=101 max_held=234"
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
            [HEADER, GFX + " secret"],
            [HEADER, GFX.replace("max=40000", "max=secret")],
            [HEADER, PRESS.replace("median=-", "median=99")],
            [HEADER, GFX.replace("over30=3", "over30=34")],
            [HEADER, GFX.replace("us=5000000", "us=0")],
        ):
            with self.assertRaises(ValueError) as error:
                summarize(lines)
            self.assertNotIn("secret", str(error.exception))
