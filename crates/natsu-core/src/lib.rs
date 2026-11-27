//! UI-agnostic launcher core: version manifests, libraries, assets, natives,
//! Java runtimes, instances and the launch pipeline.

pub mod account;
pub mod assets;
pub mod config;
mod error;
pub mod install;
pub mod instance;
pub mod java;
pub mod launch;
pub mod libraries;
pub mod logs;
pub mod manifest;
pub mod natives;
pub mod options;
pub mod paths;
pub mod system;
pub mod version;

pub use error::{Error, Result};
pub use natsu_download::{Downloader, Progress};
