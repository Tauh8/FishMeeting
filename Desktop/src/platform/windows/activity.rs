// Only session state and owning PID are needed to identify a meeting.
// All COM references are created and dropped on the detector worker.
use crate::{
    detection::{activity_for, application_id, Audio},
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
                    activity_for(
                        &mut result,
                        windows,
                        application_id(&exe),
                        &exe,
                        Audio {
                            pid,
                            input: mic,
                            output: !mic,
                        },
                    );
                }
            }
        }
    }
    result
}
