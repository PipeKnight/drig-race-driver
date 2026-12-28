"""The push gate tells a program that Windows could not start from an error in the code."""

import os
from pathlib import Path
import subprocess
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parents[1]
LINK = '''   Compiling grid-app v0.1.0
error: linking with `rust-lld.exe` failed: exit code: 0xc0000142
  |
  = note: "rust-lld.exe" "-flavor" "link"

error: could not compile `grid-app` (test "view_encoder") due to 1 previous error
warning: build failed, waiting for other jobs to finish...
'''
TYPE = 'error[E0308]: mismatched types\n --> crates\\grid-app\\src\\a.rs:1:1\n'
TEXT = 'Windows could not start a process (0xC0000142'


@unittest.skipUnless(os.name == 'nt', 'needs Windows PowerShell')
class StartFailureTests(unittest.TestCase):
    def test_which_failures_are_named(self):
        cases = {
            'link': (101, LINK, f'{TEXT}); run the gate again'),
            'four links': (101, LINK * 4, f'{TEXT}, 4 times); run the gate again'),
            'colours': (101, LINK.replace('error:', '\x1b[31merror\x1b[0m:'), f'{TEXT}); run the gate again'),
            'cargo itself, no log': (-1073741502, None, f'{TEXT}); run the gate again'),
            'unsigned exit code': (3221225794, '', f'{TEXT}); run the gate again'),
            'a real error too': (101, LINK + TYPE, ''),
            'a real error only': (101, TYPE, ''),
            'another link error': (101, LINK.replace('0xc0000142', '1'), ''),
            'a failed test too': (100, LINK + '        FAIL [   0.010s] grid-app a::b\n', ''),
            'a failed step without the code': (1, 'nothing\n', ''),
        }
        with tempfile.TemporaryDirectory() as tmp:
            calls = []
            for number, (code, text, _) in enumerate(cases.values()):
                log = Path(tmp) / f'step [{number}].log'
                if text is not None:
                    log.write_text(text, encoding='utf-8')
                calls.append(f"'[' + (Get-StartFailure {code} '{log}') + ']'")
            command = f". '{TOOLS / 'start_failures.ps1'}'; " + '; '.join(calls)
            done = subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', command],
                                  capture_output=True, text=True, check=True)
        self.assertEqual(done.stderr, '')
        self.assertEqual(dict(zip(cases, done.stdout.splitlines())),
                         {name: f'[{text}]' for name, (_, _, text) in cases.items()})


class GateTests(unittest.TestCase):
    def test_the_gate_and_push_main_say_it(self):
        gate = (TOOLS / 'prepush.ps1').read_text(encoding='utf-8-sig')
        self.assertIn("(Join-Path $PSScriptRoot 'start_failures.ps1')", gate)
        self.assertIn('$noStart = Get-StartFailure $code $log', gate)
        push = (TOOLS / 'push_main.ps1').read_text(encoding='utf-8-sig')
        self.assertIn(f"FAIL \\(.*{TEXT.split(' (')[0]}'", push)
        self.assertEqual(push.count('-match $NoStart'), 2)


if __name__ == '__main__':
    unittest.main()
