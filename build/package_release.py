"""Package N.E.K.O's Rust runtime and standard Inno Setup installer."""
from pathlib import Path
import argparse,hashlib,json,shutil,subprocess,zipfile
from pe_resources import embed_icon,update_resources
from portable_archive import create_portable, hashes, require_smaller, verify_portable
from branding import (CENTER_NAMES, MAIN_NAMES, PRODUCT, SETUP_NAMES, UNINSTALL_NAMES,
                      UPDATER_NAMES, artifact_prefix, icon_path, require_file)

def sha(path):
    with path.open('rb') as f: return hashlib.file_digest(f,'sha256').hexdigest()

def write_runtime_inventory(runtime, version):
    manifest = runtime / 'Assets/RuntimeFiles.json'
    files = {p.relative_to(runtime).as_posix(): sha(p)
             for p in sorted(runtime.rglob('*')) if p.is_file() and p != manifest}
    manifest.write_text(json.dumps(dict(schemaVersion=1, product=PRODUCT, version=version, files=files),
                                   ensure_ascii=False) + '\n', encoding='utf-8')

def archive(directory,path,prefix,excluded=()):
    with zipfile.ZipFile(path,'w',zipfile.ZIP_DEFLATED,compresslevel=9) as z:
        for p in sorted(directory.rglob('*')):
            if p.is_file() and not set(p.relative_to(directory).parts).intersection(excluded):
                z.write(p,Path(prefix)/p.relative_to(directory))
    with zipfile.ZipFile(path) as z:
        assert z.testzip() is None
        assert all('..' not in Path(p).parts and 'Data' not in Path(p).parts for p in z.namelist())

def copy_runtime_assets(source, target, include_legacy_branding=True):
    # Keep archival branding and repository metadata in the source archive only.
    source = source.resolve()
    omitted = {'ShaderCache', 'Allegro', '.gitattributes', 'LyricIsland-v2.ico', 'LyricIsland-v2.png'}
    legacy_branding = {'LyricIsland-v3.ico', 'LyricIsland-v3.png'}
    if not include_legacy_branding:
        omitted.update(legacy_branding)
    def ignore(directory, names):
        return {name for name in names
                if name in omitted or (name.startswith('HarmonyOS_Sans_') and name.endswith('.ttf'))
                or (not include_legacy_branding and name.startswith('DotIsle-Tray') and name.endswith('.ico'))}
    shutil.copytree(source, target, ignore=ignore)

