use anyhow::{ensure, Context, Result};
use objc2::{rc::Retained, AnyThread};
use objc2_foundation::{ns_string, NSData, NSString, NSUserDefaults};
use serde_json::Value;
pub type Store = NSUserDefaults;
pub fn suite(name: &str) -> Result<Retained<NSUserDefaults>> {
    NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&NSString::from_str(name)))
        .context("无法打开模型设置")
}
pub fn object(d: &NSUserDefaults, k: &str) -> Result<Value> {
    let k = NSString::from_str(k);
    if let Some(bytes) = d.dataForKey(&k) {
        let v: Value = serde_json::from_slice(&bytes.to_vec())?;
        ensure!(v.is_object(), "语音配置格式错误");
        Ok(v)
    } else {
        ensure!(d.objectForKey(&k).is_none(), "模型配置格式错误");
        Ok(Value::Null)
    }
}
pub fn put(d: &NSUserDefaults, k: &str, v: &Value) -> Result<()> {
    let data = NSData::with_bytes(&serde_json::to_vec(v)?);
    // NSData is a property-list value and NSUserDefaults retains a copy.
    unsafe {
        d.setObject_forKey(Some(&data), &NSString::from_str(k));
    }
    Ok(())
}

pub fn voice(d: &Store) -> (Option<String>, f64) {
    (
        d.stringForKey(ns_string!("doubao.tts.voice"))
            .map(|v| v.to_string()),
        d.doubleForKey(ns_string!("doubao.tts.speed")),
    )
}
pub fn finish(d: &Store, name: Option<&str>, speed: Option<f64>) -> Result<()> {
    if let Some(name) = name {
        let voice = NSString::from_str(name);
        unsafe { d.setObject_forKey(Some(&voice), ns_string!("doubao.tts.voice")) }
    }
    if let Some(speed) = speed {
        d.setDouble_forKey(speed, ns_string!("doubao.tts.speed"))
    }
    ensure!(d.synchronize(), "模型设置未写入，请重试");
    Ok(())
}

#[cfg(test)]
pub fn remove_test_domain(name: &str) {
    assert!(name.starts_with("local.fishmeeting.test."));
    if let Ok(d) = suite(name) {
        d.removePersistentDomainForName(&NSString::from_str(name));
    }
}

pub fn legacy(d: &Store) -> crate::shared::Legacy {
    let strings = |key: &NSString| {
        d.stringArrayForKey(key)
            .map(|a| a.iter().map(|s| s.to_string()).collect())
            .unwrap_or_default()
    };
    let enabled = ns_string!("fishmeeting.nameAlerts.remindersEnabled");
    crate::shared::Legacy {
        names: strings(ns_string!("fishmeeting.nameAlerts.aliases")),
        projects: strings(ns_string!("FishMeeting.createdProjects")),
        enabled: d.objectForKey(enabled).map(|_| d.boolForKey(enabled)),
        style: d
            .stringForKey(ns_string!("fishmeeting.nameAlerts.reminderStyle"))
            .map(|v| v.to_string()),
        language: d
            .stringForKey(ns_string!("fishmeeting.meeting.language"))
            .map(|v| v.to_string()),
    }
}
