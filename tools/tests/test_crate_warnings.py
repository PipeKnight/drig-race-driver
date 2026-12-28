"""The push gate finds compiler warnings from crates/ in a cargo log and ignores all others."""

import os
from pathlib import Path
import re
import subprocess
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parents[1]
OURS = '''warning: field `frame_ms` is never read
   --> crates\\grid-app\\src\\render_scale.rs:194:5
    |
188 | struct Watch {
    |        ----- field in this struct

'''
THEIRS = '''warning: unnecessary qualification
   --> third_party\\wgpu-hal\\src\\vulkan\\device.rs:794:24
    |
note: the lint level is defined here
   --> crates/grid-app/src/lib.rs:1:1

'''
COUNT = 'warning: `grid-app` (bin "grid-app") generated 1 warning\n    Finished `release` profile in 3.2s\n'


@unittest.skipUnless(os.name == 'nt', 'needs Windows PowerShell')
class CrateWarningTests(unittest.TestCase):
    def found(self, text):
        with tempfile.TemporaryDirectory() as tmp:
            log = Path(tmp) / 'build [1].log'
            log.write_text(text, encoding='utf-8')
            command = f". '{TOOLS / 'crate_warnings.ps1'}'; Get-CrateWarnings '{log}'"
            done = subprocess.run(['powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-Command', command],
                                  capture_output=True, text=True, check=True)
        self.assertEqual(done.stderr, '')
        return done.stdout.splitlines()

    def test_our_warning_is_named_once(self):
        self.assertEqual(self.found(THEIRS + OURS + OURS + COUNT),
                         ['crates\\grid-app\\src\\render_scale.rs:194:5: field `frame_ms` is never read'])

    def test_linux_paths_colours_and_lint_names(self):
        text = '\x1b[33mwarning[unused]\x1b[0m: unused import\n  \x1b[34m--> \x1b[0mcrates/grid-world/src/a.rs:3:5\n'
        self.assertEqual(self.found(text), ['crates/grid-world/src/a.rs:3:5: unused import'])

    def test_other_warnings_do_not_count(self):
        self.assertEqual(self.found(THEIRS + COUNT), [])
        self.assertEqual(self.found('test prints --> crates\\x.rs:1:1\n   --> crates\\x.rs:1:1\n'), [])
        self.assertEqual(self.found(''), [])

    def test_the_gate_reads_every_build_step(self):
        gate = (TOOLS / 'prepush.ps1').read_text(encoding='utf-8-sig')
        self.assertIn("(Join-Path $PSScriptRoot 'crate_warnings.ps1')", gate)
        self.assertEqual(len(re.findall(r'\{ Get-CrateWarnings \$log \}', gate)), 1)
        self.assertRegex(gate, r'if \(\$crateWarnings\.Count\) \{ \$code = 1 \}')


if __name__ == '__main__':
    unittest.main()
