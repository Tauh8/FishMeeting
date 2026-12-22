// Sparkle owns scheduling, EdDSA verification, extraction and installation.
// SPUUserDriver runs on the main thread, as does the single eframe window.
// Replies are copied out of Objective-C callbacks and consumed exactly once.
use crate::{
    egui,
    model::{now, root, write},
};
use anyhow::{ensure, Context, Result};
use block2::{Block, RcBlock};
use objc2::{
    define_class, msg_send,
    rc::Retained,
    runtime::{AnyClass, AnyObject, Bool},
    ClassType, MainThreadOnly,
};
use objc2_foundation::{NSBundle, NSError, NSObject, NSObjectProtocol, NSSet, NSString};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

type Cancel = Block<dyn Fn()>;
type Choice = Block<dyn Fn(isize)>;
const SKIP: isize = 0;
const INSTALL: isize = 1;
const DISMISS: isize = 2;
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Prefs {
    background: bool,
    beta: bool,
    deferred: String,
    until: f64,
}
impl Prefs {
    fn persist(&self) -> Result<()> {
        write(&root().join("updates.json"), self)
    }
    fn defer(&mut self, build: String) {
        self.deferred = build;
        self.until = now() + 86400.;
    }
    fn hidden(&self, build: &str, manual: bool) -> bool {
        !manual && self.deferred == build && self.until > now()
    }
}
#[derive(Default, PartialEq, Clone, Copy)]
enum Intent {
    #[default]
    Ask,
    Now,
    OnQuit,
}
#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    Checking(RcBlock<dyn Fn()>),
    Offer(RcBlock<dyn Fn(isize)>, bool),
    Download(RcBlock<dyn Fn()>),
    Extract(f32),
    Ready(RcBlock<dyn Fn(isize)>),
    Installing,
}
#[derive(Default)]
struct Panel {
    prefs: Prefs,
    busy: bool,
    manual: bool,
    phase: Phase,
    build: String,
    version: String,
    message: String,
    intent: Intent,
    total: u64,
    received: u64,
}
thread_local! {static PANEL:RefCell<Panel>=RefCell::new(Panel::default());}
fn edit<T>(f: impl FnOnce(&mut Panel) -> T) -> T {
    PANEL.with(|s| f(&mut s.borrow_mut()))
}
fn notify(message: String) {
    edit(|s| {
        s.message = message;
        s.phase = Phase::Idle;
    });
}
fn ready_action(intent: Intent, busy: bool) -> Option<isize> {
    match intent {
        Intent::OnQuit => Some(DISMISS),
        Intent::Now if !busy => Some(INSTALL),
        _ => None,
    }
}
define_class!(
    #[unsafe(super=NSObject)]
    #[thread_kind=MainThreadOnly]
    struct FishMeetingUpdateDriver;
    unsafe impl NSObjectProtocol for FishMeetingUpdateDriver {}
    impl FishMeetingUpdateDriver {
        #[unsafe(method_id(allowedChannelsForUpdater:))]
        fn channels(&self,_updater:&AnyObject)->Retained<NSSet<NSString>>{
            if edit(|s|s.prefs.beta){NSSet::setWithObject(&*NSString::from_str("beta"))}else{NSSet::new()}
        }
        #[unsafe(method(showUpdatePermissionRequest:reply:))]
        fn permission(&self,_request:&AnyObject,reply:&Block<dyn Fn(*mut AnyObject)>){
            // SUEnableAutomaticChecks is explicitly configured in the bundle.
            if let Some(class)=AnyClass::get(c"SUUpdatePermissionResponse"){
                unsafe{
                    let obj:objc2::rc::Allocated<AnyObject>=msg_send![class,alloc];
                    let response:Retained<AnyObject>=msg_send![obj,initWithAutomaticUpdateChecks: true, sendSystemProfile:false];
                    reply.call((Retained::as_ptr(&response).cast_mut(),))
                }
            }
        }
        #[unsafe(method(showUserInitiatedUpdateCheckWithCancellation:))]
        fn checking(&self,cancel:&Cancel){
            edit(|s|{s.manual=true;s.message.clear();s.phase=Phase::Checking(cancel.copy())});
        }
        #[unsafe(method(showUpdateFoundWithAppcastItem:state:reply:))]
        fn found(&self,item:&AnyObject,state:&AnyObject,reply:&Choice){
            let (manual,stage,version,build,info):(bool,isize,Retained<NSString>,Retained<NSString>,bool)=unsafe{(msg_send![state,userInitiated],msg_send![state,stage],msg_send![item,displayVersionString],msg_send![item,versionString],msg_send![item,isInformationOnlyUpdate])};
            let answer=edit(|s|{
                s.build=build.to_string();s.version=version.to_string();s.manual=manual;
                s.phase=Phase::Idle;s.intent=Intent::Ask;s.message.clear();
                if (!manual&&stage==2)||s.prefs.hidden(&s.build,manual){return Some(DISMISS)}
                if info {s.message=format!("请前往 GitHub 查看 {} 版更新说明",s.version);return Some(DISMISS)}
                if !manual&&!s.busy&&s.prefs.background{return Some(INSTALL)}
                s.phase=Phase::Offer(reply.copy(),stage==2);
                None
            });
            if let Some(choice)=answer {reply.call((choice,))}
        }
        #[unsafe(method(showUpdateReleaseNotesWithDownloadData:))]
        fn release_notes(&self,_data:&AnyObject){}
        #[unsafe(method(showUpdateReleaseNotesFailedToDownloadWithError:))]
        fn notes_error(&self,_error:&NSError){}
        #[unsafe(method(showUpdateNotFoundWithError:acknowledgement:))]
        fn current(&self,_error:&NSError,done:&Cancel){
            notify("已是最新版本".into()); done.call(())
        }
        #[unsafe(method(showUpdaterError:acknowledgement:))]
        fn error(&self,error:&NSError,done:&Cancel){
            notify(format!("更新失败 · {}",error.localizedDescription())); done.call(())
        }
        #[unsafe(method(showDownloadInitiatedWithCancellation:))]
        fn begin_download(&self,cancel:&Cancel){
            edit(|s|{s.total=0;s.received=0;s.phase=Phase::Download(cancel.copy())})
        }
        #[unsafe(method(showDownloadDidReceiveExpectedContentLength:))]
        fn length(&self,total:u64){edit(|s|s.total=total)}
        #[unsafe(method(showDownloadDidReceiveDataOfLength:))]
        fn receive(&self,amount:u64){edit(|s|s.received=s.received.saturating_add(amount))}
        #[unsafe(method(showDownloadDidStartExtractingUpdate))]
        fn extract(&self){edit(|s|s.phase=Phase::Extract(0.))}
        #[unsafe(method(showExtractionReceivedProgress:))]
        fn progress(&self,v:f64){edit(|s|s.phase=Phase::Extract(v as f32))}
        #[unsafe(method(showReadyToInstallAndRelaunch:))]
        fn ready(&self,reply:&Choice){
            let answer=edit(|s|{
                let choice=ready_action(s.intent,s.busy);
                if choice.is_none(){s.phase=Phase::Ready(reply.copy())}
                else if choice==Some(DISMISS){s.phase=Phase::Idle;s.message="将在退出时安装更新".into();}
                choice
            });
            if let Some(v)=answer{reply.call((v,))}
        }
        #[unsafe(method(showInstallingUpdateWithApplicationTerminated:retryTerminatingApplication:))]
        fn installing(&self,_terminated:Bool,_retry:Option<&Cancel>){edit(|s|s.phase=Phase::Installing)}
        #[unsafe(method(showUpdateInstalledAndRelaunched:acknowledgement:))]
        fn complete(&self,_relaunched:Bool,done:&Cancel){notify("更新已安装".into());done.call(())}
        #[unsafe(method(dismissUpdateInstallation))]
        fn close(&self){edit(|s|{s.manual=false;s.phase=Phase::Idle;})}
    }
);
pub fn framework() -> Result<&'static AnyClass> {
    let host = NSBundle::mainBundle();
    let path = NSString::from_str(&format!(
        "{}/Contents/Frameworks/Sparkle.framework",
        host.bundlePath()
    ));
    let bundle = NSBundle::bundleWithPath(&path).context("找不到 Sparkle 组件")?;
    ensure!(unsafe { bundle.load() }, "无法加载 Sparkle 组件");
    AnyClass::get(c"SPUUpdater").context("Sparkle 组件不可用")
}
#[derive(Default)]
pub struct Updater {
    initialized: bool,
    engine: Option<Retained<AnyObject>>,
}
impl Updater {
    fn start(&mut self) -> Result<()> {
        let class = framework()?;
        let host = NSBundle::mainBundle();
        let driver: Retained<FishMeetingUpdateDriver> =
            unsafe { msg_send![FishMeetingUpdateDriver::class(), new] };
        let prefs = std::fs::read(root().join("updates.json"))
            .ok()
            .and_then(|s| serde_json::from_slice(&s).ok())
            .unwrap_or_default();
        edit(|s| s.prefs = prefs);
        // SPUUpdater retains its user driver; the same object is its delegate.
        unsafe {
            let obj: objc2::rc::Allocated<AnyObject> = msg_send![class, alloc];
            let engine: Retained<AnyObject> = msg_send![obj,initWithHostBundle:&*host, applicationBundle:&*host, userDriver:&*driver, delegate:&*driver];
            let mut err: *mut NSError = std::ptr::null_mut();
            let ok: bool = msg_send![&*engine,startUpdater:&mut err];
            if !ok {
                anyhow::bail!(
                    "{}",
                    err.as_ref()
                        .map(|e| e.localizedDescription().to_string())
                        .unwrap_or_else(|| "无法启动自动更新".into())
                )
            }
            self.engine = Some(engine);
        }
        Ok(())
    }
    pub fn tick(&mut self, busy: bool) {
        if cfg!(test) {
            return;
        }
        edit(|s| s.busy = busy);
        if self.initialized {
            return;
        }
        self.initialized = true;
        if let Err(e) = self.start() {
            notify(e.to_string());
            return;
        }
        if let Some(engine) = &self.engine {
            unsafe {
                let on: bool = msg_send![&**engine, automaticallyChecksForUpdates];
                if on {
                    let _: () = msg_send![&**engine, checkForUpdatesInBackground];
                }
            }
        }
    }
    pub fn settings(&mut self, ui: &mut egui::Ui) {
        if let Some(engine) = &self.engine {
            let e = &**engine;
            let mut auto: bool = unsafe { msg_send![e, automaticallyChecksForUpdates] };
            let can_check: bool = unsafe { msg_send![e, canCheckForUpdates] };
            if ui.checkbox(&mut auto, "启动时及每小时检查更新").changed() {
                unsafe {
                    let _: () = msg_send![e,setAutomaticallyChecksForUpdates:auto];
                }
            }
            edit(|s| {
                let a = ui
                    .add_enabled(
                        auto,
                        egui::Checkbox::new(&mut s.prefs.background, "后台下载更新"),
                    )
                    .changed();
                let b = ui.checkbox(&mut s.prefs.beta, "接收测试版").changed();
                if (a || b) && s.prefs.persist().is_err() {
                    s.message = "更新偏好保存失败".into()
                }
            });
            if ui
                .add_enabled(can_check, egui::Button::new("检查更新"))
                .clicked()
            {
                unsafe {
                    let _: () = msg_send![e, checkForUpdates];
                }
            }
        }
        let message = edit(|s| s.message.clone());
        if !message.is_empty() {
            ui.small(message);
        }
    }
    pub fn show(&self, ctx: &egui::Context, busy: bool) {
        if self.engine.is_none() {
            return;
        }
        let mut choice = None;
        edit(|s| {
            s.busy = busy;
            if matches!(s.phase, Phase::Idle) {
                return;
            }
            egui::Window::new("软件更新")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::RIGHT_BOTTOM, [-18., -18.])
                .show(ctx, |ui| {
                    ui.set_width(300.);
                    let v = &s.version;
                    match &s.phase {
                        Phase::Checking(_) => {
                            ui.label("正在检查更新…");
                            if ui.button("取消").clicked() {
                                choice = Some(Intent::Ask)
                            }
                        }
                        Phase::Offer(_, _) | Phase::Ready(_) => {
                            let ready = matches!(s.phase, Phase::Ready(_) | Phase::Offer(_, true));
                            ui.strong(if ready {
                                format!("FishMeeting {v} 已准备好")
                            } else {
                                format!("发现新版本 {v}")
                            });
                            if busy {
                                ui.small("会议任务进行中，可在退出后安装。");
                            }
                            ui.horizontal_wrapped(|ui| {
                                if !matches!(s.phase, Phase::Offer(_, true))
                                    && ui.link("明天提醒").clicked()
                                {
                                    choice = Some(Intent::Ask)
                                }
                                if ui.button("退出时安装").clicked() {
                                    choice = Some(Intent::OnQuit)
                                }
                                if !busy && ui.button("立即更新").clicked() {
                                    choice = Some(Intent::Now)
                                }
                            });
                        }
                        Phase::Download(_) => {
                            ui.strong(format!("正在下载 {v}"));
                            if s.total > 0 {
                                ui.add(
                                    egui::ProgressBar::new(s.received as f32 / s.total as f32)
                                        .show_percentage(),
                                );
                            }
                            if ui.button("取消下载").clicked() {
                                choice = Some(Intent::Ask)
                            }
                        }
                        Phase::Extract(t) => {
                            ui.label("正在验证并准备更新");
                            ui.add(egui::ProgressBar::new(*t));
                        }
                        Phase::Installing => {
                            ui.label("正在安装更新…");
                        }
                        Phase::Idle => {}
                    }
                });
        });
        // Sparkle may synchronously invoke the next callback. Release the
        // RefCell borrow first and never reuse a reply from a previous step.
        if let Some(action) = choice {
            let phase = edit(|s| {
                s.intent = action;
                if action == Intent::Ask && matches!(s.phase, Phase::Ready(_) | Phase::Offer(..)) {
                    s.prefs.defer(s.build.clone());
                    if s.prefs.persist().is_err() {
                        s.message = "提醒时间未能保存".into()
                    }
                }
                std::mem::take(&mut s.phase)
            });
            match phase {
                Phase::Checking(cancel) | Phase::Download(cancel) => cancel.call(()),
                Phase::Offer(reply, staged) => reply.call((
                    if action == Intent::Ask || (staged && action == Intent::OnQuit) {
                        DISMISS
                    } else {
                        INSTALL
                    },
                )),
                Phase::Ready(reply) => reply.call((match action {
                    Intent::Ask => SKIP,
                    Intent::OnQuit => DISMISS,
                    Intent::Now => INSTALL,
                },)),
                _ => {}
            }
        }
    }
}
// Exercise the real Sparkle delegate and the signed feed from a packaged app.
// Never consents to downloading or installing an update.
pub fn verify_feed() -> Result<()> {
    let marker = objc2::MainThreadMarker::new().context("非主线程")?;
    let _app = objc2_app_kit::NSApplication::sharedApplication(marker);
    let mut controller = Updater::default();
    controller.start()?;
    let engine = controller.engine.as_deref().context("更新不可用")?;
    unsafe {
        let _: () = msg_send![engine, checkForUpdates];
    }
    let started = std::time::Instant::now();
    while started.elapsed().as_secs() < 40 {
        objc2::rc::autoreleasepool(|_| {
            objc2_foundation::NSRunLoop::currentRunLoop().runUntilDate(
                &objc2_foundation::NSDate::dateWithTimeIntervalSinceNow(0.05),
            );
        });
        let (message, offered) = edit(|s| (s.message.clone(), matches!(s.phase, Phase::Offer(..))));
        if offered {
            println!("Update available");
            return Ok(());
        }
        if !message.is_empty() {
            ensure!(message == "已是最新版本", "{message}");
            println!("Current version");
            return Ok(());
        }
    }
    anyhow::bail!("检查更新超时")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_restart_during_a_meeting() {
        assert_eq!(ready_action(Intent::Now, true), None);
        assert_eq!(ready_action(Intent::Now, false), Some(INSTALL));
        assert_eq!(ready_action(Intent::OnQuit, true), Some(DISMISS));
        assert_eq!(ready_action(Intent::Ask, false), None);
    }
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
