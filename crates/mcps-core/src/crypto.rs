use std::fmt;

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit, Nonce,
    aead::{Aead, Payload},
};
use serde::{Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::{
    error::{CoreError, Result},
    types::CredOwner,
};

const ENVELOPE_VERSION: u8 = 1;
const NONCE_LEN: usize = 12;

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

#[derive(Clone, Zeroize, ZeroizeOnDrop)]
pub struct Vault {
    key: [u8; 32],
}

impl fmt::Debug for Vault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Vault([REDACTED])")
    }
}

impl Vault {
    pub fn from_hex(hex_key: &str) -> Result<Self> {
        let trimmed = hex_key.trim();
        let decoded = hex::decode(trimmed)
            .map_err(|e| CoreError::InvalidMasterKey(format!("expected 64 hex chars: {e}")))?;
        let key: [u8; 32] = decoded
            .try_into()
            .map_err(|_| CoreError::InvalidMasterKey("expected 32 bytes".to_owned()))?;
        Ok(Self { key })
    }

    pub fn from_key_material(raw: &str) -> Result<Self> {
        let trimmed = raw.trim();
        if trimmed.len() == 64
            && let Ok(vault) = Self::from_hex(trimmed)
        {
            return Ok(vault);
        }
        if trimmed.len() < 32 {
            return Err(CoreError::InvalidMasterKey(
                "must be 64 hex chars or at least 32 characters".to_owned(),
            ));
        }
        let mut hasher = Sha256::new();
        hasher.update(b"mcps:master-key:v1:");
        hasher.update(trimmed.as_bytes());
        let key: [u8; 32] = hasher.finalize().into();
        Ok(Self { key })
    }

    pub fn from_bytes(key: [u8; 32]) -> Self {
        Self { key }
    }

    pub fn encrypt_bytes(&self, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        let mut nonce_bytes = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes).map_err(|_| CoreError::RandomFailed)?;
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| CoreError::EncryptionFailed)?;

        let mut out = Vec::with_capacity(1 + NONCE_LEN + ciphertext.len());
        out.push(ENVELOPE_VERSION);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    pub fn decrypt_bytes(&self, envelope: &[u8], aad: &[u8]) -> Result<Vec<u8>> {
        let Some((&version, rest)) = envelope.split_first() else {
            return Err(CoreError::DecryptionFailed);
        };
        if version != ENVELOPE_VERSION || rest.len() <= NONCE_LEN {
            return Err(CoreError::DecryptionFailed);
        }
        let (nonce_slice, ciphertext) = rest.split_at(NONCE_LEN);
        let nonce_bytes: [u8; NONCE_LEN] = nonce_slice
            .try_into()
            .map_err(|_| CoreError::DecryptionFailed)?;
        let nonce = Nonce::from(nonce_bytes);
        let cipher = ChaCha20Poly1305::new((&self.key).into());
        cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: ciphertext,
                    aad,
                },
            )
            .map_err(|_| CoreError::DecryptionFailed)
    }

    pub fn encrypt_json<T: Serialize>(&self, value: &T, aad: &[u8]) -> Result<Vec<u8>> {
        let bytes = serde_json::to_vec(value)?;
        self.encrypt_bytes(&bytes, aad)
    }

    pub fn decrypt_json<T: DeserializeOwned>(&self, envelope: &[u8], aad: &[u8]) -> Result<T> {
        let bytes = self.decrypt_bytes(envelope, aad)?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn encrypt_prefixed_string(&self, plaintext: &str, aad: &[u8]) -> Result<String> {
        if plaintext.starts_with("enc:v1:") {
            return Ok(plaintext.to_owned());
        }
        let encrypted = self.encrypt_bytes(plaintext.as_bytes(), aad)?;
        Ok(format!("enc:v1:{}", URL_SAFE_NO_PAD.encode(encrypted)))
    }

    pub fn decrypt_prefixed_string(&self, raw: &str, aad: &[u8]) -> Result<String> {
        let Some(encoded) = raw.strip_prefix("enc:v1:") else {
            return Ok(raw.to_owned());
        };
        let envelope = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| CoreError::DecryptionFailed)?;
        let plaintext = self.decrypt_bytes(&envelope, aad)?;
        String::from_utf8(plaintext).map_err(|_| CoreError::DecryptionFailed)
    }
}

