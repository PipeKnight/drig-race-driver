"""A smooth pass on uneven hand-offs, independent of the Bevy frame counter."""

from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


class PresentJerkTests(unittest.TestCase):
    def trace(self, omit=None):
        rows = []
        # The last tick is dropped by the analyser. The hand-off IDs are
        # deliberately unrelated to the Bevy FrameCount.
        for n, ms in enumerate((0, 20, 64, 96)):
            rows.append(f'present_path frame={n} tick={10 + 2*n} steps={n*2} alpha=0.5 raw_alpha=0.5 '
                        f'present={50+n} dt_ms=32 cam=0,0,0 0:4,0,0:4,0,0 '
                        f'1:{10+n},0,0:{10+n},0,0 2:-8,0,0:-8,0,0')
            if n != omit:
                rows.append(f'present_done frame={50+n} t_ms={ms}')
        with tempfile.TemporaryDirectory() as work:
            path = Path(work) / 'trace.log'
            path.write_text('\n'.join(rows), encoding='utf-8')
            return subprocess.check_output(
                [sys.executable, '-I', Path(__file__).parents[1] / 'present_jerk.py', path, '--ahead'],
                text=True,
            )

    def test_delivery_is_separate_from_simulation_and_only_counts_car_ahead(self):
        out = self.trace()
        self.assertIn('eye: n=1 >0.1=0', out)
        self.assertIn('delivery 0.375 m car=1', out)
        self.assertIn('clock regular n=1 raw_p99_ms=12.000 shown_p99_ms=12.000', out)

    def test_missing_handoff_is_not_a_stall(self):
        self.assertIn('delivery: none', self.trace(1))
