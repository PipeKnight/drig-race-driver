"""Line count and table of DRIG's own Rust code (tools/progress_report.py)."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import progress_report as pr  # noqa: E402

SOURCE = """//! Header.

/// Doc.
#[inline]
pub fn a() -> u32 { // counted
    1
}

#[cfg(test)]
use std::fmt;

#[cfg(test)]
mod tests {
    // note
    #[test]
    fn b() {
        assert_eq!(super::a(), 1);
    }
}
pub fn c() {}
"""


class ProgressRustTests(unittest.TestCase):
    def test_blank_and_comment_lines_do_not_count_and_test_modules_are_apart(self):
        self.assertEqual(pr.rust_lines(SOURCE), (7, 7))

    def test_every_file_has_one_group(self):
        for path, group in {"crates/grid-app/src/hud.rs": "app", "crates/grid-app/src/bin/x.rs": "programs",
                            "crates/grid-app/src/hud/tests.rs": "tests", "crates/grid-world/tests/drive.rs": "tests",
                            "crates/grid-tools/src/car.rs": "sim", "crates/grid-tools/src/main.rs": "programs",
                            "crates/grid-app/src/main.rs": "app", "crates/grid-world/src/contests.rs": "sim",
                            "crates/grid-formats/src/pssg.rs": "formats", "crates/grid-probes/tests/a.rs": "programs"}.items():
            self.assertEqual(pr.rust_group(path), group, path)

    def test_the_table_shows_the_change_since_the_release_and_a_sum(self):
        groups = dict.fromkeys(pr.RUST_GROUPS, 10)
        p = {"rust": {"files": 1, "lines": 50, "groups": groups,
                      "since": {"tag": "v1", "lines": 1045, "groups": {**groups, "app": 1005}}}}
        lines = pr.rust_block(p).split("\n")
        self.assertIn("Since v1", lines[0])
        self.assertTrue(lines[2].endswith("| 10 | -995 |"))
        self.assertTrue(lines[3].endswith("| 10 | 0 |"))
        self.assertEqual(lines[-1], "| **Together** | **50** | -995 |")
        del p["rust"]["since"]
        self.assertTrue(pr.rust_block(p).endswith("| **50** | – |"))

    def test_the_picture_shows_the_sum_and_every_release(self):
        days = ["2026-10-07", "2026-11-20", "2026-12-24"]
        bands = [{"title": t, "color": c, "points": list(zip(days, v))}
                 for t, c, v in (("a", "blue", (100, 200_000, 260_000)), ("b", "half", (0, 50_000, 120_000)))]
        svg = pr.progress_chart.code(bands, [("v1", "2026-11-24"), ("v2", "2026-12-24")], "2026-12-24", "light")
        for part in (">380,000<", ">260,000<", ">v1<", ">v2<", ">400k<", ">7 Oct 2026<"):
            self.assertIn(part, svg)


if __name__ == "__main__":
    unittest.main()
