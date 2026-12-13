//! Formatting has no filesystem effects. A template is a single pass over fixed
//! names: data from papers, questions and notes is never evaluated as a template.

use super::{Config, Fields, digest, vault};
use crate::{libraries::LibraryInfo, model::{self, Paper}, notebook::{Entry, Kind}, openlink};
use anyhow::{Result, bail, ensure};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const START: &str = "<!-- wisp:begin -->\n";
pub(super) const END: &str = "\n<!-- wisp:end -->";
pub(super) const NOTES: &str = "<!-- wisp:notes -->\n";
pub(super) const AFTER: &str = "\n<!-- wisp:/notes -->";
pub(super) const QUESTIONS: &str = "<!-- wisp:questions -->";
pub(super) const SLOT: &str = "<!-- wisp:slot -->";
pub(super) const INDEX: &str = "_Wisp Index";
pub(super) const CHAT: &str = "_Wisp Conversations";

pub(super) fn ordinary(text: &str) -> Result<()> {
    ensure!(!text.contains("<!-- wisp:"), "正文中有保留的 Wisp 标记，请移除后再保存。");
    Ok(())
}

fn expand(text: &str, values: &[(&str, &str)]) -> Result<String> {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        out.push_str(before);
        let Some((name, tail)) = after.split_once("}}") else { bail!("模板缺少结束标记。") };
        let Some((_, value)) = values.iter().find(|(k, _)| *k == name) else { bail!("未知模板字段：{name}") };
        out.push_str(value);
        rest = tail;
    }
    out.push_str(rest);
    Ok(out)
}

fn safe(text: &str) -> String {
    text.chars().map(|c| if c.is_control() || "/\\:*?\"<>|#^[]%".contains(c) { '-' } else { c }).take(72).collect::<String>().trim_matches([' ', '.']).into()
}

pub(super) fn filename(config: &Config, paper: &Paper, key: &str) -> Result<String> {
    let year = paper.year.map(|y| y.to_string()).unwrap_or_default();
    let name = expand(&config.filename, &[("citekey", key), ("title", &paper.title), ("id", &paper.id), ("year", &year), ("journal", &paper.journal)])?;
    let name = safe(&name);
    vault::component(&name)?;
    ensure!(![INDEX, CHAT].iter().any(|s| name.eq_ignore_ascii_case(s)), "与索引或问答文件重名。");
    Ok(name)
}

pub(super) fn properties(config: &Config, info: &LibraryInfo, p: &Paper, key: &str) -> Result<Fields> {
    let mut out = vec![("wisp_library".into(), json!(info.id)), ("wisp_id".into(), json!(p.id))];
    for field in config.fields.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let value = match field {
            "title" => json!(p.title),
            "authors" => json!(p.authors.split(';').map(str::trim).filter(|a| !a.is_empty()).collect::<Vec<_>>()),
            "year" => json!(p.year),
            "journal" => json!(p.journal),
            "doi" => json!(p.doi),
            "pmid" => json!(p.pmid),
            "url" => json!(p.url),
            "citekey" => json!(key),
            "tags" => json!(p.tags.iter().map(|tag| tag.replace(char::is_whitespace, "-")).collect::<Vec<_>>()),
            "status" => json!(model::label(&model::READINGS, &p.reading)),
            "library" => json!(info.name),
            _ => bail!("未知属性：{field}"),
        };
        ensure!(!out.iter().any(|(k, _)| k == field), "属性重复：{field}");
        out.push((field.to_string(), value));
    }
    Ok(out)
}

fn section(title: &str, body: &str) -> String {
    if body.trim().is_empty() { String::new() } else { format!("## {title}\n\n{}", body.trim()) }
}

