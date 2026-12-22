// FM2.<base64url(salt[32] || nonce[12] || ciphertext || tag[16])>
// The random code is input to HKDF, never the message encryption key.
use super::{Profile, INVALID};
use aes_gcm_siv::{
    aead::{Aead, Payload},
    Aes256GcmSiv, KeyInit, Nonce,
};
use anyhow::{anyhow, ensure, Result};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hkdf::Hkdf;
use sha2::Sha256;
use zeroize::Zeroizing;

pub(super) const CODE_PREFIX: &str = "FM2-";
const PACK_PREFIX: &str = "FM2.";
const CONTEXT: &[u8] = b"FishMeeting/model-invitation/FM2/AES-256-GCM-SIV";
const SALT: usize = 32;
const NONCE: usize = 12;
const TAG: usize = 16;
const MAX: usize = 128 * 1024;

pub(super) type Secret = Zeroizing<[u8; 32]>;

fn invalid() -> anyhow::Error {
    anyhow!(INVALID)
}

fn derive(master: &[u8], salt: &[u8]) -> Result<Secret> {
    let mut key = Zeroizing::new([0u8; 32]);
    Hkdf::<Sha256>::new(Some(salt), master)
        .expand(CONTEXT, key.as_mut())
        .map_err(|_| invalid())?;
    Ok(key)
}

pub(super) struct Envelope(Vec<u8>);
impl Envelope {
    pub(super) fn parse(bundle: &str) -> Result<Self> {
        ensure!(bundle.len() <= MAX, INVALID);
        let text = bundle
            .trim()
            .strip_prefix(PACK_PREFIX)
            .ok_or_else(invalid)?;
        let bytes = URL_SAFE_NO_PAD.decode(text).map_err(|_| invalid())?;
        ensure!(bytes.len() > SALT + NONCE + TAG, INVALID);
        Ok(Self(bytes))
    }
    pub(super) fn open(&self, code: &str) -> Result<(Profile, Secret)> {
        let token = code.trim().strip_prefix(CODE_PREFIX).ok_or_else(invalid)?;
        ensure!(token.len() == 43, INVALID);
        let mut master = Zeroizing::new([0u8; 32]);
        ensure!(
            URL_SAFE_NO_PAD
                .decode_slice(token, master.as_mut())
                .map_err(|_| invalid())?
                == 32,
            INVALID
        );
        let key = derive(master.as_ref(), &self.0[..SALT])?;
        Ok((self.resume(&key)?, key))
    }
    pub(super) fn resume(&self, key: &Secret) -> Result<Profile> {
        let nonce: &[u8; NONCE] = self.0[SALT..SALT + NONCE]
            .try_into()
            .map_err(|_| invalid())?;
        let msg = &self.0[SALT + NONCE..];
        let cipher = Aes256GcmSiv::new_from_slice(key.as_ref()).map_err(|_| invalid())?;
        let data = Zeroizing::new(
            cipher
                .decrypt(&Nonce::from(*nonce), Payload { msg, aad: CONTEXT })
                .map_err(|_| invalid())?,
        );
        let p: Profile = serde_json::from_slice(&data).map_err(|_| invalid())?;
        p.validate().map_err(|_| invalid())?;
        Ok(p)
    }
    #[cfg(any(target_os = "macos", test))]
    pub(super) fn seal(plain: &[u8], master: &Secret) -> Result<String> {
        use rand::{rngs::OsRng, RngCore};
        let mut salt = [0u8; SALT];
        let mut nonce = [0u8; NONCE];
        OsRng.try_fill_bytes(&mut salt)?;
        OsRng.try_fill_bytes(&mut nonce)?;
        let key = derive(master.as_ref(), &salt)?;
        let cipher = Aes256GcmSiv::new_from_slice(key.as_ref()).map_err(|_| invalid())?;
        let encrypted = cipher
            .encrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: plain,
                    aad: CONTEXT,
                },
            )
            .map_err(|_| anyhow!("无法加密邀请配置"))?;
        let bytes = [salt.as_slice(), nonce.as_slice(), &encrypted].concat();
        let bundle = format!("{PACK_PREFIX}{}\n", URL_SAFE_NO_PAD.encode(bytes));
        ensure!(bundle.len() <= MAX, "模型配置超出邀请包大小限制");
        Ok(bundle)
    }
}
