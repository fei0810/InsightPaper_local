use super::*;
use crate::{ai::{Said, Transcript}, annotation::Kind, libraries, model::new_id, notes::Questions, store::Conversation};
use std::fs;

struct Fixture {
    root: PathBuf,
    info: LibraryInfo,
    store: Store,
    config: Config,
    paper: Paper,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(new_id("vault-test"));
        let info = libraries::create(&root, "课题组", "", "blue").unwrap();
        let mut store = Store::open(&info.dir).unwrap();
        let paper = store.add_paper(Paper {
            title: "Study: a \"trial\"".into(), year: Some(2025), authors: "Zhang, Jia; Li, Wei".into(),
            tags: vec!["trial".into()], notes: "Original\n\nSecond paragraph".into(), ..Default::default()
        }).unwrap();
        let config = Config { vault: root.join("My Vault"), ..Config::default() };
        fs::create_dir(&config.vault).unwrap();
        Self { root, info, store, config, paper }
    }
    fn one(&self) -> Job {
        Job::One { selection: Selection { paper_id: self.paper.id.clone(), ..Default::default() }, title: String::new() }
    }
    fn run(&mut self, job: Job) -> Result<Report> { run(&mut self.store, &self.info, &self.config, &job, false) }
    fn path(&self) -> PathBuf { self.config.vault.join(&self.config.folder).join("Zhang2025.md") }
    fn text(&self) -> String { fs::read_to_string(self.path()).unwrap() }
    fn clean(self) { drop(self.store); fs::remove_dir_all(self.root).unwrap() }
}

/// The end of a link to a file of the vault: the system's path, its separators encoded (`/`, on Windows `\`).
fn linked(parts: &[&str]) -> String { parts.join(if cfg!(windows) { "%5C" } else { "%2F" }) }

#[test]
fn preview_is_read_only_and_writes_keep_ids_user_fields_and_thoughts() {
    let mut f = Fixture::new();
    let job = f.one();
    let doc = run(&mut f.store, &f.info, &f.config, &job, true).unwrap().preview;
    assert!(!f.path().parent().unwrap().exists());
    assert!(f.store.obsidian_links().unwrap().is_empty());
    assert!(doc.contains("year: 2025") && doc.contains("[[Topics/trial|trial]]") && doc.contains("wisp-study://open?"));
    assert!(f.run(job.clone()).unwrap().url.ends_with(&linked(&["My%20Vault", "Literature", "Zhang2025.md"])));
    assert_eq!(f.text(), doc);
    let text = doc.replace("tags: [\"trial\"]", "tags:\n  - trial\n  - personal\nrating: 5") + "\n[[My link]]\n";
    fs::write(f.path(), &text).unwrap();
    assert_eq!(f.run(job.clone()).unwrap().unchanged, 1);
    assert_eq!(f.text(), text);
    f.paper.notes = "New notes".into();
    f.paper.year = Some(2026);
    f.paper.tags.push("changed".into());
    f.store.save_paper(&mut f.paper).unwrap();
    assert_eq!(f.run(Job::Sync).unwrap().written, 1);
    let result = f.text();
    for word in ["year: 2026", "New notes", "changed", "personal", "rating: 5", "[[My link]]"] { assert!(result.contains(word), "{word}: {result}") }
    assert_eq!(f.run(job).unwrap().unchanged, 1);
    f.clean();
}

