use crate::detection::{family, Audio};
use crate::window::Window;
use std::collections::BTreeMap;
// Only inspect Core Audio's activity flags and owning process identities.
// No audio tap, microphone input, window content, logging or persistence.
pub(crate) fn activities(windows: &[Window]) -> BTreeMap<String, Audio> {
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
