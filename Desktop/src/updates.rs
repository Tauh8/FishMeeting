use crate::{
    egui,
    model::{now, root, write},
    platform::updates::Updater,
};
use anyhow::Result;
use serde::{Deserialize, Serialize};
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub disabled: bool,
    pub background: bool,
    pub beta: bool,
    deferred: String,
    until: f64,
}
impl Prefs {
    pub fn persist(&self) -> Result<()> {
        write(&root().join("updates.json"), self)
    }
    pub fn defer(&mut self, build: String) {
        self.deferred = build;
        self.until = now() + 86400.;
    }
    pub fn hidden(&self, build: &str, manual: bool) -> bool {
        !manual && self.deferred == build && self.until > now()
    }
}
#[derive(Default, PartialEq, Clone, Copy)]
pub enum Intent {
    #[default]
    Ask,
    Now,
    OnQuit,
}

// Native installers can report progress. Portable builds only offer a download link.
#[allow(dead_code)]
pub enum Stage {
    Idle,
    Checking,
    Offer { ready: bool, defer: bool },
    Download(u64, u64),
    Extract(f32),
    Installing,
}
pub struct Status {
    pub auto: bool,
    pub can_check: bool,
    pub native_install: bool,
    pub background: bool,
    pub beta: bool,
    pub message: String,
    pub version: String,
    pub stage: Stage,
}
impl Updater {
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        let mut view = self.status();
        let check = |ui: &mut egui::Ui, value: &mut bool, name: &str| {
            crate::desktop::checkbox(
                ui,
                value,
                egui::RichText::new(name).color(crate::desktop::INK),
            )
            .changed()
        };
        let mut changed = check(ui, &mut view.auto, "启动时及每小时检查更新");
        if view.native_install {
            changed |= ui
                .add_enabled_ui(view.auto, |ui| {
                    check(ui, &mut view.background, "后台下载更新")
                })
                .inner;
            changed |= check(ui, &mut view.beta, "接收测试版");
        }
        if changed {
            self.configure(&view);
        }
        let dismissed = ui.make_persistent_id("dismissed-update-message");
        if ui
            .add_enabled(view.can_check, egui::Button::new("检查更新"))
            .clicked()
        {
            ui.data_mut(|d| d.remove::<String>(dismissed));
            self.check();
        } else if matches!(view.stage, Stage::Idle) && !view.message.is_empty() {
            if !ui.data(|d| d.get_temp::<String>(dismissed).as_deref() == Some(&view.message))
                && crate::desktop::inline_message(ui, &view.message, crate::desktop::MUTED)
            {
                ui.data_mut(|d| d.insert_temp(dismissed, view.message));
            }
        } else {
            ui.data_mut(|d| d.remove::<String>(dismissed));
        }
    }
    pub fn show(&mut self, ctx: &egui::Context, busy: bool) {
        let view = self.status();
        if matches!(view.stage, Stage::Idle) || (busy && !view.native_install) {
            return;
        }
        let mut action = None;
        let panel = egui::Window::new("软件更新")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::RIGHT_BOTTOM, [-18., -18.]);
        panel.show(ctx, |ui| {
            ui.set_width(300.);
            let v = &view.version;
            match view.stage {
                Stage::Idle => {}
                Stage::Checking => {
                    ui.label("正在检查更新…");
                    if ui.button("取消").clicked() {
                        action = Some(Intent::Ask);
                    }
                }
                Stage::Offer { ready, defer } => {
                    ui.strong(if ready {
                        format!("FishMeeting {v} 已准备好")
                    } else {
                        format!("发现新版本 {v}")
                    });
                    if busy {
                        ui.small("会议任务进行中，可在退出后安装。");
                    }
                    ui.horizontal_wrapped(|ui| {
                        if defer && ui.link("明天提醒").clicked() {
                            action = Some(Intent::Ask);
                        }
                        if view.native_install {
                            if ui.button("退出时安装").clicked() {
                                action = Some(Intent::OnQuit);
                            }
                            if !busy && ui.button("立即更新").clicked() {
                                action = Some(Intent::Now);
                            }
                        } else {
                            let url = format!(
                                "https://github.com/Tauh8/FishMeeting/releases/tag/desktop-v{v}"
                            );
                            if ui.hyperlink_to("前往下载", url).clicked() {
                                action = Some(Intent::Now);
                            }
                        }
                    });
                }
                Stage::Download(received, total) => {
                    ui.strong(format!("正在下载 {v}"));
                    if total > 0 {
                        let progress = egui::ProgressBar::new(received as f32 / total as f32);
                        ui.add(progress.show_percentage());
                    }
                    if ui.button("取消下载").clicked() {
                        action = Some(Intent::Ask);
                    }
                }
                Stage::Extract(t) => {
                    ui.label("正在验证并准备更新");
                    ui.add(egui::ProgressBar::new(t));
                }
                Stage::Installing => {
                    ui.label("正在安装更新…");
                }
            }
        });
        if let Some(a) = action {
            self.respond(a)
        }
    }
}
use std::time::Duration;
pub(crate) fn version(v: &str) -> Option<[u32; 3]> {
    let mut pieces = v.split('.');
    let mut next = || pieces.next()?.parse().ok();
    let numbers = [next()?, next()?, next()?];
    pieces.next().is_none().then_some(numbers)
}
const REPO: &str = "https://github.com/Tauh8/FishMeeting";
const REQUIRED_ASSETS: [&str; 2] = ["windows-x64.zip", "arm64.dmg"];

