// Only session state and owning PID are needed to identify a meeting.
// All COM references are created and dropped on the detector worker.
use crate::{
    detection::{activity_for, application_id, Audio},
    window::Window,
};
use std::collections::BTreeMap;
use windows::{
    core::{Interface, HRESULT},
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

pub(super) struct Com(bool);
impl Com {
    pub(super) unsafe fn init() -> Option<Self> {
        const RPC_E_CHANGED_MODE: HRESULT = HRESULT(0x8001_0106_u32 as i32);
        let hr = CoInitializeEx(None, COINIT_MULTITHREADED);
        if hr.is_err() && hr != RPC_E_CHANGED_MODE {
            return None;
        }
        Some(Self(hr.is_ok()))
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() }
        }
    }
}

pub(crate) fn activities(windows: &[Window]) -> BTreeMap<String, Audio> {
    let mut result = BTreeMap::<String, Audio>::new();
    unsafe {
        let Some(_com) = Com::init() else {
            return result;
        };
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn com_init_handles_sta_thread_without_failing() {
        std::thread::spawn(|| unsafe {
            assert!(CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok());
            {
                let guard = Com::init().expect("RPC_E_CHANGED_MODE must be tolerated");
                assert!(!guard.0);
                let _ = activities(&[]);
            }
            CoUninitialize();
        })
        .join()
        .unwrap();
    }
}
