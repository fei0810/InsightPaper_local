//! Proposed integration tests for crates/core/tests/. Fixtures are synthetic.
use wisp_core::{cite::Style, docx, manuscript, model, restyle, store::Store};

fn inspect(bytes: &[u8]) -> restyle::Inspected {
    restyle::inspect(bytes, &[], &[], None).unwrap()
}

fn assert_sources(view: &restyle::Inspected, expected: &[&str]) {
    let mut actual = Vec::new();
    for group in &view.citations {
        assert_eq!(group.kind, "field");
        assert!(group.problem.is_empty(), "{:?}", group.problem);
        for item in &group.cites {
            let entry = view.entries.iter().find(|e| e.id == item.id).unwrap();
            let doi = entry.record.as_ref().unwrap()["DOI"].as_str().unwrap();
            actual.push(doi.strip_prefix("10.5555/wisp-fixture-").unwrap());
        }
    }
    assert_eq!(actual.as_slice(), expected);
}

#[test]
fn zero_does_not_identify_a_work() {
    let view = inspect(include_bytes!("fixtures/endnote/01-zero.docx"));
    assert_sources(&view, &["a", "b", "a"]);
    assert_eq!(view.entries.len(), 2);
}

#[test]
fn nul_after_complete_xml_is_not_a_cut() {
    for bytes in [
        &include_bytes!("fixtures/endnote/02-nul.docx")[..],
        &include_bytes!("fixtures/endnote/03-clean.docx")[..],
    ] {
        assert_sources(&inspect(bytes), &["a", "b"]);
        assert!(restyle::unreadable_fields(bytes).unwrap().is_empty());
    }
}

#[test]
fn missing_closing_tag_remains_a_cut() {
    let bytes = include_bytes!("fixtures/endnote/04-truncated.docx");
    assert_eq!(restyle::unreadable_fields(bytes).unwrap().len(), 1);
    assert!(
        inspect(bytes)
            .citations
            .iter()
            .any(|c| c.problem.contains(restyle::CUT))
    );
}

fn check_export(bytes: &[u8], expected: &[&str], records: usize, table: usize) {
    let draft =
        manuscript::from_word_file(bytes, &docx::read(bytes).unwrap(), "fixture.docx", None);
    let root = std::env::temp_dir().join(model::new_id("endnote-regression"));
    let mut store = Store::in_memory(&root).unwrap();
    let doc = store
        .import_manuscript(&draft, "docx", "fixture.docx", Some(bytes))
        .unwrap();
    let (word, _) = store
        .manuscript_word_for_endnote(&doc, &[], "Test", Style::Numeric)
        .unwrap();
    let rows = store
        .manuscript_endnote_records(&doc, Style::Numeric)
        .unwrap();
    assert_eq!(rows.len(), records, "missing or duplicated library records");
    let view = inspect(&word.bytes);
    assert_sources(&view, expected);
    assert_eq!(
        view.citations.iter().filter(|c| c.place == "table").count(),
        table
    );
    assert_eq!(view.entries.len(), records);
    assert_eq!(view.list.as_ref().map(|r| r.len()), Some(records));
    // The bibliography and the .enl export must identify the same sources.
    for entry in &view.entries {
        let doi = entry.record.as_ref().unwrap()["DOI"].as_str().unwrap();
        assert_eq!(rows.iter().filter(|(_, xml)| xml.contains(doi)).count(), 1);
    }
    drop(store);
    let _ = std::fs::remove_file(root.join("manuscripts").join(format!("{}.docx", doc.id)));
    let _ = std::fs::remove_dir(root.join("manuscripts"));
    let _ = std::fs::remove_dir(root);
}

#[test]
fn shared_and_table_only_records_survive() {
    check_export(
        include_bytes!("fixtures/endnote/05-table.docx"),
        &["a", "a", "b", "c"],
        3,
        2,
    );
}

#[test]
fn same_doi_with_and_without_record_number_is_one_work() {
    check_export(
        include_bytes!("fixtures/endnote/06-mixed.docx"),
        &["a", "a", "c"],
        2,
        1,
    );
}

#[test]
fn no_body_citations_is_still_a_manuscript_with_citations() {
    check_export(include_bytes!("fixtures/endnote/07-only-table.docx"), &["b"], 1, 1);
}
