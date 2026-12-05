//! Native configuration, logs and IPC client used by Slint and the WPF bridge.
use std::{path::{Path,PathBuf},io::{Read,Write},time::{Instant,Duration},sync::{Mutex,OnceLock}};
use windows::{core::PCWSTR,Win32::{Foundation::{HANDLE,CloseHandle,GetLastError,ERROR_ALREADY_EXISTS},System::Pipes::{WaitNamedPipeW,PeekNamedPipe}}};
use serde_json::Value;
/// Auto-reset wake event shared by the island and its settings worker.
pub struct SettingsWake { handles: Vec<HANDLE> }
unsafe impl Send for SettingsWake{}
unsafe impl Sync for SettingsWake{}
impl SettingsWake{
    pub fn new()->Option<Self>{
        let pipe=std::env::var("LYRICISLAND_TEST_PIPE").unwrap_or_else(|_|lyric_core::brand::SETTINGS_PIPE.into());
        let mut names=vec![format!("Local\\NekoControlCenter.SettingsWake.{pipe}")];
        if pipe==lyric_core::brand::SETTINGS_PIPE { names.push(format!("Local\\DotIsle.SettingsWake.{}",lyric_core::brand::LEGACY_SETTINGS_PIPE)); }
        let mut handles=Vec::new();
        for name in names { let wide=name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
            if let Ok(handle)=unsafe{windows::Win32::System::Threading::CreateEventW(None,false,false,PCWSTR(wide.as_ptr()))}{handles.push(handle);}
        }
        if handles.is_empty(){None}else{Some(Self{handles})}
    }
    pub fn signal(&self){unsafe{for handle in &self.handles{let _=windows::Win32::System::Threading::SetEvent(*handle);}}}
    pub fn wait(&self,ms:u32){unsafe{
        let handles=self.handles.clone();
        windows::Win32::System::Threading::WaitForMultipleObjects(&handles,false,ms);
    }}
}
impl Drop for SettingsWake{fn drop(&mut self){unsafe{for handle in &self.handles{let _=windows::Win32::Foundation::CloseHandle(*handle);}}}}
pub fn data_directory()->PathBuf{
    data_directory_under(&PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()))
}
fn data_directory_under(app_data:&Path)->PathBuf{app_data.join(lyric_core::brand::DATA_DIRECTORY)}
pub fn read_settings(path:&Path)->Value{
    if std::fs::metadata(path).is_ok_and(|m|m.len()<=1024*1024){if let Ok(file)=std::fs::File::open(path){if let Ok(value)=serde_json::from_reader(file){return value}}}
    serde_json::json!({})
}
pub fn save_settings(path:&Path,settings:&Value)->Result<(),String>{crate::storage::atomic_write(path,&serde_json::to_vec_pretty(settings).map_err(|e|e.to_string())?)}
pub fn pipe_request(pipe:&str,request:&Value)->Result<Value,String>{
    let result=pipe_request_primary(pipe,request);
    match result {
        Ok(value)=>Ok(value),
        // Fall back only when the request never reached the new server. Retrying a delivered
        // mutation against the legacy pipe would otherwise apply the same change twice.
        Err((error,false)) if pipe==lyric_core::brand::SETTINGS_PIPE=>pipe_request_primary(lyric_core::brand::LEGACY_SETTINGS_PIPE,request).map_err(|_|error),
        Err((error,_))=>Err(error),
    }
}
fn pipe_request_primary(pipe:&str,request:&Value)->Result<Value,(String,bool)>{
    let path=format!("\\\\.\\pipe\\{pipe}");let wide=path.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
    // Replay is only safe when the request never reached the server (failed write) or the command
    // is read-only; a delivered mutation must never be sent twice. The server used to recreate its
    // pipe instance after every reply, so a client could briefly connect to a doomed instance and
    // die with ERROR_PIPE_NOT_CONNECTED (233) / ERROR_BROKEN_PIPE (109).
    let readonly=request["command"].as_str().is_some_and(|command|command=="state");
    let attempts=if readonly{4}else{2};
    for attempt in 0..attempts{
        if attempt>0{std::thread::sleep(Duration::from_millis(120));}
        match pipe_attempt(&path,&wide,request,readonly){
            Ok(value)=>return Ok(value),
            Err((message,retryable,delivered))=>{
                if !retryable||attempt+1==attempts{return Err((message,delivered))}
            }
        }
    }
    unreachable!("pipe_request exits through the last attempt")
}
fn pipe_attempt(path:&str,wide:&[u16],request:&Value,readonly:bool)->Result<Value,(String,bool,bool)>{
    use std::os::windows::io::AsRawHandle;
    // Retry transient gaps before sending bytes; never replay a mutation.
    let connect_until=Instant::now()+Duration::from_secs(2);
    let mut file=loop{
        if unsafe{WaitNamedPipeW(PCWSTR(wide.as_ptr()),100).as_bool()}{
            match std::fs::OpenOptions::new().read(true).write(true).open(path){Ok(file)=>break file,Err(error) if !matches!(error.raw_os_error(),Some(2|231|535))=>return Err((error.to_string(),false,false)),_=>{}}
        }
        if Instant::now()>=connect_until{return Err(("灵动岛未连接，请先启动主程序。".into(),false,false))}
        std::thread::sleep(Duration::from_millis(15));
    };
    let mut request=request.to_string();request.push('\n');
    // A failed write means the request was not delivered in full: retrying even a mutation is safe.
    if let Err(error)=file.write_all(request.as_bytes()){return Err((error.to_string(),true,false))}
    let deadline=Instant::now()+Duration::from_secs(8);let mut response=vec![];
    loop{
        if Instant::now()>deadline{return Err(("设置连接超时。".into(),false,true))}let mut available=0;
        if let Err(error)=unsafe{PeekNamedPipe(HANDLE(file.as_raw_handle()),None,0,None,Some(&mut available),None)}{
            return Err((error.to_string(),readonly,true))
        }
        if available==0{std::thread::sleep(Duration::from_millis(10));continue}
        let mut buffer=vec![0u8;available.min(65536) as usize];
        match file.read(&mut buffer){
            Ok(0)=>return Err(("连接已关闭。".into(),readonly,true)),
            Ok(read)=>response.extend_from_slice(&buffer[..read]),
            // A delivered mutation must never be replayed; read-only commands are safe to retry.
            Err(error)=>return Err((error.to_string(),readonly,true)),
        }
        if response.len()>1024*1024{return Err(("设置响应过大。".into(),false,true))}
        if response.contains(&b'\n'){return serde_json::from_slice(&response).map_err(|e|(e.to_string(),false,true))}
    }
}
/// The island process owns this mutex from startup to exit (see lyric-native main); a live
/// handle means one state-request failure is a race, not a missing island.
pub fn island_running()->bool{
    let test=std::env::var("LYRICISLAND_TEST_PIPE").unwrap_or_default();
    let names=if test.starts_with("LyricIsland.Settings.test."){vec![format!("Local.NekoControlCenter.Native.Test.{test}"),format!("Local.LyricIsland.Native.Test.{test}")]}
        else{vec![lyric_core::brand::ISLAND_MUTEX.into(),lyric_core::brand::LEGACY_ISLAND_MUTEX.into()]};
    names.into_iter().any(|name|{
        let wide=name.encode_utf16().chain(Some(0)).collect::<Vec<_>>();
        unsafe{
            let Ok(mutex)=windows::Win32::System::Threading::CreateMutexW(None,false,PCWSTR(wide.as_ptr()))else{return false};
            let running=GetLastError()==ERROR_ALREADY_EXISTS;
            let _=CloseHandle(mutex);
            running
        }
    })
}

