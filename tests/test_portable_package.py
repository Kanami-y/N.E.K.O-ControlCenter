import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / 'build'))
import package_portable
import verify_lyrics_engine


class PortablePackageTests(unittest.TestCase):
    def test_check_center_returns_validated_center(self):
        with tempfile.TemporaryDirectory() as scratch:
            center = Path(scratch) / 'NekoControlCenter.Center.exe'
            pe = bytearray(512)
            struct.pack_into('<I', pe, 0x3c, 0x80)
            struct.pack_into('<H', pe, 0x80 + 24 + 68, 2)
            center.write_bytes(pe)
            result = subprocess.CompletedProcess([], 0, stdout=b'DOTISLE_HARDWARE_RENDERER=1\n')
            with mock.patch.object(package_portable.subprocess, 'run', return_value=result), \
                    mock.patch.object(package_portable.subprocess, 'CREATE_NO_WINDOW', 0, create=True):
                self.assertEqual(package_portable.check_center(Path(scratch)), center)

    def test_portable_main_uses_center_and_creates_docs_directory(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            binary = root / 'binary'
            binary.mkdir()
            center = binary / 'NekoControlCenter.Center.exe'
            center.write_bytes(b'center')
            for name in ('NekoControlCenter.exe', 'NekoControlCenter.Updater.exe', 'Uninstall.exe',
                         *package_portable.MODULES):
                (binary / name).write_bytes(name.encode())
            output = root / 'output'
            output.mkdir()
            version = '5.4.0'
            prefix = package_portable.artifact_prefix(version)
            notes = output / f'{prefix}-Notes.md'
            notes.write_text('- portable regression\n', encoding='utf-8')
            release_notes = root / 'release-notes.md'
            release_notes.write_text('- portable regression\n', encoding='utf-8')
            shader = root / 'shader'
            shader.mkdir()
            (shader / 'core.bin').write_bytes(b'shader')

            def fake_assets(source, target, **kwargs):
                target.mkdir(parents=True)
                (target / 'docs').mkdir()
                (target / 'fixture.bin').write_bytes(b'asset')

            def fake_copytree(source, target, **kwargs):
                target.mkdir(parents=True)
                (target / 'fixture.bin').write_bytes(b'fixture')

            def fake_archive(source, target, prefix):
                target.write_bytes(b'ota')

            def fake_portable(source, target):
                target.write_bytes(b'portable')

            argv = ['package_portable.py', '--binary-dir', str(binary), '--output', str(output),
                    '--work-dir', str(root / 'work'), '--version', version,
                    '--shader-cache', str(shader), '--release-notes', str(release_notes)]
            with mock.patch.object(sys, 'argv', argv), \
                    mock.patch.object(package_portable, 'check_center', return_value=center), \
                    mock.patch.object(package_portable, 'embed_icon'), \
                    mock.patch.object(package_portable, 'copy_runtime_assets', side_effect=fake_assets), \
                    mock.patch.object(package_portable.shutil, 'copytree', side_effect=fake_copytree), \
                    mock.patch.object(package_portable, 'create_portable', side_effect=fake_portable), \
                    mock.patch.object(package_portable, 'verify_portable'), \
                    mock.patch.object(package_portable, 'archive', side_effect=fake_archive), \
                    mock.patch.object(verify_lyrics_engine, 'verify'):
                package_portable.main()

            runtime = output / prefix
            self.assertEqual((runtime / 'NekoControlCenter.Center.exe').read_bytes(), b'center')
            self.assertTrue((runtime / 'docs/NEKO-INTEGRATION.md').is_file())
            self.assertTrue((runtime / 'docs/PLUGIN-DEVELOPMENT.md').is_file())
            self.assertTrue((output / f'{prefix}-Portable.7z').is_file())
            self.assertTrue((output / f'{prefix}-Portable.zip').is_file())
            inventory = json.loads((runtime / 'Assets/RuntimeFiles.json').read_text(encoding='utf-8'))
            self.assertIn('Assets/ShaderCache/Hybrid29/fixture.bin', inventory['files'])


if __name__ == '__main__':
    unittest.main()
