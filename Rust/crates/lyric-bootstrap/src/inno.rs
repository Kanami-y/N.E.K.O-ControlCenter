//! Data lifecycle for the standard Inno Setup shell. No UI or package copying lives here.
use crate::{error::{Error,Result},installer,paths,payload,registry::{self,Key,LEGACY_RUN_VALUE,LEGACY_UNINSTALL_KEY,RUN_KEY,RUN_VALUE,UNINSTALL_KEY}};
use serde_json::json;
use std::path::Path;

pub fn prepare(target:&Path,record:&Path,migration:Option<&Path>)->Result<()>{
 paths::normalize_target(&target.to_string_lossy())?;
 installer::reject_links(target)?;
 let previous=installer::stop_running(None);
 let source=migration.map(|p|p.to_path_buf()).or_else(||previous.map(|p|p.data));
 paths::write_json(record,&json!({"migration":source}))
}
pub fn finalize(target:&Path,record:&Path,data_override:Option<&Path>,key:&str)->Result<()>{
  if !(key.starts_with(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DotIsle")||key.starts_with(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NekoControlCenter"))||!key.ends_with("_is1"){return Err(Error("卸载登记路径无效".into()))}
  let isolated=key.contains(r"\DotIsle.QA")||key.contains(r"\NekoControlCenter.QA");
  if isolated&&data_override.is_none(){return Err(Error("隔离安装必须指定独立数据目录".into()))}
  if data_override.is_some_and(|path|paths::isolated_data_target(path).is_some()){return Err(Error("数据目录不能位于旧版 DotIsle 目录内，旧卸载器可能删除它。".into()))}
  let old=payload::read_marker(target).ok();
  let data=data_override.map(paths::full_path).transpose()?.or_else(||old.as_ref().and_then(payload::marker_data).map(|existing|paths::isolated_data_target(&existing).unwrap_or(existing))).unwrap_or_else(paths::owned_data_default);
  installer::reject_links(&data)?;
  let recorded=paths::read_json(record).ok().and_then(|value|value["migration"].as_str().filter(|s|!s.is_empty()).map(|value| Path::new(value).to_path_buf()));
  let source=recorded.or_else(||paths::same_path(&data,&paths::owned_data_default()).then(paths::legacy_data_source).flatten());
  if let Some(source)=source{
   installer::migrate_data(&source,&data)?;
  }
 installer::mark_data_owner(&data,target)?;
 let files=payload::relative_files(target)?.into_iter().filter(|f|!f.to_lowercase().starts_with("unins")&&!f.starts_with("Data/")).collect::<Vec<_>>();
  paths::write_json(&target.join(payload::INSTALLED_MARKER),&json!({"product":lyric_core::brand::PRODUCT_ID,"version":payload::VERSION,"dataDirectory":data,"files":files,"installer":"Inno","uninstallKey":key}))?;
 if isolated{return Ok(())}
 installer::repair_startup_in_place(target)?;
  paths::write_json(&paths::local_app_data().join("NekoControlCenter/install.json"),&json!({"target":target}))?;
  for key in [UNINSTALL_KEY,LEGACY_UNINSTALL_KEY] {
   if let Some(old)=Key::open(key)?{if old.string("InstallLocation").is_some_and(|p|paths::same_path(p,target)){drop(old);registry::delete_tree(key)?;}}
  }
 Ok(())
}
pub fn cleanup(target:&Path,remove:bool)->Result<()>{
 let marker=payload::read_marker(target)?;
  if !payload::owned_product(&marker){return Err(Error("安装标识无效".into()))}
 let data=payload::marker_data(&marker).unwrap_or_default();
  if remove&&data.exists(){
   let mut owned=false;
   for name in [installer::DATA_OWNER,installer::LEGACY_DATA_OWNER] {
    let owner_path=data.join(name);
    if owner_path.is_file() {
     let owner=paths::read_json(&owner_path)?;
     if owner["installation"].as_str().is_some_and(|p|paths::same_path(p,target)){owned=true;}
    }
   }
   if !owned{return Err(Error("其他安装正在使用数据，请保留数据。".into()))}
 }
 installer::stop_owned_programs(target)?;
 if remove{installer::delete_owned_data(&data,target)?;}
  if marker["uninstallKey"].as_str().is_some_and(|k|k.contains(r"\DotIsle.QA")||k.contains(r"\NekoControlCenter.QA")){return Ok(())}
   for pointer in [paths::local_app_data().join("NekoControlCenter/install.json"),paths::local_app_data().join("DotIsle/install.json")] {
   if let Ok(value)=paths::read_json(&pointer){if value["target"].as_str().is_some_and(|p|paths::same_path(p,target)){paths::remove_file_if_present(&pointer)?;}}
  }
  if let Some(run)=Key::open(RUN_KEY)?{
   let key=Key::create(RUN_KEY)?;
   for name in [RUN_VALUE,LEGACY_RUN_VALUE] {if run.string(name).is_some_and(|p|paths::starts_with_path(&p,&target)){key.delete_value(name)?;}}
  }
 Ok(())
}
pub fn repair(target:&Path,marker:&serde_json::Value)->Result<()>{
 let key=marker["uninstallKey"].as_str().ok_or_else(||Error("缺少标准卸载登记路径".into()))?;
  if !(key.starts_with(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\DotIsle")||key.starts_with(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\NekoControlCenter"))||!key.ends_with("_is1"){return Err(Error("卸载登记路径无效".into()))}
 let uninstall=target.join("unins000.exe");if !uninstall.is_file(){return Err(Error("标准卸载器缺失，请重新安装修复。".into()))}
 if Key::open(key)?.is_some(){return Ok(())}
  let key=Key::create(key)?;key.set_string("DisplayName",lyric_core::brand::DISPLAY_NAME)?;key.set_string("DisplayVersion",payload::marker_version(marker))?;
  key.set_string("InstallLocation",&target.to_string_lossy())?;key.set_string("DisplayIcon",&target.join(lyric_core::brand::EXE).to_string_lossy())?;
 let command=format!("\"{}\"",uninstall.display());key.set_string("UninstallString",&command)?;key.set_string("QuietUninstallString",&(command+" /VERYSILENT /SUPPRESSMSGBOXES"))?;
 key.set_u32("NoModify",1)?;key.set_u32("NoRepair",1)?;Ok(())
}