const LOG_LIMIT:u64=2*1024*1024;
const LOG_FILES:usize=8;
#[derive(Default)]struct LogState{last:std::collections::HashMap<(PathBuf,String), (Instant,usize)>,pruned:Option<Instant>}
static LOG_LOCK:OnceLock<Mutex<LogState>>=OnceLock::new();
fn owned_log(name:&str)->bool{(name.starts_with("app_debug-")||name.starts_with("app_error-"))&&name.ends_with(".log")}
pub fn redact(message:&str)->String{
    let mut out=message.chars().take(4096).filter(|c|*c!='\r'&&*c!='\n'&&*c!='\0').collect::<String>();
    if let Some(home)=std::env::var_os("USERPROFILE"){let home=home.to_string_lossy();if !home.is_empty(){out=out.replace(home.as_ref(),"%USERPROFILE%");}}
    static QUERY:OnceLock<regex::Regex>=OnceLock::new();
    out=QUERY.get_or_init(||regex::Regex::new(r"(https?://[^\s?]+)\?[^\s]+" ).unwrap()).replace_all(&out,"$1?[redacted]").into_owned();
    static SECRET:OnceLock<regex::Regex>=OnceLock::new();
    SECRET.get_or_init(||regex::Regex::new(r"(?i)(authorization|access_token|refresh_token|cookie|password|secret)\s*[:=]\s*[^\s,;]+").unwrap()).replace_all(&out,"$1=[redacted]").into_owned()
}
fn prune(directory:&Path){
    let Ok(files)=std::fs::read_dir(directory)else{return};
    let mut files=files.flatten().filter_map(|entry|{let name=entry.file_name().to_string_lossy().to_string();if !owned_log(&name){return None}let meta=entry.metadata().ok()?;if !meta.is_file(){return None}Some((meta.modified().ok()?,entry.path()))}).collect::<Vec<_>>();
    files.sort_by(|a,b|b.0.cmp(&a.0));
    let mut bytes=0u64;
    for(index,(modified,path))in files.into_iter().enumerate(){bytes+=std::fs::metadata(&path).map(|m|m.len()).unwrap_or(0);if index>=LOG_FILES||bytes>18*1024*1024||modified.elapsed().is_ok_and(|age|age>Duration::from_secs(7*86400)){let _=std::fs::remove_file(path);}}
}
pub fn log(directory:&Path,category:&str,message:&str){
    let Ok(mut state)=LOG_LOCK.get_or_init(Default::default).lock()else{return};
    let now=Instant::now();let message=redact(message);let category=category.chars().take(48).collect::<String>();
    let key=(directory.to_path_buf(),format!("{category}|{message}"));let mut repeats=0;
    if let Some((last,count))=state.last.get_mut(&key){if last.elapsed()<Duration::from_secs(15){*count+=1;return}repeats=*count;*last=now;*count=0;}
    else{if state.last.len()>=128{state.last.retain(|_,(time,_)|time.elapsed()<Duration::from_secs(60));if state.last.len()>=128{state.last.clear();}}state.last.insert(key,(now,0));}
    let _=std::fs::create_dir_all(directory);
    if state.pruned.is_none_or(|last|last.elapsed()>Duration::from_secs(60)){prune(directory);state.pruned=Some(now);}
    let time=unsafe{windows::Win32::System::SystemInformation::GetLocalTime()};let today=format!("{:04}-{:02}-{:02}",time.wYear,time.wMonth,time.wDay);
    let prefix=if category.contains("ERROR")||category=="NATIVE_RENDER"{"app_error"}else{"app_debug"};
    let path=directory.join(format!("{prefix}-{today}.log"));
    if std::fs::metadata(&path).is_ok_and(|m|m.len()>=LOG_LIMIT){let stamp=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();let _=std::fs::rename(&path,directory.join(format!("{prefix}-{today}.{stamp}.log")));prune(directory);}
    if let Ok(mut file)=std::fs::OpenOptions::new().create(true).append(true).open(path){let _=writeln!(file,"[{} {:02}:{:02}:{:02}.{:03}] [{} pid={}] {}{}",today,time.wHour,time.wMinute,time.wSecond,time.wMilliseconds,category,std::process::id(),message,if repeats>0{format!(" (suppressed {repeats} identical repeats)")}else{String::new()});}
}
#[cfg(test)]mod log_tests{use super::*;
#[test]fn redacts_secrets_and_limits_each_event(){let s=redact("access_token=abc cookie=x https://example.com/a?token=hidden\nnext");assert!(!s.contains("abc"));assert!(!s.contains("hidden"));assert!(!s.contains('\n'));assert_eq!(redact(&"x".repeat(10000)).len(),4096);}
#[test]fn bounds_owned_logs_and_keeps_other_files(){let dir=std::env::temp_dir().join(format!("dotisle-log-budget-{}",std::process::id()));std::fs::create_dir_all(&dir).unwrap();for i in 0..15{std::fs::write(dir.join(format!("app_debug-test.{i}.log")),"test").unwrap();}std::fs::write(dir.join("user.txt"),"keep").unwrap();prune(&dir);assert!(std::fs::read_dir(&dir).unwrap().count()<=9);assert!(dir.join("user.txt").exists());let _=std::fs::remove_dir_all(dir);}
#[test]fn default_data_directory_never_reuses_legacy_profile(){let root=std::env::temp_dir().join(format!("dotisle-data-default-{}",std::process::id()));let _=std::fs::remove_dir_all(&root);std::fs::create_dir_all(root.join("DotIsle/V3")).unwrap();assert_eq!(data_directory_under(&root),root.join(lyric_core::brand::DATA_DIRECTORY));std::fs::remove_dir_all(root).unwrap();}
}
