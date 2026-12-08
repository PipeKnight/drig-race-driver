"""Run the versioned gameplay scenario suite and report its results."""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from typing import NamedTuple

ROOT = Path(__file__).resolve().parents[1]
SUITE_VERSION = 1


class Scenario(NamedTuple):
    id: str
    description: str
    test: str | None
    requires_game_data: bool = False
    # A run of a grid-tools binary instead of a unit test (`run_command`):
    # "soak" or "race". These also need the private body-contact files.
    command: str | None = None


# Private inputs of the soak and race binaries: environment variable, file in local/, required.
PRIVATE = (
    ("GRID_CONTACT_DIRECTIONS", "body-contact-directions.bin", True),
    ("GRID_BODY_EVENT_PARAMETERS", "body-impact-parameters.bin", True),
    ("GRID_DEFORMATION_PARAMETERS", "deformation-parameters.bin", False),
    ("GRID_AI_CHARACTERISTICS", "ai-driver-characteristics.tsv", False),
)

SCENARIOS = (
    Scenario("lap-timing", "Three laps, best lap and finish time",
             "race::tests::lap_times_and_best_lap_follow_the_line_crossings"),
    Scenario("lapped-opponent", "A lapped opponent still owes the full race distance",
             "race::tests::lapped_cars_must_complete_the_full_distance"),
    Scenario("timed-race", "A timed race ends at the limit and ranks by progress",
             "race::tests::a_time_limited_race_ends_at_the_limit_and_ranks_by_progress"),
    Scenario("flashback-limit", "Jumping in uses one flashback until the allowance runs out",
             "flashback::tests::each_jump_in_uses_one_until_none_remain"),
    Scenario("drift-scoring", "A drift accumulates score, changes rating and banks points",
             "drift::tests::a_single_drift_scores_steps_ratings_and_banks_after_the_combo_time"),
    Scenario("career-payout", "An event pays prize money, reputation and sponsors",
             "career::tests::an_event_pays_prize_reputation_sponsors_and_drains_the_pot"),
    Scenario("bmw-tour-grid", "BMW Si Tour layout order, lap counts and starting field",
             "career::tests::bmw_si_tour_draw_and_field_follow_the_original", True),
    Scenario("le-mans-payout", "Le Mans pays by class out of the event prize pool",
             "career::tests::routine_b_pays_the_le_mans_24_hours_by_class_from_the_whole_pot", True),
    Scenario("rookie-career", "Driver offers lead to forming a team with the shipped career tables",
             "career::tests::a_rookie_career_runs_on_the_shipped_data", True),
    Scenario("drift-settings", "The shipped drift settings match the decoded values",
             "drift::tests::shipped_drift_xml_matches_the_decoded_values", True),
    Scenario("traffic-jarama", "Jarama route 1, quick seed 22: 5,000 ticks with no soak failure",
             None, True, "soak"),
    Scenario("donington-race", "Donington route 0: 12 AI Lacettis, one lap, all cars finish "
             "within 12,000 ticks without physics failure", None, True, "race"),
)


def private_files():
    """The private inputs from the environment or local/ (this checkout, then the
    main checkout's, as tools/prepush.ps1 does); None without the required ones."""
    common = subprocess.run(["git", "rev-parse", "--path-format=absolute", "--git-common-dir"],
                            cwd=ROOT, capture_output=True, text=True)
    folders = [ROOT / "local"]
    if common.returncode == 0 and common.stdout.strip():
        folders.append(Path(common.stdout.strip()).parent / "local")
    found = {}
    for variable, name, required in PRIVATE:
        path = os.environ.get(variable)
        if not path:
            path = next((str(f / name) for f in folders if (f / name).is_file()), None)
        if path:
            found[variable] = path
        elif required:
            return None
    return found


def build_binaries():
    command = ["cargo", "build", "--locked", "--release", "-p", "grid-tools", "--bin", "grid-soak",
               "--bin", "grid-opponent-race", "--message-format=json-render-diagnostics"]
    build = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, text=True,
                           check=True, timeout=1800)
    binaries = {}
    for line in build.stdout.splitlines():
        message = json.loads(line)
        if message["reason"] == "compiler-artifact" and message.get("executable"):
            binaries[message["target"]["name"]] = message["executable"]
    if not {"grid-soak", "grid-opponent-race"} <= binaries.keys():
        raise ValueError("expected the grid-soak and grid-opponent-race executables")
    return binaries


def race_verdict(output, returncode):
    """None when all 12 cars finished before the tick limit, else why not."""
    if returncode != 0:
        return f"exit code {returncode}"
    if "race finalized" in output:
        return "the race hit the tick limit"
    results = [line.split(None, 3) for line in output.splitlines()
               if line.startswith("classification ")]
    if len(results) != 12:
        return f"{len(results)} classified cars, expected 12"
    for fields in results:
        result = fields[3].strip() if len(fields) > 3 else ""
        # A finish is the winner's time or a gap; DNF, Wrecked, running or (est.) are not.
        if not re.fullmatch(r"\+?[0-9:.]+", result):
            return f"not a finish: {' '.join(fields[1:])}"
    return None


