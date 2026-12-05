"""Compile the setup exe from an existing portable runtime directory."""
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

os.environ['PATH'] = r'C:\Windows\System32' + os.pathsep + os.environ.get('PATH', '')

from package_release import archive, sha, embed_icon, update_resources
from branding import PRODUCT, SETUP_NAMES, artifact_prefix, icon_path, require_file

root = Path(__file__).resolve().parents[1]
runtime = Path(sys.argv[1])
version = sys.argv[2]
binary_dir = Path(sys.argv[3])
out = Path(sys.argv[4])
iscc = Path(sys.argv[5])

scratch = Path(tempfile.mkdtemp(prefix='neko-setup-'))
engine = scratch / 'NekoControlCenter.Engine.exe'
shutil.copy2(require_file(binary_dir, SETUP_NAMES, 'setup engine'), engine)
embed_icon(engine, icon_path(root))
payload = scratch / 'InstallPayload.zip'
archive(runtime, payload, artifact_prefix(version))
update_resources(engine, [
    (10, 'NekoControlCenter.InstallPayload.zip', payload.read_bytes()),
    (10, 'NekoControlCenter.InstallPayload.sha256', sha(payload).encode('ascii')),
])
out.mkdir(parents=True, exist_ok=True)
subprocess.run([
    str(iscc), '/Qp', '/DAppVersion=' + version,
    '/DStageDir=' + str(runtime.resolve()),
    '/DOutputDir=' + str(out.resolve()),
    '/DEngineFile=' + str(engine),
    str(root / 'build/installer.iss'),
], check=True)
print(out / (f'{PRODUCT}-{version}-Setup.exe'))
