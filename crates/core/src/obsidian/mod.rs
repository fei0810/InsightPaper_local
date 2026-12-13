//! Local Obsidian integration. Permissions live in the user's settings, never
//! in a portable library. The library knows only a scope hash and relative names.

mod vault;
mod render;
mod merge;
#[cfg(test)]
mod tests;

use crate::{cite, libraries::LibraryInfo, model::Paper, notebook, notes::{self, Selection}, reflist, store::Store};
use anyhow::{Result, ensure};
use rusqlite::params;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::{BTreeMap, BTreeSet, HashMap}, path::{Path, PathBuf}};
pub use vault::{Hit, search};

const INDEX_ID: &str = "@index";
type Fields = Vec<(String, Value)>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Config {
    pub vault: PathBuf,
    pub folder: String,
    pub filename: String,
    pub template: String,
    pub fields: String,
    pub automatic: bool,
    pub two_way: bool,
    /// Empty means the assistant may not read any files in this vault.
    pub search: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            vault: PathBuf::new(), folder: "Literature".into(), filename: "{{citekey}}".into(),
            fields: "title, authors, year, journal, doi, pmid, citekey, tags, status".into(),
            template: "# {{title}}\n\n{{source}}\n\n{{abstract}}\n\n{{notes}}\n\n{{annotations}}\n\n{{topics}}\n\n{{related}}".into(),
            automatic: false, two_way: false, search: String::new(),
        }
    }
}

fn digest(text: &str) -> String { format!("{:x}", Sha256::digest(text.as_bytes())) }

/// A copy or an import of a library does not inherit a grant by sharing its ID.
pub fn setting_key(info: &LibraryInfo) -> String { digest(&format!("{}\0{}", info.id, info.dir.display())) }

/// Tool callers can name a library, never a vault, folder or permission.
pub fn configured(info: &LibraryInfo) -> Result<Config> {
    let mut settings = crate::settings::Settings::load(&crate::settings::settings_file())?;
    settings.obsidian.remove(&setting_key(info)).ok_or_else(|| anyhow::anyhow!("请先在桌面端的「笔记」中设置 Obsidian 仓库。"))
}

impl Config {
    pub fn scope(&self) -> String { digest(&format!("{}\0{}", self.vault.display(), self.folder)) }

    pub fn validate(&self) -> Result<()> {
        for part in self.folder.split('/') { vault::component(part)? }
        // Validate the real root, but do not create anything just to preview.
        let mut path = self.vault.clone();
        ensure!(path.is_absolute() && path.is_dir() && !path.is_symlink(), "请选择本机的 Obsidian 仓库目录。");
        for part in self.folder.split('/') {
            path.push(part);
            if !path.try_exists()? { break }
            ensure!(!path.is_symlink() && path.is_dir(), "仓库中有无效的目录或符号链接。");
        }
        if !self.search.is_empty() { vault::folder(self, &self.search, false)?; }
        let info = LibraryInfo::default();
        let p = Paper { id: "P".into(), title: "Title".into(), journal: "Journal".into(), year: Some(2026), ..Default::default() };
        render::filename(self, &p, "Author2026")?;
        render::properties(self, &info, &p, "Author2026")?;
        render::paper(self, &info, &p, "Author2026", &p.title, true, &[], &[])?;
        Ok(())
    }

    pub fn url(&self, stem: &str) -> Result<String> {
        vault::component(stem)?;
        let mut path = self.vault.clone();
        // Part by part, so that the system's own separator stands between them all: on Windows a folder of several parts
        // joined whole keeps its slashes among the backslashes.
        for part in self.folder.split('/') {
            vault::component(part)?;
            path.push(part);
        }
        path.push(format!("{stem}.md"));
        Ok(format!("obsidian://open?path={}", crate::lookup::encode(&path.to_string_lossy()).replace('/', "%2F")))
    }
}

/// One save includes exactly the questions selected this time. A library export
/// does not imply consent to export conversations. Sync touches only bound files.
#[derive(Clone, Debug)]
pub enum Job {
    One { selection: Selection, title: String },
    All,
    Sync,
}

