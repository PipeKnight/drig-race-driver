"""A script that takes pictures, or looks for a panic in the game's log, also looks for shader errors.

The game leaves out what a broken shader should draw and goes on, so the run looks healthy
(docs/TOOLCHAIN.md "Shader checks"). It prints one `shader_error` line for each such pipeline.
"""

from pathlib import Path
import unittest

TOOLS = Path(__file__).resolve().parents[1]
# A script that sets one of these takes pictures of a window.
PICTURES = ["GRID_WINDOW_SHOTS", "GRID_WINDOW_SHOT_TICKS", "GRID_RESULTS_SHOT", "GRID_FLASHBACK_CAPTURE", "GRID_REPLAY_CAPTURE"]


class CaptureScripts(unittest.TestCase):
    def test_a_log_check_knows_shader_errors(self):
        checked, blind = 0, []
        for path in sorted(TOOLS.rglob("*")):
            if path.suffix not in (".py", ".ps1", ".sh") or path.parent.name == "tests":
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
            reads = "panicked" in text and ("grid-app" in text or "GRID_" in text)
            if reads or any(name in text for name in PICTURES):
                checked += 1
                # frame_split_smoke.ps1 judges the runs it is asked for.
                if "shader_error" not in text and "frame_split_smoke.ps1" not in text:
                    blind.append(path.relative_to(TOOLS).as_posix())
        self.assertGreater(checked, 5)
        self.assertEqual(blind, [])


if __name__ == "__main__":
    unittest.main()
