//! What `/citecheck` of a whole paper goes through, and what a model makes of it.
//!
//!     cargo run --release -p wisp_net --example citecheck_probe -- FILE.pdf [--rows]
//!     cargo run --release -p wisp_net --example citecheck_probe -- FILE.pdf --base http://127.0.0.1:3425/v1 --key … --model m
//!         [--with cited.pdf,other.pdf] [--take 8] [--agree] [--cache folder] [--steps 24] [--protocol openai]
//!
//! Without a model nothing is sent: the sentences of the PDF that cite, what is cited and what never was
//! (`tools::read_citations`); `--rows` prints every one of them. With one, the question is asked the way the paper's
//! conversation asks it, the calls run on a library made for it, until the model stops calling tools or reaches the
//! steps a question may take in the window. `--with` are PDFs of works the paper cites, put into the library first;
//! `--take` takes in the first so many entries of its list before the question (their records, from Crossref and Europe
//! PMC). What asks the person first (`import_cited_works`) is refused, or agreed to with `--agree`. No PDF is downloaded.
//! Printed are the answer, the sentences it says nothing of, and its quotations that are not in the paper they name.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;
use wisp_core::ai::{self, ChatEvent, Profile, Protocol, Scope};
use wisp_core::store::Store;
use wisp_core::{libraries, tools};

/// The network, through a folder that keeps what it answered.
fn fetched(cache: Option<&Path>, url: &str) -> Result<String, String> {
    let Some(cache) = cache else { return wisp_net::get_text(url) };
    let path = cache.join(format!("{:016x}.txt", url.bytes().fold(0xcbf29ce484222325u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3))));
    if let Ok(kept) = std::fs::read_to_string(&path) { return Ok(kept) }
    let body = wisp_net::get_text(url)?;
    std::fs::create_dir_all(cache).ok();
    std::fs::write(&path, &body).ok();
    Ok(body)
}

fn main() -> Result<(), String> {
    let (mut given, mut files, mut rows): (BTreeMap<String, String>, Vec<PathBuf>, bool) = Default::default();
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        match word.strip_prefix("--") {
            Some("rows") => rows = true,
            Some("agree") => { given.insert("agree".into(), "yes".into()); }
            Some(name) => { given.insert(name.to_string(), words.next().ok_or(format!("--{name} needs a value"))?); }
            None => files.push(word.into()),
        }
    }
    if files.is_empty() { return Err("citecheck_probe FILE.pdf… [--rows] | FILE.pdf --base <address> --model <m> [--key <key>] [--with a.pdf,b.pdf] [--take 8] [--cache <folder>] [--steps 24]".into()) }
    let root = std::env::temp_dir().join(format!("wisp-citecheck-probe-{}", std::process::id()));
    let done = files.iter().enumerate().try_for_each(|(n, file)| probe(file, &given, rows, &root.join(n.to_string())));
    std::fs::remove_dir_all(&root).ok();
    done
}

