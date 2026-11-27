//! Identity passed to the game at launch.

use md5::{Digest, Md5};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchAccount {
    pub username: String,
    /// UUID without dashes.
    pub uuid: String,
    pub access_token: String,
    /// `msa` for Microsoft accounts, `legacy` for the offline dev account.
    pub user_type: String,
    pub xuid: String,
}

impl LaunchAccount {
    /// Offline account for development and testing only (spec §8); it is
    /// not offered as a user-facing mode. Uses the same name-derived UUID as
    /// the vanilla server's offline mode.
    pub fn offline_dev(username: &str) -> Self {
        Self {
            username: username.to_owned(),
            uuid: offline_uuid(username),
            access_token: "0".into(),
            user_type: "legacy".into(),
            xuid: "0".into(),
        }
    }
}

/// Java's `UUID.nameUUIDFromBytes("OfflinePlayer:" + name)` (version 3).
pub fn offline_uuid(username: &str) -> String {
    let mut bytes: [u8; 16] = Md5::digest(format!("OfflinePlayer:{username}")).into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    hex::encode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_vanilla() {
        // Offline-mode UUID for "Notch": b50ad385-829d-3141-a216-7e7d7539ba7f
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
    }
}
