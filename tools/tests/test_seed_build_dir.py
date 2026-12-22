"""A seeded build dir keeps unchanged path crates Fresh and never keeps old code.

Builds a throwaway workspace of three tiny crates with the real cargo (a few seconds).
"""

import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

TOOLS = Path(__file__).resolve().parents[1]


def run(cwd, *cmd, **env):
    done = subprocess.run([str(c) for c in cmd], cwd=cwd, env={**os.environ, **{k: str(v) for k, v in env.items()}},
                          capture_output=True, text=True)
    if done.returncode:
        raise AssertionError(f'{cmd}: {done.stdout}\n{done.stderr}')
    return done.stdout + done.stderr


def powershell(cwd, *args, **env):
    return run(cwd, 'powershell', '-NoProfile', '-ExecutionPolicy', 'Bypass', *args, **env)


@unittest.skipUnless(os.name == 'nt' and shutil.which('cargo'), 'needs Windows and cargo')
class SeedBuildDirTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.tmp = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        cls.root = Path(cls.tmp.name).resolve()
        cls.repo = cls.root / 'repo'
        files = {
            '.gitignore': 'target\n',
            'Cargo.toml': '[workspace]\nmembers = ["grid-app"]\nexclude = ["third_party"]\nresolver = "2"\n',
            'grid-app/Cargo.toml': '[package]\nname = "grid-app"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n'
                                   'scripted = { path = "../third_party/scripted" }\nplain = { path = "../third_party/plain" }\n',
            'grid-app/src/main.rs': 'fn main() { println!("{} {}", scripted::V, plain::V) }\n',
            # A build script without rerun-if lines, as in naga and wgpu.
            'third_party/scripted/build.rs': 'fn main() {}\n',
        }
        for name in 'scripted', 'plain':
            files[f'third_party/{name}/Cargo.toml'] = f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n'
            files[f'third_party/{name}/src/lib.rs'] = 'pub const V: &str = "old";\n'
        for path, text in files.items():
            (cls.repo / path).parent.mkdir(parents=True, exist_ok=True)
            (cls.repo / path).write_text(text)
        run(cls.repo, 'cargo', 'generate-lockfile')
        cls.git(cls.repo, 'init', '-q')
        cls.commit(cls.repo)

        # The seed, as build_seed.ps1 makes it.
        cls.seed = cls.root / 'seed'
        checkout = cls.checkout('seed-checkout')
        pin = '. {0}; foreach ($c in Get-VendorCrates "{1}" HEAD) {{ if (-not $c.Same) {{ throw $c.Name }}; Set-VendorTimes $c.Path }}'
        powershell(checkout, '-Command', pin.format(TOOLS / 'vendor_times.ps1', checkout))
        run(checkout, 'cargo', 'build', '--release', CARGO_BUILD_BUILD_DIR=cls.seed)
        revision = cls.git(checkout, 'rev-parse', 'HEAD').strip()
        (cls.seed / 'seed.json').write_text(json.dumps({'revision': revision, 'vendor_times': True}))
        for name in 'scripted', 'plain':
            unit = cls.seed / 'aarch64-linux-android/release/.fingerprint' / f'{name}-0123456789abcdef'
            unit.mkdir(parents=True)
            (unit / 'unit').write_text('')

    @classmethod
    def tearDownClass(cls):
        cls.tmp.cleanup()

    @classmethod
    def git(cls, cwd, *args):
        return run(cwd, 'git', '-c', 'user.name=t', '-c', 'user.email=t@example.invalid', '-c', 'core.autocrlf=false', *args)

    @classmethod
    def commit(cls, cwd):
        cls.git(cwd, 'add', '-A')
        cls.git(cwd, 'commit', '-qm', 'x')

    @classmethod
    def checkout(cls, name):
        cls.git(cls.repo, 'worktree', 'add', '-q', '--detach', cls.root / name)
        return cls.root / name

    def seed_dir(self, checkout, *args):
        return powershell(checkout, '-File', TOOLS / 'seed_build_dir.ps1', '-Source', self.seed, *args,
                          CARGO_BUILD_BUILD_DIR=self.root / f'{checkout.name}-build')

    def build(self, checkout):
        """The crates cargo compiled, and what the program prints."""
        log = run(checkout, 'cargo', 'build', '--release', '-v', CARGO_BUILD_BUILD_DIR=self.root / f'{checkout.name}-build')
        compiled = {line.split()[1] for line in log.splitlines() if line.split()[:1] == ['Compiling']}
        return compiled, run(checkout, checkout / 'target/release/grid-app.exe').strip()

    def test_unchanged_crates_stay_fresh_and_a_later_edit_rebuilds(self):
        checkout = self.checkout('same')
        self.seed_dir(checkout)
        self.assertEqual(self.build(checkout), ({'grid-app'}, 'old old'))
        (checkout / 'third_party/scripted/src/lib.rs').write_text('pub const V: &str = "new";\n')
        self.assertEqual(self.build(checkout), ({'scripted', 'grid-app'}, 'new old'))

    def changed(self, name, commit):
        """A checkout whose `plain` differs from the seed, with file times older than the seed's build."""
        checkout = self.checkout(name)
        source = checkout / 'third_party/plain/src/lib.rs'
        source.write_text('pub const V: &str = "new";\n')
        if commit:
            self.commit(checkout)
        for path in (checkout / 'third_party/plain').rglob('*'):
            os.utime(path, (1.5e9, 1.5e9))
        return checkout

    def test_changed_crates_older_than_the_seed_rebuild(self):
        for name, commit in ('committed', True), ('uncommitted', False):
            with self.subTest(name):
                checkout = self.changed(name, commit)
                self.assertIn('rebuild: plain', self.seed_dir(checkout))
                self.assertEqual(self.build(checkout), ({'plain', 'grid-app'}, 'old new'))

    def test_android_top_up_leaves_out_changed_crates(self):
        checkout = self.changed('android', True)
        self.seed_dir(checkout)
        self.seed_dir(checkout, '-Android')
        units = self.root / 'android-build/aarch64-linux-android/release/.fingerprint'
        self.assertEqual([unit.name for unit in units.iterdir()], ['scripted-0123456789abcdef'])


if __name__ == '__main__':
    unittest.main()
