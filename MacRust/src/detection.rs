use crate::window::Window;
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Detector {
    calls: BTreeMap<String, Call>,
    recent: BTreeMap<String, (Instant, isize, bool)>,
    shown: Option<String>,
    tracked: Option<String>,
}
pub struct Snapshot {
    at: Instant,
    signals: BTreeMap<String, Signal>,
}
struct Signal {
    window: Window,
    start: bool,
    active: bool,
    blocked: bool,
}
struct Call {
    since: Instant,
    active: bool,
    window: Window,
    stopped: Option<Instant>,
    ignored: bool,
}

impl Detector {
    pub fn update(
        &mut self,
        snapshot: Snapshot,
        enabled: bool,
        recording: bool,
        prompt: &mut Option<Window>,
    ) -> bool {
        if !enabled {
            *self = Self::default();
            *prompt = None;
            return false;
        }
        let Snapshot { at, signals } = snapshot;
        if !recording {
            // Stopping a recording manually dismisses that room until it
            // actually ends, even when the app keeps its audio device open.
            if let Some(key) = self.tracked.take() {
                if let Some(call) = self.calls.get_mut(&key) {
                    call.ignored = true;
                }
            }
            if prompt.is_none() {
                if let Some(key) = self.shown.take() {
                    if let Some(call) = self.calls.get_mut(&key) {
                        call.ignored = true;
                    }
                }
            }
        } else if self.tracked.is_none() {
            self.tracked = self.shown.take();
        }
        self.recent.retain(|_, (until, _, _)| *until > at);
        for (key, signal) in &signals {
            if signal.start {
                self.calls.entry(key.clone()).or_insert_with(|| Call {
                    since: at,
                    active: false,
                    window: signal.window.clone(),
                    stopped: None,
                    ignored: false,
                });
            }
        }
        let mut ended = false;
        self.calls.retain(|key, call| {
            let signal = signals.get(key);
            if !call.active {
                let Some(s) = signal.filter(|s| s.start) else {
                    return false;
                };
                if s.window.handle != call.window.handle {
                    call.since = at;
                }
                call.window = s.window.clone();
                if at.saturating_duration_since(call.since) < Duration::from_secs(5) {
                    return true;
                }
                if !recording {
                    if let Some((_, handle, ignored)) = self.recent.get(key) {
                        if *handle == 0 || call.window.handle == 0 || *handle == call.window.handle
                        {
                            if !ignored {
                                return true;
                            }
                            call.ignored = true;
                        }
                    }
                }
                self.recent.remove(key);
                call.active = true;
            }
            if let Some(s) = signal.filter(|s| s.active) {
                call.stopped = None;
                if s.start {
                    call.window = s.window.clone();
                }
                return true;
            }
            let stopped = call.stopped.get_or_insert(at);
            let grace =
                if call.window.handle != 0 && (recording || !signal.is_some_and(|s| s.blocked)) {
                    10
                } else {
                    3
                };
            if at.saturating_duration_since(*stopped) < Duration::from_secs(grace) {
                return true;
            }
            if recording && self.tracked.as_ref() == Some(key) {
                ended = true;
            }
            self.recent.insert(
                key.clone(),
                (
                    at + Duration::from_secs(if call.ignored { 45 } else { 12 }),
                    call.window.handle,
                    call.ignored,
                ),
            );
            false
        });
        let first = self
            .calls
            .iter()
            .filter(|(_, call)| call.active && !call.ignored)
            .min_by_key(|(_, call)| call.since);
        if recording {
            if self.tracked.is_none() {
                // Choosing a capture window can dismiss the prompt several
                // polls before a manual recording starts. Still follow its end.
                self.tracked = first
                    .or_else(|| {
                        self.calls
                            .iter()
                            .filter(|(_, call)| call.active && call.stopped.is_none())
                            .min_by_key(|(_, call)| call.since)
                    })
                    .map(|(key, _)| key.clone());
            }
            *prompt = None;
            self.shown = None;
        } else {
            self.shown = first.map(|(key, _)| key.clone());
            *prompt = first.map(|(_, call)| call.window.clone());
        }
        ended
    }
}
#[derive(Default)]
struct Audio {
    input: bool,
    output: bool,
    pid: u32,
}
fn family(bundle: &str, pid: u32, name: &str, windows: &[Window]) -> Option<String> {
    if pid == std::process::id() || pid == 0 {
        return None;
    }
    if let Some(w) = windows
        .iter()
        .find(|w| w.pid == pid && !w.bundle.is_empty())
    {
        return Some(w.bundle.clone());
    }
    if bundle.starts_with("com.apple.webkit.") {
        // WebKit helpers share a bundle ID across unrelated host applications.
        // Merge only a resolved host, never unrelated duplex activity.
        for suffix in [
            " Graphics and Media",
            " Web Content",
            " WebContent",
            " Networking",
        ] {
            if let Some(owner) = name.strip_suffix(suffix) {
                if let Some(w) = windows.iter().find(|w| owner_title(w).0 == owner) {
                    return Some(w.bundle.clone());
                }
            }
        }
        return None;
    }
    Some(
        match bundle {
            s if s.starts_with("com.citrolabs.ego.helper") => {
                let full = windows.iter().any(|w| w.bundle == "com.citrolabs.ego");
                let lite = windows.iter().any(|w| w.bundle == "com.citrolabs.ego.lite");
                if full && lite {
                    return None;
                }
                if lite {
                    "com.citrolabs.ego.lite"
                } else {
                    "com.citrolabs.ego"
                }
            }
            s if s.starts_with("com.tencent.meeting.services.") => "com.tencent.meeting",
            "us.zoom.cpthost" | "us.zoom.xos.cpthost" => "us.zoom.xos",
            "com.microsoft.teams2.modulehost" => "com.microsoft.teams2",
            "" => return None,
            other => other.split_once(".helper").map_or(other, |(id, _)| id),
        }
        .to_owned(),
    )
}

