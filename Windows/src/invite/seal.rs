use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::{rngs::OsRng, RngCore};

pub(super) fn generate(c: &Config) -> Result<(String, Zeroizing<String>)> {
    let p = Profile::from_config(c);
    p.validate()?;
    let plain = Zeroizing::new(serde_json::to_vec(&p)?);
    let mut master = Zeroizing::new([0u8; 32]);
    OsRng.try_fill_bytes(master.as_mut())?;
    let bundle = Envelope::seal(&plain, &master)?;
    let mut code = Zeroizing::new(String::from(envelope::CODE_PREFIX));
    URL_SAFE_NO_PAD.encode_string(master.as_ref(), &mut code);
    let check = unlock(&bundle, &code)?;
    ensure!(
        Zeroizing::new(serde_json::to_vec(&check)?) == plain,
        "邀请配置验证失败"
    );
    Ok((bundle, code))
}
