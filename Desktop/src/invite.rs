// Only the authenticated envelope is built into the app. The independent
// random invitation code is supplied by the recipient, never by the build.
use crate::model::{root, Config};
mod cache;
mod envelope;
use anyhow::{anyhow, ensure, Result};
use envelope::Envelope;
use serde::{Deserialize, Serialize};
use std::fs;
use std::{borrow::Cow, path::Path};
use zeroize::{Zeroize, Zeroizing};
mod panel;
mod seal;
#[cfg(test)]
mod tests;

const BUNDLE: &str = include_str!("invite/profile.fm");
const INVALID: &str = "邀请码不匹配，请检查是否复制完整，或选择对应的邀请文件。";

// This allowlist deliberately excludes names, reminders, prompts, projects,
// screenshot consent, dictionary, unselected accounts and personal preferences.
#[derive(Clone, Serialize, Deserialize)]
struct Profile {
    base: String,
    model: String,
    key: String,
    speech: String,
    file_key: String,
    tts: crate::speech::VoiceOptions,
    live_asr: crate::audio::LiveOptions,
    file_asr: crate::audio::FileOptions,
    routes: std::collections::BTreeMap<String, crate::providers::Route>,
}
impl Profile {
    fn from_config(c: &Config) -> Self {
        Self {
            base: c.base.clone(),
            model: c.model.clone(),
            key: c.key.clone(),
            speech: c.speech.clone(),
            file_key: c.file_key.clone(),
            tts: c.tts.clone(),
            live_asr: c.live_asr.clone(),
            file_asr: c.file_asr.clone(),
            routes: c.routes.clone(),
        }
    }
    fn apply(self, c: &mut Config) {
        c.base = self.base;
        c.model = self.model;
        c.key = self.key;
        c.speech = self.speech;

        {
            c.file_key = self.file_key;
            c.tts = self.tts;
            c.live_asr = self.live_asr;
            c.file_asr = self.file_asr;
            c.routes = self.routes;
        }
    }
    fn validate(&self) -> Result<()> {
        let route = |base: &str, model: &str, key: &str| -> Result<()> {
            let url = reqwest::Url::parse(base).map_err(|_| anyhow!("服务地址无效"))?;
            ensure!(
                url.scheme() == "https"
                    && url.has_host()
                    && url.username().is_empty()
                    && url.password().is_none()
                    && url.query().is_none()
                    && url.fragment().is_none(),
                "邀请配置需要 HTTPS 服务地址"
            );
            ensure!(
                !model.trim().is_empty() && !key.trim().is_empty(),
                "请先配置模型与密钥"
            );
            Ok(())
        };
        route(&self.base, &self.model, &self.key)?;
        ensure!(!self.speech.trim().is_empty(), "请先配置豆包语音服务");

        for (lane, r) in &self.routes {
            ensure!(
                matches!(lane.as_str(), "fast" | "slow" | "chat"),
                "无法分享未知模型用途"
            );
            route(&r.base, &r.model, &r.key)?;
        }
        Ok(())
    }
}

fn unlock(bundle: &str, code: &str) -> Result<Profile> {
    Envelope::parse(bundle)?
        .open(code)
        .map(|(profile, _)| profile)
}

#[derive(Default)]
pub struct Invitation {
    personal: Option<Box<Profile>>,
    input: String,
    error: String,
    remember: bool,
    focus: bool,
    bundle: String,
    selected: Option<String>,
}
impl Invitation {
    fn profile_file() -> std::path::PathBuf {
        root().join("model-invite-profile.fm")
    }

    fn read_bundle(path: &Path) -> Result<String> {
        use std::io::Read;
        let info = fs::symlink_metadata(path)?;
        ensure!(
            info.is_file() && info.len() <= 128 * 1024,
            "请选择有效的 .fm 邀请文件"
        );
        let mut text = String::new();
        fs::File::open(path)?
            .take(128 * 1024 + 1)
            .read_to_string(&mut text)?;
        Envelope::parse(&text)?;
        Ok(text)
    }

    fn installed_bundle() -> Result<String> {
        if !BUNDLE.trim().is_empty() {
            return Ok(BUNDLE.to_owned());
        }
        let path = Self::profile_file();
        if path.try_exists()? {
            return Self::read_bundle(&path);
        }
        Ok(String::new())
    }