pub fn credential_aad(server_id: Uuid, owner: CredOwner) -> Vec<u8> {
    format!("mcps:v1:{server_id}:{}", owner.aad_label()).into_bytes()
}

pub fn state_aad(server_id: Uuid, user_id: Uuid) -> Vec<u8> {
    format!("mcps:v1:state:{server_id}:{user_id}").into_bytes()
}

pub fn skill_auth_aad(source_id: Uuid) -> Vec<u8> {
    format!("mcps:v1:skill:{source_id}").into_bytes()
}

pub fn oauth_client_secret_aad(server_id: Uuid) -> Vec<u8> {
    format!("mcps:v1:oauth-client-secret:{server_id}").into_bytes()
}

pub fn oauth_provider_secret_aad(provider_slug: &str) -> Vec<u8> {
    format!("mcps:v1:oauth-provider-secret:{provider_slug}").into_bytes()
}

pub fn provider_credential_aad(provider_slug: &str, owner: CredOwner) -> Vec<u8> {
    format!(
        "mcps:v1:provider-cred:{provider_slug}:{}",
        owner.aad_label()
    )
    .into_bytes()
}

pub fn sha256_hex(input: &[u8]) -> String {
    let digest = Sha256::digest(input);
    hex::encode(digest)
}

pub fn sha256_base64url(input: &[u8]) -> String {
    let digest = Sha256::digest(input);
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn constant_time_eq_hex(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

pub fn random_urlsafe(byte_len: usize) -> Result<String> {
    let mut buf = vec![0u8; byte_len];
    getrandom::fill(&mut buf).map_err(|_| CoreError::RandomFailed)?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

pub fn canonical_json_hash(value: &serde_json::Value) -> String {
    let canonical = canonicalize(value);
    let bytes = serde_json::to_vec(&canonical).unwrap_or_default();
    sha256_hex(&bytes)
}

fn canonicalize(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Object(map) => {
            let mut entries: Vec<(&String, &serde_json::Value)> = map.iter().collect();
            entries.sort_by_key(|(a, _)| *a);
            let mut sorted = serde_json::Map::new();
            for (k, v) in entries {
                sorted.insert(k.clone(), canonicalize(v));
            }
            serde_json::Value::Object(sorted)
        }
        serde_json::Value::Array(items) => {
            serde_json::Value::Array(items.iter().map(canonicalize).collect())
        }
        serde_json::Value::Null
        | serde_json::Value::Bool(_)
        | serde_json::Value::Number(_)
        | serde_json::Value::String(_) => value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_aad_tamper_fails() {
        let vault = Vault::from_bytes([7u8; 32]);
        let server_id = Uuid::new_v4();
        let user_a = Uuid::new_v4();
        let user_b = Uuid::new_v4();

        let aad_a = credential_aad(server_id, CredOwner::Personal(user_a));
        let aad_b = credential_aad(server_id, CredOwner::Personal(user_b));

        let encrypted = vault.encrypt_bytes(b"secret-token", &aad_a).unwrap();
        let decrypted = vault.decrypt_bytes(&encrypted, &aad_a).unwrap();
        assert_eq!(decrypted, b"secret-token");

        assert!(vault.decrypt_bytes(&encrypted, &aad_b).is_err());
    }

    #[test]
    fn canonical_hash_is_key_order_independent() {
        let a = serde_json::json!({"b": 2, "a": {"y": 1, "x": 2}});
        let b = serde_json::json!({"a": {"x": 2, "y": 1}, "b": 2});
        assert_eq!(canonical_json_hash(&a), canonical_json_hash(&b));
    }
}
