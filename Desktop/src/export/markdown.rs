use super::*;
use std::fmt::Write as _;

// Treat speech and model output as literal text, never as active links or HTML.
fn plain(s: &str) -> String {
    let mut out = String::new();
    for (i, line) in s.lines().enumerate() {
        if i > 0 {
            out.push_str("  \n");
        }
        let line = line.trim();
        for (pos, ch) in line.char_indices() {
            if matches!(ch, '\\' | '`' | '*' | '_' | '[' | ']' | '~' | '|')
                || (pos == 0 && matches!(ch, '#' | '-' | '+'))
                || (matches!(ch, '.' | ')')
                    && pos > 0
                    && line[..pos].bytes().all(|b| b.is_ascii_digit())
                    && line[pos + 1..].starts_with(' '))
            {
                out.push('\\');
            }
            match ch {
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '&' => out.push_str("&amp;"),
                _ => out.push(ch),
            }
        }
    }
    out
}

fn render(doc: &Document<'_>, folder: &str) -> String {
    let mut out = format!("# {}\n\n{}\n\n", plain(doc.title), plain(&doc.meta));
    for block in &doc.blocks {
        match block {
            Block::Heading(title) => writeln!(out, "## {}\n", plain(title)),
            Block::Point { text, lead, time } => {
                let bold = if *lead { "**" } else { "" };
                let time = time
                    .as_ref()
                    .map(|t| format!("　`{t}`"))
                    .unwrap_or_default();
                writeln!(out, "{bold}{}{bold}{time}\n", plain(text))
            }
            Block::Figure(i) => {
                let f = &doc.figures[*i];
                writeln!(
                    out,
                    "![会议画面 {}]({folder}/{:02}.{})\n\n*{}*\n",
                    i + 1,
                    i + 1,
                    f.ext,
                    plain(&f.caption)
                )
            }
            Block::Detail(s) => writeln!(out, "{}\n", plain(s)),
            Block::Task { done, text } => {
                writeln!(out, "- [{}] {}", if *done { "x" } else { " " }, plain(text))
            }
            Block::Speech {
                speaker,
                time,
                text,
            } => writeln!(out, "`{time}`　**{}**　{}\n", plain(speaker), plain(text)),
        }
        .expect("writing to a String");
    }
    out
}

pub(super) fn save(doc: &Document<'_>, path: &Path) -> Result<()> {
    if doc.figures.is_empty() {
        return atomic_file(path, |file| Ok(file.write_all(render(doc, "").as_bytes())?));
    }
    // Reuse the same relative paths on repeat exports, without modifying an
    // existing attachment folder or invalidating other documents beside it.
    let mut hash = Sha256::new();
    for fig in &doc.figures {
        hash.update(Sha256::digest(&fig.bytes));
    }
    let name = format!("images-{}", &format!("{:x}", hash.finalize())[..16]);
    let dir = path.with_file_name(&name);
    let created = match platform::private_dir().create(&dir) {
        Ok(()) => true,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            ensure!(dir.symlink_metadata()?.is_dir(), "图片目录不可用");
            false
        }
        Err(e) => return Err(e.into()),
    };
    let mut written = Vec::new();
    let result = (|| {
        for (i, fig) in doc.figures.iter().enumerate() {
            let dest = dir.join(format!("{:02}.{}", i + 1, fig.ext));
            if created {
                let mut file = platform::private_file().open(&dest)?;
                written.push(dest);
                file.write_all(&fig.bytes)?;
                file.sync_all()?;
            } else {
                ensure!(
                    dest.symlink_metadata()
                        .is_ok_and(|m| m.is_file() && m.len() == fig.bytes.len() as u64)
                        && fs::read(dest)? == fig.bytes,
                    "图片目录已更改，请选择其他保存位置"
                );
            }
        }
        atomic_file(path, |file| {
            Ok(file.write_all(render(doc, &name).as_bytes())?)
        })
    })();
    if created && result.is_err() {
        for path in written {
            let _ = fs::remove_file(path);
        }
        let _ = fs::remove_dir(dir);
    }
    result
}
