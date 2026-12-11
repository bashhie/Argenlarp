//! Preserved VODKA option names/values, skuza-oss/vodka 8c515cb, GPL-3.0-or-later.
//! These are launcher preferences. Only compatibility.rs may translate them.
use crate::settings::Values;
use anyhow::{Result, ensure};
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Definition {
    pub key: &'static str,
    pub label: &'static str,
    pub choices: Vec<String>,
    pub control: &'static str,
    pub original_default: &'static str,
    pub explanation: &'static str,
}
pub fn definitions() -> Vec<Definition> {
    let select = |key, label, choices: &[&str], original_default, explanation| Definition {
        key,
        label,
        choices: choices.iter().map(|s| (*s).into()).collect(),
        control: "select",
        original_default,
        explanation,
    };
    let mut defs = vec![
        select(
            "rt",
            "Ray Tracing",
            &["hardware", "off"],
            "hardware",
            "VODKA LARP_RT: hardware follows the title's DXR path; off uses upstream's empty TLAS path. Requires visual validation.",
        ),
        select(
            "useMfgUnlocker",
            "Built-in MFG-Unlocker",
            &["0", "1"],
            "1",
            "Preserved for recovery. On is unavailable in this non-invasive integration because it loads an external DLL into VODKA.",
        ),
        select(
            "lazyPipelines",
            "Lazy Pipeline Compilation",
            &["0", "1"],
            "0",
            "Maps to VODKA LARP_LAZY_PIPELINES; skips eager startup compilation. Shader stalls can occur during play.",
        ),
        select(
            "subrenderWorkers",
            "Subrender Workers",
            &[
                "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "13", "14", "15",
                "16",
            ],
            "8",
            "5–8 map to the existing runtime. Other original choices remain saved and are reported before launch. Matching title hooks are required.",
        ),
        select(
            "dlssInt8",
            "DLSS INT8 Acceleration (RTX 20/30)",
            &[
                "off",
                "auto-precision",
                "auto-performance",
                "m-int8",
                "m-perf",
                "l-int8",
                "l-perf",
            ],
            "off",
            "Stock mode uses the installed runtime. INT8 modes require a package loader and runtime integration that Argenlarp does not have.",
        ),
        select(
            "ultimateEdition",
            "Ultimate Edition",
            &["0", "1"],
            "0",
            "Selection is preserved. Content ownership overrides are unavailable in Argenlarp.",
        ),
        select(
            "viceCityPack",
            "Vice City Pack",
            &["0", "1"],
            "0",
            "Selection is preserved. Content ownership overrides are unavailable in Argenlarp.",
        ),
        select(
            "upscaler_sharpener",
            "DLSS sharpener",
            &["rcas", "cas"],
            "rcas",
            "Use the native VODKA Graphics sharpener control. Reset this duplicate legacy override before launch.",
        ),
        select(
            "ray_reconstruction",
            "Ray Reconstruction",
            &["off", "on"],
            "off",
            "Use the native VODKA Graphics control and verified publisher runtime. Reset this duplicate legacy override before launch.",
        ),
        select(
            "hdr",
            "HDR",
            &["off", "on"],
            "off",
            "HDR10 presentation via LARP_HDR. Requires Windows HDR and a compatible display. The runtime reports SDR fallback when unavailable.",
        ),
        select(
            "resolution",
            "Resolution (legacy launch override)",
            &[
                "3840x2160",
                "5120x1440",
                "3440x1440",
                "2560x1440",
                "1920x1080",
                "1664x936",
                "1280x720",
            ],
            "default",
            "Imported launch override, which wins over settings.ini. Runtime default lets Graphics and Quick settings control resolution.",
        ),
        select(
            "controls",
            "Input mode",
            &["auto", "mnk", "pad"],
            "auto",
            "Maps keyboard/mouse enablement to VODKA LARP_MNK. Native F10 Controls owns actual bindings.",
        ),
        select(
            "prompts",
            "Button Prompts",
            &["auto", "keys", "xbox", "playstation"],
            "auto",
            "Choose prompts in VODKA F10 Controls (bindings.ini). Legacy environment overrides are unavailable.",
        ),
        select(
            "vehicleAutoCenter",
            "Vehicle Camera Auto-Center",
            &["auto", "off", "on"],
            "auto",
            "Edit live in VODKA F10 Controls or use native F8. This legacy environment override is unavailable.",
        ),
    ];
    for (key, label) in [
        ("depth_of_field", "Depth of field"),
        ("vignette", "Vignette"),
        ("aim_vignette", "Aim and speed vignette"),
        ("dark_edges", "Dark screen edges"),
        ("heat_haze", "Heat haze"),
    ] {
        defs.push(select(key, label, &["off", "on"], "on", "Native VODKA Graphics/F10 control; restart required. Reset this duplicate legacy override and use Graphics."));
    }
    for (key, label, control, original_default, explanation) in [
        (
            "mipBias",
            "Texture Mip Bias",
            "decimal",
            "Auto",
            "Maps a finite texture sampler bias to VODKA LARP_MIP_BIAS at startup.",
        ),
        (
            "dstorageCacheGb",
            "DirectStorage Cache Cap",
            "integer",
            "256",
            "GiB, 0 disables new decoded disk-cache entries. Maps to LARP_DSTORAGE_CACHE_GB without deleting existing files.",
        ),
        (
            "mfgUnlocker",
            "Custom MFG-Unlocker DLL",
            "path",
            "blank",
            "Preserved for recovery. External MFG DLL loading is unavailable in this non-invasive integration.",
        ),
        (
            "bindings",
            "Mouse & Keyboard Bindings",
            "path",
            "blank",
            "Existing VODKA bindings.ini, passed as LARP_MNK_BINDINGS. F10 Controls edits and persists native bindings.",
        ),
    ] {
        defs.push(Definition {
            key,
            label,
            choices: vec![],
            control,
            original_default,
            explanation,
        });
    }
    defs
}
pub fn validate(values: &Values) -> Result<()> {
    let defs = definitions();
    for (key, value) in values {
        let Some(def) = defs.iter().find(|d| d.key == key) else {
            // A newer VODKA configuration can carry keys unknown to this build.
            // Preserve their values; the compatibility plan reports that they
            // have no runtime mapping instead of forwarding arbitrary flags.
            continue;
        };
        if value == "default" {
            continue;
        }
        let valid = match def.control {
            "integer" => value.parse::<u64>().is_ok_and(|n| n <= (u64::MAX >> 30)),
            "decimal" => value.parse::<f32>().is_ok_and(f32::is_finite),
            "path" => value.len() <= 32767 && !value.contains('\0'),
            _ => def.choices.contains(value),
        };
        ensure!(valid, "Invalid value for {}", def.label);
    }
    Ok(())
}