pub(crate) fn latest() -> anyhow::Result<String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("FishMeeting/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .build()?;
    if let Ok(resp) = client
        .get("https://api.github.com/repos/Tauh8/FishMeeting/releases/latest")
        .send()
        .and_then(|r| r.error_for_status())
    {
        if let Ok(json) = resp.json::<serde_json::Value>() {
            return release_version(&json);
        }
    }
    latest_from_web(&client)
}
fn tag_from_release_url(location: &str) -> anyhow::Result<String> {
    let tag = location
        .split(['?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('/')
        .next()
        .and_then(|v| v.strip_prefix("desktop-v"))
        .filter(|v| version(v).is_some())
        .ok_or_else(|| anyhow::anyhow!("发布版本无效"))?;
    Ok(tag.to_owned())
}
fn verify_assets_html(tag: &str, html: &str) -> anyhow::Result<String> {
    for suffix in REQUIRED_ASSETS {
        let file = format!("FishMeeting-{tag}-{suffix}");
        anyhow::ensure!(html.contains(&file), "缺少 {file}");
    }
    Ok(tag.to_owned())
}
fn latest_from_web(client: &reqwest::blocking::Client) -> anyhow::Result<String> {
    let no_redirect = reqwest::blocking::Client::builder()
        .user_agent(concat!("FishMeeting/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()?;
    let head = no_redirect.get(format!("{REPO}/releases/latest")).send()?;
    let location = head
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| anyhow::anyhow!("缺少最新发布跳转地址"))?;
    let tag = tag_from_release_url(location)?;
    let html = client
        .get(format!("{REPO}/releases/expanded_assets/desktop-v{tag}"))
        .send()?
        .error_for_status()?
        .text()?;
    verify_assets_html(&tag, &html)
}
fn release_version(response: &serde_json::Value) -> anyhow::Result<String> {
    let tag = response["tag_name"]
        .as_str()
        .and_then(|v| v.strip_prefix("desktop-v"))
        .filter(|v| version(v).is_some())
        .ok_or_else(|| anyhow::anyhow!("发布版本无效"))?;
    for suffix in REQUIRED_ASSETS {
        let file = format!("FishMeeting-{tag}-{suffix}");
        anyhow::ensure!(
            response["assets"]
                .as_array()
                .is_some_and(|items| items.iter().any(|i| i["name"] == file)),
            "缺少 {file}"
        );
    }
    Ok(tag.to_owned())
}
#[cfg(test)]
mod tests {
    #[test]
    fn compare_numeric_versions() {
        assert!(version("1.10.0") > version("1.9.0"));
        assert!(version("1.10.0-alpha").is_none());
    }

    #[test]
    fn releases_must_contain_both_exact_builds() {
        let mut v = serde_json::json!({"tag_name":"desktop-v1.25.0","assets":[{"name":"FishMeeting-1.25.0-windows-x64.zip"}]});
        assert!(release_version(&v).is_err());
        v["assets"]
            .as_array_mut()
            .unwrap()
            .push(serde_json::json!({"name":"FishMeeting-1.25.0-arm64.dmg"}));
        assert_eq!(release_version(&v).unwrap(), "1.25.0");
        v["tag_name"] = "desktop-v1.25.1".into();
        assert!(release_version(&v).is_err());
    }

    #[test]
    fn web_fallback_validates_redirect_tag_and_assets() {
        assert_eq!(
            tag_from_release_url(
                "https://github.com/Tauh8/FishMeeting/releases/tag/desktop-v1.27.0"
            )
            .unwrap(),
            "1.27.0"
        );
        assert!(
            tag_from_release_url("https://github.com/Tauh8/FishMeeting/releases/tag/v1.27.0")
                .is_err()
        );
        assert_eq!(
            verify_assets_html(
                "1.27.0",
                "FishMeeting-1.27.0-windows-x64.zip FishMeeting-1.27.0-arm64.dmg"
            )
            .unwrap(),
            "1.27.0"
        );
        assert!(verify_assets_html("1.27.0", "FishMeeting-1.27.0-windows-x64.zip").is_err());
    }

    use super::*;
    #[test]
    fn deferral_only_suppresses_same_build_until_tomorrow() {
        let mut p = Prefs::default();
        p.defer("123".into());
        assert!(p.hidden("123", false));
        assert!(!p.hidden("123", true));
        assert!(!p.hidden("124", false));
        p.until = now() - 1.;
        assert!(!p.hidden("123", false));
    }
}
