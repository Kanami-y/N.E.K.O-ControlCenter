"""Shared release names for N.E.K.O and legacy DotIsle/LyricIsland inputs."""
from pathlib import Path

PRODUCT = 'NekoControlCenter'
LEGACY_PRODUCT = 'DotIsle'
LEGACY_OTA_PREFIX = 'LyricIsland'
APP_NAME = 'N.E.K.O 控制中心'
REPOSITORY = 'Kanami-y/N.E.K.O-ControlCenter'

CENTER_NAMES = ('NekoControlCenter.Center.exe', 'LyricIsland.Center.exe')
MAIN_NAMES = ('NekoControlCenter.exe', 'LyricIsland.exe')
UPDATER_NAMES = ('NekoControlCenter.Updater.exe', 'lyric-updater.exe', 'LyricIsland.Updater.exe')
UNINSTALL_NAMES = ('Uninstall.exe', 'lyric-uninstall.exe')
SETUP_NAMES = ('NekoControlCenter.Setup.exe', 'lyric-setup.exe', 'DotIsle.Setup.exe')


def first_file(directory, names):
    directory = Path(directory)
    return next((directory / name for name in names if (directory / name).is_file()), None)


def require_file(directory, names, label):
    found = first_file(directory, names)
    if found is None:
        raise RuntimeError(f'Missing {label}: expected one of {", ".join(names)} in {directory}')
    return found


def artifact_prefix(version):
    return f'{PRODUCT}-{version}'


def legacy_ota_prefix(version):
    return f'{LEGACY_OTA_PREFIX}-{version}'


def release_notes_candidates(version):
    return (
        f'N.E.K.O-{version}-Notes.md',
        f'{PRODUCT}-{version}-Notes.md',
        f'{LEGACY_PRODUCT}-{version}-Notes.md',
    )


def find_release_notes(root, version):
    notes = Path(root) / 'release-notes'
    return first_file(notes, release_notes_candidates(version))


def icon_path(root):
    preferred = Path(root) / 'Assets/NekoControlCenter.ico'
    legacy = Path(root) / 'Assets/LyricIsland-v3.ico'
    return preferred if preferred.is_file() else legacy
