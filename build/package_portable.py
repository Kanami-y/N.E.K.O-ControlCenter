"""Build only the portable N.E.K.O distribution (runtime dir + 7z + OTA zip).

Mirrors the runtime assembly of package_release.py but skips Inno Setup and the
installer comparison, so a portable package can be produced for manual checks.
"""
from pathlib import Path
import argparse, hashlib, json, os, shutil, struct, subprocess

# Prefer Windows' libarchive bsdtar over Git's GNU tar (no 7zip writer).
os.environ['PATH'] = os.pathsep.join([r'C:\Windows\System32', os.environ.get('PATH', '')])

from package_release import copy_runtime_assets, archive, write_runtime_inventory
from branding import (CENTER_NAMES, MAIN_NAMES, SETUP_NAMES, UNINSTALL_NAMES, UPDATER_NAMES,
                      artifact_prefix, icon_path, require_file)
from pe_resources import embed_icon
from portable_archive import create_portable, hashes, verify_portable

MODULES = ['dotisle_core.dll', 'dotisle_desktop.dll', 'dotisle_focus.dll', 'dotisle_todos.dll',
           'dotisle_music.dll', 'dotisle_lyrics.dll', 'dotisle_notifications.dll',
           'dotisle_history.dll', 'dotisle_automation.dll', 'dotisle_devices.dll',
           'dotisle_osd.dll', 'dotisle_sound.dll', 'dotisle_widgets.dll',
           'dotisle_themes.dll', 'dotisle_glow.dll']


def sha(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def check_center(binary_dir):
    center = require_file(binary_dir, CENTER_NAMES, 'Go control center')
    if center.stat().st_size == 0:
        raise RuntimeError('Build the Go control center before packaging')
    pe = center.read_bytes()
    offset = struct.unpack_from('<I', pe, 0x3c)[0]
    if struct.unpack_from('<H', pe, offset + 24 + 68)[0] != 2:
        raise RuntimeError('Center must use the Windows GUI subsystem (-H=windowsgui)')
    renderer = subprocess.run([str(center.resolve()), '--check-renderer-build'],
                              capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
    if renderer.returncode != 0 or renderer.stdout.strip() != b'DOTISLE_HARDWARE_RENDERER=1':
        raise RuntimeError('Center is missing the production MyGo renderer patch; run Go/settings-center/build.cmd')
    return center


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--binary-dir', type=Path, required=True)
    ap.add_argument('--output', type=Path, required=True)
    ap.add_argument('--work-dir', type=Path, required=True)
    ap.add_argument('--version', required=True)
    ap.add_argument('--shader-cache', type=Path, required=True)
    ap.add_argument('--release-notes', type=Path, required=True)
    ap.add_argument('--legacy-compat', action='store_true')
    args = ap.parse_args()

    root = Path(__file__).resolve().parents[1]
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    center = check_center(args.binary_dir)

    from verify_lyrics_engine import verify as verify_lyrics_engine
    verify_lyrics_engine(args.binary_dir)

    name = artifact_prefix(args.version)
    runtime = out / name
    if runtime.exists():
        raise RuntimeError(f'Runtime directory already exists: {runtime}')
    runtime.mkdir()

    for candidates, shipped in ((MAIN_NAMES, 'NekoControlCenter.exe'),
                                (UPDATER_NAMES, 'NekoControlCenter.Updater.exe'),
                                (UNINSTALL_NAMES, 'Uninstall.exe')):
        built = require_file(args.binary_dir, candidates, shipped)
        target = runtime / shipped
        shutil.copy2(built, target)
        embed_icon(target, icon_path(root))
    shutil.copy2(center, runtime / 'NekoControlCenter.Center.exe')
    for module in MODULES:
        shutil.copy2(args.binary_dir / module, runtime / module)

    copy_runtime_assets(root / 'Assets', runtime / 'Assets', include_legacy_branding=args.legacy_compat)
    shutil.copytree(args.shader_cache, runtime / 'Assets/ShaderCache/Hybrid29')
    shutil.copytree(root / 'licenses', runtime / 'licenses')
    shutil.copy2(root / 'build/e_sqlite3.dll', runtime / 'e_sqlite3.dll')
    for doc in ['README.md', 'GESTURE-TUTORIAL.md', 'NETEASE-SEEKFIX.md', 'CHANGELOG.md',
                'LICENSE', 'FONT-NOTICE.md', 'THIRD-PARTY-NOTICES.md', 'REWRITE.md']:
        shutil.copy2(root / doc, runtime / doc)
    (runtime / 'docs').mkdir(exist_ok=True)
    for doc in ['PLUGIN-DEVELOPMENT.md', 'UNIFIED-CONTROL-CENTER.md', 'DISCLAIMER.md',
                'AI-QUOTA-NATIVE.md', 'NEKO-INTEGRATION.md']:
        shutil.copy2(root / 'docs' / doc, runtime / 'docs' / doc)
    notes_dir = runtime / 'release-notes'
    notes_dir.mkdir()
    shutil.copy2(out / (name + '-Notes.md'), notes_dir / f'N.E.K.O-{args.version}-Notes.md')
    shutil.copytree(root / 'examples/plugins', runtime / 'examples/plugins')
    shutil.copy2(args.release_notes, runtime / 'ReleaseNotes.md')

    (runtime / 'Portable.json').write_text(
        json.dumps({'portable': True, 'version': args.version}) + '\n', encoding='utf8')
    write_runtime_inventory(runtime, args.version)

    portable = out / (name + '-Portable.7z')
    create_portable(runtime, portable)
    verify_portable(portable, name, hashes(runtime))

    ota = out / (name + '-Portable.zip')
    archive(runtime, ota, name)
    (out / (name + '-SHA256.txt')).write_text(sha(ota) + '  ' + ota.name + '\n', encoding='ascii')
    if args.legacy_compat:
        legacy = 'LyricIsland-' + args.version
        legacy_zip = out / (legacy + '-Portable.zip')
        archive(runtime, legacy_zip, legacy)
        (out / (legacy + '-SHA256.txt')).write_text(
            sha(legacy_zip) + '  ' + legacy_zip.name + '\n', encoding='ascii')
    print(json.dumps({'runtime': str(runtime), 'portable7z': str(portable),
                      'portableZip': str(ota),
                      'portable7zSize': portable.stat().st_size,
                      'portableZipSize': ota.stat().st_size},
                     ensure_ascii=False, indent=2))


if __name__ == '__main__':
    main()
