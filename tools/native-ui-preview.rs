//! Isolated execution of the exact product GDI painters and F10 compositor.
//! Fixture numbers are explicitly labelled; these frames do not certify gameplay.
#![allow(dead_code)]
#[path = "../argenlarp-integration/f10-integration/appearance.rs"]
mod appearance;
#[path = "../argenlarp-integration/f10-integration/compositor.rs"]
mod compositor;
#[path = "../argenlarp-integration/f10-integration/dashboard.rs"]
mod dashboard;
#[path = "../argenlarp-integration/f10-integration/motion.rs"]
mod motion;
#[path = "../argenlarp-integration/f10-integration/progress_motion.rs"]
mod progress_motion;
#[path = "../argenlarp-integration/f10-integration/tokens.rs"]
mod tokens;
use appearance::{Control, Line, View, Words};
use std::path::Path;

fn save(dir: &Path, name: &str, w: u32, h: u32, pixels: &[[u8; 4]]) {
    let bytes = w * h * 4;
    let mut bmp = Vec::with_capacity(bytes as usize + 54);
    bmp.extend(b"BM");
    bmp.extend((bytes + 54).to_le_bytes());
    bmp.extend([0; 4]);
    bmp.extend(54u32.to_le_bytes());
    bmp.extend(40u32.to_le_bytes());
    bmp.extend((w as i32).to_le_bytes());
    bmp.extend((-(h as i32)).to_le_bytes());
    bmp.extend(1u16.to_le_bytes());
    bmp.extend(32u16.to_le_bytes());
    bmp.extend([0; 4]);
    bmp.extend(bytes.to_le_bytes());
    bmp.extend([0; 16]);
    for &[r, g, b, _] in pixels {
        bmp.extend([b, g, r, 255]);
    }
    std::fs::write(dir.join(format!("{name}.bmp")), bmp).unwrap();
}
fn sample() -> View {
    let row = |label: &str, value: &str, values: &[&str], control: Control| Line::Row {
        label: label.into(),
        value: value.into(),
        values: values.iter().map(|s| s.to_string()).collect(),
        control,
        dim: false,
        pending: false,
    };
    View{chinese:false,title:"ARGENLARP".into(),tabs:vec!["RENDERING".into(),"GRAPHICS".into(),"WORLD & GEOMETRY".into(),"TEXTURES".into(),"PROFILES".into()],tab:0,
        lines:vec![row("Display mode","Borderless",&["Default","Windowed","Borderless","Fullscreen"],Control::Choice),row("Frame limit","60 FPS",&["Default","30 FPS","60 FPS","120 FPS","Unlimited"],Control::Choice),row("Vertical sync","On",&["Off","On"],Control::Switch(true)),row("Upscaling","FSR",&["Default","Native","DLSS","FSR","XeSS"],Control::Choice),row("Sharpness","0.35",&[],Control::Slider{position:3,steps:11}),row("Frame generation","Off",&["Off","On"],Control::Switch(false)),row("Motion blur","Off",&["Off","On"],Control::Switch(false))],picked:0,
        help_title:"Display mode".into(),help_text:"Choose how your session uses the display. Borderless keeps the desktop resolution and makes switching between applications quick.".into(),options:vec![("Default".into(),false),("Windowed".into(),false),("Borderless".into(),true),("Fullscreen".into(),false)],choosing:None,notes:vec!["Saved: Borderless".into(),"Running: Borderless".into(),"Changes apply to this session.".into()],foot_note:Some("NATIVE RENDERER HARNESS · deterministic settings fixture".into()),pad:false,ask_reset:false,domains:["Overview","Graphics","Diagnostics","Controls","Interface","Advanced"].iter().map(|s|s.to_string()).collect(),domain:1,query:"/ Search settings".into(),graph:Vec::new(),modal:None,detail:0,see:20,text:1.0,status:"ALL CHANGES SAVED".into(),words:Words{options:"Options".into(),buttons:std::array::from_fn(|_|(String::new(),' ')),reset_title:String::new(),reset_text:String::new(),yes:"YES".into(),no:"NO".into()}}
}
fn metric(label: &str, value: &str) -> dashboard::Metric {
    dashboard::Metric {
        label: label.into(),
        value: value.into(),
        color: None,
    }
}
fn main() {
    let out = std::env::args().nth(1).expect("output directory");
    let dir = Path::new(&out);
    std::fs::create_dir_all(dir).unwrap();
    if std::env::args().any(|arg| arg == "--long-lists") {
        let mut v = sample();
        let source = v.lines.clone();
        for _ in 0..12 {
            v.lines.extend(source.iter().cloned());
        }
        for (width, height) in [(640, 360), (1264, 681), (1920, 1080), (2560, 1080), (1024, 768)] {
            for (name, picked) in [("start", 0), ("middle", v.lines.len() / 2), ("end", v.lines.len() - 1)] {
                v.picked = picked;
                let (pw, ph, pixels) = appearance::paint(&v, width, height).unwrap();
                assert_eq!((pw, ph, pixels.len()), (width, height, (width * height) as usize));
                save(dir, &format!("long-list-{width}x{height}-{name}"), width, height, &pixels);
                println!("long-list {width}x{height} {name}: {} rows, {} pixels", v.lines.len(), pixels.len());
            }
        }
        return;
    }
    let (w, h) = (1280, 720);
    let mut v = sample();
    let (_, _, pixels) = appearance::paint(&v, w, h).unwrap();
    save(dir, "f10-open", w, h, &pixels);
    let mut fx = compositor::Compositor::new(w, h);
    fx.set(pixels, &v, false);
    fx.advance(1.0, false);
    v.picked = 2;
    v.help_title = "Vertical sync".into();
    v.help_text="Synchronize presentation with the display to reduce tearing. Your pending edits are saved only when you apply them.".into();
    let (_, _, pixels) = appearance::paint(&v, w, h).unwrap();
    save(dir, "f10-selected", w, h, &pixels);
    fx.set(pixels, &v, false);
    fx.advance(1.0, false);
    if let Line::Row {
        value,
        control,
        pending,
        ..
    } = &mut v.lines[2]
    {
        *value = "Off".into();
        *control = Control::Switch(false);
        *pending = true;
    }
    v.status = "1 UNSAVED".into();
    let (_, _, pixels) = appearance::paint(&v, w, h).unwrap();
    fx.set(pixels, &v, false);
    for n in 0..17 {
        let pixels = fx.advance(if n == 0 { 0.0 } else { 1.0 / 60.0 }, false);
        save(dir, &format!("f10-toggle-{n:02}"), w, h, pixels);
    }
    v.picked = 3;
    v.choosing = Some(2);
    v.help_title = "Upscaling".into();
    v.options = ["Default", "Native", "DLSS", "FSR", "XeSS"]
        .iter()
        .enumerate()
        .map(|(i, s)| (s.to_string(), i == 3))
        .collect();
    let (_, _, pixels) = appearance::paint(&v, w, h).unwrap();
    fx.set(pixels, &v, false);
    for n in 0..17 {
        let pixels = fx.advance(if n == 0 { 0.0 } else { 1.0 / 60.0 }, false);
        save(dir, &format!("f10-dropdown-{n:02}"), w, h, pixels);
    }
    save(dir, "f10-interaction", w, h, fx.advance(1.0, false));
    let mut diag = dashboard::Diagnostics {
        fps: "84".into(),
        frame_time: "11.9 ms".into(),
        compact: true,
        frame: vec![metric("1% low", "67 fps / 14.9 ms")],
        ..Default::default()
    };
    let (dw, dh, pixels) = dashboard::diagnostics(&diag, 1.0).unwrap();
    save(dir, "f9-open", dw, dh, &pixels);
    let mut visibility = motion::Visibility::default();
    visibility.set(true, false);
    for n in 0..17 {
        let p = visibility
            .value
            .advance(if n == 0 { 0.0 } else { 1.0 / 60.0 });
        let width = (dw as f32 * p) as usize;
        let mut clipped = pixels.clone();
        for row in clipped.chunks_exact_mut(dw as usize) {
            row[width.min(dw as usize)..].fill([14, 18, 23, 255]);
        }
        save(dir, &format!("f9-entrance-{n:02}"), dw, dh, &clipped);
    }
    diag.compact = false;
    diag.frame = vec![
        metric("1% low", "67 fps / 14.9 ms"),
        metric("0.1% low", "51 fps / 19.6 ms"),
        metric("longest", "32 fps / 31.2 ms"),
        metric("GPU", "86% / 3 MB/frame"),
        metric("CPU", "28% / PC 42%"),
        metric("busiest thread", "71%"),
    ];
    diag.memory = vec![
        metric("RAM", "6.2 GB"),
        metric("VRAM", "5.1 / 6.2 / 7.1 GB"),
    ];
    diag.pipelines = vec![
        metric("Shader cache hits", "12480"),
        metric("Translation misses", "126"),
        metric("New PSO creations", "342"),
        metric("PSO loads from cache", "4826"),
        metric("pipelines", "5168"),
    ];
    diag.graph = (0..120)
        .map(|i| {
            let v = 0.23 + (i as f32 * 0.8).sin().abs() * 0.12 + (if i == 44 { 0.48 } else { 0.0 });
            (v, i == 44)
        })
        .collect();
    diag.pools = vec![
        (
            "Streamed textures".into(),
            "2.4 GB".into(),
            0.34,
            tokens::SECONDARY,
        ),
        ("Geometry".into(), "812 MB".into(), 0.11, tokens::ACCENT),
        (
            "Render targets".into(),
            "664 MB".into(),
            0.09,
            (120, 165, 212),
        ),
        ("Ray tracing".into(), "416 MB".into(), 0.06, tokens::WARNING),
    ];
    diag.memory_parts = diag.pools.iter().map(|p| (p.2, p.3)).collect();
    diag.budget_mark = Some(0.87);
    let (dw, dh, pixels) = dashboard::diagnostics(&diag, 1.0).unwrap();
    save(dir, "f9-diagnostics", dw, dh, &pixels);
    diag.compact = true;
    diag.fps = "-".into();
    diag.frame_time = "—".into();
    let (dw, dh, pixels) = dashboard::diagnostics(&diag, 1.0).unwrap();
    save(dir, "f9-idle", dw, dh, &pixels);
    for (name, state, progress, failed) in [
        ("pipeline-idle", "IDLE", Some(0.0), None),
        ("pipeline-active", "COMPILING", Some(0.62), None),
        ("pipeline-indeterminate", "COMPILING", None, None),
        ("pipeline-completed", "COMPLETE", Some(1.0), None),
        ("pipeline-failed", "FAILED", Some(0.94), Some("3".into())),
    ] {
        let view = dashboard::Compiler {
            state: state.into(),
            completed: if state == "IDLE" {
                "0".into()
            } else {
                "1248".into()
            },
            activity: "28 / 8 pending / active".into(),
            runtime: "Running".into(),
            progress,
            failures: failed,
        };
        let (cw, ch, pixels) = dashboard::compiler(&view, 1.0).unwrap();
        if state == "COMPLETE" {
            let mut complete = pixels.clone();
            // The exact retained-upload copies emitted by the runtime completion path.
            for along in (0..556u32).step_by(60) {
                let n = 60.min(556 - along);
                for y in 0..3 {
                    for x in 0..n {
                        complete[((83 + y) * cw + 22 + along + x) as usize] =
                            pixels[((3 + y) * cw + 22 + x) as usize];
                    }
                }
            }
            save(dir, name, cw, ch, &complete);
        } else {
            save(dir, name, cw, ch, &pixels);
        }
        if state == "COMPILING" {
            for n in 0..42 {
                let mut frame = pixels.clone();
                if let Some(([sx, sy, sw, sh], [dx, dy])) =
                    progress_motion::glint(cw, cw, n as f32 / 42.0, progress)
                {
                    for y in 0..sh {
                        for x in 0..sw {
                            frame[((dy + y) * cw + dx + x) as usize] =
                                pixels[((sy + y) * cw + sx + x) as usize];
                        }
                    }
                }
                save(dir, &format!("{name}-motion-{n:02}"), cw, ch, &frame);
            }
        }
    }
    println!("Native GDI renderer frames: {}", dir.display());
}