def main():
    ap=argparse.ArgumentParser()
    ap.add_argument('--binary-dir',type=Path,required=True)
    ap.add_argument('--output',type=Path,required=True)
    ap.add_argument('--work-dir',type=Path,required=True)
    ap.add_argument('--iscc',type=Path,required=True)
    ap.add_argument('--version',required=True)
    ap.add_argument('--shader-cache',type=Path,required=True)
    ap.add_argument('--qa-setup',action='store_true')
    ap.add_argument('--legacy-compat',action='store_true',
                    help='Also emit LyricIsland-<version> OTA assets for old-channel compatibility')
    args=ap.parse_args()
    root=Path(__file__).resolve().parents[1]
    out=args.output.resolve();out.mkdir(parents=True,exist_ok=True)
    scratch=args.work_dir.resolve();scratch.mkdir(parents=True,exist_ok=True)
    # Reject a missing or stale Center before creating any runtime files.
    center=require_file(args.binary_dir,CENTER_NAMES,'Go control center')
    if center.stat().st_size == 0:
        raise RuntimeError('Build the Go control center before packaging')
    import struct
    pe=center.read_bytes()
    offset=struct.unpack_from('<I',pe,0x3c)[0]
    if struct.unpack_from('<H',pe,offset+24+68)[0] != 2:
        raise RuntimeError('Center must use the Windows GUI subsystem (-H=windowsgui)')
    renderer = subprocess.run([str(center.resolve()), '--check-renderer-build'],
                              capture_output=True, timeout=15, creationflags=subprocess.CREATE_NO_WINDOW)
    if renderer.returncode != 0 or renderer.stdout.strip() != b'DOTISLE_HARDWARE_RENDERER=1':
        raise RuntimeError('Center is missing the production MyGo renderer patch; run Go/settings-center/build.cmd')
    from branding import first_file
    source_center=first_file(root/'Go/settings-center',CENTER_NAMES)
    if source_center is not None and sha(source_center) != sha(center):
        raise RuntimeError('Stale Center in binary-dir: copy the current Go build before packaging')
    from verify_lyrics_engine import verify as verify_lyrics_engine
    verify_lyrics_engine(args.binary_dir)
    name=artifact_prefix(args.version)
    runtime=out/name;assert not runtime.exists(),'Use a fresh version directory'
    runtime.mkdir()
    binaries=((MAIN_NAMES,'NekoControlCenter.exe'),
              (UPDATER_NAMES,'NekoControlCenter.Updater.exe'),
              (UNINSTALL_NAMES,'Uninstall.exe'))
    for candidates,shipped in binaries:
        built=require_file(args.binary_dir,candidates,shipped)
        target=runtime/shipped
        shutil.copy2(built,target)
        embed_icon(target,icon_path(root))
    # The MyGo control center ships beside NekoControlCenter.exe (show_settings_page
    # prefers it); its icon and manifest are embedded at link time via
    # rsrc_windows_amd64.syso, so no PE resource rewrite here.
    shutil.copy2(center,runtime/'NekoControlCenter.Center.exe')
    for module in ['dotisle_core.dll', 'dotisle_desktop.dll', 'dotisle_focus.dll', 'dotisle_todos.dll', 'dotisle_music.dll', 'dotisle_lyrics.dll', 'dotisle_notifications.dll', 'dotisle_history.dll', 'dotisle_automation.dll', 'dotisle_devices.dll', 'dotisle_osd.dll', 'dotisle_sound.dll', 'dotisle_widgets.dll', 'dotisle_themes.dll', 'dotisle_glow.dll']:
        shutil.copy2(args.binary_dir/module,runtime/module)
    copy_runtime_assets(root/'Assets', runtime/'Assets', include_legacy_branding=args.legacy_compat)
    shutil.copytree(args.shader_cache,runtime/'Assets/ShaderCache/Hybrid29')
    shutil.copytree(root/'licenses',runtime/'licenses')
    # Read-only SQLite reader for the notification listener and legacy song_maps.db import.
    shutil.copy2(root/'build/e_sqlite3.dll',runtime/'e_sqlite3.dll')
    for doc in ['README.md','GESTURE-TUTORIAL.md','NETEASE-SEEKFIX.md','CHANGELOG.md','LICENSE','FONT-NOTICE.md','THIRD-PARTY-NOTICES.md','REWRITE.md']:
        shutil.copy2(root/doc,runtime/doc)
    (runtime/'docs').mkdir()
    shutil.copy2(root/'docs/PLUGIN-DEVELOPMENT.md',runtime/'docs/PLUGIN-DEVELOPMENT.md')
    shutil.copy2(root/'docs/UNIFIED-CONTROL-CENTER.md',runtime/'docs/UNIFIED-CONTROL-CENTER.md')
    shutil.copy2(root/'docs/DISCLAIMER.md',runtime/'docs/DISCLAIMER.md')
    shutil.copy2(root/'docs/AI-QUOTA-NATIVE.md',runtime/'docs/AI-QUOTA-NATIVE.md')
    shutil.copy2(root/'docs/NEKO-INTEGRATION.md',runtime/'docs/NEKO-INTEGRATION.md')
    notes_dir=runtime/'release-notes'
    notes_dir.mkdir()
    shutil.copy2(out/(name+'-Notes.md'),notes_dir/f'N.E.K.O-{args.version}-Notes.md')
    shutil.copytree(root/'examples/plugins',runtime/'examples/plugins')
    shutil.copy2(out/(name+'-Notes.md'),runtime/'ReleaseNotes.md')
    # Ownership and original hashes let a later successful update retire only
    # obsolete distribution files; user-added or modified files remain intact.
    write_runtime_inventory(runtime, args.version)
    installer_stage=scratch/'installer-stage'
    shutil.copytree(runtime,installer_stage)
    payload=scratch/'InstallPayload.zip'
    archive(installer_stage,payload,name)
    engine=scratch/'NekoControlCenter.Engine.exe'
    shutil.copy2(require_file(args.binary_dir,SETUP_NAMES,'setup engine'),engine)
    embed_icon(engine,icon_path(root))
    update_resources(engine,[(10,'NekoControlCenter.InstallPayload.zip',payload.read_bytes()),(10,'NekoControlCenter.InstallPayload.sha256',sha(payload).encode('ascii'))])
    def compile_setup(destination,extra):
        destination.mkdir(parents=True,exist_ok=True)
        command=[str(args.iscc),'/Qp','/DAppVersion='+args.version,'/DStageDir='+str(installer_stage),'/DOutputDir='+str(destination),'/DEngineFile='+str(engine),*extra,str(root/'build/installer.iss')]
        with (scratch/('inno-qa.log' if extra else 'inno.log')).open('wb') as log:
            subprocess.run(command,stdout=log,stderr=subprocess.STDOUT,check=True)
    compile_setup(out,[])
    if args.qa_setup:
        compile_setup(scratch/'qa-setup',['/DAppId=NekoControlCenter.QA.Release318','/DOutputBase='+name+'-QA-Setup','/DIncludeVerifyEngine=1'])
    (runtime/'Portable.json').write_text(json.dumps({'portable':True,'version':args.version})+'\n',encoding='utf8')
    write_runtime_inventory(runtime, args.version)
    portable = out / (name + '-Portable.7z')
    create_portable(runtime, portable)
    require_smaller(portable, out / (name + '-Setup.exe'))
    verify_portable(portable, name, hashes(runtime))
    ota=out/(name+'-Portable.zip')
    archive(runtime,ota,name)
    (out/(name+'-SHA256.txt')).write_text(sha(ota)+'  '+ota.name+'\n',encoding='ascii')
    if args.legacy_compat:
        legacy='LyricIsland-'+args.version
        legacy_ota=out/(legacy+'-Portable.zip')
        archive(runtime,legacy_ota,legacy)
        (out/(legacy+'-SHA256.txt')).write_text(sha(legacy_ota)+'  '+legacy_ota.name+'\n',encoding='ascii')
    report={'version':args.version,'runtime':str(runtime),'setup':str(out/(name+'-Setup.exe')),'engine':str(engine),'payloadSha256':sha(payload),'binaries':{p.name:sha(p) for p in runtime.glob('*.exe')}}
    (scratch/'package.json').write_text(json.dumps(report,ensure_ascii=False,indent=2),encoding='utf8')
    print(json.dumps(report,ensure_ascii=False,indent=2))

if __name__=='__main__': main()
