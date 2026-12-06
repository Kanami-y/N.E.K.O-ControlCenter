//! Portable N.E.K.O control-center domain logic.
//!
//! This crate intentionally has no Windows-only or Tauri dependency.  The same
//! settings and persistence contracts are used by the Unix desktop shell and by
//! the existing Windows implementation.

pub mod capabilities;
pub mod error;
pub mod focus;
pub mod history;
pub mod ipc;
pub mod lyrics;
pub mod overlay;
pub mod settings;
pub mod storage;
pub mod todos;
pub mod updates;

pub use error::{AppError, AppResult};
pub use overlay::{OverlayBackend, OverlayRuntimeState, OverlayState};
pub use settings::Settings;
pub use storage::{DataDirectory, OpenReport, Storage};
