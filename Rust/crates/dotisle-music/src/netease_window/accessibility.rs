//! Resolve the actual timeline row from the player's semantic play control.
//! CEF may omit the slider label; its raw accessibility containers still expose
//! the row geometry. Only inspect that play control's footer ancestry.
use std::cell::RefCell;
use windows::{core::{BSTR,Interface},Win32::{Foundation::{HWND,RECT},System::{Variant::VARIANT,Com::{CoInitializeEx,CoUninitialize,CoCreateInstance,COINIT_MULTITHREADED,CLSCTX_INPROC_SERVER}},UI::Accessibility::*}};
#[derive(Clone,Copy,Debug,PartialEq,Eq,serde::Serialize)]pub(super)struct Slider{pub left:i32,pub top:i32,pub right:i32,pub bottom:i32}
struct Com(bool);impl Drop for Com{fn drop(&mut self){if self.0{unsafe{CoUninitialize()}}}}
struct Context{automation:IUIAutomation,_apartment:Com}
thread_local!{static CONTEXT:RefCell<Option<Context>>=const{RefCell::new(None)};}
impl Context{unsafe fn new()->Option<Self>{
 let result=CoInitializeEx(None,COINIT_MULTITHREADED);let apartment=Com(result.is_ok());
 if result.is_err()&&result.0!=0x80010106u32 as i32{return None}
 let automation:IUIAutomation=CoCreateInstance(&CUIAutomation8,None,CLSCTX_INPROC_SERVER).ok()?;
 let timeouts=automation.cast::<IUIAutomation2>().ok()?;timeouts.SetConnectionTimeout(500).ok()?;timeouts.SetTransactionTimeout(500).ok()?;
 Some(Self{automation,_apartment:apartment})
}}
fn row(r:RECT,play:RECT,client:RECT,scale:f64)->bool{
 let(w,h)=(r.right-r.left,r.bottom-r.top);let center=(play.left+play.right)/2;
 w as f64>=160.*scale&&h>0&&h as f64<=24.*scale&&r.left<=center&&r.right>=center&&r.left>=client.left-2&&r.right<=client.right+2&&r.top>=client.bottom-(180.*scale)as i32&&r.bottom<=client.bottom+2
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super)enum TransportAction{Toggle,Previous,Next}
impl TransportAction{
 pub(super)fn parse(value:&str)->Option<Self>{match value.trim().to_ascii_lowercase().as_str(){"toggle"=>Some(Self::Toggle),"previous"=>Some(Self::Previous),"next"=>Some(Self::Next),_=>None}}
 fn label(self)->&'static str{match self{Self::Toggle=>"播放/暂停",Self::Previous=>"上一首",Self::Next=>"下一首"}}
}
fn transport_row(r:RECT,play:RECT,scale:f64)->bool{
 let w=r.right-r.left;let h=r.bottom-r.top;let play_center=(play.top+play.bottom)/2;let center=(r.top+r.bottom)/2;
 w>0&&h>0&&(center-play_center).abs()<=(80.*scale)as i32&&r.right>=play.left-(600.*scale)as i32&&r.left<=play.right+(600.*scale)as i32
}
fn semantic_transport_name(name:&str,action:TransportAction)->bool{
 let name=name.trim().to_lowercase().replace(|c:char|c.is_whitespace()||c=='_'||c=='-',"");
 if ["歌词","lyric","播放列表","队列","queue"].iter().any(|word|name.contains(word)){return false}
 match action{
  TransportAction::Previous=>name.contains("上一首")||name.contains("上一曲")||name.contains("previoustrack")||name.contains("previoussong")||["previous","prev","prevtrack","prevsong","playprevious","skiptoprevious"].contains(&name.as_str()),
  TransportAction::Next=>name.contains("下一首")||name.contains("下一曲")||name.contains("nexttrack")||name.contains("nextsong")||["next","playnext","skiptonext"].contains(&name.as_str()),
   TransportAction::Toggle=>semantic_toggle_name(&name),
  }
}
fn semantic_toggle_name(name:&str)->bool{
 let name=name.trim().to_lowercase().replace(|c:char|c.is_whitespace()||c=='_'||c=='-',"");
 ["播放/暂停","播放","暂停","play/pause","playorpause","play","pause"].contains(&name.as_str())
}
unsafe fn invoke(element:&IUIAutomationElement,label:&str)->Result<(),String>{
  if let Ok(pattern)=element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId){return pattern.Invoke().map_err(|_|format!("网易云底部{label}按钮后台调用失败"))}
  let pattern:IUIAutomationLegacyIAccessiblePattern=element.GetCurrentPatternAs(UIA_LegacyIAccessiblePatternId).map_err(|_|format!("网易云底部{label}按钮不支持后台调用"))?;
  pattern.DoDefaultAction().map_err(|_|format!("网易云底部{label}按钮后台调用失败"))
}
// Invoke the real CEF button through UIA. No synthetic mouse input, activation,
// webcmd, or guessed automation id is used for previous/next.
pub(super)fn transport(window:HWND,renderer:HWND,dpi:u32,action:TransportAction)->Result<(),String>{
 CONTEXT.with(|slot|{let mut slot=slot.borrow_mut();if slot.is_none(){*slot=unsafe{Context::new()}}
  let c=slot.as_ref().ok_or_else(||"网易云无障碍控制初始化失败".to_string())?;
  let mut last_error=None;
  for root in [renderer,window]{
   match unsafe{resolve_transport(c,root,dpi,action)}{Ok(true)=>return Ok(()),Ok(false)=>{},Err(error)=>last_error=Some(error)}
   match unsafe{resolve_semantic_transport(c,root,dpi,action)}{Ok(true)=>return Ok(()),Ok(false)=>{},Err(error)=>last_error=Some(error)}
  }
  Err(last_error.unwrap_or_else(||"网易云底部播放按钮未就绪，已取消后台播放操作".into()))
  })
}
unsafe fn resolve_semantic_transport(c:&Context,window:HWND,dpi:u32,action:TransportAction)->Result<bool,String>{
 let root=c.automation.ElementFromHandle(window).ok().ok_or_else(||"网易云无障碍控制未就绪".to_string())?;
 let condition=c.automation.CreateTrueCondition().map_err(|_|"网易云底部控件查询失败".to_string())?;
 let found=root.FindAll(TreeScope_Descendants,&condition).map_err(|_|"网易云底部控件查询失败".to_string())?;
 let count=found.Length().map_err(|_|"网易云底部控件查询失败".to_string())?;let client=root.CurrentBoundingRectangle().map_err(|_|"网易云窗口位置未就绪".to_string())?;
 let scale=dpi as f64/96.;let mut candidates=Vec::new();
 for index in 0..count{let element=found.GetElement(index).map_err(|_|"网易云底部控件未就绪".to_string())?;
  if element.CurrentControlType().ok()!=Some(UIA_ButtonControlTypeId){continue}
  let name=element.CurrentName().map(|name|name.to_string()).unwrap_or_default();if !semantic_transport_name(&name,action){continue}
  let rect=element.CurrentBoundingRectangle().unwrap_or(RECT{left:0,top:0,right:0,bottom:0});let height=rect.bottom-rect.top;let width=rect.right-rect.left;
  if width>0&&height>0&&height as f64<=80.*scale&&rect.bottom>=client.bottom-(180.*scale)as i32&&rect.bottom<=client.bottom+2{candidates.push(element)}
 }
 match candidates.len(){0=>Ok(false),1=>invoke(&candidates[0],action.label()).map(|()|true),_=>Err(format!("网易云底部{}按钮匹配不唯一，已取消后台播放操作",action.label()))}
}
unsafe fn resolve_transport(c:&Context,window:HWND,dpi:u32,action:TransportAction)->Result<bool,String>{
 let root=c.automation.ElementFromHandle(window).ok().ok_or_else(||"网易云无障碍控制未就绪".to_string())?;
 let condition=c.automation.CreatePropertyCondition(UIA_AutomationIdPropertyId,&VARIANT::from(BSTR::from("btn_pc_minibar_play"))).map_err(|_|"网易云底部播放按钮查询失败".to_string())?;
 let found=root.FindAll(TreeScope_Descendants,&condition).map_err(|_|"网易云底部播放按钮查询失败".to_string())?;
 let count=found.Length().map_err(|_|"网易云底部播放按钮查询失败".to_string())?;
 if count==0{return Ok(false)}
 if count!=1{return Err("网易云底部播放按钮匹配不唯一，已取消后台播放操作".into())}
 let play=found.GetElement(0).map_err(|_|"网易云底部播放按钮未就绪".to_string())?;
 if action==TransportAction::Toggle{return invoke(&play,action.label()).map(|()|true)}
 let play_rect=play.CurrentBoundingRectangle().map_err(|_|"网易云底部播放按钮位置未就绪".to_string())?;
 let walker=c.automation.RawViewWalker().map_err(|_|"网易云底部控件层级未就绪".to_string())?;let scale=dpi as f64/96.;let mut current=play;let mut candidates:Vec<(IUIAutomationElement,String,RECT)>=Vec::new();
 for _ in 0..6{
  let parent=walker.GetParentElement(&current).map_err(|_|"网易云底部控件层级未就绪".to_string())?;let role=parent.CurrentAriaRole().map_err(|_|"网易云底部控件层级未就绪".to_string())?.to_string();
  let mut child=walker.GetFirstChildElement(&parent).ok();let mut count=0;
  while let Some(e)=child{if count>=64{break}count+=1;let next=walker.GetNextSiblingElement(&e).ok();
   if e.CurrentControlType().ok()==Some(UIA_ButtonControlTypeId){
    let name=e.CurrentName().map(|name|name.to_string()).unwrap_or_default();
    if semantic_transport_name(&name,action){let rect=e.CurrentBoundingRectangle().unwrap_or(RECT{left:0,top:0,right:0,bottom:0});
     if transport_row(rect,play_rect,scale){let id=e.CurrentAutomationId().map(|id|id.to_string()).unwrap_or_default();let key=format!("{id}|{name}|{},{},{},{}",rect.left,rect.top,rect.right,rect.bottom);
      if !candidates.iter().any(|(_,n,r)|format!("{id}|{n}|{},{},{},{}",r.left,r.top,r.right,r.bottom)==key){candidates.push((e,name,rect))}
     }
    }
   }
   child=next;
  }
  current=parent;if role=="contentinfo"{break}
  let rect=current.CurrentBoundingRectangle().unwrap_or(RECT{left:0,top:0,right:0,bottom:0});if rect.bottom-rect.top>(240.*scale)as i32{break}
 }
 match candidates.len(){
  0=>Err(format!("网易云底部没有可用的{}按钮",action.label())),
  1=>invoke(&candidates[0].0,action.label()).map(|()|true),
  _=>Err(format!("网易云底部{}按钮匹配不唯一，已取消后台播放操作",action.label())),
 }
}
// The hidden native root may omit CEF descendants; connect to its provider first.
pub(super)fn slider(window:HWND,renderer:HWND,dpi:u32)->Option<Slider>{CONTEXT.with(|slot|{let mut slot=slot.borrow_mut();if slot.is_none(){*slot=unsafe{Context::new()}}let c=slot.as_ref()?;unsafe{resolve(c,renderer,renderer,dpi).or_else(||resolve(c,window,renderer,dpi))}})}
unsafe fn resolve(c:&Context,window:HWND,renderer:HWND,dpi:u32)->Option<Slider>{
 let root=c.automation.ElementFromHandle(window).ok()?;
 let condition=c.automation.CreatePropertyCondition(UIA_AutomationIdPropertyId,&VARIANT::from(BSTR::from("btn_pc_minibar_play"))).ok()?;
 let found=root.FindAll(TreeScope_Descendants,&condition).ok()?;if found.Length().ok()?!=1{return None}
 let mut current=found.GetElement(0).ok()?;let play=current.CurrentBoundingRectangle().ok()?;
 if play.right<=play.left||play.bottom<=play.top{return None}
 let renderer_element=c.automation.ElementFromHandle(renderer).ok()?;let client=renderer_element.CurrentBoundingRectangle().ok()?;
 let walker=c.automation.RawViewWalker().ok()?;let scale=dpi as f64/96.;let mut rows=Vec::new();
 for _ in 0..6{
  let parent=walker.GetParentElement(&current).ok()?;let role=parent.CurrentAriaRole().ok()?.to_string();
  let mut child=walker.GetFirstChildElement(&parent).ok();let mut count=0;
  while let Some(e)=child{if count>=32{break}count+=1;
   let rect=e.CurrentBoundingRectangle().ok()?;
   if row(rect,play,client,scale){
    // A classic progress row also contains the two time labels. Descend
    // through its sole wide group child to exclude both labels.
    let mut actual=rect;let mut inner=walker.GetFirstChildElement(&e).ok();let mut groups=Vec::new();let mut inner_count=0;
    while let Some(next)=inner{if inner_count>=16{break}inner_count+=1;let r=next.CurrentBoundingRectangle().ok()?;
     if next.CurrentControlType().ok()?==UIA_GroupControlTypeId&&row(r,play,client,scale){groups.push(r)}inner=walker.GetNextSiblingElement(&next).ok();
    }
    if groups.len()==1{actual=groups[0]}
    if !rows.iter().any(|r:&RECT|r.left==actual.left&&r.right==actual.right&&r.top==actual.top&&r.bottom==actual.bottom){rows.push(actual)}
   }
   child=walker.GetNextSiblingElement(&e).ok();
  }
  current=parent;if role=="contentinfo"{break}
  let rect=current.CurrentBoundingRectangle().ok()?;if rect.bottom-rect.top>(220.*scale)as i32{break}
 }
 if rows.len()!=1||client.right<=client.left||client.bottom<=client.top{return None}let r=rows[0];
 // Hidden native hosts can move while CEF retains its accessibility origin.
 // Use the renderer and row from the same provider coordinate space.
 Some(Slider{left:r.left-client.left,top:r.top-client.top,right:r.right-client.left,bottom:r.bottom-client.top})
}
#[cfg(test)]mod tests{use super::*;
 #[test]fn only_a_wide_timeline_in_the_play_controls_footer_is_accepted(){let client=RECT{left:100,top:100,right:1156,bottom:852};let play=RECT{left:608,top:790,right:648,bottom:830};
  assert!(row(RECT{left:100,top:769,right:1156,bottom:772},play,client,1.));
  assert!(row(RECT{left:470,top:825,right:786,bottom:845},play,client,1.));
  for r in [RECT{left:100,top:100,right:1156,bottom:103},RECT{left:130,top:800,right:400,bottom:818},RECT{left:100,top:770,right:1156,bottom:852},RECT{left:600,top:800,right:650,bottom:810}]{assert!(!row(r,play,client,1.));}
 }
 #[test]fn transport_actions_use_semantic_button_names(){let play=RECT{left:608,top:790,right:648,bottom:830};
  for name in ["上一首","播放上一曲","Previous track","Prev"]{assert!(semantic_transport_name(name,TransportAction::Previous),"{name}");}
  for name in ["下一首","下一曲","Next track"]{assert!(semantic_transport_name(name,TransportAction::Next),"{name}");}
  for name in ["下一首歌词","Next lyric","播放列表","队列","Preview","Next up"]{assert!(!semantic_transport_name(name,TransportAction::Next),"{name}");}
  assert!(!semantic_transport_name("Preview",TransportAction::Previous));
  assert!(!semantic_transport_name("下一首",TransportAction::Previous));
  assert!(!semantic_transport_name("播放/暂停",TransportAction::Toggle));
  assert!(transport_row(RECT{left:500,top:790,right:540,bottom:830},play,1.));
  assert!(transport_row(RECT{left:660,top:790,right:700,bottom:830},play,1.));
  assert!(!transport_row(RECT{left:500,top:700,right:540,bottom:740},play,1.));
  assert!(!transport_row(RECT{left:0,top:790,right:40,bottom:830},play,1.));
 }
 #[test]fn toggle_semantic_names_accept_common_player_labels(){for name in ["播放/暂停","播放","暂停","Play/Pause","Play","Pause"]{assert!(semantic_toggle_name(name),"{name}");}for name in ["下一首","播放列表","歌词"]{assert!(!semantic_toggle_name(name),"{name}");}}
}