fn marks(info: &LibraryInfo, entries: &[Entry]) -> String {
    let mut out = vec![];
    for mark in entries {
        let kind = match mark.kind { Kind::Note => continue, Kind::Highlight => "高亮", Kind::Comment => "批注", Kind::Underline => "下划线" };
        let file = if mark.attachment == 0 { String::new() } else { format!("S{} · ", mark.attachment) };
        let mut url = openlink::paper(&info.id, &mark.paper_id, Some(mark.page));
        url.push_str(&format!("&file={}", crate::lookup::encode(&mark.file)));
        let mut lines = vec![format!("[{file}p.{} · {kind}]({url})", mark.page)];
        for part in [&mark.quote, &mark.note] {
            if !part.trim().is_empty() { lines.push(part.trim().to_string()) }
        }
        let block = &digest(&mark.id)[..20];
        out.push(format!("> {}\n\n^wisp-{block}", lines.join("\n\n").replace('\n', "\n> ")));
    }
    section("原文摘录与批注", &out.join("\n\n"))
}

pub(super) fn link(config: &Config, name: &str, title: &str) -> String {
    let alias = title.split_whitespace().collect::<Vec<_>>().join(" ").replace(['[', ']', '|'], " ");
    format!("[[{}/{name}|{alias}]]", config.folder)
}

pub(super) fn paper(config: &Config, info: &LibraryInfo, p: &Paper, key: &str, title: &str, personal: bool, entries: &[Entry], related: &[String]) -> Result<String> {
    let template = config.template.replace("\r\n", "\n");
    ordinary(&template)?;
    ensure!(template.matches("{{notes}}").count() == 1, "正文模板必须包含且只包含一个 {{notes}}。");
    let url = openlink::paper(&info.id, &p.id, None);
    let source = format!("[在 Wisp Study 中打开]({url})");
    let notes = if personal { section("我的笔记", SLOT) } else { String::new() };
    let mut terms = BTreeSet::new();
    for word in p.tags.iter().chain(p.fields.values().flatten()) {
        let name = safe(word);
        if !name.is_empty() { terms.insert(format!("[[Topics/{name}|{name}]]")); }
    }
    let body = expand(&template, &[
        ("title", title), ("id", &p.id), ("source", &source), ("citekey", key), ("authors", &p.authors), ("journal", &p.journal),
        ("year", &p.year.map(|v| v.to_string()).unwrap_or_default()), ("doi", &p.doi), ("library", &info.name),
        ("abstract", &section("摘要", &p.abstract_text)), ("notes", &notes), ("annotations", &marks(info, entries)),
        ("topics", &section("主题", &terms.into_iter().collect::<Vec<_>>().join(" · "))),
        ("related", &section("相关文献", &related.join("\n"))),
    ])?;
    ordinary(&body.replacen(SLOT, "", 1))?;
    ensure!(body.matches(SLOT).count() == usize::from(personal), "文献包含保留标记。");
    Ok(body.trim().replace("\r\n", "\n"))
}

/// Group by topics, publication year and reading status. Only actual bindings,
/// never predicted names of papers whose first export failed.
pub(super) fn index(config: &Config, info: &LibraryInfo, papers: &[Paper], bound: &BTreeMap<String, String>) -> String {
    let mut out = format!("# {}\n", info.name);
    for (heading, dimension) in [("主题", 0), ("年份", 1), ("阅读状态", 2)] {
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for p in papers {
            let Some(name) = bound.get(&p.id) else { continue };
            let keys = match dimension {
                0 if !p.tags.is_empty() => p.tags.clone(),
                0 => vec!["未分类".into()],
                1 => vec![p.year.map(|y| y.to_string()).unwrap_or_else(|| "年份未知".into())],
                _ => vec![model::label(&model::READINGS, &p.reading).into()],
            };
            for key in keys { groups.entry(key).or_default().push(link(config, name, &p.title)) }
        }
        out.push_str(&format!("\n## {heading}\n"));
        for (key, mut links) in groups {
            links.sort();
            out.push_str(&format!("\n### {key}\n\n- {}\n", links.join("\n- ")));
        }
    }
    if let Some(name) = bound.get("") { out.push_str(&format!("\n{}\n", link(config, name, "文献库问答"))) }
    out
}
