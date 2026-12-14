//! Bounded source-frame recorder. Disabled: one initialized pointer check, no IO.
use std::{path::Path, sync::{OnceLock, Mutex, mpsc::{SyncSender,sync_channel}}, time::Instant};
struct Recorder { began: Instant, last: Mutex<Option<Instant>>, send: SyncSender<(u128,f64,u64)> }
static RECORDER: OnceLock<Recorder> = OnceLock::new();
static PRESENTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
pub fn enable(directory:&Path)->std::io::Result<()> {
    use std::io::Write;
    std::fs::create_dir(directory)?;
    let mut file=std::io::BufWriter::new(std::fs::File::create_new(directory.join("source-frames.csv"))?);
    writeln!(file,"elapsed_ns,native_frame_ms,presented_count")?;file.flush()?;
    let (send,recv)=sync_channel::<(u128,f64,u64)>(8192);
    std::thread::Builder::new().name("argenlarp-frame-capture".into()).spawn(move||{
        let mut n=0;
        for (at,ms,presents) in recv {if writeln!(file,"{at},{ms:.6},{presents}").is_err(){break;}n+=1;if n%60==0{let _=file.flush();}}
        let _=file.flush();
    })?;
    RECORDER.set(Recorder{began:Instant::now(),last:Mutex::new(None),send}).map_err(|_|std::io::Error::other("Capture already initialized"))
}
pub fn presented(n:u64){PRESENTS.fetch_add(n,std::sync::atomic::Ordering::Relaxed);}
pub fn frame(){
    let Some(r)=RECORDER.get()else{return;};
    let now=Instant::now();let before=r.last.lock().unwrap_or_else(|e|e.into_inner()).replace(now);
    if let Some(before)=before {
        if r.send.try_send((now.duration_since(r.began).as_nanos(),now.duration_since(before).as_secs_f64()*1000.0,PRESENTS.load(std::sync::atomic::Ordering::Relaxed))).is_err(){
            static WARNED:std::sync::atomic::AtomicBool=std::sync::atomic::AtomicBool::new(false);
            if !WARNED.swap(true,std::sync::atomic::Ordering::Relaxed){tracing::warn!("ArgenLARP frame capture incomplete: writer queue overflow; benchmark invalid");}
        }
    }
}
