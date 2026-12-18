//! Mods and other content (spec §5, milestone M4): the Modrinth API,
//! picking compatible versions, installing with required dependencies into a
//! shared content-addressed cache, update checks, pins and removal; `.mrpack`
//! modpack import and export (M5).

pub mod catalog;
pub mod cfbrowse;
pub mod content;
pub mod curseforge;
pub mod gitea;
pub mod links;
pub mod modrinth;
pub mod mrpack;
pub mod repair;

pub use content::{InstallReport, Installed, Request, Target, Update};
pub use catalog::Catalog;
pub use curseforge::CurseForge;
pub use gitea::Gitea;
pub use modrinth::Modrinth;
