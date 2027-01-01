"""The push gate runs a test again only when it had passed and its process did not end."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parents[1]
BIN = 'grid-app::bin/grid-app'


def late(name, output='ok'):
    told = f'    test {name} ... ok\n\n    test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.01s\n'
    return (f'     TIMEOUT [ 600.141s] ( 904/3599) {BIN} {name}\n  stdout \u2500\u2500\u2500\n\n    running 1 test\n'
            + (told if output == 'ok' else output) + '\n    (test timed out)\n\n')


def log(blocks, summary, after=''):
    return ('        PASS [   0.023s] (   1/3599) ' + BIN + ' x::y\n' + blocks
            + f'     Summary [1278.088s] {summary}\n' + after + 'error: test run failed\n')


ONE = log(late('a::b'), '3599 tests run: 3598 passed (2 leaky), 1 timed out, 0 skipped',
          f'     TIMEOUT [ 600.141s] ( 904/3599) {BIN} a::b\n')
TWO = log(late('a::b') + late('c::d'), '3599 tests run: 3597 passed, 2 timed out, 0 skipped')


@unittest.skipUnless(os.name == 'nt', 'needs Windows PowerShell')
class HangTests(unittest.TestCase):
    def shell(self, calls):
        command = f". '{TOOLS / 'hang_rerun.ps1'}'; " + '; '.join(calls)
        done = subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', command],
                              capture_output=True, text=True, check=True)
        self.assertEqual(done.stderr, '')
        return done.stdout.splitlines()

    def test_which_runs_count_as_hung_only(self):
        many = [f'm::t{k}' for k in range(4)]
        cases = {
            'one': (ONE, 'a::b'),
            'two': (TWO, 'a::b c::d'),
            'colours': (ONE.replace('TIMEOUT', '\x1b[31mTIMEOUT\x1b[0m'), 'a::b'),
            'a failed test too': (log(late('a::b'), '3599 tests run: 3597 passed, 1 failed, 1 timed out, 0 skipped'), ''),
            'stopped at work': (log(late('a::b', '    still busy\n'), '9 tests run: 8 passed, 1 timed out, 0 skipped'), ''),
            'one ok, one at work': (log(late('a::b') + late('c::d', ''), '9 tests run: 7 passed, 2 timed out, 0 skipped'), ''),
            'another test said ok': (log(late('a::b', '    test a::bc ... ok\n'), '9 tests run: 8 passed, 1 timed out, 0 skipped'), ''),
            'four': (log(''.join(map(late, many)), '99 tests run: 95 passed, 4 timed out, 0 skipped'), ' '.join(many)),
            'not all run': (log(late('a::b'), '7/9 tests run: 6 passed, 1 timed out, 0 skipped'), ''),
            'another error': (ONE + 'error: could not compile `grid-app`\n', ''),
            'all passed': (log('', '9 tests run: 9 passed, 0 skipped'), ''),
            'empty': ('', ''),
        }
        with tempfile.TemporaryDirectory() as tmp:
            calls = []
            for number, (text, _) in enumerate(cases.values()):
                path = Path(tmp) / f'step [{number}].log'
                path.write_text(text, encoding='utf-8')
                calls.append(f"'[' + (@(Get-HungTest '{path}' | ForEach-Object {{ $_.Name }}) -join ' ') + ']'")
            said = self.shell(calls)
        self.assertEqual(dict(zip(cases, said)), {name: f'[{text}]' for name, (_, text) in cases.items()})

    def test_the_command_names_the_binary_and_the_test(self):
        tests = f"@([pscustomobject]@{{Binary='{BIN}';Name='a::b'}}, [pscustomobject]@{{Binary='{BIN}';Name='c::d'}})"
        self.assertEqual(
            self.shell([f"Get-HungTestCommand 'nextest run --workspace --bins --run-ignored all' {tests}"]),
            [f'nextest run --workspace --bins --run-ignored all -E "(binary_id(={BIN}) and test(=a::b)) or '
             f'(binary_id(={BIN}) and test(=c::d))"'])

    def test_the_second_run_must_pass_and_end(self):
        cases = {
            'both': ('2 tests run: 2 passed, 3597 skipped', True),
            'leaky': ('2 tests run: 2 passed (1 leaky), 3597 skipped', True),
            'one hung again': ('2 tests run: 1 passed, 1 timed out, 3597 skipped', False),
            'one failed': ('2 tests run: 1 passed, 1 failed, 3597 skipped', False),
            'one missing': ('1 test run: 1 passed, 3598 skipped', False),
        }
        with tempfile.TemporaryDirectory() as tmp:
            calls = []
            for number, (text, _) in enumerate(cases.values()):
                path = Path(tmp) / f'{number}.log'
                path.write_text(f'     Summary [   0.031s] {text}\n', encoding='utf-8')
                calls.append(f"Test-HungTestRerun '{path}' 2")
            said = self.shell(calls)
        self.assertEqual(dict(zip(cases, said)), {name: str(ok) for name, (_, ok) in cases.items()})


@unittest.skipUnless(os.name == 'nt', 'needs Windows PowerShell')
class RuleTests(unittest.TestCase):
    AGAIN = '     Summary [   0.031s] {} tests run: {} passed, 3597 skipped'
    FAILED = log(late('a::b'), '3599 tests run: 3597 passed, 1 failed, 1 timed out, 0 skipped')
    BUSY = log(late('a::b', '    still busy\n'), '9 tests run: 8 passed, 1 timed out, 0 skipped')

    def rule(self, text, allowed, again, code=0):
        """Passed, count, how often nextest was called, the note and the case lines."""
        with tempfile.TemporaryDirectory() as tmp:
            path, cases, calls = Path(tmp) / 'step.log', Path(tmp) / 'cases.log', Path(tmp) / 'calls'
            path.write_text(text, encoding='utf-8')
            command = (f". '{TOOLS / 'hang_rerun.ps1'}'; $r = Invoke-HungTestRerun '{path}' 'nextest run' {allowed} "
                       f"{{ param($c, $l) Add-Content -LiteralPath '{calls}' $c; Set-Content -LiteralPath $l '{again}'; {code} }} "
                       f"'{cases}' 'REPO HEAD test-workspace'; \"$($r.Passed) $($r.Count)\"; $r.Note")
            done = subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', command],
                                  capture_output=True, text=True, check=True)
            self.assertEqual(done.stderr, '')
            lines = [p.read_text(encoding='utf-8-sig').splitlines() if p.exists() else [] for p in (calls, cases)]
        first, note = (done.stdout.splitlines() + [''])[:2]
        return first, len(lines[0]), note, lines[1]

    def test_passed_but_hung_is_repeated_once(self):
        first, calls, note, cases = self.rule(TWO, 3, self.AGAIN.format(2, 2))
        self.assertEqual((first, calls), ('True 2', 1))
        self.assertIn(f'{BIN} a::b; {BIN} c::d; passed and ended', note)
        self.assertEqual(len(cases), 2)
        self.assertRegex(cases[0], r'^20\S+Z REPO HEAD test-workspace grid-app::bin/grid-app a::b: passed and ended')

    def test_failed_or_hung_at_work_is_not_repeated(self):
        for text in (self.FAILED, self.BUSY):
            self.assertEqual(self.rule(text, 3, self.AGAIN.format(1, 1)), ('False 0', 0, '', []))

    def test_hung_again_or_too_many_stops_the_gate(self):
        first, calls, note, cases = self.rule(ONE, 3, '     Summary [   9.0s] 1 test run: 0 passed, 1 timed out', 100)
        self.assertEqual((first, calls, len(cases)), ('False 1', 1, 1))
        self.assertIn('not clean when run again', note)
        first, calls, note, cases = self.rule(TWO, 1, self.AGAIN.format(2, 2))
        self.assertEqual((first, calls, len(cases)), ('False 2', 0, 2))
        self.assertIn('more than 3 in this gate', note)


class GateTests(unittest.TestCase):
    def test_the_gate_uses_it(self):
        gate = (TOOLS / 'prepush.ps1').read_text(encoding='utf-8-sig')
        self.assertIn("(Join-Path $PSScriptRoot 'hang_rerun.ps1')", gate)
        self.assertIn('$again = Invoke-HungTestRerun $log $s.Command ($HungTestMost - $hungTests)', gate)
        self.assertIn('if ($hangNote) { $status += $hangNote }', gate)


if __name__ == '__main__':
    unittest.main()
