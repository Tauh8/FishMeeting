use super::*;
use crate::vocabulary::{entries, store, Entry};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use unicode_normalization::UnicodeNormalization;

const WORDS: &str = "词典.txt";
const IGNORED: &str = "dictionary-harvest-ignored.json";
fn folder(key: &str) -> String {
    format!("{:x}", Sha256::digest(key.as_bytes()))
}
pub(crate) fn normalized(name: &str) -> String {
    match name.trim() {
        "未标注" => String::new(),
        n => n.nfc().collect::<String>(),
    }
}
pub(crate) fn key(name: &str) -> String {
    normalized(name).to_lowercase()
}
fn check_dir(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(m) => {
            ensure!(m.is_dir(), "词典路径无效");
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn read_text(path: &Path) -> Result<Option<String>> {
    read_file(path)?
        .map(String::from_utf8)
        .transpose()
        .context("词典内容无法读取")
}
fn put(path: &Path, s: &str) -> Result<()> {
    atomic_file(path, |w| Ok(w.write_all(s.as_bytes())?))
}
fn directory(home: &Path, name: &str) -> Result<PathBuf> {
    if key(name).is_empty() {
        return Ok(home.into());
    }
    let projects = home.join("项目词典");
    check_dir(&projects)?;
    let dir = projects.join(folder(&key(name)));
    check_dir(&dir)?;
    Ok(dir)
}
fn read_scope(dir: &Path, s: &str, c: &mut Config) -> Result<()> {
    if let Some(raw) = read_text(&dir.join(WORDS))? {
        let rows = raw
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| {
                let (term, aliases) = l.split_once('=').unwrap_or((l, ""));
                Entry::new(term, aliases)
            })
            .collect::<Vec<_>>();
        store(c, s, &rows);
    }
    if let Some(bytes) = read_file(&dir.join(IGNORED))? {
        let ignored: BTreeSet<String> = serde_json::from_slice(&bytes)?;
        c.ignored.insert(s.into(), ignored);
    }
    Ok(())
}
pub fn read(home: &Path, c: &mut Config) -> Result<()> {
    read_scope(home, "", c)?;
    let projects = home.join("项目词典");
    let mut known: BTreeMap<_, _> = c
        .projects
        .iter()
        .map(|p| (folder(&key(p)), normalized(p)))
        .collect();
    if check_dir(&projects)? {
        for f in fs::read_dir(&projects)? {
            let f = f?;
            if !f.file_type()?.is_dir() {
                continue;
            }
            let hash = f.file_name().to_string_lossy().into_owned();
            if let Some(s) = read_text(&f.path().join("project.txt"))? {
                let s = normalized(&s);
                if !s.is_empty() && hash == folder(&key(&s)) {
                    known.insert(hash, s);
                } else {
                    known.remove(&hash);
                }
            }
        }
        for (hash, name) in known {
            if !name.is_empty() && check_dir(&projects.join(&hash))? {
                read_scope(&projects.join(hash), &name, c)?
            }
        }
    }
    Ok(())
}
pub fn merge(c: &mut Config, old: &Config) {
    for scope in old
        .words
        .keys()
        .chain(old.ignored.keys())
        .collect::<BTreeSet<_>>()
    {
        let name = c
            .words
            .keys()
            .chain(c.ignored.keys())
            .find(|k| key(k) == key(scope))
            .cloned()
            .unwrap_or_else(|| normalized(scope));
        if let Some(ignored) = old.ignored.get(scope) {
            c.ignored
                .entry(name.clone())
                .or_default()
                .extend(ignored.iter().cloned());
        }
        if !old.words.contains_key(scope) {
            continue;
        }
        let mut rows = entries(c, &name);
        let mut forms = BTreeSet::new();
        for row in &rows {
            forms.extend(row.forms().map(str::to_lowercase));
        }
        for mut row in entries(old, scope) {
            let term = row.name.to_lowercase();
            if let Some(dst) = rows.iter_mut().find(|e| e.name.to_lowercase() == term) {
                dst.aliases.extend(
                    row.aliases
                        .into_iter()
                        .filter(|s| forms.insert(s.to_lowercase())),
                );
            } else if forms.insert(term) {
                row.aliases.retain(|s| forms.insert(s.to_lowercase()));
                rows.push(row);
            }
        }
        store(c, &name, &rows)
    }
}
pub fn save(home: &Path, old: &Config, c: &Config) -> Result<()> {
    for scope in old
        .words
        .keys()
        .chain(c.words.keys())
        .chain(old.ignored.keys())
        .chain(c.ignored.keys())
        .collect::<BTreeSet<_>>()
    {
        let words = old.words.get(scope) != c.words.get(scope);
        let ignored = old.ignored.get(scope) != c.ignored.get(scope);
        if !words && !ignored {
            continue;
        }
        let dir = directory(home, scope)?;
        let mut disk = Config::default();
        read_scope(&dir, scope, &mut disk)?;
        ensure!(
            (!words || disk.words.get(scope) == old.words.get(scope))
                && (!ignored || disk.ignored.get(scope) == old.ignored.get(scope)),
            "词典已在其他窗口修改，请重新打开应用"
        );
        if !key(scope).is_empty() {
            let path = dir.join("project.txt");
            if let Some(name) = read_text(&path)? {
                ensure!(key(&name) == key(scope), "项目名称与词典不一致")
            } else {
                put(&path, &normalized(scope))?
            }
        }
        if words {
            put(
                &dir.join(WORDS),
                &entries(c, scope)
                    .iter()
                    .map(Entry::line)
                    .collect::<Vec<_>>()
                    .join("\n"),
            )?
        }
        if ignored {
            write(
                &dir.join(IGNORED),
                &c.ignored.get(scope).cloned().unwrap_or_default(),
            )?
        }
    }
    Ok(())
}
