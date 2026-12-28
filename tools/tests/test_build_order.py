"""With little free memory the push gate builds the grid-app binary before its test program."""

import os
from pathlib import Path
import re
import subprocess
import unittest

TOOLS = Path(__file__).resolve().parents[1]
APP = 'test --release -p grid-app --lib --bins --test * --no-fail-fast --no-run'
WORKSPACE = 'test --workspace --release --lib --test * --bin grid-app --no-fail-fast --no-run'


@unittest.skipUnless(os.name == 'nt', 'needs Windows PowerShell')
class BuildOrderTests(unittest.TestCase):
    def orders(self, *cases):
        calls = '; '.join(f"'[' + (Get-AppBuildOrder '{command}' {free}) + ']'" for command, free in cases)
        done = subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command',
                               f". '{TOOLS / 'build_order.ps1'}'; {calls}"], capture_output=True, text=True, check=True)
        self.assertEqual(done.stderr, '')
        return [line[1:-1] for line in done.stdout.splitlines()]

    def test_the_limit_decides_for_both_test_builds(self):
        self.assertEqual(self.orders((APP, 0.4), (APP, 23.9), (APP, 24), (APP, 60), (WORKSPACE, 10), (WORKSPACE, 30)),
                         ['apart', 'apart', 'together', 'together', 'apart', 'together'])

    def test_other_commands_stay_as_they_are(self):
        self.assertEqual(self.orders(('build --release -p grid-app --bin grid-app', 1),
                                     ('test --release -p grid-formats --lib --test * --no-fail-fast --no-run', 1),
                                     ('nextest run --release -p grid-app --lib --bins', 1),
                                     ('clippy --release -p grid-app --all-targets -- -D warnings', 1)), [''] * 4)

    def test_the_gates_own_commands_are_recognised(self):
        gate = (TOOLS / 'prepush.ps1').read_text(encoding='utf-8-sig')
        self.assertIn("(Join-Path $PSScriptRoot 'build_order.ps1')", gate)
        app = re.search(r"\$appTest = '(.*?) -- ", gate).group(1)
        workspace = re.search(r"Add-Test 'test-workspace' '(.*?) -- ", gate).group(1)
        self.assertEqual(self.orders((f'{app} --no-run', 5), (f'{workspace} --no-run', 5)), ['apart', 'apart'])
        binary = re.search(r"\$script:AppBinaryCommand = '(.*?)'", (TOOLS / 'build_order.ps1').read_text(encoding='utf-8')).group(1)
        self.assertIn(f"Add-Step 'build-grid-app' 'cargo' '{binary}'", gate)


if __name__ == '__main__':
    unittest.main()