#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub written: usize,
    pub unchanged: usize,
    pub imported: usize,
    pub errors: Vec<String>,
    pub url: String,
    pub preview: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize, PartialEq)]
struct Record {
    stem: String,
    title: String,
    fields: Fields,
    body: String,
    /// Empty when the person did not choose to save personal notes.
    personal: String,
    questions: BTreeSet<String>,
}

impl Store {
    /// The UI's open connection sees its own writes in total_changes and all
    /// other writers' commits in data_version. No vault polling for push only.
    pub fn obsidian_version(&self) -> Result<(u64, i64)> {
        Ok((self.db.total_changes(), self.data_version()?))
    }

    pub fn obsidian_links(&self) -> Result<BTreeMap<(String, String), String>> {
        let mut stmt = self.db.prepare("SELECT scope,subject,stem FROM obsidian_notes")?;
        Ok(stmt.query_map([], |row| Ok(((row.get(0)?, row.get(1)?), row.get(2)?)))?.collect::<rusqlite::Result<_>>()?)
    }

    fn obsidian_records(&self, scope: &str) -> Result<BTreeMap<String, Record>> {
        let mut stmt = self.db.prepare("SELECT subject,record FROM obsidian_notes WHERE scope=?1")?;
        let records = stmt.query_map([scope], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?;
        let mut held = BTreeMap::new();
        for row in records {
            let (id, text) = row?;
            let record: Record = serde_json::from_str(&text)?;
            vault::component(&record.stem)?;
            held.insert(id, record);
        }
        Ok(held)
    }
}

struct Pending {
    id: String,
    record: Record,
    generated: String,
    local: Option<String>,
    extra: String,
    images: Vec<notes::Attachment>,
}

impl Pending {
    fn write(mut self, store: &mut Store, config: &Config, base: Option<&Record>, folder: &Path, preview: bool, report: &mut Report) -> Result<()> {
        let name = &self.record.stem;
        vault::component(name)?;
        let path = folder.join(format!("{name}.md"));
        let bytes = vault::read(&path, vault::MAX_NOTE)?;
        ensure!(base.is_some() || bytes.is_none(), "文件已存在，未覆盖：{}", path.display());
        ensure!(base.is_none() || bytes.is_some(), "文件已移动或删除，请还原后再同步：{}", path.display());
        let raw = bytes.as_deref().map(std::str::from_utf8).transpose()?;
        let draft = merge::merge(config, base.zip(raw), &mut self.record, &self.generated, self.local.as_deref(), &self.extra)?;
        ensure!(draft.text.len() as u64 <= vault::MAX_NOTE, "笔记超过 4 MiB。");
        if preview { report.preview = draft.text; return Ok(()) }
        for image in &self.images { vault::image(config, image)? }
        let changed = raw != Some(&draft.text);
        if !changed && base == Some(&self.record) && draft.pull.is_none() { report.unchanged += 1; return Ok(()) }
        // Compare-and-set only the notes column. Never write a stale paper
        // snapshot over metadata that changed while this job was running.
        let tx = store.db.transaction()?;
        if let Some(note) = &draft.pull {
            ensure!(tx.execute("UPDATE papers SET notes=?1, updated_at=?2 WHERE id=?3 AND notes=?4 AND id NOT IN (SELECT paper_id FROM trashed_papers)",
                params![note, crate::time::now_iso(), self.id, self.local])? == 1, "同步期间本地笔记有变化，请重试。");
        }
        tx.execute("INSERT INTO obsidian_notes (scope,subject,stem,record) VALUES (?1,?2,?3,?4) ON CONFLICT(scope,subject) DO UPDATE SET stem=excluded.stem,record=excluded.record",
            params![config.scope(), self.id, self.record.stem, serde_json::to_string(&self.record)?])?;
        if changed { vault::publish(&path, bytes.as_deref(), draft.text.as_bytes())? }
        else { ensure!(vault::read(&path, vault::MAX_NOTE)? == bytes, "同步期间 Obsidian 笔记有变化，请重试。") }
        tx.commit()?;
        if draft.pull.is_some() { report.imported += 1 }
        if changed { report.written += 1 } else { report.unchanged += 1 }
        Ok(())
    }
}

fn selected(store: &Store, info: &LibraryInfo, selection: &Selection, record: &mut Record) -> Result<(String, Vec<notes::Attachment>)> {
    let mut extra = String::new();
    let mut images = vec![];
    if selection.conversations.is_empty() { return Ok((extra, images)) }
    notes::questions(store, selection, &mut images, |conversation, number, heading, markdown| {
        let key = digest(&format!("{}\0{number}", conversation.id));
        if !record.questions.insert(key) { return }
        let resolve = |library: &str, paper: &str, n: usize| {
            if library != info.id { return None }
            store.paper_files(paper).ok()?.into_iter().filter(|f| f.kind != "fulltext" && f.format == "pdf").nth(n.checked_sub(1)?).map(|f| f.id)
        };
        let text = crate::remote::shown(markdown, &conversation.transcript.sources, &info.id, &resolve);
        extra.push_str(&format!("\n\n{heading}\n\n{}", text.trim()));
    })?;
    images.retain(|a| extra.contains(&format!("({})", a.name)));
    for a in &images { extra = extra.replace(&format!("({})", a.name), &format!("(Attachments/{})", a.name)) }
    Ok((extra, images))
}

pub fn run(store: &mut Store, info: &LibraryInfo, config: &Config, job: &Job, preview: bool) -> Result<Report> {
    config.validate()?;
    let _lock = if preview { None } else { Some(store.lock_notes()?) };
    let records = store.obsidian_records(&config.scope())?;
    let mut report = Report::default();
    if matches!(job, Job::Sync) && records.is_empty() { return Ok(report) }
    let folder = if preview && records.is_empty() { config.vault.join(&config.folder) } else { vault::folder(config, &config.folder, !preview)? };
    let mut papers = store.list_papers()?;
    let count = papers.len();
    papers.extend(store.inbox()?);
    let trash = store.list_trash()?;
    let keys = cite::Index::new(&papers, trash.iter().map(|t| &t.paper), &store.cite_keys()?);
    let mut names: BTreeMap<_, _> = records.iter().map(|(id, r)| (id.clone(), r.stem.clone())).collect();
    let mut chosen = vec![];
    let mut selection = Selection::default();
    let mut title = String::new();
    match job {
        Job::One { selection: pick, title: custom } => {
            selection = pick.clone();
            title = custom.trim().to_string();
            ensure!(selection.paper_id.is_empty() || papers.iter().any(|p| p.id == selection.paper_id), "文献不存在或已移入回收站。");
            ensure!(!selection.paper_id.is_empty() || !selection.conversations.is_empty(), "请先选择要保存的问答。");
            chosen.push(selection.paper_id.clone());
        }
        Job::All => chosen.extend(papers[..count].iter().map(|p| p.id.clone())),
        Job::Sync => chosen.extend(papers.iter().filter(|p| records.contains_key(&p.id)).map(|p| p.id.clone())),
    }
    let by_id: HashMap<_, _> = papers.iter().map(|p| (p.id.as_str(), p)).collect();
    let mut reserved: BTreeSet<_> = names.values().map(|n| n.to_lowercase()).collect();
    for id in &chosen {
        if names.contains_key(id) { continue }
        let mut name = if id.is_empty() { render::CHAT.into() } else { render::filename(config, by_id[id.as_str()], keys.key(id).unwrap_or(id))? };
        if !reserved.insert(name.to_lowercase()) {
            name = format!("{name}-{}", &digest(id)[..10]);
            ensure!(reserved.insert(name.to_lowercase()), "笔记文件名冲突。");
        }
        names.insert(id.clone(), name);
    }
    let mut marks: HashMap<String, Vec<notebook::Entry>> = HashMap::new();
    let only = if chosen.len() == 1 { chosen[0].as_str() } else { "" };
    let files = if only.is_empty() { store.list_files()? } else { store.paper_files(only)? };
    for mark in notebook::entries(&papers.iter().collect::<Vec<_>>(), &files, store.pdf_annotations(only, "")?) {
        if mark.kind != notebook::Kind::Note { marks.entry(mark.paper_id.clone()).or_default().push(mark) }
    }
    for entries in marks.values_mut() { entries.sort_by(|a, b| (a.attachment, a.page, &a.id).cmp(&(b.attachment, b.page, &b.id))) }
    let lists = store.reference_lists()?;
    let shelf = reflist::Shelf::of(&papers);
    let mut bound: BTreeMap<_, _> = records.iter().map(|(k, r)| (k.clone(), r.stem.clone())).collect();
    for id in chosen {
        let base = records.get(&id);
        let stem = names[&id].clone();
        let save = |store: &mut Store, report: &mut Report| -> Result<()> {
            let mut record = base.cloned().unwrap_or_else(|| Record { stem: stem.clone(), ..Record::default() });
            let (extra, images) = selected(store, info, &selection, &mut record)?;
            let (generated, local) = if id.is_empty() {
                if !title.is_empty() { record.title = title.clone() }
                record.fields = vec![("wisp_library".into(), json!(info.id))];
                let label = if record.title.is_empty() { format!("{} · 文献库问答", info.name) } else { record.title.clone() };
                (format!("# {label}"), None)
            } else {
                let p = by_id[id.as_str()];
                let key = keys.key(&id).unwrap_or(&id);
                if !title.is_empty() { record.title = if title == p.title { String::new() } else { title.clone() } }
                let personal = !record.personal.is_empty() || match job {
                    Job::One { .. } => selection.include_notes.unwrap_or(true),
                    Job::All => true,
                    Job::Sync => false,
                };
                let title = if record.title.is_empty() { &p.title } else { &record.title };
                let mut related = BTreeSet::new();
                for entry in lists.get(&id).into_iter().flat_map(|list| &list.entries) {
                    if let Some(other) = shelf.holds(entry) && other != id && let Some(name) = names.get(&other) {
                        related.insert(format!("- {}", render::link(config, name, &by_id[other.as_str()].title)));
                    }
                }
                record.fields = render::properties(config, info, p, key)?;
                let body = render::paper(config, info, p, key, title, personal, marks.get(&id).map_or(&[], Vec::as_slice), &related.into_iter().collect::<Vec<_>>())?;
                let update_notes = !matches!(job, Job::One { .. }) || selection.include_notes != Some(false);
                (body, update_notes.then(|| p.notes.clone()))
            };
            render::ordinary(&generated.replacen(render::SLOT, "", 1))?;
            Pending { id: id.clone(), record, generated, local, extra, images }.write(store, config, base, &folder, preview, report)
        };
        if let Err(e) = save(store, &mut report) {
            if matches!(job, Job::One { .. }) { return Err(e.context(stem)) }
            report.errors.push(format!("{stem} · {e:#}"));
        } else {
            if matches!(job, Job::One { .. }) { report.url = config.url(&stem)? }
            bound.insert(id, stem);
        }
    }
    if !matches!(job, Job::One { .. }) && (matches!(job, Job::All) || records.contains_key(INDEX_ID)) {
        let record = Record { stem: render::INDEX.into(), fields: vec![("wisp_library".into(), json!(info.id))], ..Record::default() };
        let generated = render::index(config, info, &papers, &bound);
        render::ordinary(&generated)?;
        let index = Pending { id: INDEX_ID.into(), record, generated, local: None, extra: String::new(), images: vec![] };
        match index.write(store, config, records.get(INDEX_ID), &folder, preview, &mut report) {
            Ok(()) => report.url = config.url(render::INDEX)?,
            Err(e) => report.errors.push(format!("{} · {e:#}", render::INDEX)),
        }
    }
    Ok(report)
}
