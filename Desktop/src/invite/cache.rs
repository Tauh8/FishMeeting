// Optional per-user cache. Retain only the key for the authenticated envelope,
// never the shareable invitation or the decrypted provider document.
use super::{envelope::Secret, INVALID};
use anyhow::{anyhow, ensure, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

const LIMIT: u64 = 4096;

fn legacy(path: &Path) -> PathBuf {
    path.with_file_name("model-invite-v1.json")
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(anyhow!("无法清除邀请记录，请检查文件权限。")),
    }
}

pub(super) fn recorded(path: &Path) -> bool {
    path.exists() || legacy(path).exists()
}

fn read(path: &Path) -> Result<Zeroizing<Vec<u8>>> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.len() <= LIMIT, INVALID);
    #[cfg(target_os = "macos")]
    {
        use std::os::unix::fs::MetadataExt;
        ensure!(
            meta.mode() & 0o077 == 0 && meta.uid() == unsafe { libc::geteuid() },
            INVALID
        );
    }
    let mut bytes = Zeroizing::new(Vec::with_capacity(meta.len() as usize));
    file.take(LIMIT + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= LIMIT, INVALID);
    Ok(bytes)
}

pub(super) fn load(path: &Path) -> Result<Option<Secret>> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            ensure!(!legacy(path).try_exists()?, "旧版邀请需要更新");
            return Ok(None);
        }
        Err(e) => return Err(e.into()),
        Ok(meta) => ensure!(meta.is_file(), INVALID),
    }
    let text = serde_json::from_slice::<String>(&read(path)?).map_err(|_| anyhow!(INVALID))?;
    let blob = URL_SAFE_NO_PAD.decode(text).map_err(|_| anyhow!(INVALID))?;
    Ok(Some(platform::unprotect(path, &blob)?))
}
pub(super) fn save(path: &Path, key: &Secret) -> Result<()> {
    let blob = platform::protect(path, key)?;
    let data = URL_SAFE_NO_PAD.encode(blob);
    ensure!(data.len() + 2 <= LIMIT as usize, INVALID);
    remove(&legacy(path))?;
    crate::model::write(path, &data)
}
pub(super) fn forget(path: &Path) -> Result<()> {
    remove(path)?;
    remove(&legacy(path))?;
    #[cfg(target_os = "macos")]
    remove(&platform::local_key(path))?;
    Ok(())
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;
    use aes_gcm_siv::{
        aead::{Aead, Payload},
        Aes256GcmSiv, KeyInit, Nonce,
    };
    use rand::{rngs::OsRng, RngCore};
    use std::{
        io::Write,
        os::unix::fs::{DirBuilderExt, OpenOptionsExt},
    };

    const PURPOSE: &[u8] = b"FishMeeting/local-invitation-cache/v2";
    // Keep the local wrapping key out of settings backups. Access to BOTH
    // private files still grants access, just as running the unlocked app does.
    pub(super) fn local_key(path: &Path) -> PathBuf {
        #[cfg(not(test))]
        {
            let _ = path;
            crate::shared::support().join("LocalAccess/invite-v2.key")
        }
        #[cfg(test)]
        {
            path.with_file_name("local-access").join("invite-v2.key")
        }
    }
    fn cipher(path: &Path, create: bool) -> Result<Aes256GcmSiv> {
        let path = local_key(path);
        if create && !path.try_exists()? {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(path.parent().unwrap())?;
            let mut key = Zeroizing::new([0u8; 32]);
            OsRng.try_fill_bytes(key.as_mut())?;
            let mut f = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .mode(0o600)
                .open(&path)?;
            f.write_all(key.as_ref())?;
            f.sync_all()?;
        }
        Aes256GcmSiv::new_from_slice(&read(&path)?).map_err(|_| anyhow!(INVALID))
    }
    pub(super) fn protect(path: &Path, key: &Secret) -> Result<Vec<u8>> {
        let mut nonce = [0u8; 12];
        OsRng.try_fill_bytes(&mut nonce)?;
        let data = cipher(path, true)?
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: key.as_ref(),
                    aad: PURPOSE,
                },
            )
            .map_err(|_| anyhow!(INVALID))?;
        Ok([nonce.as_slice(), &data].concat())
    }
    pub(super) fn unprotect(path: &Path, blob: &[u8]) -> Result<Secret> {
        ensure!(blob.len() == 12 + 32 + 16, INVALID);
        let nonce: &[u8; 12] = blob[..12].try_into()?;
        let plain = Zeroizing::new(
            cipher(path, false)?
                .decrypt(
                    &Nonce::from(*nonce),
                    Payload {
                        msg: &blob[12..],
                        aad: PURPOSE,
                    },
                )
                .map_err(|_| anyhow!(INVALID))?,
        );
        let mut key = Zeroizing::new([0u8; 32]);
        key.copy_from_slice(&plain);
        Ok(key)
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::{
        ptr::{null, null_mut},
        slice,
    };
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
        },
    };
    use zeroize::Zeroize;

    fn dpapi(data: &[u8], encrypt: bool) -> Result<Zeroizing<Vec<u8>>> {
        let src = CRYPT_INTEGER_BLOB {
            cbData: data.len().try_into()?,
            pbData: data.as_ptr().cast_mut(),
        };
        let mut dst = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        // No CRYPTPROTECT_LOCAL_MACHINE: restrict decryption to this user.
        // DPAPI borrows the input, allocating the result with LocalAlloc.
        let ok = unsafe {
            if encrypt {
                CryptProtectData(
                    &src,
                    null(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut dst,
                )
            } else {
                CryptUnprotectData(
                    &src,
                    null_mut(),
                    null(),
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut dst,
                )
            }
        };
        ensure!(ok != 0 && !dst.pbData.is_null(), INVALID);
        let out = unsafe {
            let raw = slice::from_raw_parts_mut(dst.pbData, dst.cbData as usize);
            let copy = Zeroizing::new(raw.to_vec());
            raw.zeroize();
            LocalFree(dst.pbData.cast());
            copy
        };
        Ok(out)
    }
    pub(super) fn protect(_: &Path, key: &Secret) -> Result<Vec<u8>> {
        Ok(dpapi(key.as_ref(), true)?.to_vec())
    }
    pub(super) fn unprotect(_: &Path, blob: &[u8]) -> Result<Secret> {
        let raw = dpapi(blob, false)?;
        ensure!(raw.len() == 32, INVALID);
        let mut key = Zeroizing::new([0u8; 32]);
        key.copy_from_slice(&raw);
        Ok(key)
    }
}