    fn submit(&mut self, c: &mut Config) -> Result<()> {
        let text = self.selected.as_ref().unwrap_or(&self.bundle).clone();
        ensure!(
            !text.is_empty(),
            "请先选择与邀请码一起收到的 profile.fm 文件"
        );
        let path = Self::file();
        if self.selected.is_some() {
            // Reject a mismatched file before touching a previously usable profile.
            unlock(&text, &self.input)?;
            if self.remember {
                use std::io::Write;
                crate::model::atomic_file(&Self::profile_file(), |w| {
                    Ok(w.write_all(text.as_bytes())?)
                })?;
            }
        }
        self.redeem(c, &text, &path)?;
        self.bundle = text;
        Ok(())
    }
    pub fn active(&self) -> bool {
        self.personal.is_some()
    }
    pub fn has_error(&self) -> bool {
        !self.error.is_empty()
    }
    fn file() -> std::path::PathBuf {
        root().join("model-invite-v2.json")
    }
    pub fn open(c: &mut Config) -> Self {
        let mut state = Self::default();
        if cfg!(test)
            || std::env::args_os()
                .nth(1)
                .is_some_and(|v| v == "--self-test")
        {
            return state;
        }
        let bundle = match Self::installed_bundle() {
            Ok(v) => v,
            Err(_) => {
                state.error = "无法读取邀请文件，请重新选择 profile.fm。".into();
                return state;
            }
        };
        if state.restore(c, &bundle, &Self::file()).is_err() {
            state.error = "邀请记录无法用于当前版本，请输入新版邀请码或清除记录。".into();
        }
        state.bundle = bundle;
        state
    }
    fn restore(&mut self, c: &mut Config, bundle: &str, path: &Path) -> Result<()> {
        let Some(key) = cache::load(path)? else {
            return Ok(());
        };
        let profile = Envelope::parse(bundle)?.resume(&key)?;
        self.activate(c, profile);
        self.remember = true;
        Ok(())
    }
    fn activate(&mut self, c: &mut Config, profile: Profile) {
        if self.personal.is_none() {
            self.personal = Some(Box::new(Profile::from_config(c)))
        }
        profile.apply(c);
        self.clear();
    }
    pub fn clear(&mut self) {
        self.input.zeroize();
        self.selected = None;
        self.error.clear();
        self.focus = false;
    }
    pub fn focus(&mut self) {
        self.focus = true;
    }
    fn redeem(&mut self, c: &mut Config, bundle: &str, path: &Path) -> Result<()> {
        let code = Zeroizing::new(std::mem::take(&mut self.input));
        let (profile, key) = Envelope::parse(bundle)?.open(&code)?;
        if self.remember {
            cache::save(path, &key).map_err(|_| anyhow!("无法保存邀请授权，可取消勾选后重试。"))?;
        } else {
            cache::forget(path)?;
        }
        self.activate(c, profile);
        Ok(())
    }
    fn leave(&mut self, c: &mut Config, path: &Path) -> Result<()> {
        let forgotten = cache::forget(path);
        if let Some(own) = self.personal.take() {
            c.speech.zeroize();
            c.key.zeroize();

            {
                c.file_key.zeroize();
                c.tts.key.zeroize();
                for route in c.routes.values_mut() {
                    route.key.zeroize()
                }
            }
            own.apply(c);
        }
        self.clear();
        self.remember = false;
        forgotten
    }
    // There are several automatic saves, including project and dictionary edits.
    // Shared credentials must never reach the recipient's own settings.
    pub fn personal_config<'a>(&self, c: &'a Config) -> Cow<'a, Config> {
        if let Some(profile) = self.personal.as_deref() {
            let mut local = c.clone();
            profile.clone().apply(&mut local);
            Cow::Owned(local)
        } else {
            Cow::Borrowed(c)
        }
    }
}
impl Drop for Invitation {
    fn drop(&mut self) {
        self.input.zeroize();
    }
}

pub fn prepare(dir: &Path, verify: bool) -> Result<()> {
    use std::io::Write;
    let c = crate::shared::selected_models()?;
    let code_path = dir.join("邀请码.txt");
    if verify {
        let code = Zeroizing::new(fs::read_to_string(&code_path)?);
        let p = unlock(&Invitation::installed_bundle()?, &code)?;
        ensure!(
            Zeroizing::new(serde_json::to_vec(&p)?)
                == Zeroizing::new(serde_json::to_vec(&Profile::from_config(&c))?),
            "邀请与当前模型配置不一致"
        );
        return Ok(());
    }
    let (bundle, code) = seal::generate(&c)?;
    crate::platform::private_dir()
        .create(dir)
        .map_err(|_| anyhow!("请指定一个尚不存在的本地私密目录"))?;
    let mut secret = crate::platform::private_file()
        .write(true)
        .create_new(true)
        .open(code_path)?;
    secret.write_all(code.as_bytes())?;
    secret.sync_all()?;
    fs::write(dir.join("profile.fm"), bundle)?;
    Ok(())
}
impl Invitation {
    pub fn needs_profile(&self) -> bool {
        BUNDLE.trim().is_empty() && self.selected.is_none() && self.bundle.is_empty()
    }
    pub fn shortcut(&self) -> &'static str {
        if self.active() {
            "邀请配置"
        } else if self.has_error() {
            "重新输入邀请码"
        } else {
            "使用邀请码"
        }
    }
}
