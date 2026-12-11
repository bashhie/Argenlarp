//! Registry metadata derived from the same definitions used for parsing and
//! engine writes. Numeric bounds never imply support for values between choices.

use super::{Setting, Target, is_world_setting};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Display,
    Upscaling,
    Frames,
    Memory,
    Population,
    World,
    Textures,
    Shadows,
    Lighting,
    Water,
    Interface,
    Experimental,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hardware {
    Any,
    Nvidia,
    UpscalerProvider,
    FrameGenerationProvider,
    SupportedTitle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub minimum: f64,
    pub maximum: f64,
    /// None for a nonuniform or enumerated list; navigate one listed choice.
    pub step: Option<f64>,
}

impl Setting {
    pub fn category(&self) -> Category {
        use Category::*;
        match self.target {
            Target::CrowdDensity | Target::TrafficDensity => return Population,
            Target::Upscaler | Target::UpscalerScale | Target::Sharpening => return Upscaling,
            Target::FrameGeneration | Target::FrameGenerator | Target::Reflex => return Frames,
            Target::NvapiCvv => return Memory,
            Target::Language | Target::HudPlacement | Target::HudScale | Target::FirstPerson => {
                return Interface;
            }
            Target::TextureDetail => return Textures,
            _ => {}
        }
        let key = self.key;
        if key.contains("shadow") || key.starts_with("rt_") {
            Shadows
        } else if key.starts_with("water") || key.starts_with("volumetrics") {
            Water
        } else if key.contains("texture") {
            Textures
        } else if is_world_setting(key) {
            World
        } else if matches!(key, "scaling_mode" | "taa") {
            Upscaling
        } else if key.starts_with("motion_blur") {
            Frames
        } else if matches!(
            key,
            "resolution" | "frame_rate" | "sync_interval" | "gamma" | "exposure"
        ) {
            Display
        } else if key.contains("lighting")
            || key.contains("illumination")
            || key.contains("reflection")
        {
            Lighting
        } else {
            Experimental
        }
    }

    pub fn hardware(&self) -> Hardware {
        match self.target {
            Target::Reflex | Target::NvapiCvv => Hardware::Nvidia,
            Target::Upscaler | Target::UpscalerScale | Target::Sharpening => {
                Hardware::UpscalerProvider
            }
            Target::FrameGeneration | Target::FrameGenerator => Hardware::FrameGenerationProvider,
            Target::Field { .. }
            | Target::OutputSize { .. }
            | Target::FirstPerson
            | Target::CrowdDensity
            | Target::TrafficDensity => Hardware::SupportedTitle,
            _ => Hardware::Any,
        }
    }

    pub fn bounds(&self) -> Bounds {
        let minimum = self
            .choices
            .iter()
            .map(|c| c.value)
            .fold(f64::INFINITY, f64::min);
        let maximum = self
            .choices
            .iter()
            .map(|c| c.value)
            .fold(f64::NEG_INFINITY, f64::max);
        let delta = self.choices.get(1).map(|c| c.value - self.choices[0].value);
        let step = delta.filter(|d| {
            *d > 0.0
                && self
                    .choices
                    .windows(2)
                    .all(|w| ((w[1].value - w[0].value) - d).abs() < 1e-6)
        });
        Bounds {
            minimum,
            maximum,
            step,
        }
    }

    /// Only these exact, finite values may be written by a menu or profile.
    pub fn accepts(&self, value: f64) -> bool {
        value.is_finite() && self.choices.iter().any(|c| (c.value - value).abs() < 1e-4)
    }

