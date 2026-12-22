use crate::updates::{Intent, Prefs, Stage, Status};
use std::{
    sync::mpsc::{channel, Receiver},
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Updater {
    checked: Option<Instant>,
    result: Option<Receiver<Result<String, String>>>,
    newer: Option<String>,
    message: String,
    prefs: Option<Prefs>,
    manual: bool,
}
use crate::updates::{latest, version};
impl Updater {
    fn prefs(&mut self) -> &mut Prefs {
        self.prefs.get_or_insert_with(|| {
            std::fs::read(crate::model::root().join("updates.json"))
                .ok()
                .and_then(|data| serde_json::from_slice(&data).ok())
                .unwrap_or_default()
        })
    }
    pub fn check(&mut self) {
        self.manual = true;
        self.begin();
    }
    fn begin(&mut self) {
        if self.result.is_some() {
            return;
        }
        self.checked = Some(Instant::now());
        let (tx, rx) = channel();
        self.result = Some(rx);
        self.message = "正在检查…".into();
        std::thread::spawn(move || {
            let _ = tx.send(latest().map_err(|_| "暂时无法检查更新".to_string()));
        });
    }
    pub fn tick(&mut self, busy: bool) {
        if cfg!(test) {
            return;
        }
        if !busy
            && !self.prefs().disabled
            && self
                .checked
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(3600))
        {
            self.begin();
        }
        let Some(Ok(res)) = self.result.as_ref().map(|r| r.try_recv()) else {
            return;
        };
        self.result = None;
        let manual = std::mem::take(&mut self.manual);
        match res {
            Ok(v) if version(&v) > version(env!("CARGO_PKG_VERSION")) => {
                self.message = format!("发现新版本 {v}");
                self.newer = (!self.prefs().hidden(&v, manual)).then_some(v);
            }
            Ok(_) => {
                self.message = "已是最新版本".into();
                self.newer = None
            }
            Err(e) => self.message = e,
        }
    }
    pub fn status(&mut self) -> Status {
        Status {
            auto: !self.prefs().disabled,
            can_check: self.result.is_none(),
            native_install: false,
            background: false,
            beta: false,
            message: self.message.clone(),
            version: self.newer.clone().unwrap_or_default(),
            stage: if self.newer.is_some() {
                Stage::Offer {
                    ready: false,
                    defer: true,
                }
            } else if self.manual {
                Stage::Checking
            } else {
                Stage::Idle
            },
        }
    }
    pub fn configure(&mut self, s: &Status) {
        self.prefs().disabled = !s.auto;
        self.save();
    }
    fn save(&mut self) {
        if self.prefs().persist().is_err() {
            self.message = "更新偏好保存失败".into()
        }
    }
    pub fn respond(&mut self, action: Intent) {
        if let Some(v) = self.newer.take() {
            if action == Intent::Ask {
                self.prefs().defer(v);
                self.save()
            }
        } else {
            self.manual = false;
            self.result = None;
            self.message.clear();
        }
    }
}
