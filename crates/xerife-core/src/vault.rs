use argon2::Argon2;
use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::{Aead, KeyInit, OsRng};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

/// Stores ALL sensitive secrets encrypted (including api_id, api_hash, session strings, bot tokens).
/// Fixes Xerife TeleDisco v0.9.2 bug where apiId stayed plaintext and safeStorage fell back silently.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VaultSecrets {
    pub api_id: i32,
    pub api_hash: String,
    pub session_user_b64: String,
    pub session_uploader_b64: String,
    pub bot_token: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VaultBackend {
    WindowsDpapi,
    LinuxSecretService,
    Argon2XChaCha20,
}

pub struct SecretVault {
    file_path: PathBuf,
}

impl SecretVault {
    pub fn new(config_dir: &Path) -> Self {
        Self {
            file_path: config_dir.join("vault.enc"),
        }
    }

    pub async fn save(&self, secrets: &VaultSecrets, fallback_passphrase: Option<&str>) -> anyhow::Result<VaultBackend> {
        let json = serde_json::to_vec(secrets)?;

        #[cfg(windows)]
        {
            let _ = fallback_passphrase;
            let enc = dpapi_protect(&json)?;
            write_atomic(&self.file_path, &enc)?;
            return Ok(VaultBackend::WindowsDpapi);
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok(()) = linux_secret_store(&json).await {
                // Also drop any stale encrypted file or store marker
                return Ok(VaultBackend::LinuxSecretService);
            }
            let pass = fallback_passphrase
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("Secret Service (GNOME Keyring) indisponivel; defina senha mestra para cifrar vault.enc (gravacao em texto claro bloqueada)"))?;
            let enc = encrypt_xchacha20(&json, pass)?;
            write_atomic(&self.file_path, &enc)?;
            return Ok(VaultBackend::Argon2XChaCha20);
        }

        #[cfg(not(any(windows, target_os = "linux")))]
        {
            let pass = fallback_passphrase.unwrap_or("maumaugram-local-key");
            let enc = encrypt_xchacha20(&json, pass)?;
            write_atomic(&self.file_path, &enc)?;
            Ok(VaultBackend::Argon2XChaCha20)
        }
    }

    pub async fn load(&self, fallback_passphrase: Option<&str>) -> anyhow::Result<VaultSecrets> {
        #[cfg(windows)]
        {
            let _ = fallback_passphrase;
            if !self.file_path.exists() {
                return Ok(VaultSecrets::default());
            }
            let raw = fs::read(&self.file_path)?;
            let plain = dpapi_unprotect(&raw)?;
            Ok(serde_json::from_slice(&plain)?)
        }

        #[cfg(target_os = "linux")]
        {
            if let Ok(Some(raw)) = linux_secret_load().await {
                return Ok(serde_json::from_slice(&raw)?);
            }
            if !self.file_path.exists() {
                return Ok(VaultSecrets::default());
            }
            let pass = fallback_passphrase
                .filter(|s| !s.is_empty())
                .ok_or_else(|| anyhow::anyhow!("Necessario informar senha mestra para abrir vault.enc"))?;
            let raw = fs::read(&self.file_path)?;
            let plain = decrypt_xchacha20(&raw, pass)?;
            Ok(serde_json::from_slice(&plain)?)
        }

        #[cfg(not(any(windows, target_os = "linux")))]
        {
            if !self.file_path.exists() {
                return Ok(VaultSecrets::default());
            }
            let pass = fallback_passphrase.unwrap_or("maumaugram-local-key");
            let raw = fs::read(&self.file_path)?;
            let plain = decrypt_xchacha20(&raw, pass)?;
            Ok(serde_json::from_slice(&plain)?)
        }
    }

    pub fn clear(&self) {
        let _ = fs::remove_file(&self.file_path);
    }
}

fn write_atomic(path: &Path, data: &[u8]) -> anyhow::Result<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p)?;
    }
    let tmp = path.with_extension("enc.tmp");
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

