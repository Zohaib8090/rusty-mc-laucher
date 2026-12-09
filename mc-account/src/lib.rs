//! Account and authentication management (no UI):
//! - Ownership gate: in release builds Play needs a Microsoft sign-in whose entitlements show the
//!   player owns Minecraft: Java Edition (`AccountSession::play_gate`)
//! - Offline accounts exist ONLY in debug builds (`cfg(debug_assertions)`); they are not compiled
//!   into release builds at all (see `tools/check_release_no_offline.sh`)
//! - Microsoft device-code -> Xbox Live -> XSTS -> Minecraft Services flow scaffolding
//! - `SecretStore` trait for OS keyring / Android Keystore token storage
//! - Injectable `Endpoints` for mocked integration testing

use std::collections::HashMap;
#[cfg(debug_assertions)]
use std::fmt::Write as _;

use serde::{Deserialize, Serialize};
#[cfg(debug_assertions)]
use sha2::{Digest, Sha256};
use thiserror::Error;

/// True only when offline accounts are compiled in. It is `false` in every release build.
pub const OFFLINE_COMPILED: bool = cfg!(debug_assertions);

/// Authentication provider kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AccountKind {
    /// Debug builds only. Does not exist in release builds.
    #[cfg(debug_assertions)]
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
#[derive(Debug, Clone, Error, PartialEq, Eq)]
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
/// Debug builds only: this function is not compiled into release builds.
#[cfg(debug_assertions)]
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


/// What we know about the player's right to play, as confirmed by Microsoft/Mojang.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ownership {
    /// Nobody has signed in.
    SignedOut,
    /// Signed in, and the entitlements check found Minecraft: Java Edition.
    Owned,
    /// Signed in, but the entitlements check did not find Minecraft: Java Edition.
    NotOwned,
    /// Sign-in could not be done (disabled, not approved yet, no Xbox profile, ...).
    LoginBlocked(AccountError),
}

/// Whether the Play button may be used, and if not, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayGate {
    Allowed,
    SignInRequired,
    NotOwned,
    LoginUnavailable(AccountError),
}

impl PlayGate {
    pub fn is_allowed(&self) -> bool {
        matches!(self, PlayGate::Allowed)
    }

    /// A clear message for the player. Empty when Play is allowed.
    pub fn message(&self) -> String {
        match self {
            PlayGate::Allowed => String::new(),
            PlayGate::SignInRequired => "Play is disabled. Sign in with the Microsoft account that owns Minecraft: Java Edition.".into(),
            PlayGate::NotOwned => "Play is disabled. This Microsoft account does not own Minecraft: Java Edition. Buy the game at minecraft.net, then sign in again.".into(),
            PlayGate::LoginUnavailable(AccountError::AppNotApproved) => "Play is disabled. Microsoft sign-in is not available yet: Mojang has not approved this app. It will work once they do.".into(),
            PlayGate::LoginUnavailable(AccountError::MicrosoftLoginDisabled) => "Play is disabled. Microsoft sign-in is not available yet, and Rusty Launcher needs it to confirm you own Minecraft: Java Edition.".into(),
            PlayGate::LoginUnavailable(e) => format!("Play is disabled. Microsoft sign-in did not finish: {e}."),
        }
    }
}

/// The signed-in state of the player, and the only place that decides if Play is allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountSession {
    pub profile: Option<AccountProfile>,
    pub ownership: Ownership,
}

impl AccountSession {
    pub fn signed_out() -> Self {
        Self { profile: None, ownership: Ownership::SignedOut }
    }

    /// Sign-in could not be completed.
    pub fn login_failed(error: AccountError) -> Self {
        Self { profile: None, ownership: Ownership::LoginBlocked(error) }
    }

    /// A finished Microsoft sign-in plus the names from the Mojang entitlements response.
    /// Ownership is `Owned` only when those names include the Java Edition game.
    pub fn from_microsoft_login(profile: AccountProfile, entitlement_items: &[&str]) -> Self {
        if profile.kind != AccountKind::Microsoft {
            return Self::signed_out();
        }
        let ownership = if has_minecraft_entitlement(entitlement_items) {
            Ownership::Owned
        } else {
            Ownership::NotOwned
        };
        Self { profile: Some(profile), ownership }
    }

    /// A debug-only session for developers. Does not exist in release builds.
    #[cfg(debug_assertions)]
    pub fn debug_offline(profile: AccountProfile) -> Self {
        Self { profile: Some(profile), ownership: Ownership::Owned }
    }

