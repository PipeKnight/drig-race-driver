"""Exercise tools/check_public_apk.py on synthetic APKs: a code-only layout passes, game data fails closed.

    py -I tools/tests/test_check_public_apk.py
"""

import hashlib
import importlib.util
import io
import tempfile
import unittest
import zipfile
from contextlib import redirect_stdout
from pathlib import Path

SPEC = importlib.util.spec_from_file_location("check_public_apk", Path(__file__).parents[1] / "check_public_apk.py")
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)

GAME_BYTES = b"not a real game file, only its stand-in"
CODE_ONLY = {
    "AndroidManifest.xml": b"<manifest/>",
    "classes.dex": b"dex",
    "classes2.dex": b"dex2",
    "resources.arsc": b"arsc",
    "res/layout/main.xml": b"<x/>",
    "META-INF/CERT.RSA": b"sig",
    "kotlin/collections/collections.kotlin_builtins": b"k",
    "lib/arm64-v8a/libgrid_android.so": b"\x7fELF",
    "assets/grid-import/import.txt": b"grid-import 1\n",
    "assets/grid-import/content.txt": b"grid-content 1\n",
    "assets/grid-import/settings.ini": b"[input]\n",
    "assets/dexopt/baseline.prof": b"pro",
    "assets/dexopt/baseline.profm": b"prm",
    "DebugProbesKt.bin": b"probe",
}


class CheckPublicApkTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory(prefix="drig apk test ")
        root = Path(self.dir.name)
        self.manifest = root / "import.txt"
        sha = hashlib.sha256(GAME_BYTES).hexdigest()
        self.content = root / "content.txt"
        added = hashlib.sha256(b"another track").hexdigest()
        self.content.write_text(f"grid-content 1\nversion {'0' * 64}\ntrack\teurope/milan\tMilan\n13\t{added}\ttracks/m.pssg\ttrack:europe/milan\n", encoding="utf-8")
        self.manifest.write_text(f"grid-import 1\nversion {'0' * 64}\n{len(GAME_BYTES)}\t{sha}\tpssg/track.pssg\n", encoding="utf-8")
        self.root = root

    def tearDown(self):
        self.dir.cleanup()

    def run_check(self, entries):
        apk = self.root / "test.apk"
        with zipfile.ZipFile(apk, "w") as z:
            for name, data in entries.items():
                z.writestr(name, data)
        out = io.StringIO()
        with redirect_stdout(out):
            code = MOD.main([str(apk), "--manifest", str(self.manifest), "--manifest", str(self.content)])
        return code, out.getvalue()

    def test_code_only_layout_passes(self):
        code, out = self.run_check(CODE_ONLY)
        self.assertEqual(code, 0, out)
        self.assertIn("public_apk=pass", out)

    def test_private_bundle_fails(self):
        code, out = self.run_check({**CODE_ONLY, "assets/grid-data/bundle.txt": b"grid-bundle 1\n"})
        self.assertEqual(code, 1)
        self.assertIn("asset", out)
        self.assertIn("bundle", out)

    def test_renamed_game_file_is_caught_by_hash(self):
        code, out = self.run_check({**CODE_ONLY, "res/raw/innocent.png": GAME_BYTES})
        self.assertEqual(code, 1)
        self.assertIn("game-file:pssg/track.pssg", out)

    def test_a_file_of_an_added_track_is_caught_too(self):
        code, out = self.run_check({**CODE_ONLY, "res/raw/innocent.png": b"another track"})
        self.assertEqual(code, 1)
        self.assertIn("game-file:tracks/m.pssg", out)

    def test_build_output_names_are_exact(self):
        code, out = self.run_check({**CODE_ONLY, "assets/dexopt/track.prof": b"x", "lib/DebugProbesKt.bin": b"y"})
        self.assertEqual(code, 1)
        self.assertIn("asset\tassets/dexopt/track.prof", out)
        self.assertIn("lib/DebugProbesKt.bin", out)

    def test_build_output_with_game_bytes_is_caught(self):
        code, out = self.run_check({**CODE_ONLY, "DebugProbesKt.bin": GAME_BYTES})
        self.assertEqual(code, 1)
        self.assertIn("game-file:pssg/track.pssg", out)

    def test_game_extension_outside_assets_fails(self):
        code, out = self.run_check({**CODE_ONLY, "res/raw/track.pssg": b"other"})
        self.assertEqual(code, 1)
        self.assertIn("extension", out)

    def test_other_abi_fails(self):
        code, out = self.run_check({**CODE_ONLY, "lib/x86_64/libgrid_android.so": b"\x7fELF"})
        self.assertEqual(code, 1)
        self.assertIn("abi", out)

    def test_missing_native_library_fails(self):
        entries = {k: v for k, v in CODE_ONLY.items() if not k.startswith("lib/")}
        code, out = self.run_check(entries)
        self.assertEqual(code, 1)
        self.assertIn("no-native-library", out)

    def test_empty_manifest_fails(self):
        self.manifest.write_text("grid-import 1\nversion x\n", encoding="utf-8")
        code, out = self.run_check(CODE_ONLY)
        self.assertEqual(code, 1)
        self.assertIn("manifest-empty", out)


if __name__ == "__main__":
    unittest.main()