def run_command(binaries, scenario, game_root, private):
    env = {**os.environ, **private}
    out = ROOT / "local" / "scenario-progress" / scenario.id
    out.mkdir(parents=True, exist_ok=True)
    if scenario.command == "soak":
        command = [binaries["grid-soak"], "run", "--seed", "22", "--profile", "quick",
                   "--ticks", "5000", "--quiet", "--out", str(out), "--game-root", str(game_root)]
    else:
        env["GRID_RACE_LAPS"] = "1"
        command = [binaries["grid-opponent-race"], str(game_root),
                   private["GRID_CONTACT_DIRECTIONS"], private["GRID_BODY_EVENT_PARAMETERS"],
                   "12", "12000", "ai"]
    try:
        result = subprocess.run(command, cwd=ROOT, env=env, text=True, capture_output=True,
                                timeout=1200)
    except subprocess.TimeoutExpired:
        print(f"{scenario.id}: timed out", file=sys.stderr)
        return "failed"
    (out / "output.log").write_text(result.stdout + result.stderr, encoding="utf-8")
    if scenario.command == "soak":
        failure = None if result.returncode == 0 else f"exit code {result.returncode}"
    else:
        failure = race_verdict(result.stdout, result.returncode)
    if failure is None:
        return "passed"
    print(f"{scenario.id}: {failure} (full output: {out / 'output.log'})", file=sys.stderr)
    return "failed"


def build_harness():
    command = ["cargo", "test", "--locked", "--release", "-p", "grid-tools", "--lib",
               "--no-run", "--message-format=json-render-diagnostics"]
    build = subprocess.run(command, cwd=ROOT, stdout=subprocess.PIPE, text=True,
                           check=True, timeout=900)
    executables = []
    for line in build.stdout.splitlines():
        message = json.loads(line)
        if (message["reason"] == "compiler-artifact" and message.get("executable")
                and message["target"]["name"] == "grid_tools" and message["profile"]["test"]):
            executables.append(message["executable"])
    if len(executables) != 1:
        raise ValueError("expected exactly one grid-tools unit test executable")
    return executables[0]


def run_scenario(executable, binaries, private, scenario, game_root):
    if scenario.requires_game_data and game_root is None:
        return "not_run"
    if scenario.command is not None:
        return "not_run" if private is None else run_command(binaries, scenario, game_root, private)
    if scenario.test is None:
        return "not_run"

    command = [executable, "--exact", scenario.test, "--color", "never", "--format", "pretty"]
    env = os.environ.copy()
    env.pop("GRID_GAME_ROOT", None)
    if scenario.requires_game_data:
        env["GRID_GAME_ROOT"] = str(game_root)
        command.append("--ignored")
    try:
        result = subprocess.run(command, cwd=ROOT, env=env, text=True, capture_output=True,
                                timeout=120)
    except subprocess.TimeoutExpired:
        print(f"{scenario.id}: timed out", file=sys.stderr)
        return "failed"

    if result.returncode == 0 and f"test {scenario.test} ... ok" in result.stdout.splitlines():
        return "passed"
    print(f"{scenario.id}: {scenario.test} did not pass", file=sys.stderr)
    print(result.stdout + result.stderr, file=sys.stderr)
    return "failed"


def counts(results):
    total = len(results)
    passed = sum(case["status"] == "passed" for case in results)
    return {
        "total": total,
        "passed": passed,
        "failed": sum(case["status"] == "failed" for case in results),
        "not_run": sum(case["status"] == "not_run" for case in results),
        "percent": round(100 * passed / total, 2),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game-root", type=Path, help="include checks requiring a local copy of GRID")
    parser.add_argument("--json", type=Path, help="write a machine-readable copy of the report")
    args = parser.parse_args()
    if args.game_root is not None and not args.game_root.is_dir():
        parser.error("--game-root must point to the original GRID data directory")
    game_root = args.game_root.resolve() if args.game_root is not None else None

    try:
        revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
        executable = build_harness()
        private = private_files() if game_root is not None else None
        binaries = build_binaries() if private is not None else None
        results = [
            {**case._asdict(),
             "status": run_scenario(executable, binaries, private, case, game_root)}
            for case in SCENARIOS
        ]
        report = {
            "metric": "fixed_gameplay_scenarios",
            "suite_version": SUITE_VERSION,
            "revision": revision,
            **counts(results),
            "without_game_data": counts([case for case in results if not case["requires_game_data"]]),
            "with_game_data": counts([case for case in results if case["requires_game_data"]]),
            "scenarios": results,
        }
        if args.json:
            args.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")

    print(f"## Fixed gameplay scenarios v{SUITE_VERSION}\n")
    print(f"Commit: `{revision}`\n")
    if game_root is None:
        capped = sum(case.test is not None and not case.requires_game_data for case in SCENARIOS)
        print(f"Run without game data: at most {capped} of {len(SCENARIOS)} scenarios can pass here; "
              "the rest need a local copy of GRID (`--game-root`) or have no automated check yet.\n")
    print("| Scope | Passed | Failed | Not run | Total | Verified |")
    print("| --- | ---: | ---: | ---: | ---: | ---: |")
    for label, row in (
        ("All scenarios", report),
        ("Without game data", report["without_game_data"]),
        ("With game data", report["with_game_data"]),
    ):
        print(f"| {label} | {row['passed']} | {row['failed']} | {row['not_run']} | "
              f"{row['total']} | {row['percent']:.2f}% |")
    print("\n| Scenario | Check | Result |")
    print("| --- | --- | --- |")
    for case in results:
        status = case["status"].replace("_", " ")
        if case["status"] == "not_run":
            if case["command"] is not None and game_root is not None:
                status += " (needs the private body-contact files)"
            elif case["test"] is None and case["command"] is None:
                status += " (no automated check)"
            else:
                status += " (needs game data)"
        print(f"| `{case['id']}` | {case['description']} | {status} |")
    print("\nVerified percentage is passed scenarios divided by all scenarios in the group; without game data")
    print("it is capped by the scenarios that need it (docs/PROGRESS.md).")
    return int(report["failed"] > 0)


if __name__ == "__main__":
    sys.exit(main())
