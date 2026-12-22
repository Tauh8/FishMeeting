use eframe::egui;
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
    dismissed: Option<String>,
}
fn version(v: &str) -> Option<[u32; 3]> {
    let mut pieces = v.split('.');
    let mut next = || pieces.next()?.parse().ok();
    let numbers = [next()?, next()?, next()?];
    pieces.next().is_none().then_some(numbers)
}
fn latest() -> anyhow::Result<String> {
    let response: serde_json::Value = reqwest::blocking::Client::builder()
        .user_agent(concat!("FishMeeting/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .build()?
        .get("https://api.github.com/repos/Tauh8/FishMeeting/releases/latest")
        .send()?
        .error_for_status()?
        .json()?;
    let tag = response["tag_name"]
        .as_str()
        .and_then(|v| v.strip_prefix("desktop-v"))
        .filter(|v| version(v).is_some())
        .ok_or_else(|| anyhow::anyhow!("发布版本无效"))?;
    let file = format!("FishMeeting-{tag}-windows-x64.zip");
    anyhow::ensure!(
        response["assets"]
            .as_array()
            .is_some_and(|items| items.iter().any(|i| i["name"] == file)),
        "没有 Windows 安装包"
    );
    Ok(tag.to_owned())
}
impl Updater {
    fn check(&mut self) {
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
            && self
                .checked
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(3600))
        {
            self.check();
        }
        if let Some(Ok(res)) = self.result.as_ref().map(|r| r.try_recv()) {
            self.result = None;
            match res {
                Ok(v) if version(&v) > version(env!("CARGO_PKG_VERSION")) => {
                    self.message = format!("发现新版本 {v}");
                    self.newer = Some(v);
                }
                Ok(_) => {
                    self.message = "已是最新版本".into();
                    self.newer = None;
                }
                Err(e) => self.message = e,
            }
        }
    }
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            if ui.button("检查更新").clicked() {
                self.dismissed = None;
                self.check();
            }
            ui.label(&self.message);
            ui.hyperlink_to(
                "查看发布页",
                "https://github.com/Tauh8/FishMeeting/releases/latest",
            );
        });
    }
    pub fn show(&mut self, ctx: &egui::Context, busy: bool) {
        let Some(v) = self.newer.clone() else { return };
        if busy || self.dismissed.as_ref() == Some(&v) {
            return;
        }
        egui::Window::new("软件更新")
            .anchor(egui::Align2::RIGHT_BOTTOM, [-14., -14.])
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(format!("FishMeeting {v} 已发布"));
                ui.horizontal(|ui| {
                    ui.hyperlink_to(
                        "前往下载",
                        format!("https://github.com/Tauh8/FishMeeting/releases/tag/desktop-v{v}"),
                    );
                    if ui.button("稍后").clicked() {
                        self.dismissed = Some(v);
                    }
                });
            });
    }
}
#[test]
fn compare_numeric_versions() {
    assert!(version("1.10.0") > version("1.9.0"));
    assert!(version("1.10.0-alpha").is_none());
}
