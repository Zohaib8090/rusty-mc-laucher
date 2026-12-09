//! Account and authentication management (no UI):
//! - Offline mode accounts (works without Microsoft/Mojang approval)
//! - Microsoft device-code -> Xbox Live -> XSTS -> Minecraft Services flow scaffolding
//! - `SecretStore` trait for OS keyring / Android Keystore token storage
//! - Injectable `Endpoints` for mocked integration testing

use std::collections::HashMap;
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

/// Authentication provider kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountKind {
    Offline,
    Microsoft,
}

/// Authenticated (or offline) player account profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub uuid: String,
    pub username: String,
    pub kind: AccountKind,
}

/// Friendly authentication and account errors.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum AccountError {
    #[error("username must be 3..=16 characters")]
    InvalidUsername,
    #[error("Microsoft login is disabled until Azure app and Mojang approval are configured")]
    MicrosoftLoginDisabled,
    #[error("Azure client_id is missing")]
    MissingClientId,
    #[error("this app is not yet approved by Mojang for Minecraft login (HTTP 403)")]
    AppNotApproved,
    #[error("this Microsoft account does not have an Xbox profile (XErr 2148916233)")]
    NoXboxAccount,
    #[error("Xbox Live is unavailable in this region or the account is banned (XErr 2148916235)")]
    XboxRegionOrBanned,
    #[error("child account requires adult consent in Microsoft Family settings (XErr 2148916238)")]
    ChildAccountConsentRequired,
    #[error("Xbox XSTS error: {0}")]
    XboxXsts(u64),
    #[error("account does not own Minecraft: Java Edition")]
    MissingEntitlement,
    #[error("secret store error: {0}")]
    SecretStore(String),
}

/// Maps Xbox XSTS `XErr` numeric codes to user-friendly messages.
pub fn map_xerr(code: u64) -> AccountError {
    match code {
        2_148_916_233 => AccountError::NoXboxAccount,
        2_148_916_235 => AccountError::XboxRegionOrBanned,
        2_148_916_238 => AccountError::ChildAccountConsentRequired,
        other => AccountError::XboxXsts(other),
    }
}

/// Maps an HTTP status code from `login_with_xbox` to a friendly `AccountError`.
pub fn map_minecraft_login_status(status: u16) -> Option<AccountError> {
    match status {
        200..=299 => None,
        403 => Some(AccountError::AppNotApproved),
        _ => Some(AccountError::AppNotApproved),
    }
}

/// Injectable authentication endpoints for production and mocked tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub ms_device_code: String,
    pub ms_token: String,
    pub xbox_authenticate: String,
    pub xsts_authorize: String,
    pub mc_login_with_xbox: String,
    pub mc_entitlements: String,
    pub mc_profile: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Self {
            ms_device_code: "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode"
                .to_string(),
            ms_token: "https://login.microsoftonline.com/consumers/oauth2/v2.0/token".to_string(),
            xbox_authenticate: "https://user.auth.xboxlive.com/user/authenticate".to_string(),
            xsts_authorize: "https://xsts.auth.xboxlive.com/xsts/authorize".to_string(),
            mc_login_with_xbox: "https://api.minecraftservices.com/authentication/login_with_xbox"
                .to_string(),
            mc_entitlements: "https://api.minecraftservices.com/entitlements/mcstore".to_string(),
            mc_profile: "https://api.minecraftservices.com/minecraft/profile".to_string(),
        }
    }
}

/// Configuration for Microsoft login (kept off until our own Azure app is approved).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AccountConfig {
    pub client_id: Option<String>,
    pub microsoft_login_enabled: bool,
}

impl AccountConfig {
    /// Validates that Microsoft login is enabled and has an Azure client ID.
    pub fn require_microsoft_ready(&self) -> Result<&str, AccountError> {
        if !self.microsoft_login_enabled {
            return Err(AccountError::MicrosoftLoginDisabled);
        }
        self.client_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            .ok_or(AccountError::MissingClientId)
    }
}

/// Platform secret storage trait (OS keyring on desktop, Android Keystore on mobile).
/// Implementations must never log or write tokens in plain files.
pub trait SecretStore {
    fn get_secret(&self, key: &str) -> Result<Option<String>, AccountError>;
    fn set_secret(&mut self, key: &str, value: &str) -> Result<(), AccountError>;
    fn delete_secret(&mut self, key: &str) -> Result<(), AccountError>;
}

/// In-memory `SecretStore` for unit tests and ephemeral sessions.
#[derive(Debug, Default)]
pub struct InMemorySecretStore {
    entries: HashMap<String, String>,
}

impl SecretStore for InMemorySecretStore {
    fn get_secret(&self, key: &str) -> Result<Option<String>, AccountError> {
        Ok(self.entries.get(key).cloned())
    }

    fn set_secret(&mut self, key: &str, value: &str) -> Result<(), AccountError> {
        self.entries.insert(key.to_string(), value.to_string());
        Ok(())
    }

    fn delete_secret(&mut self, key: &str) -> Result<(), AccountError> {
        self.entries.remove(key);
        Ok(())
    }
}

/// Creates a deterministic offline player profile without network calls.
pub fn create_offline_account(username: &str) -> Result<AccountProfile, AccountError> {
    let trimmed = username.trim();
    if trimmed.len() < 3 || trimmed.len() > 16 {
        return Err(AccountError::InvalidUsername);
    }

    let mut hasher = Sha256::new();
    hasher.update(b"OfflinePlayer:");
    hasher.update(trimmed.as_bytes());
    let digest = hasher.finalize();

    // Format first 16 bytes as a v3-style dashed UUID string.
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0F) | 0x30;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;

    let mut uuid = String::with_capacity(36);
    for (idx, b) in bytes.iter().enumerate() {
        if matches!(idx, 4 | 6 | 8 | 10) {
            uuid.push('-');
        }
        let _ = write!(uuid, "{b:02x}");
    }

    Ok(AccountProfile {
        uuid,
        username: trimmed.to_string(),
        kind: AccountKind::Offline,
    })
}

/// Verifies that the Mojang entitlements response includes `game_minecraft` or `product_minecraft`.
pub fn has_minecraft_entitlement(entitlement_items: &[&str]) -> bool {
    entitlement_items
        .iter()
        .any(|name| *name == "game_minecraft" || *name == "product_minecraft")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_deterministic_offline_account() {
        let a = create_offline_account("Zohaib").unwrap();
        let b = create_offline_account("Zohaib").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.kind, AccountKind::Offline);
        assert_eq!(a.uuid.len(), 36);
    }

    #[test]
    fn maps_403_and_xerr_codes_to_friendly_errors() {
        assert_eq!(
            map_minecraft_login_status(403),
            Some(AccountError::AppNotApproved)
        );
        assert_eq!(map_xerr(2_148_916_233), AccountError::NoXboxAccount);
        assert_eq!(
            map_xerr(2_148_916_238),
            AccountError::ChildAccountConsentRequired
        );
    }

    #[test]
    fn checks_entitlement_and_secret_store() {
        assert!(has_minecraft_entitlement(&["game_minecraft"]));
        assert!(!has_minecraft_entitlement(&["other_product"]));

        let mut store = InMemorySecretStore::default();
        store.set_secret("refresh_token", "tok_123").unwrap();
        assert_eq!(
            store.get_secret("refresh_token").unwrap().as_deref(),
            Some("tok_123")
        );
        store.delete_secret("refresh_token").unwrap();
        assert_eq!(store.get_secret("refresh_token").unwrap(), None);
    }
}