// Only inspect Core Audio's activity flags and owning process identities.
// No audio tap, microphone input, window content, logging or persistence.
fn activities(windows: &[Window]) -> BTreeMap<String, Audio> {
    use objc2_core_audio::*;
    use objc2_core_foundation::{CFRetained, CFString};
    use std::ptr::{null, NonNull};
    fn address(selector: u32) -> AudioObjectPropertyAddress {
        AudioObjectPropertyAddress {
            mSelector: selector,
            mScope: kAudioObjectPropertyScopeGlobal,
            mElement: kAudioObjectPropertyElementMain,
        }
    }
    fn flag(object: u32, selector: u32) -> u32 {
        let mut value = 0u32;
        let mut size = 4;
        let status = unsafe {
            AudioObjectGetPropertyData(
                object,
                NonNull::from(&mut address(selector)),
                0,
                null(),
                NonNull::from(&mut size),
                NonNull::from(&mut value).cast(),
            )
        };
        if status == 0 && size == 4 {
            value
        } else {
            0
        }
    }
    fn bundle(object: u32) -> String {
        let mut ptr: *mut CFString = std::ptr::null_mut();
        let mut size = std::mem::size_of_val(&ptr) as u32;
        let status = unsafe {
            AudioObjectGetPropertyData(
                object,
                NonNull::from(&mut address(kAudioProcessPropertyBundleID)),
                0,
                null(),
                NonNull::from(&mut size),
                NonNull::from(&mut ptr).cast(),
            )
        };
        if status != 0 {
            return String::new();
        }
        // Core Audio returns this property retained.
        NonNull::new(ptr)
            .map(|p| {
                unsafe { CFRetained::from_raw(p) }
                    .to_string()
                    .to_lowercase()
            })
            .unwrap_or_default()
    }
    fn app_name(pid: u32) -> String {
        objc2::rc::autoreleasepool(|_| {
            // +runningApplicationWithProcessIdentifier: takes a signed pid_t.
            let app: Option<objc2::rc::Retained<objc2_app_kit::NSRunningApplication>> = unsafe {
                objc2::msg_send![objc2::class!(NSRunningApplication), runningApplicationWithProcessIdentifier: pid as i32]
            };
            app.and_then(|a| a.localizedName())
                .map(|v| v.to_string())
                .unwrap_or_default()
        })
    }
    let mut result = BTreeMap::<String, Audio>::new();
    let mut address = address(kAudioHardwarePropertyProcessObjectList);
    let sys = kAudioObjectSystemObject as u32;
    let mut bytes = 0u32;
    let status = unsafe {
        AudioObjectGetPropertyDataSize(
            sys,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut bytes),
        )
    };
    if status != 0 || bytes == 0 || !bytes.is_multiple_of(4) {
        return result;
    }
    let mut objects = vec![0u32; bytes as usize / 4];
    let status = unsafe {
        AudioObjectGetPropertyData(
            sys,
            NonNull::from(&mut address),
            0,
            null(),
            NonNull::from(&mut bytes),
            NonNull::from(&mut objects[0]).cast(),
        )
    };
    if status != 0 {
        return result;
    }
    for object in objects.into_iter().take(bytes as usize / 4) {
        let input = flag(object, kAudioProcessPropertyIsRunningInput) != 0;
        let output = flag(object, kAudioProcessPropertyIsRunningOutput) != 0;
        if !input && !output {
            continue;
        }
        let pid = flag(object, kAudioProcessPropertyPID);
        let bundle = bundle(object);
        let name = if bundle.starts_with("com.apple.webkit.") {
            app_name(pid)
        } else {
            String::new()
        };
        if let Some(key) = family(&bundle, pid, &name, windows) {
            let a = result.entry(key).or_default();
            a.input |= input;
            a.output |= output;
            a.pid = pid;
        }
    }
    result
}
fn owner_title(w: &Window) -> (&str, &str) {
    w.title.split_once(" · ").unwrap_or((&w.title, &w.title))
}
fn has(s: &str, patterns: &[&str]) -> bool {
    patterns.iter().any(|p| s.contains(p))
}
fn classify(key: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match key {
        "com.tencent.meeting" | "com.tencent.voovmeeting" | "com.tencent.wemeet" => (
            "腾讯会议",
            &["腾讯会议", "voov meeting", "tencent meeting", "快速会议"],
        ),
        "us.zoom.xos" | "us.zoom.zoom" | "cn.zoom.xos" => (
            "Zoom",
            &["zoom meeting", "zoom webinar", "zoom 会议", "zoom会议"],
        ),
        "com.electron.lark" | "com.bytedance.macos.feishu" | "com.bytedance.macos.lark" => (
            "飞书",
            &["飞书会议", "飞书视频会议", "lark meeting", "feishu meeting"],
        ),
        "com.alibaba.dingtalkmac" | "com.alibaba.dingtalk" => {
            ("钉钉", &["钉钉会议", "钉钉视频会议", "dingtalk meeting"])
        }
        "com.tencent.weworkmac" | "com.tencent.wework" => {
            ("企业微信", &["腾讯会议", "企微会议", "企业微信会议"])
        }
        "com.microsoft.teams" | "com.microsoft.teams2" => (
            "Microsoft Teams",
            &["teams meeting", "teams 会议", "会议 |", "通话 |", "call |"],
        ),
        "cisco-systems.spark"
        | "com.cisco.webexmeetingsapp"
        | "com.webex.meetingmanager"
        | "com.cisco.webex" => ("Webex", &["webex meeting", "webex 会议", "webex webinar"]),
        "com.huawei.hwmeeting" | "com.huawei.cloudmeeting" | "com.huawei.meeting" => (
            "华为云会议",
            &["华为云会议", "huawei cloud meeting", "welink meeting"],
        ),
        "com.eeo.classin" | "com.eeo.classinmac" => (
            "ClassIn",
            &["classin", "上课中", "授课中", "直播", "教室", "课程"],
        ),
        "com.google.chrome"
        | "com.apple.safari"
        | "com.microsoft.edgemac"
        | "company.thebrowser.browser"
        | "org.mozilla.firefox"
        | "com.citrolabs.ego"
        | "com.citrolabs.ego.lite"
        | "com.brave.browser"
        | "com.apple.safaritechnologypreview"
        | "com.google.chrome.beta"
        | "com.google.chrome.canary"
        | "com.microsoft.edgemac.beta"
        | "com.vivaldi.vivaldi"
        | "com.operasoftware.opera"
        | "org.mozilla.firefoxdeveloperedition"
        | "company.thebrowser.dia"
        | "com.openai.atlas"
        | "com.apple.safari.webapp" => ("网页会议", &[]),
        x if x.starts_with("com.apple.safari.webapp.") => ("网页会议", &[]),
        _ => return None,
    })
}
fn browser_meeting(t: &str) -> bool {
    if matches!(
        t,
        "google meet"
            | "zoom"
            | "腾讯会议"
            | "雨课堂"
            | "学堂在线"
            | "中国大学mooc"
            | "学习通"
            | "classin"
            | "microsoft teams"
            | "coursera"
            | "webex"
    ) || has(
        t,
        &[
            "youtube",
            "哔哩哔哩",
            "bilibili",
            "google search",
            "google 搜索",
            "百度搜索",
            " - bing",
            "帮助中心",
            "support.google.com",
            "官网",
            "下载",
            "知乎",
            "如何使用",
            "使用教程",
            " - 搜索",
            "课程搜索",
        ],
    ) {
        return false;
    }
    if let Some(rest) = t.strip_prefix("meet") {
        if rest.trim_start().starts_with(['-', '–', '—', '|', '·'])
            && rest.trim().chars().count() > 1
        {
            return true;
        }
    }
    has(
        t,
        &[
            "google meet",
            "meet.google.com",
            "google 视频会议",
            "zoom meeting",
            "zoom webinar",
            "zoom 会议",
            "zoom会议",
            "zoom 视频会议",
            "teams 会议",
            "teams meeting",
            "webex meeting",
            "webex 会议",
            "webex webinar",
            "腾讯会议",
            "voov meeting",
            "飞书会议",
            "飞书视频会议",
            "lark meeting",
            "钉钉会议",
            "钉钉视频会议",
            "dingtalk meeting",
            "华为云会议",
            "huawei cloud meeting",
            "雨课堂",
            "学堂在线",
            "中国大学mooc",
            "中国大学 mooc",
            "学习通",
            "智慧树网",
            "classin",
            "腾讯课堂",
            "coursera",
            "edx.org",
            "udemy",
            "网易云课堂",
            "智慧职教",
            "在线课堂",
            "直播课堂",
            "课堂直播",
            "网课直播",
            "在线授课",
            "课堂回放",
            "virtual classroom",
            "jitsi meet",
            "正在会议中",
            "视频会议中",
            "在线研讨会",
            "会议直播",
        ],
    ) || (t.contains("microsoft teams")
        && has(t, &["meeting", "会议", "通话", "webinar", "call |"]))
}