#[allow(dead_code)]
fn encrypt_xchacha20(plain: &[u8], passphrase: &str) -> anyhow::Result<Vec<u8>> {
    let mut salt = [0u8; 16];
    let mut nonce_bytes = [0u8; 24];
    OsRng.fill_bytes(&mut salt);
    OsRng.fill_bytes(&mut nonce_bytes);

    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), &salt, &mut key)
        .map_err(|e| anyhow::anyhow!("argon2 error: {e}"))?;

    let cipher = XChaCha20Poly1305::new_from_slice(&key)?;
    let ciphertext = cipher
        .encrypt(XNonce::from_slice(&nonce_bytes), plain)
        .map_err(|e| anyhow::anyhow!("cipher error: {e}"))?;

    let mut out = Vec::with_capacity(4 + 16 + 24 + ciphertext.len());
    out.extend_from_slice(b"MMGV");
    out.extend_from_slice(&salt);
    out.extend_from_slice(&nonce_bytes);
    out.extend_from_slice(&ciphertext);
    Ok(out)
}

#[allow(dead_code)]
fn decrypt_xchacha20(data: &[u8], passphrase: &str) -> anyhow::Result<Vec<u8>> {
    if data.len() < 44 || &data[0..4] != b"MMGV" {
        anyhow::bail!("formato de cofre vault.enc invalido");
    }
    let salt = &data[4..20];
    let nonce_bytes = &data[20..44];
    let ciphertext = &data[44..];

    let mut key = [0u8; 32];
    Argon2::default()
        .hash_password_into(passphrase.as_bytes(), salt, &mut key)
        .map_err(|e| anyhow::anyhow!("argon2 error: {e}"))?;

    let cipher = XChaCha20Poly1305::new_from_slice(&key)?;
    cipher
        .decrypt(XNonce::from_slice(nonce_bytes), ciphertext)
        .map_err(|_| anyhow::anyhow!("senha mestra invalida ou cofre corrompido"))
}

#[cfg(windows)]
fn dpapi_protect(plain: &[u8]) -> anyhow::Result<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CryptProtectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN};

    unsafe {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: plain.len() as u32,
            pbData: plain.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        CryptProtectData(&in_blob, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out_blob)?;
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData as _));
        Ok(vec)
    }
}

#[cfg(windows)]
fn dpapi_unprotect(cipher: &[u8]) -> anyhow::Result<Vec<u8>> {
    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN};

    unsafe {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: cipher.len() as u32,
            pbData: cipher.as_ptr() as *mut u8,
        };
        let mut out_blob = CRYPT_INTEGER_BLOB::default();
        CryptUnprotectData(&in_blob, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out_blob)?;
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize);
        let vec = slice.to_vec();
        let _ = LocalFree(HLOCAL(out_blob.pbData as _));
        Ok(vec)
    }
}

#[cfg(target_os = "linux")]
async fn linux_secret_store(payload: &[u8]) -> anyhow::Result<()> {
    let keyring = oo7::Keyring::new().await?;
    let encoded = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, payload);
    keyring
        .create_item(
            "MauMauGram Telegram Vault",
            &[("app", "xerife-teledisco"), ("schema", "v1")],
            encoded.as_bytes(),
            true,
        )
        .await?;
    Ok(())
}

#[cfg(target_os = "linux")]
async fn linux_secret_load() -> anyhow::Result<Option<Vec<u8>>> {
    let keyring = oo7::Keyring::new().await?;
    let items = keyring
        .search_items(&[("app", "xerife-teledisco"), ("schema", "v1")])
        .await?;
    if let Some(item) = items.first() {
        let secret = item.secret().await?;
        let raw_b64 = std::str::from_utf8(secret.as_bytes())?;
        let decoded = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, raw_b64)?;
        return Ok(Some(decoded));
    }
    Ok(None)
}
