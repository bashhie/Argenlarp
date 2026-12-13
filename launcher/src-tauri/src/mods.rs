//! Inspect installed native plugins and scripts without loading executable code.
use crate::config::Config;
use anyhow::{Result, ensure};
use serde::Serialize;
use std::{collections::BTreeMap, fs, path::{Path,PathBuf}};

#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub struct Component { pub name:String,pub path:PathBuf,pub kind:&'static str,pub enabled:bool,pub conflict:bool,pub bytes:u64 }
#[derive(Serialize)]
#[serde(rename_all="camelCase")]
pub struct Inventory { pub components:Vec<Component>,pub native_mods_enabled:bool,pub warnings:Vec<String> }
fn linked(meta:&fs::Metadata)->bool {
    #[cfg(windows)] {use std::os::windows::fs::MetadataExt;meta.file_attributes()&0x400!=0}
    #[cfg(not(windows))] {meta.is_symlink()}
}
fn scan(dir:&Path,kind:&'static str,out:&mut Vec<Component>,warnings:&mut Vec<String>)->Result<()> {
    let meta=match fs::symlink_metadata(dir){Ok(m)=>m,Err(e)if e.kind()==std::io::ErrorKind::NotFound=>return Ok(()),Err(e)=>return Err(e.into())};
    if linked(&meta){warnings.push(format!("Linked directory not inspected: {}",dir.display()));return Ok(());}
    ensure!(meta.is_dir(),"Mod location is not a directory");
    for entry in fs::read_dir(dir)?.take(4096){
        let entry=entry?;let meta=fs::symlink_metadata(entry.path())?;
        if linked(&meta)||!meta.is_file(){continue;}
        let name=entry.file_name().to_string_lossy().into_owned();
        let base=name.strip_suffix(".disabled").unwrap_or(&name);
        if !["dll","asi","lua","js","py"].iter().any(|ext|base.to_ascii_lowercase().ends_with(&format!(".{ext}"))){continue;}
        out.push(Component{name,path:entry.path(),kind,enabled:!entry.file_name().to_string_lossy().ends_with(".disabled"),conflict:false,bytes:meta.len()});
    }
    Ok(())
}
pub fn inventory(config:&Config)->Result<Inventory>{
    let mut components=Vec::new();let mut warnings=Vec::new();
    let root=config.paths.larp_exe.parent().unwrap_or(Path::new("."));
    for (dir,kind) in [(root.join("mods"),"Native plugin"),(root.join("vise/plugins"),"VISE plugin"),(root.join("vise/scripts"),"VISE script"),(config.paths.game_dir.join("vise/plugins"),"VISE plugin"),(config.paths.game_dir.join("vise/scripts"),"VISE script")]{scan(&dir,kind,&mut components,&mut warnings)?;}
    let mut counts=BTreeMap::new();for c in &components{if c.enabled{*counts.entry(c.name.to_ascii_lowercase()).or_insert(0usize)+=1;}}
    for c in &mut components{c.conflict=counts.get(&c.name.to_ascii_lowercase()).is_some_and(|n|*n>1);}
    warnings.push("Presence does not establish ABI compatibility. This page never loads, downloads or removes plugins.".into());
    Ok(Inventory{components,native_mods_enabled:!config.launch.no_mods,warnings})
}
#[cfg(test)]mod tests{
    #[test]fn inspection_preserves_files_and_reports_conflicts(){let d=tempfile::tempdir().unwrap();let root=d.path();std::fs::create_dir_all(root.join("mods")).unwrap();std::fs::create_dir_all(root.join("vise/plugins")).unwrap();for p in ["mods/test.dll","vise/plugins/test.dll","mods/disabled.asi.disabled"]{std::fs::write(root.join(p),b"fixture-never-loaded").unwrap();}let mut c=crate::config::Config::default();c.paths.larp_exe=root.join("argenlarp.exe");c.paths.game_dir=root.join("game");let i=super::inventory(&c).unwrap();assert_eq!(i.components.len(),3);assert_eq!(i.components.iter().filter(|c|c.conflict).count(),2);assert_eq!(std::fs::read(root.join("mods/test.dll")).unwrap(),b"fixture-never-loaded");}
}
