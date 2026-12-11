//! Versioned, line-oriented startup contract shared with the native launcher.
//! A completed setup stage never asserts that gameplay or a rendered image was
//! verified. Emitted on stderr without a tracing filter or user paths.

use std::fmt;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

const PREFIX: &str = "ARGENLARP_STATUS 1 ";
static INITIALIZATION_STARTED: AtomicBool = AtomicBool::new(false);
static ENGINE_INITIALIZED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
    InitializationStarted,
    ConfigurationLoaded,
    ProfileResolved,
    EngineInitialized,
    AdapterInitialized,
    PresentationInitialized,
    TitleSettingsApplied,
    ConfigurationInvalid,
    ProfileFailed,
    AdapterFailed,
    DependencyUnavailable,
    InitializationFailed,
    ShutdownCompleted,
}

impl Phase {
    pub const ALL: [Self; 13] = [
        Self::InitializationStarted,
        Self::ConfigurationLoaded,
        Self::ProfileResolved,
        Self::EngineInitialized,
        Self::AdapterInitialized,
        Self::PresentationInitialized,
        Self::TitleSettingsApplied,
        Self::ConfigurationInvalid,
        Self::ProfileFailed,
        Self::AdapterFailed,
        Self::DependencyUnavailable,
        Self::InitializationFailed,
        Self::ShutdownCompleted,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::InitializationStarted => "INITIALIZATION_STARTED",
            Self::ConfigurationLoaded => "CONFIGURATION_LOADED",
            Self::ProfileResolved => "PROFILE_RESOLVED",
            Self::EngineInitialized => "ENGINE_INITIALIZED",
            Self::AdapterInitialized => "ADAPTER_INITIALIZED",
            Self::PresentationInitialized => "RUNTIME_INITIALIZED",
            Self::TitleSettingsApplied => "GAME_INITIALIZED",
            Self::ConfigurationInvalid => "CONFIGURATION_INVALID",
            Self::ProfileFailed => "PROFILE_FAILED",
            Self::AdapterFailed => "ADAPTER_FAILED",
            Self::DependencyUnavailable => "DEPENDENCY_UNAVAILABLE",
            Self::InitializationFailed => "INITIALIZATION_FAILED",
            Self::ShutdownCompleted => "SHUTDOWN_COMPLETED",
        }
    }

    pub fn failed(self) -> bool {
        matches!(
            self,
            Self::ConfigurationInvalid
                | Self::ProfileFailed
                | Self::AdapterFailed
                | Self::DependencyUnavailable
                | Self::InitializationFailed
        )
    }

    pub fn message(self) -> &'static str {
        match self {
            Self::InitializationStarted => "ArgenLARP runtime initialization started",
            Self::ConfigurationLoaded => "Runtime configuration loaded",
            Self::ProfileResolved => "Runtime profile resolved",
            Self::EngineInitialized => {
                "Runtime setup completed; graphics and gameplay remain unverified"
            }
            Self::AdapterInitialized => {
                "Graphics adapter initialized; presentation remains unverified"
            }
            Self::PresentationInitialized => {
                "Runtime presentation initialized; gameplay is unverified"
            }
            Self::TitleSettingsApplied => "Title settings applied; gameplay is unverified",
            Self::ConfigurationInvalid => {
                "Runtime configuration is invalid. Review Game & Paths and Diagnostics."
            }
            Self::ProfileFailed => {
                "Runtime profile initialization failed. Review the console and Controls selections."
            }
            Self::AdapterFailed => {
                "Graphics initialization failed. Review PC Setup, the driver and Agility runtime."
            }
            Self::DependencyUnavailable => {
                "A runtime dependency is unavailable. Review Runtimes and Diagnostics."
            }
            Self::InitializationFailed => {
                "Runtime initialization failed. Review Diagnostics for the failing stage."
            }
            Self::ShutdownCompleted => "Runtime shutdown completed",
        }
    }

    /// Exact records only; embedded log text and future protocol versions are
    /// not evidence that the current runtime finished initialization.
    pub fn parse(line: &str) -> Option<Self> {
        let code = line.trim_end_matches(['\r', '\n']).strip_prefix(PREFIX)?;
        Self::ALL.into_iter().find(|phase| phase.code() == code)
    }

    pub fn emit(self) {
        if self == Self::InitializationStarted {
            INITIALIZATION_STARTED.store(true, Ordering::Release);
        }
        if matches!(
            self,
            Self::EngineInitialized
                | Self::AdapterInitialized
                | Self::PresentationInitialized
                | Self::TitleSettingsApplied
        ) {
            ENGINE_INITIALIZED.store(true, Ordering::Release);
        }
        // A closed launcher pipe is not a reason to panic or abort cleanup.
        let _ = writeln!(std::io::stderr().lock(), "{PREFIX}{}", self.code());
    }

    pub fn engine_initialized() -> bool {
        ENGINE_INITIALIZED.load(Ordering::Acquire)
    }

    pub fn report_initialization_failure() {
        if INITIALIZATION_STARTED.load(Ordering::Acquire) && !Self::engine_initialized() {
            Self::InitializationFailed.emit();
        }
    }
}

/// Attach a stage to an anyhow error without sending paths or raw diagnostics
/// through the status record. The detailed error keeps its existing log path.
#[derive(Debug)]
pub struct Failure(pub Phase);

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.message())
    }
}
impl std::error::Error for Failure {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protocol_roundtrips_every_stage_and_rejects_ambiguous_readiness() {
        for phase in Phase::ALL {
            assert_eq!(
                Phase::parse(&format!("{PREFIX}{}\r\n", phase.code())),
                Some(phase)
            );
        }
        for line in [
            "ArgenLARP runtime ready",
            "process started",
            "ARGENLARP_STATUS 2 ENGINE_INITIALIZED",
            "log: ARGENLARP_STATUS 1 ENGINE_INITIALIZED",
            "ARGENLARP_STATUS 1 ENGINE_INITIALIZED extra",
        ] {
            assert_eq!(Phase::parse(line), None);
        }
    }
}