fn probe(file: &Path, given: &BTreeMap<String, String>, rows: bool, root: &Path) -> Result<(), String> {
    let said = |error: anyhow::Error| format!("{error:#}");
    let info = libraries::create(root, "核查", "", "blue").map_err(said)?;
    let mut store = Store::open(&info.dir).map_err(said)?;
    let cache = given.get("cache").map(PathBuf::from);
    let model = given.get("model");
    let online = model.is_some();
    let fetch = move |url: &str| if online { fetched(cache.as_deref(), url) } else { Err("这次探测不联网。".to_string()) };
    let download = |_: &str| -> Result<Vec<u8>, String> { Err("这次探测不下载文件。".into()) };
    let take_in = |store: &mut Store, path: &Path| -> Result<String, String> {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let mut paper = store.add_paper(wisp_core::model::Paper { title: name, ..Default::default() }).map_err(said)?;
        let file = store.import_file(&paper.id, path, "fulltext").map_err(said)?;
        let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
        let pages = wisp_core::fulltext::pdf_pages(&bytes);
        // Known by its title, as the list of the paper that cites it writes it.
        if let Some(title) = wisp_core::pdftext::title_guess(bytes) { paper.title = title }
        store.save_paper(&mut paper).map_err(said)?;
        store.save_fulltext_pages(&file.id, &pages).map_err(said)?;
        Ok(paper.id)
    };
    let paper = take_in(&mut store, file)?;
    for path in given.get("with").map(String::as_str).unwrap_or("").split(',').filter(|path| !path.is_empty()) { take_in(&mut store, Path::new(path))?; }
    let began = Instant::now();
    let read = tools::call_in(&mut store, &info, "read_citations", &json!({"paperId": paper}), &fetch, &download);
    println!("== {} ({:.0} ms)", file.display(), began.elapsed().as_secs_f32() * 1000.);
    let read = match read { Ok(read) => read, Err(error) => { println!("{error}"); return Ok(()) } };
    let counts = |read: &Value| println!("{} 处引用，{} 处可以核对；参考文献 {} 条；{}；正文没有引用的 {}", read["sentences"], read["checkable"], read["listed"], read["works"], read["unchecked"]["neverCited"]);
    counts(&read);
    if rows {
        let pages = wisp_core::citegraph::all_passages(std::fs::read(file).map_err(|error| error.to_string())?).map(|(passages, _)| passages).unwrap_or_default();
        for (n, passage) in pages.iter().enumerate() { println!("{:>3} p{} {:?} {}", n + 1, passage.page, passage.selected.cited.iter().map(|(number, entry)| number.unwrap_or(entry.map_or(0, |at| at as u32 + 1))).collect::<Vec<_>>(), if passage.selected.text.is_empty() { "—— 句子没有读出来" } else { &passage.selected.text }) }
    }
    let Some(model) = model else { return Ok(()) };
    if let Some(take) = given.get("take").and_then(|take| take.parse::<u32>().ok()) {
        let took = tools::call_in(&mut store, &info, "import_cited_works", &json!({"paperId": paper, "numbers": (1..=take).collect::<Vec<_>>()}), &fetch, &download)?;
        println!("先收进：{}", tools::describe_result(&Ok(took)));
    }
    let protocol = match given.get("protocol").map(String::as_str) { Some("anthropic") => Protocol::Anthropic, Some("responses") => Protocol::Responses, _ => Protocol::OpenAI };
    let base_url = given.get("base").cloned().unwrap_or_default();
    let proxy = if base_url.contains("//127.0.0.1") || base_url.contains("//localhost") { "direct" } else { "" };
    let profile = Profile { protocol, base_url, api_key: given.get("key").cloned().unwrap_or_default(), model: model.clone(), proxy: proxy.into(), ..Default::default() };
    let ask = ai::expand_slash("/citecheck");
    let papers = store.list_papers().map_err(said)?;
    let fields = store.list_fields().map_err(said)?;
    let mut ctx = ai::build_context_with(&info.name, &info.topic, &papers.iter().collect::<Vec<_>>(), &fields, &store.all_fulltext().map_err(said)?, &[], &Scope::Paper(paper.clone()), &ask, &[], 0, &wisp_core::compact::budget(&profile));
    ctx.add_sources(&papers);
    let mut wire = vec![ai::user_message_with(protocol, &ask, &[])];
    let catalog = tools::library_catalog();
    let agree = given.contains_key("agree");
    let mut table = ai::Table::default();
    let (mut answer, mut used, mut steps, mut finished) = (String::new(), (0, 0), 0, false);
    let most = given.get("steps").and_then(|steps| steps.parse().ok()).unwrap_or(24);
    while steps < most {
        steps += 1;
        let (events, heard) = async_channel::unbounded();
        let offered = tools::table(&catalog, &[], &serde_json::to_string(&wire).unwrap_or_default());
        if steps == 1 { table.offer(&offered, &[]) } else { table.add(&offered) }
        wisp_net::stream_chat(ai::chat_request_with(&profile, &ctx, &wire, &[], table.tools())?, protocol, events);
        let mut turn = None;
        while let Ok(event) = heard.try_recv() {
            match event {
                ChatEvent::Done(done) => turn = Some(done),
                ChatEvent::Used(now) => used = (used.0 + now.input, used.1 + now.output),
                ChatEvent::Error(error) => return Err(error),
                ChatEvent::Text(text) => answer.push_str(&text),
                ChatEvent::Retrying(..) => {}
            }
        }
        let turn = turn.ok_or("the stream ended without a turn")?;
        wire.extend(turn.wire());
        if turn.calls.is_empty() { finished = true; break }
        if !turn.runnable() { return Err(format!("the answer was cut off: {}", turn.stop)) }
        answer.push('\n');
        let mut results = vec![];
        for call in turn.calls {
            let line = tools::describe_call(&call.name, call.args.as_ref().unwrap_or(&Value::Null));
            let mut ended = call.args.clone().and_then(|mut args| {
                ai::resolve_labels(&mut args, &ctx.sources);
                if call.name == tools::MORE { return tools::bring(&catalog, &args) }
                // As when the person says no to the card that asks.
                if !agree && catalog.iter().any(|tool| tool.name == call.name && tool.confirm) { return Err("用户没有同意执行这一步。".into()) }
                tools::call_in(&mut store, &info, &call.name, &args, &fetch, &download)
            });
            eprintln!("  {steps:>2} {line} → {}", tools::describe_result(&ended).chars().take(100).collect::<String>());
            ctx.add_sources(&store.list_papers().map_err(said)?);
            if let Ok(value) = &mut ended { ai::add_labels(value, &ctx.sources) }
            results.push(match ended { Ok(value) => (call.id, tools::output_text(&value), false), Err(error) => (call.id, error, true) });
        }
        let results = ai::tool_results(protocol, &results);
        // As the window says it before the last step (`chat_run.rs`).
        wire.extend(if steps + 1 >= most { ai::with_note(protocol, results, ai::LAST_STEP_NOTE) } else { results });
    }
    println!("\n{answer}\n");
    let read = tools::call_in(&mut store, &info, "read_citations", &json!({"paperId": paper}), &fetch, &download)?;
    counts(&read);
    // Every sentence that could be checked, by its number: which of them the answer has no word of.
    let (mut from, mut asked): (u64, Vec<u64>) = (1, vec![]);
    loop {
        let batch = tools::call_in(&mut store, &info, "read_citations", &json!({"paperId": paper, "from": from, "limit": 20}), &fetch, &download)?;
        asked.extend(batch["citations"].as_array().into_iter().flatten().filter_map(|row| row["n"].as_u64()));
        match batch["next"].as_u64() { Some(next) => from = next, None => break }
    }
    let unsaid: Vec<u64> = asked.iter().copied().filter(|n| !answer.contains(&format!("第 {n} 处"))).collect();
    let (papers, texts) = (store.list_papers().map_err(said)?, store.all_fulltext().map_err(said)?);
    let quoted: Vec<ai::Citation> = ai::citations(&answer).into_iter().filter(|cited| !cited.quote.is_empty()).collect();
    let wrong: Vec<String> = quoted.iter().filter(|cited| {
        let Some(paper) = ctx.sources.iter().find(|source| source.label == cited.label).and_then(|source| papers.iter().find(|paper| paper.id == source.paper_id)) else { return true };
        ai::locate_quote(&cited.quote, paper, texts.get(&paper.id).map(|(_, pages)| pages.as_slice())).is_none()
    }).map(|cited| format!("[{} {:?}]", cited.label, cited.quote)).collect();
    println!("{model}：{steps} 步{}，{:.0} 秒，{} / {} tokens；可以核对的 {} 处里没有写到的 {unsaid:?}；摘录 {} 处，对不上原文的 {}：{}", if finished { "" } else { "（到了步数上限）" }, began.elapsed().as_secs_f32(), used.0, used.1, asked.len(), quoted.len(), wrong.len(), wrong.join(" "));
    Ok(())
}
