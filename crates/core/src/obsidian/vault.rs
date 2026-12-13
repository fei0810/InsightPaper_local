//! All vault IO goes through a checked directory. Neither paths in a library nor
//! links inside a vault may grant access outside the folder the user chose.

use super::Config;
use anyhow::{Context, Result, bail, ensure};
use std::{fs, io::{Read, Write}, path::{Component, Path, PathBuf}};

pub(super) const MAX_NOTE: u64 = 4 * 1024 * 1024;

fn link(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Includes directory junctions.
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    m.is_symlink()
}

pub(super) fn component(part: &str) -> Result<()> {
    let reserved = part.split('.').next().unwrap_or("").trim().to_ascii_uppercase();
    ensure!(!part.is_empty() && !part.starts_with('.') && !part.ends_with(['.', ' ']) && part.trim() == part &&
        !part.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|', '#', '^', '[', ']', '%']) && !part.chars().any(char::is_control) &&
        !matches!(reserved.as_str(), "CON" | "PRN" | "AUX" | "NUL") && !((reserved.starts_with("COM") || reserved.starts_with("LPT")) && reserved.len() == 4 && reserved.ends_with(|c: char| c.is_ascii_digit())) &&
        matches!(Path::new(part).components().next(), Some(Component::Normal(_))), "无效的 Obsidian 文件名或子目录：{part}");
    Ok(())
}

/// The root itself must exist. A disconnected drive must not silently become a new vault.
pub(super) fn folder(config: &Config, relative: &str, create: bool) -> Result<PathBuf> {
    let mut path = config.vault.clone();
    ensure!(path.is_absolute(), "请先选择 Obsidian 仓库。");
    let m = fs::symlink_metadata(&path).with_context(|| format!("无法读取仓库：{}", path.display()))?;
    ensure!(!link(&m) && m.is_dir(), "请选择真实的仓库目录，不能使用符号链接。");
    for part in relative.split('/') {
        component(part)?;
        path.push(part);
        if create && !path.try_exists()? { fs::create_dir(&path)? }
        let m = fs::symlink_metadata(&path).with_context(|| format!("无法读取目录：{}", path.display()))?;
        ensure!(m.is_dir() && !link(&m), "不能通过链接访问仓库子目录。");
    }
    Ok(path)
}

pub(super) fn read(path: &Path, limit: u64) -> Result<Option<Vec<u8>>> {
    let m = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    ensure!(m.is_file() && !link(&m) && m.len() <= limit, "文件过大、不是普通文件或是链接：{}", path.display());
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(limit + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() as u64 <= limit, "文件过大。");
    Ok(Some(bytes))
}

/// Stage next to the target, recheck the exact bytes just before replacing it.
/// For a new file, a racing creator wins and we report a conflict.
pub(super) fn publish(path: &Path, old: Option<&[u8]>, data: &[u8]) -> Result<()> {
    let temp = path.with_file_name(format!(".{}.tmp", crate::model::new_id("wisp")));
    let mut out = fs::File::create_new(&temp)?;
    let result = (|| -> Result<()> {
        out.write_all(data)?;
        if old.is_some() { out.set_permissions(fs::symlink_metadata(path)?.permissions())? }
        out.sync_all()?;
        drop(out);
        if let Some(before) = old {
            ensure!(read(path, MAX_NOTE)?.as_deref() == Some(before), "保存期间文件已更改，请重新预览。");
            fs::rename(&temp, path)?;
        } else {
            fs::hard_link(&temp, path).context("无法安全地新建文件，目标已存在或磁盘不支持硬链接。")?;
        }
        Ok(())
    })();
    let _ = fs::remove_file(temp);
    result
}

pub(super) fn image(config: &Config, attachment: &crate::notes::Attachment) -> Result<()> {
    component(&attachment.name)?;
    let directory = folder(config, &format!("{}/Attachments", config.folder), true)?;
    let path = directory.join(&attachment.name);
    match read(&path, attachment.bytes.len() as u64)? {
        Some(b) if b == attachment.bytes => Ok(()),
        Some(_) => bail!("同名图片内容不同，已停止保存。"),
        None => publish(&path, None, &attachment.bytes),
    }
}

/// Bounded, on-demand search. No persistent index and no paths from a model.
/// Return only snippets with their source, never the enclosing absolute path.
pub fn search(config: &Config, query: &str) -> Result<Vec<Hit>> {
    ensure!(!config.search.is_empty(), "未授权检索 Obsidian 笔记。");
    let words = crate::figure::search_words(query);
    ensure!(!words.is_empty() && words.len() <= 12 && query.len() <= 512, "请输入 1 到 12 个检索词。");
    let start = folder(config, &config.search, false)?;
    let mut pending = vec![start];
    let mut hits = vec![];
    let mut budget = 64 * 1024 * 1024;
    let mut remaining = 20_000;
    while let Some(dir) = pending.pop() {
        for item in fs::read_dir(&dir)? {
            ensure!(remaining > 0, "目录过大，请缩小检索范围。");
            remaining -= 1;
            let item = item?;
            let path = item.path();
            if item.file_name().to_string_lossy().starts_with('.') { continue }
            let meta = fs::symlink_metadata(&path)?;
            if link(&meta) { continue }
            if meta.is_dir() { pending.push(path); continue }
            if !meta.is_file() || !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("md")) || meta.len() > MAX_NOTE { continue }
            ensure!(meta.len() <= budget, "目录过大，请缩小检索范围。");
            budget -= meta.len();
            let Some(raw) = read(&path, MAX_NOTE)? else { continue };
            let Ok(text) = String::from_utf8(raw) else { continue };
            let name = path.strip_prefix(&config.vault)?.to_string_lossy().replace('\\', "/");
            let lower = text.to_lowercase();
            let title = name.to_lowercase();
            if !words.iter().all(|w| lower.contains(w) || title.contains(w)) { continue }
            let score = words.iter().map(|w| lower.matches(w).take(20).count() + usize::from(title.contains(w)) * 20).sum::<usize>();
            let at = words.iter().filter_map(|w| lower.find(w)).min().unwrap_or(0);
            let skip = lower[..at].chars().count().saturating_sub(100);
            let excerpt = text.chars().skip(skip).take(450).collect::<String>();
            hits.push((score, Hit { path: name, excerpt }));
            hits.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.path.cmp(&y.path)));
            hits.truncate(8);
        }
    }
    Ok(hits.into_iter().map(|(_, hit)| hit).collect())
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Hit {
    pub path: String,
    pub excerpt: String,
}