    /// A binding without a known consumer must never become an active control.
    pub fn unavailable_reason(&self) -> Option<&'static str> {
        super::UNAVAILABLE_SETTINGS
            .contains(&self.key)
            .then_some("No consumer of this title field has been identified; editing is disabled.")
    }

    pub fn persistence(&self) -> &'static str {
        "settings.ini beside this title's saves; environment/launch overrides take precedence; Apply saves staged edits atomically"
    }

    pub fn performance(&self) -> &'static str {
        use Category::*;
        match self.category() {
            Population => {
                "Lower values reduce future ambient population work. Existing actors expire through the title's lifecycle. No measured FPS gain is implied."
            }
            World => {
                "More distant or detailed geometry can increase CPU submission, GPU work and streaming. The actual effect is build and scene dependent."
            }
            Textures => {
                "Finer mip levels and larger streaming distances can increase VRAM, reads and upload work; lower budgets can delay texture upgrades."
            }
            Shadows | Lighting | Water => {
                "Higher quality can increase GPU work and transient memory. This title field's visual effect still requires a scene comparison."
            }
            Upscaling => {
                "Internal resolution changes GPU work and render-target memory. Provider support and a title frame reset are required."
            }
            Frames => {
                "Generation adds GPU work and memory; output FPS differs from simulation FPS. Frame caps and latency options affect pacing."
            }
            Memory => {
                "Allocation policy is chosen at device startup and can affect available VRAM; restart required."
            }
            Display => {
                "Output resolution affects GPU work and memory; caps affect pacing. Exposure/gamma do not reduce scene complexity."
            }
            Interface => {
                "Changes interface or input behavior; no scene-performance improvement is claimed."
            }
            Experimental => {
                "Performance and visual effects are unverified on this host. No automatic recommendation is made."
            }
        }
    }

    pub fn visual_quality(&self) -> &'static str {
        use Category::*;
        match self.category() {
            Population => {
                "Reduces ambient people or traffic gradually; scripted actors and scenario pedestrians are retained."
            }
            World => {
                "Lower detail can introduce nearer LOD transitions, fewer visible small objects or simpler vegetation and vehicle geometry."
            }
            Textures => {
                "Coarser or later texture upgrades reduce sharpness and can make detail appear later."
            }
            Shadows => {
                "Changes the title's shadow configuration; inspect the relevant sun, local-light or ray-traced shadow path in game."
            }
            Lighting | Water => {
                "Changes the title's lighting, reflection, water or volumetric configuration; effect is scene dependent."
            }
            Upscaling => {
                "Lower internal resolution can reduce fine detail and temporal stability; sharpening can add halos."
            }
            Frames => {
                "Generated pictures can contain interpolation artifacts; motion-blur values change blur length and strength."
            }
            _ => self.about,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BLOCK_SIZE, Kind, SETTINGS, validate_combination};
    use super::*;

    #[test]
    fn stored_and_environment_requests_obey_the_same_generation_dependency() {
        let values = |upscaler, generated| {
            move |key: &str| match key {
                "upscaler" => upscaler,
                "frame_generation" => generated,
                _ => None,
            }
        };
        assert!(validate_combination(values(Some(0.0), Some(1.0))).is_err());
        assert!(validate_combination(values(Some(0.0), Some(5.0))).is_err());
        for pair in [
            (Some(0.0), Some(0.0)),
            (Some(0.0), None),
            (None, Some(1.0)),
            (Some(2.0), Some(1.0)),
        ] {
            assert!(validate_combination(values(pair.0, pair.1)).is_ok());
        }
    }

    #[test]
    fn every_registry_entry_has_unique_id_valid_bounds_and_a_real_binding() {
        let mut ids = std::collections::HashSet::new();
        for setting in SETTINGS {
            assert!(ids.insert(setting.key), "duplicate {}", setting.key);
            assert!(!setting.label.is_empty() && !setting.about.is_empty());
            let bounds = setting.bounds();
            assert!(bounds.minimum.is_finite() && bounds.maximum.is_finite());
            for choice in setting.choices {
                assert!(setting.accepts(choice.value), "{}", setting.key);
                assert!((bounds.minimum..=bounds.maximum).contains(&choice.value));
            }
            assert!(!setting.accepts(f64::NAN));
            assert!(!setting.accepts(f64::INFINITY));
            assert!(!setting.persistence().is_empty());
            assert!(!setting.performance().is_empty() && !setting.visual_quality().is_empty());
            if let Target::Field { at, kind } = setting.target {
                assert!(at + if kind == Kind::Bool { 1 } else { 4 } <= BLOCK_SIZE);
            }
        }
    }
}