    /// The session an app starts with: nobody signed in. Debug builds start with a developer
    /// offline account instead (`debug_offline`); release builds never do.
    pub fn startup(config: &AccountConfig) -> Self {
        #[cfg(debug_assertions)]
        if let Ok(profile) = create_offline_account("DebugPlayer") {
            return Self::debug_offline(profile);
        }
        match config.require_microsoft_ready() {
            Ok(_) => Self::signed_out(),
            Err(e) => Self::login_failed(e),
        }
    }

    pub fn play_gate(&self) -> PlayGate {
        match (&self.profile, &self.ownership) {
            (Some(p), Ownership::Owned) => {
                #[cfg(debug_assertions)]
                if p.kind == AccountKind::Offline {
                    return PlayGate::Allowed;
                }
                if p.kind == AccountKind::Microsoft {
                    PlayGate::Allowed
                } else {
                    PlayGate::SignInRequired
                }
            }
            (Some(_), Ownership::NotOwned) => PlayGate::NotOwned,
            (_, Ownership::LoginBlocked(e)) => PlayGate::LoginUnavailable(e.clone()),
            _ => PlayGate::SignInRequired,
        }
    }

    /// Name to show in the "Playing as" box.
    pub fn display_name(&self) -> String {
        match &self.profile {
            Some(p) => p.username.clone(),
            None => "Not signed in".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn microsoft_profile() -> AccountProfile {
        AccountProfile { uuid: "00000000-0000-0000-0000-000000000001".into(), username: "Steve".into(), kind: AccountKind::Microsoft }
    }

    #[test]
    fn play_is_blocked_until_signed_in_and_owned() {
        // Nobody signed in.
        let gate = AccountSession::signed_out().play_gate();
        assert_eq!(gate, PlayGate::SignInRequired);
        assert!(!gate.is_allowed());
        assert!(gate.message().contains("Sign in with the Microsoft account"));
        // Signed in, but does not own the Java Edition.
        let gate = AccountSession::from_microsoft_login(microsoft_profile(), &["other_product"]).play_gate();
        assert_eq!(gate, PlayGate::NotOwned);
        assert!(gate.message().contains("does not own Minecraft: Java Edition"));
        // Signed in and owns it.
        let gate = AccountSession::from_microsoft_login(microsoft_profile(), &["game_minecraft"]).play_gate();
        assert!(gate.is_allowed());
        assert_eq!(gate.message(), "");
    }

    #[test]
    fn login_problems_keep_play_disabled_with_a_clear_message() {
        let not_approved = AccountSession::login_failed(AccountError::AppNotApproved).play_gate();
        assert!(!not_approved.is_allowed());
        assert!(not_approved.message().contains("Mojang has not approved"));
        let disabled = AccountSession::login_failed(AccountError::MicrosoftLoginDisabled).play_gate();
        assert!(!disabled.is_allowed());
        assert!(disabled.message().contains("Minecraft: Java Edition"));
    }

    #[test]
    fn ownership_cannot_be_claimed_without_a_microsoft_profile() {
        #[cfg(debug_assertions)]
        {
            let off = create_offline_account("Alex").unwrap();
            // An offline profile passed to the Microsoft path is refused.
            assert_eq!(AccountSession::from_microsoft_login(off, &["game_minecraft"]).play_gate(), PlayGate::SignInRequired);
        }
    }

    #[test]
    fn microsoft_login_is_off_by_default_so_startup_blocks_play_in_release() {
        let session = AccountSession::startup(&AccountConfig::default());
        if OFFLINE_COMPILED {
            assert!(session.play_gate().is_allowed(), "debug builds start with a developer account");
        } else {
            assert!(!session.play_gate().is_allowed());
            assert_eq!(session.display_name(), "Not signed in");
        }
    }

    /// Run with `cargo test --release -p mc-account`: proves the release build has no offline path.
    #[cfg(not(debug_assertions))]
    #[test]
    fn release_build_has_no_offline_path() {
        assert!(!OFFLINE_COMPILED);
        // The profile kinds are exactly one: Microsoft. (A match without a wildcard fails to
        // compile if an Offline variant ever exists in release.)
        let kind = AccountKind::Microsoft;
        match kind {
            AccountKind::Microsoft => {}
        }
    }

    #[cfg(debug_assertions)]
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
