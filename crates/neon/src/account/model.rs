use std::time::{SystemTime, UNIX_EPOCH};

use neon_sdk::AppliedAccount;
use serde_json::{Value, json};
use zeroize::Zeroize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoginKind {
    Microsoft,
    Cookie,
    Offline,
}

impl LoginKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Microsoft => "microsoft",
            Self::Cookie => "cookie",
            Self::Offline => "offline",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Microsoft => "Microsoft",
            Self::Cookie => "Cookie",
            Self::Offline => "Offline",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        match id {
            "microsoft" => Some(Self::Microsoft),
            "cookie" => Some(Self::Cookie),
            "offline" => Some(Self::Offline),
            _ => None,
        }
    }
}

#[derive(Clone)]
pub struct Account {
    pub id: u64,
    pub name: String,
    pub uuid: String,
    pub kind: LoginKind,
    pub online: bool,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at: u64,
    pub needs_reauth: bool,
}

impl Account {
    pub fn is_expired(&self) -> bool {
        const SAFETY_SECONDS: u64 = 600;

        self.online && self.expires_at <= unix_seconds() + SAFETY_SECONDS
    }

    pub fn applied(&self) -> AppliedAccount {
        AppliedAccount {
            name: self.name.clone(),
            uuid: self.uuid.clone(),
            access_token: self.access_token.clone(),
            online: self.online,
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "uuid": self.uuid,
            "kind": self.kind.id(),
            "online": self.online,
            "access_token": self.access_token,
            "refresh_token": self.refresh_token,
            "expires_at": self.expires_at,
            "needs_reauth": self.needs_reauth,
        })
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        Some(Self {
            id: value["id"].as_u64()?,
            name: value["name"].as_str()?.to_owned(),
            uuid: value["uuid"].as_str()?.to_owned(),
            kind: LoginKind::from_id(value["kind"].as_str()?)?,
            online: value["online"].as_bool().unwrap_or(true),
            access_token: value["access_token"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            refresh_token: value["refresh_token"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            expires_at: value["expires_at"].as_u64().unwrap_or_default(),
            needs_reauth: value["needs_reauth"].as_bool().unwrap_or(false),
        })
    }
}

impl Drop for Account {
    fn drop(&mut self) {
        self.access_token.zeroize();
        self.refresh_token.zeroize();
    }
}

pub fn unix_seconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

pub fn offline_uuid(name: &str) -> String {
    use md5::{Digest, Md5};

    let mut hash = Md5::new();

    hash.update(format!("OfflinePlayer:{name}").as_bytes());

    let mut bytes: [u8; 16] = hash.finalize().into();

    bytes[6] = (bytes[6] & 0x0f) | 0x30;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;

    let mut out = String::with_capacity(32);

    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }

    out
}
