// Only session state and owning PID are needed to identify a meeting.
// All COM references are created and dropped on the detector worker.
use crate::{
    detection::{family, Audio},
    window::Window,
};
use std::collections::BTreeMap;
use windows::{
    core::Interface,
    Win32::{Media::Audio::*, System::Com::*},
};

pub(super) fn process(pid: u32) -> String {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::*};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return String::new();
        }
        let mut name = [0u16; 1024];
        let mut len = name.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, name.as_mut_ptr(), &mut len);
        CloseHandle(h);
        if ok == 0 {
            return String::new();
        }
        String::from_utf16_lossy(&name[..len as usize])
            .rsplit('\\')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase()
    }
}

pub(super) fn bundle(exe: &str) -> &'static str {
    match exe {
        "wemeetapp.exe" | "wemeet.exe" | "tencentmeeting.exe" | "voovmeeting.exe" => {
            "com.tencent.meeting"
        }
        "zoom.exe" | "caphost.exe" | "cpthost.exe" => "us.zoom.xos",
        "feishu.exe" | "lark.exe" | "larkmeetings.exe" => "com.electron.lark",
        "dingtalk.exe" | "dingtalkmeeting.exe" => "com.alibaba.dingtalk",
        "wxwork.exe" | "wecom.exe" => "com.tencent.wework",
        "teams.exe" | "ms-teams.exe" => "com.microsoft.teams2",
        "webex.exe" | "ciscocollabhost.exe" | "atmgr.exe" => "com.cisco.webex",
        "huaweicloudmeeting.exe" | "hwmeeting.exe" | "welink.exe" => "com.huawei.meeting",
        "classin.exe" => "com.eeo.classin",
        "chrome.exe" => "com.google.chrome",
        "msedge.exe" => "com.microsoft.edgemac",
        "firefox.exe" => "org.mozilla.firefox",
        "brave.exe" => "com.brave.browser",
        "opera.exe" => "com.operasoftware.opera",
        "vivaldi.exe" => "com.vivaldi.vivaldi",
        "ego.exe" => "com.citrolabs.ego",
        "arc.exe" => "company.thebrowser.browser",
        _ => "",
    }
}
struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

pub(crate) fn activities(windows: &[Window]) -> BTreeMap<String, Audio> {
    let mut result = BTreeMap::<String, Audio>::new();
    unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return result;
        }
        let _com = Com;
        let Ok(devices): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return result;
        };
        for (flow, mic) in [(eRender, false), (eCapture, true)] {
            let Ok(list) = devices.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else {
                continue;
            };
            for i in 0..list.GetCount().unwrap_or_default() {
                let Ok(device) = list.Item(i) else { continue };
                let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                    continue;
                };
                let Ok(sessions) = mgr.GetSessionEnumerator() else {
                    continue;
                };
                for j in 0..sessions.GetCount().unwrap_or_default() {
                    let Ok(session) = sessions.GetSession(j) else {
                        continue;
                    };
                    if session.GetState().ok() != Some(AudioSessionStateActive) {
                        continue;
                    }
                    let Ok(control) = session.cast::<IAudioSessionControl2>() else {
                        continue;
                    };
                    let Ok(pid) = control.GetProcessId() else {
                        continue;
                    };
                    let exe = process(pid);
                    if let Some(key) = family(bundle(&exe), pid, &exe, windows) {
                        let a = result.entry(key).or_default();
                        a.input |= mic;
                        a.output |= !mic;
                        a.pid = pid;
                    }
                }
            }
        }
    }
    result
}

#[test]
fn browser_helpers_and_meeting_processes_are_distinct() {
    assert_eq!(bundle("wemeetapp.exe"), "com.tencent.meeting");
    assert_eq!(bundle("msedge.exe"), "com.microsoft.edgemac");
    assert_eq!(bundle("notzoom.exe"), "");
}