#[test]
fn only_personal_notes_flow_back_and_conflicting_edits_stop() {
    let mut f = Fixture::new();
    f.run(f.one()).unwrap();
    let external = f.text().replace("Original", "Obsidian");
    fs::write(f.path(), &external).unwrap();
    assert!(f.run(f.one()).is_err());
    assert_eq!(f.store.get_paper(&f.paper.id).unwrap().notes, f.paper.notes);
    f.config.two_way = true;
    assert_eq!(f.run(Job::Sync).unwrap().imported, 1);
    assert_eq!(f.store.get_paper(&f.paper.id).unwrap().notes, "Obsidian\n\nSecond paragraph");
    assert_eq!(f.run(Job::Sync).unwrap().imported, 0);
    let next = external.replace("Obsidian", "External");
    fs::write(f.path(), &next).unwrap();
    f.paper.notes = "Local".into();
    f.store.save_paper(&mut f.paper).unwrap();
    let report = f.run(Job::Sync).unwrap();
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains("External") && report.errors[0].contains("Local"));
    assert_eq!(f.text(), next);
    assert_eq!(f.store.get_paper(&f.paper.id).unwrap().notes, "Local");
    fs::write(f.path(), external.replace("## 我的笔记", "## Edited")).unwrap();
    assert!(f.run(f.one()).is_err());
    assert!(f.text().contains("## Edited"));
    f.clean();
}

#[test]
fn a_batch_exports_unmarked_papers_and_stable_pdf_blocks_and_preserves_an_index() {
    let mut f = Fixture::new();
    let other = f.store.add_paper(Paper { title: "Second work".into(), doi: "10.1234/abc".into(), authors: "Li, Wei".into(), year: Some(2021), ..Default::default() }).unwrap();
    f.store.save_deposited(&f.paper.id, &[crate::reflist::Entry { text: other.title.clone(), doi: other.doi.clone(), ..Default::default() }]).unwrap();
    let pdf = f.root.join("supp.pdf");
    fs::write(&pdf, b"%PDF-1.4 supplementary").unwrap();
    let file = f.store.import_file(&f.paper.id, &pdf, "supplement").unwrap();
    let mark = f.store.add_pdf_annotation(&f.paper.id, &file.id, 4, Kind::Highlight, "Exact quote", &[[1., 2., 3., 4.]]).unwrap();
    let result = f.run(Job::All).unwrap();
    assert_eq!(result.written, 3, "{result:?}");
    let index = f.path().with_file_name("_Wisp Index.md");
    assert!(fs::read_to_string(&index).unwrap().contains("[[Literature/Li2021|Second work]]"));
    let old = f.text();
    assert!(old.contains("[[Literature/Li2021|Second work]]"));
    assert!(old.contains(&format!("page=4&file={}", file.id)) && old.contains("Exact quote"));
    let block = old.lines().find(|s| s.starts_with("^wisp-")).unwrap();
    f.store.update_pdf_annotation_note(&file.id, &mark.id, "New comment").unwrap();
    assert_eq!(f.run(Job::Sync).unwrap().written, 1);
    assert!(f.text().contains(block) && f.text().contains("New comment"));
    fs::write(&index, "Personal index").unwrap();
    assert_eq!(f.run(Job::All).unwrap().errors.len(), 1);
    assert_eq!(fs::read_to_string(index).unwrap(), "Personal index");
    f.clean();
}

#[test]
fn overlapping_selections_add_only_new_questions_and_keep_local_images() {
    let mut f = Fixture::new();
    let mut chat = Conversation { paper_id: f.paper.id.clone(), transcript: Transcript { items: vec![
        Said::User { text: "Question one".into(), images: vec!["image1".into()], files: vec![], prompt: String::new() },
        Said::Answer { text: "Answer one".into() },
        Said::User { text: "Question two".into(), images: vec![], files: vec![], prompt: String::new() },
        Said::Answer { text: "Answer two".into() },
    ], ..Default::default() }, ..Default::default() };
    f.store.save_conversation(&mut chat).unwrap();
    f.store.save_conversation_image(&chat.id, "image1", "image/png", &[1, 2, 3]).unwrap();
    let save = |questions| Job::One { selection: Selection { paper_id: chat.paper_id.clone(), include_notes: Some(false), conversations: vec![Questions { id: chat.id.clone(), questions }] }, title: String::new() };
    f.run(save(vec![1])).unwrap();
    assert!(!f.text().contains("Answer two") && !f.text().contains("Original"));
    f.run(save(vec![1, 2])).unwrap();
    assert_eq!(f.run(save(vec![2])).unwrap().unchanged, 1);
    let text = f.text();
    assert!(text.contains("Attachments/image-") && text.contains("Answer two"));
    assert_eq!(text.matches("Answer one").count(), 1);
    assert!(text.find("Answer one").unwrap() < text.find("Answer two").unwrap());
    assert_eq!(fs::read_dir(f.path().with_file_name("Attachments")).unwrap().count(), 1);
    f.run(f.one()).unwrap();
    assert!(f.text().contains("Original") && f.text().contains("Answer one"));
    f.clean();
}

