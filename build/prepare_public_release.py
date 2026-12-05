"""Separate user downloads from local acceptance and component-pack artifacts."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import shutil

from portable_archive import require_smaller


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def prepare(directory, output, version, gitee_output=None):
    if not re.fullmatch(r'\d+\.\d+\.\d+(?:-rc[1-9]\d*)?', version):
        raise ValueError('Invalid version')
    new_prefix = f'NekoControlCenter-{version}'
    old_prefix = f'DotIsle-{version}'
    new_brand = (directory / f'{new_prefix}-SHA256.txt').is_file()
    prefix = new_prefix if new_brand else old_prefix
    manifest_name = f'{prefix}-SHA256.txt'
    entries = {}
    for line in (directory / manifest_name).read_text(encoding='utf-8-sig').splitlines():
        match = re.fullmatch(r'([0-9a-fA-F]{64})\s+([^/\\:]+)', line)
        if not match or match[2] in entries or match[2] in ('.', '..'):
            raise ValueError('Invalid checksum manifest')
        entries[match[2]] = match[1].lower()
    notes_name = f'{prefix}-Notes.md'
    public = [f'{prefix}-{suffix}' for suffix in ('Setup.exe', 'Portable.7z', 'Source.zip', 'Notes.md')]
    ota_prefixes = [new_prefix] if new_brand else [f'LyricIsland-{version}']
    legacy_checksum = f'LyricIsland-{version}-SHA256.txt'
    legacy_zip = f'LyricIsland-{version}-Portable.zip'
    if new_brand and {legacy_checksum, legacy_zip} <= entries.keys():
        ota_prefixes.append(f'LyricIsland-{version}')
    for ota_prefix in ota_prefixes:
        ota_checksum = f'{ota_prefix}-SHA256.txt'
        public.append(f'{ota_prefix}-Portable.zip')
        if ota_checksum != manifest_name:
            public.append(ota_checksum)
    for name in public:
        if entries.get(name) != digest(directory / name):
            raise ValueError('Unverified public asset: ' + name)
    notes = (directory / notes_name).read_text(encoding='utf-8-sig').strip()
    if not notes or len(notes) > 6000 or not any(line.startswith('- ') and line[2:].strip() for line in notes.splitlines()):
        raise ValueError('Release notes must include a non-empty change list readable by old updaters')
    require_smaller(directory / public[1], directory / public[0])
    if output.exists() or (gitee_output is not None and (gitee_output.exists() or gitee_output.resolve() == output.resolve())):
        raise ValueError('Use a new public asset directory')
    output.mkdir(parents=True)
    for name in public:
        shutil.copy2(directory / name, output / name)
    ota_names = []
    for ota_prefix in ota_prefixes:
        ota_checksum = f'{ota_prefix}-SHA256.txt'
        ota_zip = f'{ota_prefix}-Portable.zip'
        full_line = f'{entries[ota_zip]}  {ota_zip}\n'
        (output / ota_checksum).write_text(full_line, encoding='ascii')
        ota_names.append(ota_checksum)
        ota_names.append(ota_zip)
    if gitee_output is not None:
        gitee_output.mkdir(parents=True)
        for ota_prefix in ota_prefixes:
            ota_checksum = f'{ota_prefix}-SHA256.txt'
            ota_zip = f'{ota_prefix}-Portable.zip'
            shutil.copy2(output / ota_zip, gitee_output / ota_zip)
            (gitee_output / ota_checksum).write_text(
                f'{entries[ota_zip]}  {ota_zip}\n', encoding='ascii')
    (output / manifest_name).write_text(''.join(f'{digest(output / name)}  {name}\n'
                                               for name in sorted(public) if name != manifest_name), encoding='ascii')
    keep = sorted(public + [manifest_name])
    return dict(success=True, version=version, keep=keep,
                remove=sorted(p.name for p in directory.iterdir() if p.is_file() and p.name not in keep),
                fullBundleOta=True, componentOta=False, giteeKeep=ota_names,
                manifestSha256=digest(output / manifest_name))


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--directory', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--version', required=True)
    parser.add_argument('--plan', type=Path, required=True)
    parser.add_argument('--gitee-output', type=Path)
    args = parser.parse_args()
    result = prepare(args.directory, args.output, args.version, args.gitee_output)
    args.plan.parent.mkdir(parents=True, exist_ok=True)
    args.plan.write_text(json.dumps(result, indent=2) + '\n', encoding='utf-8')
    print(json.dumps(result))
