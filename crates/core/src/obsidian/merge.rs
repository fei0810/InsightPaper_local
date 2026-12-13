//! Merge only the region we generated. Personal notes have their own common
//! ancestor. Text outside the region (including previously exported questions)
//! is never rendered again. A changed generated region stops the write.

use super::{Config, Fields, Record, digest, render::*};
use anyhow::{Result, ensure, bail};
use serde_json::Value;
use std::collections::BTreeMap;

/// JSON scalars and inline arrays are valid YAML. Only replace changed properties.
/// Leave unknown keys, formatting, comments and extra tags authored in the vault.
fn frontmatter(old: &str, base: &Fields, new: &Fields) -> Result<String> {
    let mut text = old.to_string();
    let parsed: BTreeMap<String, serde_yaml::Value> = serde_yaml::from_str(old)?;
    for (key, prior) in base {
        let value = new.iter().find(|(k, _)| k == key).map(|(_, v)| v);
        let current = parsed.get(key);
        if matches!(key.as_str(), "wisp_id" | "wisp_library") {
            ensure!(current == Some(&serde_yaml::to_value(prior)?), "文件的文献或文献库标识已变更。");
        }
        if value == Some(prior) { continue }
        let mut replacement = value.cloned();
        if current != Some(&serde_yaml::to_value(prior)?) {
            if key == "tags" && let Some(tags) = current.and_then(|v| v.as_sequence()) {
                let mut next = value.and_then(Value::as_array).cloned().unwrap_or_default();
                for tag in tags {
                    let item = serde_json::to_value(tag)?;
                    if !prior.as_array().is_some_and(|old| old.contains(&item)) && !next.contains(&item) { next.push(item) }
                }
                replacement = Some(Value::Array(next));
            } else if current == value.map(serde_yaml::to_value).transpose()?.as_ref() {
                continue
            } else {
                bail!("属性「{key}」两端均有变更，请先核对。")
            }
        }
        // Replace a plain one-line field or an Obsidian-style block array.
        // Ambiguous YAML (anchors, flow maps, inline comments) needs a person.
        let prefix = format!("{key}:");
        let offset = text.lines().position(|line| line.starts_with(&prefix)).ok_or_else(|| anyhow::anyhow!("请检查属性：{key}"))?;
        let mut lines: Vec<_> = text.lines().map(str::to_string).collect();
        let mut end = offset + 1;
        while end < lines.len() && (lines[end].starts_with(' ') || lines[end].starts_with("- ")) { end += 1 }
        ensure!(!lines[offset..end].iter().any(|line| line.trim_start().starts_with('#') || line.contains(" #")), "属性「{key}」含有注释，请先核对。");
        lines.splice(offset..end, replacement.map(|val| format!("{key}: {val}")));
        text = lines.join("\n");
    }
    for (key, value) in new {
        if base.iter().any(|(k, _)| k == key) { continue }
        ensure!(!parsed.contains_key(key), "新属性与已有属性「{key}」重名。");
        text.push_str(&format!("\n{key}: {value}"));
    }
    Ok(text)
}

pub(super) struct Draft {
    pub text: String,
    /// Only set when Obsidian changed the editable block and Wisp did not.
    pub pull: Option<String>,
}

fn split<'a>(text: &'a str, start: &str, end: &str) -> Result<(&'a str, &'a str, &'a str)> {
    ensure!(text.matches(start).count() == 1 && text.matches(end).count() == 1, "笔记标记缺失或重复，请核对原文件。");
    let (head, tail) = text.split_once(start).unwrap();
    let Some((body, tail)) = tail.split_once(end) else { bail!("笔记标记的顺序已变更。") };
    Ok((head, body, tail))
}

pub(super) fn merge(config: &Config, previous: Option<(&Record, &str)>, next: &mut Record, generated: &str, local: Option<&str>, extra: &str) -> Result<Draft> {
    let mut pull = None;
    let mut personal = local.unwrap_or_default().replace("\r\n", "\n");
    let mut crlf = false;
    let (head, tail) = if let Some((base, raw)) = previous {
        crlf = raw.contains("\r\n");
        let raw = raw.replace("\r\n", "\n");
        let (head, body, tail) = split(&raw, START, END)?;
        let Some((yaml, after)) = head.strip_prefix("---\n").and_then(|s| s.split_once("\n---\n")) else { bail!("笔记的 YAML 属性区缺失。") };
        let yaml = frontmatter(yaml, &base.fields, &next.fields)?;
        let managed = if !base.personal.is_empty() {
            let (before, remote, after) = split(body, NOTES, AFTER)?;
            ordinary(remote)?;
            // Saving just a conversation must leave the existing notes block and
            // its common ancestor untouched, even when two-way sync is enabled.
            if local.is_none() {
                personal = remote.to_string();
            } else if digest(remote) != base.personal && personal != remote {
                let short = |s: &str| s.chars().take(600).collect::<String>();
                ensure!(config.two_way && digest(&personal) == base.personal,
                    "「我的笔记」有冲突，未覆盖。请手动合并后让两端内容一致，或仅在 Obsidian 有改动时开启双向同步。\n\nWisp Study\n{}\n\nObsidian\n{}", short(&personal), short(remote));
                personal = remote.to_string();
                pull = Some(personal.clone());
            }
            format!("{before}{SLOT}{after}")
        } else { body.to_string() };
        ensure!(digest(&managed) == base.body || managed == generated,
            "自动生成区已被编辑，未覆盖。请将手写内容移到区域外并还原改动。\n\nObsidian\n{}\n\nWisp Study\n{}",
            managed.chars().take(400).collect::<String>(), generated.chars().take(400).collect::<String>());
        (format!("---\n{yaml}\n---\n{after}"), tail.to_string())
    } else {
        let yaml = next.fields.iter().map(|(k, v)| format!("{k}: {v}")).collect::<Vec<_>>().join("\n");
        (format!("---\n{yaml}\n---\n\n"), format!("\n\n{QUESTIONS}\n\n## 我的思考\n\n"))
    };
    next.body = digest(generated);
    let mut body = generated.to_string();
    if generated.contains(SLOT) {
        ordinary(&personal)?;
        if local.is_some() { next.personal = digest(&personal) }
        body = generated.replace(SLOT, &format!("{NOTES}{personal}{AFTER}"));
    }
    ordinary(extra)?;
    let tail = if extra.is_empty() { tail } else {
        ensure!(tail.matches(QUESTIONS).count() == 1, "问答插入标记缺失或重复。");
        tail.replacen(QUESTIONS, &format!("{}\n\n{QUESTIONS}", extra.trim()), 1)
    };
    let text = format!("{head}{START}{body}{END}{tail}");
    // Reject malformed user content before introducing an ambiguous file.
    split(&text, START, END)?;
    Ok(Draft { text: if crlf { text.replace('\n', "\r\n") } else { text }, pull })
}