#[test]
fn excluding_notes_after_the_first_save_neither_publishes_nor_imports_edits() {
    let mut f = Fixture::new();
    let mut chat = Conversation { paper_id: f.paper.id.clone(), transcript: Transcript { items: vec![
        Said::User { text: "Question only".into(), images: vec![], files: vec![], prompt: String::new() },
        Said::Answer { text: "A reply".into() },
    ], ..Default::default() }, ..Default::default() };
    f.store.save_conversation(&mut chat).unwrap();
    let question = Job::One { selection: Selection { paper_id: chat.paper_id, include_notes: Some(false),
        conversations: vec![Questions { id: chat.id, questions: vec![1] }] }, title: String::new() };
    f.run(f.one()).unwrap();
    f.config.two_way = true;
    f.paper.notes = "Private draft".into();
    f.store.save_paper(&mut f.paper).unwrap();
    f.run(question.clone()).unwrap();
    let saved = f.text();
    assert!(saved.contains("A reply") && saved.contains("Original") && !saved.contains("Private draft"));
    fs::write(f.path(), saved.replace("Original", "External")).unwrap();
    assert_eq!(f.run(question.clone()).unwrap().imported, 0);
    assert_eq!(f.run(Job::Sync).unwrap().errors.len(), 1);
    f.paper.notes = "Original\n\nSecond paragraph".into();
    f.store.save_paper(&mut f.paper).unwrap();
    assert_eq!(f.run(question).unwrap().imported, 0);
    assert_eq!(f.store.get_paper(&f.paper.id).unwrap().notes, f.paper.notes);
    assert_eq!(f.run(Job::Sync).unwrap().imported, 1);
    assert!(f.store.get_paper(&f.paper.id).unwrap().notes.starts_with("External"));
    f.clean();
}

#[test]
fn no_clobber_or_escaping_the_chosen_directory_and_search_requires_a_grant() {
    let mut f = Fixture::new();
    fs::create_dir(f.path().parent().unwrap()).unwrap();
    fs::write(f.path(), "Another file").unwrap();
    assert!(f.run(f.one()).is_err());
    assert_eq!(f.text(), "Another file");
    assert!(search(&f.config, "file").is_err());
    f.config.search = "Literature".into();
    fs::write(f.path().with_file_name(".private.md"), "Another file").unwrap();
    fs::write(f.path().with_file_name("paper.txt"), "Another file").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&f.root, f.path().with_file_name("linked")).unwrap();
        std::os::unix::fs::symlink(f.path(), f.path().with_file_name("other.md")).unwrap();
        let bad = Config { folder: "Literature/linked".into(), ..f.config.clone() };
        assert!(bad.validate().is_err());
    }
    let hits = search(&f.config, "ANOTHER file").unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path, "Literature/Zhang2025.md");
    for bad in ["../outside", "/abs", "a\\b", ".obsidian", "bad/../dir", "", "CON"] {
        f.config.folder = bad.into();
        f.config.search = bad.into();
        assert!(f.run(f.one()).is_err());
        assert!(search(&f.config, "file").is_err());
    }
    f.clean();
}

