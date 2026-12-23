use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{cell::RefCell, path::PathBuf};
pub struct Store {
    file: PathBuf,
    data: RefCell<Value>,
}
pub fn suite(name: &str) -> Result<Store> {
    let file = crate::model::root().join(format!("{name}.json"));
    let v: Value = match crate::shared::read_file(&file)? {
        Some(data) => serde_json::from_slice(&data)?,
        None => json!({}),
    };
    ensure!(v.is_object(), "模型配置格式错误");
    Ok(Store {
        file,
        data: RefCell::new(v),
    })
}
pub fn object(d: &Store, k: &str) -> Result<Value> {
    let v = d.data.borrow()[k].clone();
    ensure!(v.is_null() || v.is_object(), "语音配置格式错误");
    Ok(v)
}
pub fn put(d: &Store, k: &str, v: &Value) -> Result<()> {
    d.data.borrow_mut()[k] = v.clone();
    Ok(())
}
pub fn voice(d: &Store) -> (Option<String>, f64) {
    let v = d.data.borrow();
    (
        v["doubao.tts.voice"].as_str().map(String::from),
        v["doubao.tts.speed"].as_f64().unwrap_or_default(),
    )
}
pub fn finish(d: &Store, name: Option<&str>, speed: Option<f64>) -> Result<()> {
    if let Some(name) = name {
        put(d, "doubao.tts.voice", &json!(name))?;
    }
    if let Some(speed) = speed {
        put(d, "doubao.tts.speed", &json!(speed))?;
    }
    crate::model::write(&d.file, &*d.data.borrow())
}

#[cfg(test)]
pub fn remove_test_domain(name: &str) {
    assert!(name.starts_with("local.fishmeeting.test."));
    if let Ok(d) = suite(name) {
        let _ = std::fs::remove_file(d.file);
    }
}

pub fn legacy(_: &Store) -> crate::shared::Legacy {
    crate::shared::Legacy::default()
}
