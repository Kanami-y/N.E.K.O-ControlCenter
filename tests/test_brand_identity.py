from __future__ import annotations

import json
import unittest
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


class BrandIdentityTests(unittest.TestCase):
    def test_rust_and_build_share_product_identity(self) -> None:
        rust = (ROOT / "Rust/crates/lyric-core/src/brand.rs").read_text(encoding="utf-8")
        branding = (ROOT / "build/branding.py").read_text(encoding="utf-8")

        for expected in (
            'pub const DISPLAY_NAME: &str = "N.E.K.O 控制中心";',
            'pub const PRODUCT_ID: &str = "NekoControlCenter";',
            'pub const EXE: &str = "NekoControlCenter.exe";',
            'pub const CENTER_EXE: &str = "NekoControlCenter.Center.exe";',
        ):
            self.assertIn(expected, rust)
        self.assertIn("PRODUCT = 'NekoControlCenter'", branding)
        self.assertIn("APP_NAME = 'N.E.K.O 控制中心'", branding)
        self.assertIn("REPOSITORY = 'Kanami-y/N.E.K.O-ControlCenter'", branding)

    def test_installer_defaults_to_new_identity(self) -> None:
        installer = (ROOT / "build/installer.iss").read_text(encoding="utf-8")
        for expected in (
            '#define AppId "NekoControlCenter"',
            'AppName=N.E.K.O 控制中心',
            'AppPublisher=N.E.K.O contributors',
            '#define OutputBase "NekoControlCenter-" + AppVersion + "-Setup"',
        ):
            self.assertIn(expected, installer)

    def test_update_endpoints_do_not_use_upstream_repository(self) -> None:
        for name in ("UpdateSources.json", "UpdateManifest.json"):
            payload = (ROOT / "Assets" / name).read_text(encoding="utf-8")
            self.assertNotIn("Heiamer/DotIsle", payload)
            self.assertNotIn("Heiamer/Dotisle", payload)
        sources = json.loads((ROOT / "Assets/UpdateSources.json").read_text(encoding="utf-8"))
        self.assertEqual(
            sources["githubRepository"],
            "https://github.com/Kanami-y/N.E.K.O-ControlCenter",
        )

    def test_verify_only_release_notes_use_new_brand_and_change_list(self) -> None:
        notes = (ROOT / "release-notes/N.E.K.O-Modular-Verification.md").read_text(encoding="utf-8")
        self.assertIn("N.E.K.O 控制中心", notes)
        self.assertTrue(any(line.startswith("- ") and line[2:].strip() for line in notes.splitlines()))


if __name__ == "__main__":
    unittest.main()