fn evaluate(key: &str, audio: Audio, windows: &[Window]) -> Option<Signal> {
    let (name, brands) = classify(key)?;
    let browser = brands.is_empty();
    let mut blocked = false;
    let mut ambiguous = None;
    let mut matches = vec![];
    let mut owned = false;
    for w in windows
        .iter()
        .filter(|w| w.bundle == key && w.size.0 >= 320. && w.size.1 >= 180.)
    {
        owned = true;
        let (owner, t) = owner_title(w);
        let t = &t.to_lowercase();
        if has(
            t,
            &[
                "麦克风测试",
                "音视频设置",
                "会议首页",
                "会议准备",
                "课程详情",
                "首页 - ",
                "音频测试",
                "测试音频",
                "设备设置",
                "主持人尚未",
                "会议已取消",
                "加入等候室",
                "会前设置",
                "会议邀请",
                "声音设置",
                "ready to join",
                "test meeting",
                "launch meeting",
                "join now",
                "meeting has ended",
                "会前检测",
                "设备测试",
                "测试扬声器",
                "测试麦克风",
                "音频设置",
                "视频设置",
                "加入会议",
                "加入前",
                "等待加入",
                "等候室",
                "会议大厅",
                "预约会议",
                "会议列表",
                "会议已结束",
                "已离开会议",
                "会议详情",
                "会前预览",
                "等待主持人",
                "尚未开始",
                "会议设置",
                "会议预览",
                "课程列表",
                "课程首页",
                "课程介绍",
                "登录",
                "下载中心",
                "设备检测",
                "声音测试",
                "预览会议",
                "waiting room",
                "pre-join",
                "join a meeting",
                "join meeting",
                "meeting ended",
                "test speaker",
                "audio settings",
                "video settings",
                "before you join",
                "meeting lobby",
                "meeting details",
                "you left the meeting",
                "聊天 |",
                "chat |",
                "calendar |",
                "日历 |",
                "chats |",
                "聊天记录",
            ],
        ) {
            blocked = true;
            continue;
        }
        if browser {
            if browser_meeting(t) {
                matches.push(w);
            }
        } else if *t == owner.to_lowercase() || *t == name.to_lowercase() {
            if matches!(name, "腾讯会议" | "华为云会议" | "ClassIn")
                && has(t, brands)
                && w.size.0 >= 700.
                && w.size.1 >= 390.
            {
                ambiguous = Some(w);
            }
        } else if has(t, brands)
            || has(
                t,
                &[
                    "会议中",
                    "的会议",
                    "视频会议",
                    "语音会议",
                    "视频通话",
                    "屏幕共享",
                    "正在共享",
                    "共享屏幕",
                    "会议号",
                    "会议 id",
                    "研讨会",
                    "组会",
                    "例会",
                    "周会",
                    "直播中",
                    "会议室",
                    "课堂",
                    "meeting in progress",
                    "in a meeting",
                    "meeting |",
                    "meeting -",
                    "webinar",
                    "screen sharing",
                    "video call",
                    "in call",
                    "huddle",
                    "live class",
                ],
            )
        {
            matches.push(w);
        }
    }
    if matches.is_empty() && !blocked {
        matches.extend(ambiguous);
    }
    let matched = !matches.is_empty();
    let veto = !matched && (blocked || browser && owned);
    let start = audio.output && (matched || (audio.input && !veto));
    // Never silently pick a room when several call windows compete.
    let window = if matches.len() == 1 {
        matches[0].clone()
    } else {
        Window {
            handle: 0,
            pid: audio.pid,
            bundle: key.into(),
            title: name.into(),
            size: (0., 0.),
        }
    };
    Some(Signal {
        window,
        start,
        active: (audio.output || audio.input) && !veto,
        blocked: veto,
    })
}
pub fn snapshot(windows: &[Window]) -> Snapshot {
    Snapshot {
        at: Instant::now(),
        signals: activities(windows)
            .into_iter()
            .filter_map(|(key, audio)| {
                let signal = evaluate(&key, audio, windows)?;
                Some((key, signal))
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn window(key: &str, title: &str) -> Window {
        Window {
            pid: 99,
            handle: 77,
            title: title.into(),
            bundle: key.into(),
            size: (900., 550.),
        }
    }
    fn sample(base: Instant, t: u64, active: bool) -> Snapshot {
        let key = "com.tencent.meeting";
        let mut signals = BTreeMap::new();
        if active {
            signals.insert(
                key.into(),
                evaluate(
                    key,
                    Audio {
                        output: true,
                        ..Default::default()
                    },
                    &[window(key, "腾讯会议 · 快速会议")],
                )
                .unwrap(),
            );
        }
        Snapshot {
            at: base + Duration::from_secs(t),
            signals,
        }
    }
    #[test]
    fn held_output_triggers_once_and_ignored_room_stays_quiet_after_reconnect() {
        let mut d = Detector::default();
        let mut prompt = None;
        let base = Instant::now();
        d.update(sample(base, 0, true), true, false, &mut prompt);
        d.update(sample(base, 4, true), true, false, &mut prompt);
        assert!(prompt.is_none());
        d.update(sample(base, 5, true), true, false, &mut prompt);
        assert_eq!(prompt.take().unwrap().handle, 77);
        for (time, active) in [
            (7, true),
            (9, false),
            (20, false),
            (22, true),
            (30, true),
            (82, true),
        ] {
            d.update(sample(base, time, active), true, false, &mut prompt);
            assert!(prompt.is_none());
        }
    }
    #[test]
    fn call_ending_waits_out_brief_output_gaps_and_only_reports_once() {
        let mut d = Detector::default();
        let mut prompt = None;
        let base = Instant::now();
        for (time, active) in [
            (0, true),
            (5, true),
            (7, false),
            (14, true),
            (15, false),
            (24, false),
        ] {
            assert!(!d.update(sample(base, time, active), true, true, &mut prompt));
            assert!(prompt.is_none());
        }
        assert!(d.update(sample(base, 25, false), true, true, &mut prompt));
        assert!(!d.update(sample(base, 26, false), true, true, &mut prompt));
    }
    #[test]
    fn stopping_manually_keeps_same_room_quiet_but_can_still_track_its_end() {
        let mut d = Detector::default();
        let mut prompt = None;
        let base = Instant::now();
        d.update(sample(base, 0, true), true, false, &mut prompt);
        d.update(sample(base, 5, true), true, false, &mut prompt);
        assert!(prompt.is_some());
        d.update(sample(base, 6, true), true, true, &mut prompt);
        d.update(sample(base, 8, true), true, false, &mut prompt);
        assert!(prompt.is_none());
        d.update(sample(base, 30, true), true, true, &mut prompt);
        d.update(sample(base, 32, false), true, true, &mut prompt);
        assert!(d.update(sample(base, 42, false), true, true, &mut prompt));
    }

    #[test]
    fn web_and_office_require_the_right_context() {
        for (key, title, duplex, expected) in [
            (
                "com.google.chrome",
                "Chrome · 如何使用腾讯会议 - Google 搜索",
                true,
                false,
            ),
            (
                "com.apple.safari",
                "Safari · 课程详情 - 雨课堂",
                true,
                false,
            ),
            (
                "com.citrolabs.ego",
                "Ego · Meet - abc-defg-ijk",
                false,
                true,
            ),
            (
                "com.microsoft.edgemac",
                "Edge · 线性代数直播课堂",
                false,
                true,
            ),
            (
                "com.microsoft.teams2",
                "Microsoft Teams · 聊天 | 周会",
                true,
                false,
            ),
            ("com.electron.lark", "飞书 · 飞书会议 例会", false, true),
            ("com.tencent.meeting", "腾讯会议 · 测试麦克风", true, false),
            ("us.zoom.xos", "Zoom · Zoom Meeting", false, true),
        ] {
            let s = evaluate(
                key,
                Audio {
                    output: true,
                    input: duplex,
                    pid: 99,
                },
                &[window(key, title)],
            )
            .unwrap();
            assert_eq!(s.start, expected, "{title}");
        }
        assert!(evaluate(
            "com.tencent.xinwechat",
            Audio {
                input: true,
                output: true,
                pid: 99
            },
            &[]
        )
        .is_none());
        assert_eq!(
            family("com.tencent.meeting.services.audio", 99, "", &[]).unwrap(),
            "com.tencent.meeting"
        );
        assert_eq!(
            family("com.google.chrome.helper", 99, "", &[]).unwrap(),
            "com.google.chrome"
        );
        assert!(family("com.apple.webkit.gpu", 99, "", &[]).is_none());
    }
}