#[test]
fn validation_rejects_unknown_templates_and_duplicate_slots() {
    let mut f = Fixture::new();
    assert!(!f.config.automatic && !f.config.two_way && f.config.search.is_empty());
    for template in ["{{unknown}} {{notes}}", "{{notes}} {{notes}}", "<!-- wisp:begin -->{{notes}}", "{{notes}} {{title", ""] {
        f.config.template = template.into();
        assert!(f.config.validate().is_err(), "{template}");
    }
    f.config.template = "# {{citekey}} · {{year}}\n\n{{notes}}".into();
    f.config.filename = "{{year}} - {{citekey}}".into();
    f.config.fields = "doi, title, url".into();
    f.run(f.one()).unwrap();
    let path = f.path().with_file_name("2025 - Zhang2025.md");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.contains("# Zhang2025 · 2025") && !text.contains("authors:"));
    assert!(text.find("doi:").unwrap() < text.find("title:").unwrap());
    f.config.filename = "replacement".into();
    assert_eq!(f.run(f.one()).unwrap().unchanged, 1);
    fs::rename(&path, path.with_file_name("personal-name.md")).unwrap();
    assert!(f.run(f.one()).is_err());
    assert!(!path.exists());
    f.clean();
}

#[test]
fn vault_scopes_permissions_and_write_races_are_independent() {
    let mut f = Fixture::new();
    let config = f.config.clone();
    let before = f.store.obsidian_version().unwrap();
    f.run(f.one()).unwrap();
    assert_ne!(before, f.store.obsidian_version().unwrap());
    let original = f.text();
    f.config.folder = "Grouped/Reading".into();
    assert_eq!(f.run(Job::Sync).unwrap().written, 0);
    assert!(!f.path().exists());
    assert!(f.run(f.one()).unwrap().url.ends_with(&linked(&["My%20Vault", "Grouped", "Reading", "Zhang2025.md"])));
    assert_ne!(config.scope(), f.config.scope());
    assert_eq!(f.store.obsidian_links().unwrap().len(), 2);
    let mut other = f.info.clone();
    other.dir = other.dir.join("copy");
    assert_ne!(setting_key(&other), setting_key(&f.info));
    let file = f.path();
    fs::write(&file, "a concurrent edit").unwrap();
    assert!(vault::publish(&file, Some(original.as_bytes()), b"should not appear").is_err());
    assert!(vault::publish(&file, None, b"should not appear").is_err());
    assert_eq!(f.text(), "a concurrent edit");
    f.config = config;
    assert_eq!(f.text(), original);
    let lock = f.store.lock_notes().unwrap();
    assert!(f.run(f.one()).is_err());
    drop(lock);
    f.clean();
}

#[test]
fn tool_schemas_do_not_accept_paths_or_allow_a_read_only_write() {
    let tools = crate::tools::catalog();
    let save = tools.iter().find(|item| item.name == "save_note_to_obsidian").unwrap();
    let search = tools.iter().find(|item| item.name == "search_obsidian").unwrap();
    assert!(save.writes && save.confirm && !search.writes);
    for name in [save.name, search.name] {
        assert!(crate::tools::fitted(name, &json!({"path":"/tmp", "query":"test"})).is_err());
    }
    assert!(crate::tools::fitted(save.name, &json!({"markdown":"do not write this"})).is_err());
    assert!(crate::tools::fitted(search.name, &json!({"query":"test", "folder":"ungranted"})).is_err());
}

#[test]
fn library_questions_keep_their_own_file_and_never_appear_in_a_batch() {
    let mut f = Fixture::new();
    let mut chat = Conversation { transcript: Transcript { items: vec![
        Said::User { text: "A library question".into(), images: vec![], files: vec![], prompt: String::new() },
        Said::Answer { text: "A library answer".into() },
    ], ..Default::default() }, ..Default::default() };
    f.store.save_conversation(&mut chat).unwrap();
    f.run(Job::All).unwrap();
    let chat_file = f.path().with_file_name("_Wisp Conversations.md");
    assert!(!chat_file.exists());
    let job = Job::One { selection: Selection { conversations: vec![Questions { id: chat.id.clone(), questions: vec![] }], ..Default::default() }, title: "Lab".into() };
    f.run(job.clone()).unwrap();
    assert_eq!(f.run(job).unwrap().unchanged, 1);
    assert!(!f.text().contains("A library question"));
    let text = fs::read_to_string(chat_file).unwrap();
    assert!(text.contains("# Lab") && text.matches("A library answer").count() == 1);
    f.clean();
}
