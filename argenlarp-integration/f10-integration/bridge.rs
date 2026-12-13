//! ArgenLARP native F10; upstream remains the only input and settings owner.
mod appearance;
mod compositor;
mod layout;
mod motion;
mod tokens;
pub(crate) mod graphics;
pub(super) mod window;

use super::{BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, Pick, RIGHT, State, UP};
use appearance::{Control, Line, View, Words};
use larp_game::settings::{Page, Target, When};
use std::cell::RefCell;

const DOMAINS: [&str; 6] = ["Graphics", "Engineering", "Controls", "Profiles", "Interface", "Compatibility"];
const TABS: [&str; 7] = ["Display", "Upscaling", "Frame Generation", "Quality", "Performance", "Picture", "Advanced"];
#[derive(Default)]
pub(super) struct Center {
    domain: usize,
    tab: usize,
    row: usize,
    edit: Option<usize>,
    previous_keys: Vec<u8>,
    query: String,
    focus_wait: bool,
    pointer_down: bool,
    slot: usize,
    painter: RefCell<Option<window::Painter>>,
    modes: Vec<(String, Vec<u32>)>,
}
#[derive(Clone)]
enum Item {
    Option(usize), Visibility(usize), Resolution, Save, Load, Slot,
    Read(String, String),
}
fn tabs(domain: usize) -> Vec<&'static str> { if domain == 0 { TABS.to_vec() } else { vec![DOMAINS[domain]] } }
fn read(label: &str, value: &str) -> Item { Item::Read(label.into(),value.into()) }
fn implemented(key: &str) -> bool { !["texture_quality","desired_fps","graphics_quality_preset","sharpen_intensity"].contains(&key) }
fn list(s: &State) -> Vec<Item> {
    let c=&s.menu.center;
    let mut rows=Vec::new();
    if c.domain == 3 { return vec![Item::Slot,Item::Save,Item::Load]; }
    if c.domain == 1 { return larp_gpu::center::rows().into_iter().map(|(k,v)|Item::Read(k,v)).collect(); }
    if c.domain == 4 { return (0..3).map(Item::Visibility).collect(); }
    if c.domain == 5 { return vec![read("Runtime", "ArgenLARP / VODKA 0.7.0 ad61e457"),read("AMD RDNA 2 / 3 / 4", "EXPERIMENTAL; FSR, FG off, NVIDIA paths gated"),read("Intel", "UNVERIFIED"),read("Resource-changing settings", "RESTART REQUIRED; no forced live renderer reset"),read("Autosave", "Flush private sibling; commit before publishing runtime value")]; }
    for (i,o) in s.opts.iter().enumerate() {
        let k=o.def.key;
        if o.def.at_launch() || o.def.ini_only() || !implemented(k) { continue; }
        let includes=match c.tab {
            0 => ["display_mode","hdr"].contains(&k),
            1 => k.starts_with("upscaler") || k == "ray_reconstruction",
            2 => ["frame_generation","frame_generator","reflex"].contains(&k),
            3 => o.def.page == Page::Untested,
            4 => ["frame_rate","texture_detail","panel_scale"].contains(&k),
            5 => o.def.page == Page::Picture && !["display_mode","hdr","sync_interval","frame_rate","texture_detail","panel_scale","upscaler","upscaler_mode","upscaler_sharpening","upscaler_sharpener","ray_reconstruction","frame_generation","frame_generator","reflex"].contains(&k),
            _ => o.def.page == Page::Untested,
        };
        if includes { rows.push(Item::Option(i)); }
    }
    match c.tab {
        0 => { rows.extend([Item::Resolution,Item::Visibility(3),Item::Visibility(4),read("Resolution policy", "RESTART REQUIRED: the title allocates output heaps at startup. Launcher confirms presentation or restores the last working size."),read("Exclusive fullscreen", "UNSUPPORTED; borderless fullscreen and windowed are implemented"),read("Refresh rate", "Desktop refresh is used; supported rates shown with each output size"),read("Dynamic resolution", "UNSUPPORTED; fixed upscaler scales only")]); rows.extend(larp_gpu::center::output_rows().into_iter().map(|(k,v)|Item::Read(k,v))); },
        1 => rows.extend([read("Upscaler status",&larp_gpu::dlss::status()),read("Render / output", &larp_gpu::dlss::dispatch_sizes().map_or("Not yet dispatched".into(),|[rw,rh,ow,oh]|format!("{rw}x{rh} / {ow}x{oh}")))]),
        2 => rows.extend([read("Generation status",&larp_gpu::dlssfg::status()),read("FG latency", "Unavailable; no calibrated end-to-end source"),Item::Visibility(2)]),
        4 => { rows.extend((0..3).map(Item::Visibility)); rows.extend(larp_gpu::center::rows().into_iter().map(|(k,v)|Item::Read(k,v))); },
        _ => {},
    }
    rows
}
fn label(s:&State,item:&Item)->String {
    match item {
        Item::Option(i)=>s.opts[*i].def.label.into(),
        Item::Visibility(i)=>graphics::LABELS[*i].into(),
        Item::Resolution=>"Output resolution (restart)".into(),
        Item::Slot=>"Named profile".into(),Item::Save=>"Save named profile".into(),Item::Load=>"Load named profile".into(),
        Item::Read(k,_)=>k.clone(),
    }
}
fn filtered(s:&State)->Vec<Item> { list(s).into_iter().filter(|i|s.menu.center.query.is_empty() || label(s,i).to_lowercase().contains(&s.menu.center.query)).collect() }
fn reason(s:&State,i:usize,to:Pick)->Option<String> {
    let o=&s.opts[i];
    if o.env.is_some() { return Some("Fixed by the launch environment; change it in the launcher".into()); }
    let v=to.map(|p|o.def.choices[p].value);
    let nv=larp_gpu::center::adapter().is_some_and(|a|a.vendor==0x10de);
    match o.def.target {
        Target::Upscaler if v.is_some_and(|v|v>0.0 && !larp_gpu::dlss::ready(v as u32)) => Some("Backend unavailable on this GPU or required redistributable missing".into()),
        Target::UpscalerScale if v==Some(1.0) && !larp_gpu::dlss::native_available() => Some("Native / DLAA is unavailable for this console, backend or output".into()),
        Target::Reflex | Target::RayReconstruction if v.is_some_and(|v|v>0.0) && !nv => Some("Requires supported NVIDIA hardware".into()),
        Target::FrameGenerator if v==Some(3.0) => Some("XeSS FG requires startup initialization; configure in launcher".into()),
        Target::FrameGenerator if v==Some(1.0) || v==Some(2.0) => larp_gpu::dlssfg::offered_by(if v==Some(1.0){larp_gpu::dlssfg::Generator::Dlss}else{larp_gpu::dlssfg::Generator::Fsr}).err(),
        Target::FrameGeneration if v.is_some_and(|v|v>0.0) => match larp_gpu::dlssfg::offered() {
            Ok((_,most)) if v.unwrap() as u32<=most => None,
            Ok((_,most))=>Some(format!("Supported maximum is {}x",most+1)),Err(e)=>Some(e),
        },
        Target::FirstPersonFov if v.is_some() && !crate::settings::first_person_fov_supported() => Some("Camera hook not verified on this executable".into()),
        _=>None,
    }
}
fn change(s:&mut State,i:usize,to:Pick) {
    if to.is_some_and(|p|p>=s.opts[i].def.choices.len()) { return; }
    if let Some(why)=reason(s,i,to) { s.menu.note=Some(format!("UNSUPPORTED: {why}")); return; }
    super::change(s,i,to);
}
fn profile_path(s:&State)->std::path::PathBuf { s.path.parent().unwrap().join("argenlarp/profiles").join(format!("custom-{}.ini",s.menu.center.slot+1)) }
fn profile(s:&mut State,write:bool) {
    let path=profile_path(s);
    let result=(||->Result<(),String>{
        if write {
            std::fs::create_dir_all(path.parent().unwrap()).map_err(|e|e.to_string())?;
            let mut text=String::from("[argenlarp-graphics]\nversion = 1\n[settings]\n");
            for o in s.opts.iter().filter(|o|!o.def.at_launch()&&!o.def.ini_only()) { text.push_str(&format!("{} = {}\n",o.def.key,o.wanted.map_or("default",|p|o.def.choices[p].text))); }
            if let Some(size)=graphics::saved_resolution(&s.path)? { text.push_str(&format!("resolution = {size}\n")); }
            for i in 0..graphics::LABELS.len() { text.push_str(&format!("argenlarp_visibility_{i} = {}\n",graphics::value(i))); }
            let previous=super::super::read_settings(&path).map_err(|e|e.to_string())?;
            super::super::save(&path,previous.as_deref(),&text).map_err(|e|e.to_string())?;
        } else {
            if std::fs::metadata(&path).map_err(|e|e.to_string())?.len()>65536 { return Err("Profile exceeds 64 KiB".into()); }
            let text=std::fs::read_to_string(&path).map_err(|e|e.to_string())?;
            if !text.starts_with("[argenlarp-graphics]\nversion = 1\n") { return Err("Unsupported profile version".into()); }
            let mut picks=Vec::new();
            let mut visibility=Vec::new();
            let mut seen=std::collections::HashSet::new();
            let mut resolution=None;
            for e in super::file::File::parse(&text).entries() {
                if e.key=="version" {continue;}
                if !seen.insert(e.key.to_owned()) { return Err("Duplicate profile setting".into()); }
                if e.key=="resolution" { if !graphics::resolutions().iter().any(|(n,_)|n==e.value){return Err("Profile output is unavailable on the active monitor; profile preserved".into());}resolution=Some(e.value.to_owned());continue; }
                if let Some(n)=e.key.strip_prefix("argenlarp_visibility_") {
                    let i=n.parse::<usize>().map_err(|_|"Invalid visibility key")?;
                    let v=e.value.parse::<usize>().map_err(|_|"Invalid visibility value")?;
                    if i>=graphics::LABELS.len() || v>=graphics::CHOICES[i].len(){return Err("Invalid visibility".into());}
                    visibility.push((i,v));continue;
                }
                let (i,o)=s.opts.iter().enumerate().find(|(_,o)|o.def.key==e.key&&!o.def.at_launch()&&!o.def.ini_only()).ok_or("Unsupported profile option")?;
                let to=super::super::parse(o.def,e.value).ok_or("Invalid profile value")?;
                if to!=o.wanted { if let Some(why)=reason(s,i,to) {return Err(why);} picks.push((i,to)); }
            }
            // Each entry commits before its runtime value is published. Failure
            // is reported with already-committed entries intact, never rolled back blindly.
            for (i,to) in picks { change(s,i,to); if s.opts[i].wanted!=to {return Err("Profile partially saved; inspect write access and retry".into());} }
            for (i,v) in visibility { graphics::change(&s.path,i,v)?; }
            if let Some(size)=resolution { graphics::set_resolution(&s.path,&size)?; }
        }
        Ok(())
    })();
    s.menu.note=Some(match result {Ok(())=>if write{"Profile saved"}else{"Profile saved and applied according to restart policy"}.into(),Err(e)=>format!("Profile: {e}")});
}
pub(super) fn opened(s:&mut State){s.menu.center.pointer_down=false;s.menu.center.previous_keys=vec![0x79];s.menu.center.modes=graphics::resolutions();OPEN.store(true,std::sync::atomic::Ordering::Release);larp_gpu::center::set_open(true);}
pub(super) fn close(s:&mut State){s.menu.center.pointer_down=false;window::pointer(None,false);if let Some(p)=s.menu.center.painter.borrow().as_ref(){p.hide();}OPEN.store(false,std::sync::atomic::Ordering::Release);larp_gpu::center::set_open(false);}
pub(super) fn raw_input(s:&mut State,keys:&[u8])->bool {
    let c=&mut s.menu.center;
    if c.focus_wait {c.previous_keys=keys.to_vec();if keys.is_empty(){c.focus_wait=false;}return true;}
    let pressed:Vec<_>=keys.iter().copied().filter(|k|!c.previous_keys.contains(k)).collect();c.previous_keys=keys.to_vec();
    if pressed.contains(&0x24)||pressed.contains(&0x23){c.domain=(c.domain+if pressed.contains(&0x24){5}else{1})%6;c.tab=0;c.row=0;c.edit=None;return true;}
    if pressed.contains(&0x51)||pressed.contains(&0x45){let n=tabs(c.domain).len();c.tab=(c.tab+if pressed.contains(&0x51){n-1}else{1})%n;c.row=0;c.edit=None;return true;}
    false
}
pub(super) fn act_on(s:&mut State,act:u32) {
    if s.menu.center.domain==2 {s.menu.page=super::CONTROLS_PAGE;super::act_on_controls(s,act);return;}
    if act&(PREV_PAGE|NEXT_PAGE)!=0 {let c=&mut s.menu.center;let n=tabs(c.domain).len();c.tab=(c.tab+if act&PREV_PAGE!=0{n-1}else{1})%n;c.row=0;c.edit=None;return;}
    let rows=filtered(s);let n=rows.len();if n==0 {if act&BACK!=0{super::close(s);}return;}
    let at=s.menu.center.row.min(n-1);
    if matches!(rows[at], Item::Resolution) && s.menu.center.edit.is_some() {
        let n=s.menu.center.modes.len();
        if n==0 { s.menu.center.edit=None; return; }
        let edit=s.menu.center.edit.unwrap().min(n-1);
        if act&(UP|LEFT)!=0 { s.menu.center.edit=Some((edit+n-1)%n); }
        else if act&(DOWN|RIGHT)!=0 { s.menu.center.edit=Some((edit+1)%n); }
        else if act&BACK!=0 { s.menu.center.edit=None; }
        else if act&CONFIRM!=0 { let chosen=s.menu.center.modes[edit].0.clone();s.menu.center.edit=None;s.menu.note=Some(graphics::set_resolution(&s.path,&chosen).unwrap_or_else(|e|format!("Resolution unchanged: {e}"))); }
        return;
    }
    if let (Some(edit),Item::Option(i))=(s.menu.center.edit,&rows[at]) {
        let n=s.opts[*i].def.choices.len()+1;
        if act&(UP|LEFT)!=0{s.menu.center.edit=Some(super::step_choice(s.opts[*i].def,edit,n-1,n));}
        else if act&(DOWN|RIGHT)!=0{s.menu.center.edit=Some(super::step_choice(s.opts[*i].def,edit,1,n));}
        else if act&CONFIRM!=0{s.menu.center.edit=None;change(s,*i,super::pick(edit));}
        else if act&BACK!=0{s.menu.center.edit=None;}return;
    }
    if act&UP!=0{s.menu.center.row=(at+n-1)%n;}
    else if act&DOWN!=0{s.menu.center.row=(at+1)%n;}
    else if act&BACK!=0{super::close(s);}
    else if act&(CONFIRM|LEFT|RIGHT)!=0 {
        match rows[at] {
            Item::Option(i)=>if act&(LEFT|RIGHT)!=0{let n=s.opts[i].def.choices.len()+1;let to=super::step_choice(s.opts[i].def,super::index(s.opts[i].wanted),if act&LEFT!=0{n-1}else{1},n);change(s,i,super::pick(to));}else{s.menu.center.edit=Some(super::index(s.opts[i].wanted));},
            Item::Visibility(i)=>{let to=(graphics::value(i)+1)%graphics::CHOICES[i].len();s.menu.note=Some(match graphics::change(&s.path,i,to){Ok(())=>if i<3{"Saved; compilation and FG scheduling unchanged"}else{"Saved; presentation policy updated"}.into(),Err(e)=>format!("Save failed; unchanged: {e}")});},
            Item::Resolution=>{let saved=graphics::saved_resolution(&s.path).ok().flatten();s.menu.center.edit=s.menu.center.modes.iter().position(|(n,_)|Some(n)==saved.as_ref()).or_else(||(!s.menu.center.modes.is_empty()).then_some(0));},
            Item::Slot=>s.menu.center.slot=(s.menu.center.slot+1)%3,
            Item::Save=>profile(s,true),Item::Load=>profile(s,false),Item::Read(..)=>{},
        }
    }
}
pub(super) fn owns_fov(s:&State,act:u32)->bool {
    if s.menu.center.domain!=0 || act&(UP|DOWN|LEFT|RIGHT|CONFIRM|BACK)==0{return false;}
    filtered(s).get(s.menu.center.row).and_then(|item|match item{Item::Option(i)=>Some(s.opts[*i].def.target==Target::FirstPersonFov),_=>None}).unwrap_or(false)
}
fn view(s:&State)->View {
    let c=&s.menu.center;let rows=filtered(s);let at=c.row.min(rows.len().saturating_sub(1));
    let mut lines=Vec::new();let mut options=Vec::new();let mut help_title="ArgenLARP F10 Graphics Center".into();let mut help_text="Valid changes autosave. HOME/END sections; Q/E pages.".into();let mut notes=Vec::new();
    if c.domain==2 {
        for r in super::control_rows(){let (label,value,_,_)=super::control_row_view(r);lines.push(Line::Row{label:label.into(),value,values:Vec::new(),control:Control::Choice,dim:false,pending:false});}
    } else {
        for (row,item) in rows.iter().enumerate(){
            let label=label(s,item);
            let (value,values,control,dim)=match item {
                Item::Option(i)=>{let o=&s.opts[*i];let values=std::iter::once(o.text(None)).chain((0..o.def.choices.len()).map(|p|o.text(Some(p)))).collect::<Vec<_>>();
                    let policy=match o.when(s.live){When::Now=>"LIVE SAFE",When::Reset=>"TRANSACTIONAL",When::Start(_)=>"RESTART REQUIRED"};
                    if row==at{help_title=label.clone();help_text=o.def.about.into();notes.push(format!("{policy}; saved: {}; running: {}",o.text(o.wanted),o.text(o.running)));notes.push(super::file::when(o.when(s.live)));options=values.iter().enumerate().map(|(p,v)|(match reason(s,*i,super::pick(p)){Some(why)=>format!("{v} — UNSUPPORTED: {why}"),None=>v.clone()},p==super::index(o.wanted))).collect();if o.def.page==Page::Untested{notes.push("Experimental: host visual behavior requires gameplay validation".into());}}
                    (format!("{} [{policy}]",o.text(o.wanted)),values,if o.env.is_some(){Control::ReadOnly}else{Control::Choice},o.env.is_some())},
                Item::Visibility(i)=>{if row==at{help_title=label.clone();help_text=match i{0=>"Master informational visibility. Individual pipeline and generated-frame overrides remain independent.",1=>"Hide the compilation banner only. Workers, priorities, cache writes and synchronization continue unchanged.",2=>"Hide generated/display-frame information only. Frame Generation and Reflex continue unchanged.",3=>"LIVE SAFE: requests DXGI Present(1, 0). A backend that cannot synchronize reports its fallback in the log.",_=>"LIVE SAFE: permits tearing only if DXGI enabled it when the swapchain was created. VSync always suppresses tearing."}.into();}(format!("{} — saved independently",graphics::display(*i)),Vec::new(),Control::Action,false)},
                Item::Read(_,v)=>(v.clone(),Vec::new(),Control::ReadOnly,true),
                Item::Resolution=>{let saved=graphics::saved_resolution(&s.path).unwrap_or_else(|e|Some(e)).unwrap_or_else(||"Title default".into());if row==at{help_title="Output resolution".into();help_text="Select a supported size and press Enter to autosave. RESTART REQUIRED; current gameplay stays at its confirmed output. Refresh follows Windows in borderless/windowed mode.".into();options=c.modes.iter().map(|(n,hz)|(format!("{n} ({} Hz)",hz.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")),*n==saved)).collect();}(format!("{saved} [RESTART REQUIRED]"),Vec::new(),Control::Choice,false)},
                Item::Slot=>(format!("Custom {}",c.slot+1),Vec::new(),Control::Action,false),
                _=>("Enter".into(),Vec::new(),Control::Action,false),
            };
            lines.push(Line::Row{label,value,values,control,dim,pending:false});
        }
    }
    View{chinese:false,title:"ARGENLARP".into(),tabs:tabs(c.domain).iter().map(|s|s.to_uppercase()).collect(),tab:c.tab,lines,picked:if c.domain==2{s.menu.cursor[super::CONTROLS_PAGE]}else{at},help_title,help_text,options,choosing:if c.domain==2{s.menu.edit}else{c.edit},notes,foot_note:s.menu.note.clone(),pad:false,ask_reset:false,domains:DOMAINS.iter().map(|s|s.to_string()).collect(),domain:c.domain,query:String::new(),graph:Vec::new(),modal:None,detail:0,see:20,text:1.0,status:if s.menu.note.as_ref().is_some_and(|n|n.contains("failed")||n.contains("UNSUPPORTED")){"CHECK SETTING STATUS"}else{"VALID CHANGES AUTOSAVE"}.into(),words:Words{options:"Supported options / application status".into(),buttons:[("".into(),'Y'),("".into(),'X'),("TAB".into(),'T'),("SELECT".into(),'A'),("BACK".into(),'B')],reset_title:String::new(),reset_text:String::new(),yes:"YES".into(),no:"NO".into()}}
}
pub(super) fn show(s:&State)->bool {let v=view(s);let mut p=s.menu.center.painter.borrow_mut();if let Some(p)=p.as_ref(){p.publish(v);}else{*p=Some(window::Painter::start(v));}true}
static OPEN:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
#[cfg(test)]
pub(crate) fn test_option_row(guard:&Option<State>,target:Target)->usize {let s=guard.as_ref().unwrap();list(s).iter().position(|i|matches!(i,Item::Option(n) if s.opts[*n].def.target==target)).unwrap()}
pub(super) fn pointer_message(hwnd:*mut std::ffi::c_void,message:u32,wparam:usize,lparam:isize)->Option<isize>{
    use windows_sys::Win32::{Foundation::RECT,UI::WindowsAndMessaging::*};
    window::event(hwnd,message);if !OPEN.load(std::sync::atomic::Ordering::Acquire){return None;}
    if message==WM_KILLFOCUS{if let Some(s)=super::super::state().as_mut(){s.menu.repeat=None;s.menu.center.focus_wait=true;s.menu.center.previous_keys.clear();s.menu.center.pointer_down=false;}return None;}
    if !matches!(message,WM_LBUTTONDOWN|WM_LBUTTONUP|WM_MOUSEWHEEL|WM_MOUSEMOVE){return None;}
    let mut guard=super::super::state();let s=guard.as_mut()?;if s.menu.rebind.is_some(){return None;}
    if message==WM_LBUTTONUP{s.menu.center.pointer_down=false;window::pointer(None,false);return Some(0);}
    if message==WM_MOUSEWHEEL{act_on(s,if (wparam>>16) as u16 as i16>0{UP}else{DOWN});super::show(s);return Some(0);}
    let mut rect=RECT::default();unsafe{GetClientRect(hwnd,&mut rect);}
    let x=lparam as u16 as i16 as i32;let y=(lparam>>16) as u16 as i16 as i32-window::input_offset();
    if message==WM_LBUTTONDOWN { s.menu.center.pointer_down=true; }
    window::pointer(layout::point(rect.right,rect.bottom,x,y),s.menu.center.pointer_down);
    if message==WM_MOUSEMOVE{return Some(0);}
    let v=view(s);let positions=appearance::visible_rows(&v);
    if let Some(hit)=layout::hit(rect.right,rect.bottom,x,y,&positions,v.tabs.len(),v.domains.len(),v.choosing.map(|_|v.options.len().saturating_sub(v.choosing.unwrap_or(0).saturating_sub(10)).min(layout::CHOICE_VISIBLE))){match hit{
        layout::Hit::Domain(i) if i<DOMAINS.len()=>{s.menu.center.domain=i;s.menu.center.tab=0;s.menu.center.row=0;s.menu.center.edit=None;},
        layout::Hit::Tab(i)=>{s.menu.center.tab=i.min(tabs(s.menu.center.domain).len()-1);s.menu.center.row=0;s.menu.center.edit=None;},
        layout::Hit::Close=>super::close(s),
        layout::Hit::Back=>act_on(s,BACK),
        layout::Hit::Choice(i)=>{let to=v.choosing.unwrap_or(0).saturating_sub(10)+i;if s.menu.center.domain==2{s.menu.edit=Some(to);}else{s.menu.center.edit=Some(to);}act_on(s,CONFIRM);},
        layout::Hit::Row(i)=>{if s.menu.center.domain==2{s.menu.cursor[super::CONTROLS_PAGE]=i;}else{s.menu.center.row=i;}act_on(s,CONFIRM);},_=>{}
    }if s.menu.open{super::show(s);}}
    Some(0)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    struct Scratch(std::path::PathBuf);
    impl Scratch { fn new(name:&str)->Self { let path=std::env::temp_dir().join(format!("argenlarp-{name}-{}",std::process::id()));std::fs::create_dir(&path).unwrap();Self(path) } }
    impl Drop for Scratch { fn drop(&mut self){let _=std::fs::remove_dir_all(&self.0);} }
    fn state(path:std::path::PathBuf)->State{State{path,file:super::super::super::file::File::parse("; preserved\n[picture]\n"),opts:larp_game::settings::SETTINGS.iter().map(|def|super::super::super::Opt{def,wanted:None,running:None,queued:None,title:None,env:None}).collect(),menu:super::super::Menu::default(),manager:None,live:false,applied:false}}
    pub(super) fn sample_view()->View{view(&state(std::env::temp_dir().join("argenlarp-window-fixture.ini")))}
    #[test]
    fn autosave_commits_before_publishing_and_preserves_external_edits(){
        let scratch=Scratch::new("f10-autosave");let p=scratch.0.join("settings.ini");std::fs::write(&p,"; external\n[picture]\nfuture = keep\n").unwrap();let mut s=state(p.clone());let i=s.opts.iter().position(|o|o.def.key=="reflection_quality").unwrap();change(&mut s,i,Some(0));assert_eq!(s.opts[i].wanted,Some(0));assert_eq!(s.opts[i].running,None);assert!(s.opts[i].queued.is_none());let t=std::fs::read_to_string(p).unwrap();assert!(t.contains("future = keep"));assert!(t.contains("reflection_quality = low"));
    }
    #[test]
    fn failed_save_leaves_running_and_saved_values_unchanged(){let scratch=Scratch::new("f10-fail");let mut s=state(scratch.0.join("absent/settings.ini"));let i=s.opts.iter().position(|o|o.def.key=="reflection_quality").unwrap();change(&mut s,i,Some(0));assert_eq!(s.opts[i].wanted,None);assert_eq!(s.opts[i].running,None);assert!(s.menu.note.as_ref().unwrap().contains("Could not save"));}
    #[test]
    fn visibility_clicks_persist_independently_and_reload_the_painted_state(){
        let scratch=Scratch::new("f10-visibility-v3");let path=scratch.0.join("settings.ini");
        let mut s=state(path.clone());s.menu.center.domain=4;
        // Load a fixture with both explicitly visible; no inherited/global
        // defaults from another test can decide this test's starting state.
        std::fs::write(path.with_file_name("argenlarp-graphics-center.ini"),"version=1\nnotifications=on\npipelines=on\ngeneration=on\n").unwrap();
        graphics::load(&path);
        let pipeline=view(&s).lines.iter().position(|line|matches!(line,Line::Row{label,..} if label==graphics::LABELS[1])).unwrap();
        s.menu.center.row=pipeline;
        // Same hit test and activation action as the native pointer handler.
        let v=view(&s);let positions=appearance::visible_rows(&v);
        let hit=(0..1080).find_map(|y|match layout::hit(1920,1080,700,y,&positions,v.tabs.len(),v.domains.len(),None){Some(layout::Hit::Row(i)) if i==pipeline=>Some(i),_=>None}).unwrap();
        s.menu.center.row=hit;act_on(&mut s,CONFIRM);act_on(&mut s,CONFIRM);
        assert_eq!(graphics::value(1),1);assert_eq!(graphics::display(1),"X Oculto");
        assert!(!larp_gpu::visibility::pipelines());assert!(larp_gpu::visibility::generation());
        let saved=std::fs::read_to_string(path.with_file_name("argenlarp-graphics-center.ini")).unwrap();
        assert!(saved.contains("pipelines=off"));assert!(saved.contains("generation=on"));
        graphics::load(&path);assert_eq!(graphics::display(1),"X Oculto");
        s.menu.center.row=2;act_on(&mut s,CONFIRM);act_on(&mut s,CONFIRM);
        assert_eq!(graphics::display(2),"X Oculto");assert!(!larp_gpu::visibility::pipelines());
        s.menu.center.row=1;act_on(&mut s,CONFIRM);assert_eq!(graphics::display(1),"✓ Visible");
        assert_eq!(graphics::display(2),"X Oculto");
        // These actions have no renderer setting target.
        for o in &s.opts{assert_eq!(o.wanted,None);assert_eq!(o.running,None);}
    }
    #[test]
    fn painted_choice_commits_the_clicked_value_and_not_the_underlying_row(){
        let scratch=Scratch::new("f10-pointer-choice");let p=scratch.0.join("settings.ini");
        std::fs::write(&p,"; retained\n[picture]\nfuture = keep\n").unwrap();
        let mut s=state(p.clone());s.menu.center.domain=0;s.menu.center.tab=0;
        let items=filtered(&s);let row=items.iter().position(|item|matches!(item,Item::Option(i) if s.opts[*i].def.key=="display_mode")).unwrap();
        s.menu.center.row=row;act_on(&mut s,CONFIRM);
        let v=view(&s);assert!(v.choosing.is_some());
        let hit=layout::hit(1920,1080,1500,462,&appearance::visible_rows(&v),v.tabs.len(),v.domains.len(),Some(v.options.len()));
        assert_eq!(hit,Some(layout::Hit::Choice(1)));
        s.menu.center.edit=Some(1);act_on(&mut s,CONFIRM);
        let text=std::fs::read_to_string(p).unwrap();assert!(text.contains("future = keep"));
        let Item::Option(i)=items[row] else {panic!()};
        assert!(text.contains(&format!("display_mode = {}",s.opts[i].def.choices[0].text)));
        assert_eq!(s.opts[i].wanted,Some(0));assert!(s.menu.center.edit.is_none());
    }
    #[test]
    fn all_supported_quality_options_are_reachable_and_dangerous_ones_stay_hidden(){let mut s=state(std::env::temp_dir().join("f10-coverage.ini"));s.menu.center.tab=3;let rows=list(&s);for (i,o) in s.opts.iter().enumerate().filter(|(_,o)|o.def.page==Page::Untested&&!o.def.at_launch()&&!o.def.ini_only()){assert_eq!(rows.iter().any(|r|matches!(r,Item::Option(n) if *n==i)),implemented(o.def.key),"{}",o.def.key);}}
    #[test]
    fn long_lists_render_at_all_output_shapes(){let mut v=sample_view();let source=v.lines.clone();for _ in 0..12{v.lines.extend(source.iter().cloned());}v.picked=v.lines.len()-1;for (w,h) in [(640,360),(1264,681),(1920,1080),(2560,1080),(1024,768)]{let (pw,ph,p)=appearance::paint(&v,w,h).unwrap();assert_eq!((pw,ph),(w,h));assert_eq!(p.len(),(w*h)as usize);}}
}
