"""Rules and dated score of the features checklist (tools/progress_features.py)."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import progress_chart  # noqa: E402
import progress_features as pf  # noqa: E402


def item(state="working", partial=("", ""), working=("2026-10-15", "F290"), rows="", **more):
    return {"id": "ai-x", "group": "ai", "item": "x", "source": "s", "state": state, "partial_since": partial[0],
            "partial_by": partial[1], "working_since": working[0], "working_by": working[1], "rows": rows, "note": "", **more}


class ProgressFeaturesTests(unittest.TestCase):
    def test_the_committed_list_keeps_the_rules(self):
        if pf.FEATURES.exists():
            self.assertEqual(pf.errors(pf.read()), [])

    def test_a_date_must_be_the_date_of_its_log_entry(self):
        self.assertEqual(pf.errors([item()]), [])
        self.assertIn("is dated 2026-10-15", pf.errors([item(working=("2026-10-14", "F290"))])[0])
        self.assertIn("no dated log entry", pf.errors([item(working=("2026-10-14", "F99999"))])[0])

    def test_dates_fit_the_state_and_a_gap_names_its_row(self):
        self.assertTrue(pf.errors([item(state="missing", rows="1")]))
        self.assertTrue(pf.errors([item(state="missing", working=("", ""))]))
        self.assertEqual(pf.errors([item(state="missing", working=("", ""), rows="1")]), [])

    def test_the_score_counts_partial_half_and_follows_the_dates(self):
        items = [item(partial=("2026-10-10", "F1"), working=("2026-10-20", "F2")),
                 item(state="missing", working=("", ""))]
        self.assertEqual([pf.score_on(items, d) for d in ("2026-10-09", "2026-10-10", "2026-10-20")], [0.0, 25.0, 50.0])
        self.assertEqual(pf.series(items), [("2026-10-06", 0.0), ("2026-10-10", 25.0), ("2026-10-20", 50.0)])

    def test_the_newest_release_keeps_its_label(self):
        near = [("v0.1.1", "2026-12-01"), ("v0.1.2", "2026-12-02"), ("v0.1.3", "2026-12-03")]
        marks = progress_chart.release_labels(near, lambda d: d - progress_chart.day("2026-12-01"), 40)
        self.assertEqual([m[2] for m in marks], [None, 1, 0])


if __name__ == "__main__":
    unittest.main()
