//! Obsidian-specific controls of the shared note picker and the library-wide
//! panel. No vault access while drawing. The timer exists only while enabled.

use super::{Destination, Form};
use crate::{app::{Choose, Cmd, Modal, Pick, Workspace}, i18n::t, input::{InputEvent, TextInput}, theme::{Theme, text_px}, ui};
use gpui::{prelude::FluentBuilder, *};
use std::{path::PathBuf, time::Duration};
use wisp_core::{libraries::LibraryInfo, obsidian::{self, Config, Job, Report, setting_key}, store::Store};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action { Manage, Pick, Advanced, Automatic, TwoWay, Settings, Disconnect, Preview, Save, All, Sync, Defaults }

pub(super) struct Panel {
    pub(super) paper_title: String,
    pub(super) preview: String,
    vault: PathBuf,
    folder: Entity<TextInput>,
    filename: Entity<TextInput>,
    fields: Entity<TextInput>,
    template: Entity<TextInput>,
    search: Entity<TextInput>,
    automatic: bool,
    two_way: bool,
    advanced: bool,
}

impl Panel {
    pub(super) fn new(this: &mut Workspace, config: Config, paper_title: String, window: &mut Window, cx: &mut Context<Workspace>) -> Self {
        let template = this.modal_input("正文模板", &config.template, true, window, cx);
        template.update(cx, |input, _| input.follow = Some(ScrollHandle::new()));
        Self {
            paper_title, preview: String::new(), vault: config.vault,
            folder: this.modal_input("仓库内的子目录", &config.folder, false, window, cx),
            filename: this.modal_input("文件名模板", &config.filename, false, window, cx),
            fields: this.modal_input("属性与顺序", &config.fields, false, window, cx),
            template, search: this.modal_input("留空关闭，填写已有子目录以授权", &config.search, false, window, cx),
            automatic: config.automatic, two_way: config.two_way, advanced: false,
        }
    }

    /// A preview describes one destination, template and title only.
    pub(super) fn watch_inputs(&self, this: &mut Workspace, title: &Entity<TextInput>, cx: &mut Context<Workspace>) {
        for field in [title, &self.folder, &self.filename, &self.fields, &self.template, &self.search] {
            this.modal_subscriptions.push(cx.subscribe(field, |this, _, event: &InputEvent, cx| {
                if *event != InputEvent::Changed { return }
                if let Some(Modal::ExportNote(form)) = &mut this.modal && form.dest == Destination::Obsidian {
                    form.vault.preview.clear();
                    form.result.clear();
                    form.error.clear();
                    form.url.clear();
                    cx.notify();
                }
            }));
        }
    }

    fn config(&self, cx: &App) -> Config {
        Config {
            vault: self.vault.clone(), folder: self.folder.read(cx).text().trim().to_string(),
            filename: self.filename.read(cx).text().trim().to_string(), fields: self.fields.read(cx).text().trim().to_string(),
            template: self.template.read(cx).text().to_string(), automatic: self.automatic, two_way: self.two_way,
            search: self.search.read(cx).text().trim().to_string(),
        }
    }
}

fn work(info: &LibraryInfo, config: &Config, job: &Job, preview: bool) -> Result<Report, String> {
    let mut store = Store::open(&info.dir).map_err(|e| e.to_string())?;
    obsidian::run(&mut store, info, config, job, preview).map_err(|e| format!("{e:#}"))
}

fn summary(done: &Report) -> String {
    tf!("写入 {} 个文件，未变更 {} 个，回写 {} 条笔记，跳过 {} 个冲突或错误。",
        "{} files written, {} unchanged, {} notes imported, {} conflicts or errors skipped.",
        done.written, done.unchanged, done.imported, done.errors.len())
}

impl Workspace {
    pub(crate) fn obsidian_url(&self, subject: &str) -> Option<String> {
        let lib = self.lib.as_ref()?;
        let config = self.settings.obsidian.get(&setting_key(&lib.info))?;
        config.url(lib.obsidian_links.get(&(config.scope(), subject.to_string()))?).ok()
    }

    pub(crate) fn vault_action(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        if action == Action::Manage { return self.open_note(None, true, window, cx) }
        let Some(Modal::ExportNote(form)) = &mut self.modal else { return };
        if form.busy || form.dest != Destination::Obsidian { return }
        form.result.clear();
        form.error.clear();
        form.vault.preview.clear();
        let panel = &mut form.vault;
        match action {
            Action::Pick => {
                let token = form.token.clone();
                let pick = self.pick_paths(Pick::Obsidian, Choose::Folder, t("选择 Obsidian 仓库"), None, cx);
                cx.spawn(async move |this, cx| {
                    let Ok(Ok(Some(paths))) = pick.await else { return };
                    let Some(path) = paths.into_iter().next() else { return };
                    this.update(cx, |this, cx| {
                        let Some(Modal::ExportNote(f)) = &mut this.modal else { return };
                        if f.token != token || f.busy || f.vault.vault == path { return }
                        f.vault.vault = path;
                        f.vault.automatic = false;
                        f.vault.two_way = false;
                        f.vault.search.update(cx, |input, cx| input.set_text("", cx));
                        f.url.clear();
                        cx.notify();
                    }).ok();
                }).detach();
            }
            Action::Advanced => panel.advanced = !panel.advanced,
            Action::Automatic => panel.automatic = !panel.automatic,
            Action::TwoWay => panel.two_way = !panel.two_way,
            Action::Defaults => {
                let defaults = Config::default();
                for (input, text) in [(&panel.filename, defaults.filename), (&panel.fields, defaults.fields), (&panel.template, defaults.template)] {
                    input.update(cx, |input, cx| input.set_text(&text, cx));
                }
            }
            Action::Disconnect => {
                if let Some(lib) = &self.lib { self.settings.obsidian.remove(&setting_key(&lib.info)); }
                self.save_settings(cx);
                self.watch_vault(cx);
                self.run(Cmd::CloseModal, window, cx);
                self.say(t("已断开 Obsidian，原有笔记和附件保留。"), cx);
            }
            _ => self.save_vault(action, cx),
        }
        cx.notify();
    }

    pub(super) fn save_vault(&mut self, action: Action, cx: &mut Context<Self>) {
        let (Some(lib), Some(Modal::ExportNote(form))) = (&self.lib, &mut self.modal) else { return };
        if form.busy || form.dest != Destination::Obsidian { return }
        let info = lib.info.clone();
        let token = form.token.clone();
        let config = form.vault.config(cx);
        let preview = action == Action::Preview;
        let job = match action {
            Action::Settings => None,
            Action::All => Some(Job::All),
            Action::Sync => Some(Job::Sync),
            _ => {
                let title = form.title.read(cx).text().trim().to_string();
                if title.is_empty() { form.error = t("请填写笔记标题。").into(); return cx.notify() }
                Some(Job::One { selection: form.selection(), title })
            }
        };
        form.busy = true;
        form.result.clear();
        form.error.clear();
        form.url.clear();
        form.vault.preview.clear();
        cx.notify();
        let key = setting_key(&info);
        let library = info.id.clone();
        let chosen = config.clone();
        let task = cx.background_executor().spawn(async move {
            match job {
                Some(job) => work(&info, &chosen, &job, preview),
                None => chosen.validate().map(|_| Report::default()).map_err(|e| format!("{e:#}")),
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                if this.lib.as_ref().is_none_or(|l| l.info.id != library) { return }
                let valid = matches!(&this.modal, Some(Modal::ExportNote(f)) if f.token == token);
                if !preview && let Ok(done) = &result {
                    // Persist per-library choices only after a successful explicit action.
                    if valid && this.settings.obsidian.get(&key) != Some(&config) {
                        this.settings.obsidian.insert(key, config);
                        this.save_settings(cx);
                        this.watch_vault(cx);
                    }
                    this.refresh_vault_links(done, cx);
                }
                if !valid {
                    match result {
                        Err(e) => this.fail(e, cx),
                        Ok(done) if !preview => this.say(summary(&done), cx),
                        _ => {}
                    }
                    return
                }
                let Some(Modal::ExportNote(f)) = &mut this.modal else { return };
                f.busy = false;
                match result {
                    Err(e) => f.error = e,
                    Ok(report) if preview => {
                        let mut body: String = report.preview.chars().take(20_000).collect();
                        if body.len() < report.preview.len() { body.push_str(t("\n\n…预览仅显示前 20,000 个字符。")) }
                        f.vault.preview = body;
                    }
                    Ok(_) if action == Action::Settings => f.result = t("已保存 Obsidian 设置。").into(),
                    Ok(report) => {
                        f.result = summary(&report);
                        f.error = report.errors.into_iter().take(5).collect::<Vec<_>>().join("\n\n");
                        f.url = report.url;
                    }
                }
                cx.notify();
            }).ok();
        }).detach();
    }

    fn refresh_vault_links(&mut self, done: &Report, cx: &mut Context<Self>) {
        if done.imported > 0 {
            if self.change(cx, |_| Ok(())) && let Some(lib) = &self.lib && let Some(paper) = lib.selected_paper() &&
                lib.notes.read(cx).text() != paper.notes && !lib.notes.read(cx).composing() {
                lib.notes.update(cx, |input, cx| input.set_text(&paper.notes, cx));
            }
        } else if done.written > 0 && let Some(lib) = &mut self.lib && let Ok(links) = lib.store.obsidian_links() { lib.obsidian_links = links }
        cx.notify();
    }

    pub(crate) fn watch_vault(&mut self, cx: &mut Context<Self>) {
        let Some(lib) = &mut self.lib else { return };
        lib.vault_watch = None;
        let key = setting_key(&lib.info);
        let Some(config) = self.settings.obsidian.get(&key).filter(|c| c.automatic).cloned() else { return };
        let id = lib.info.id.clone();
        lib.vault_watch = Some(cx.spawn(async move |this, cx| {
            let mut previous_error = String::new();
            let mut last_sync = None;
            let scope = config.scope();
            loop {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                let Ok(Some((info, version, skip))) = this.update(cx, |this, cx| {
                    let lib = this.lib.as_ref().filter(|l| l.info.id == id)?;
                    if this.settings.obsidian.get(&key) != Some(&config) { return None }
                    let version = lib.store.obsidian_version().ok();
                    let unchanged = !config.two_way && version.is_some() && last_sync == version;
                    let skip = unchanged || this.modal.is_some() || lib.notes.read(cx).composing() || !lib.obsidian_links.keys().any(|(saved, _)| *saved == scope);
                    Some((lib.info.clone(), version, skip))
                }) else { break };
                if skip { continue }
                let chosen = config.clone();
                let result = cx.background_executor().spawn(async move { work(&info, &chosen, &Job::Sync, false) }).await;
                if result.as_ref().is_ok_and(|done| done.errors.is_empty()) { last_sync = version }
                this.update(cx, |this, cx| {
                    if this.lib.as_ref().is_none_or(|lib| lib.info.id != id) { return }
                    let error = match result {
                        Ok(done) => {
                            this.refresh_vault_links(&done, cx);
                            if done.imported > 0 { this.say(summary(&done), cx) }
                            if done.errors.is_empty() { String::new() } else { tf!("Obsidian 有 {} 个文件需要核对，请打开「笔记」中的同步面板。", "{} Obsidian files need review. Open sync in Notes.", done.errors.len()) }
                        }
                        Err(e) => e,
                    };
                    if !error.is_empty() && previous_error != error { this.fail(error.clone(), cx) }
                    previous_error = error;
                }).ok();
            }
        }));
    }

    pub(super) fn vault_panel(&self, form: &Form, window: &Window, cx: &mut Context<Self>) -> Div {
        let panel = &form.vault;
        let button = |id: &'static str, label: &'static str, action, cx: &mut Context<Self>| ui::secondary_button(id, t(label))
            .when(form.busy, |d| d.opacity(0.5).cursor_default())
            .when(!form.busy, |d| d.on_click(self.on(Cmd::Vault(action), cx)));
        let toggle = |id: &'static str, label: &'static str, value, action, cx: &mut Context<Self>| ui::menu_row(id, t(label), value, None).flex_none()
            .when(!form.busy, |d| d.on_click(self.on(Cmd::Vault(action), cx)));
        let hint = |label: &'static str| div().flex_none().text_size(text_px(12.)).text_color(Theme::text_secondary()).child(t(label));
        let root = if panel.vault.as_os_str().is_empty() { t("未选择仓库").to_string() } else { panel.vault.display().to_string() };
        let configured = self.lib.as_ref().is_some_and(|lib| self.settings.obsidian.contains_key(&setting_key(&lib.info)));
        let mut body = div().flex().flex_col().flex_none().gap(px(10.))
            .child(ui::form_row(t("本机仓库"), div().flex().items_center().gap(px(8.))
                .child(div().flex_1().min_w_0().truncate().child(root.clone()).id("vault-root").tooltip(move |_, cx| cx.new(|_| crate::write_assist::Tip(root.clone())).into()))
                .child(button("vault-pick", "选择仓库…", Action::Pick, cx))))
            .child(ui::form_row(t("笔记目录"), ui::field(&panel.folder, window, cx)))
            .child(hint("按文献更新。请在「我的思考」下写作，自动生成区内的手动改动会暂停更新。"))
            .child(ui::ghost_button("vault-advanced", Some(if panel.advanced { "chevron-down" } else { "chevron-right" }), Some(t("模板、同步与检索权限").into()))
                .when(!form.busy, |d| d.on_click(self.on(Cmd::Vault(Action::Advanced), cx))));
        if panel.advanced {
            body = body.child(div().flex().flex_col().gap(px(8.)).flex_none().p(px(12.)).rounded(px(8.)).bg(Theme::bg_sunken())
                .child(ui::form_row(t("文件名模板"), ui::field(&panel.filename, window, cx)))
                .child(hint("新文件可用 {{citekey}}、{{title}}、{{year}}、{{journal}}、{{id}}。已有文件保持原名。"))
                .child(ui::form_row(t("属性与顺序"), ui::field(&panel.fields, window, cx)))
                .child(hint("用逗号分隔属性，可增删或重排。另可选 url 和 library。"))
                .child(ui::form_row(t("正文模板"), ui::field_up_to("vault-template", 148., &panel.template, window, cx)))
                .child(hint("保留一个 {{notes}}。正文还可用 {{doi}}、{{authors}}、{{library}} 和文件名字段中的文献信息。"))
                .child(button("vault-default", "恢复默认模板", Action::Defaults, cx))
                .child(toggle("vault-auto", "打开文献库期间，每分钟更新已关联的笔记", panel.automatic, Action::Automatic, cx))
                .child(toggle("vault-pull", "双向同步「我的笔记」", panel.two_way, Action::TwoWay, cx))
                .child(hint("开启后，Obsidian 的笔记区修改会写回文献库。两端都改过时保留双方并提示核对。"))
                .child(ui::form_row(t("AI 检索目录"), ui::field(&panel.search, window, cx)))
                .child(hint("留空禁止检索。填写仓库内已有的子目录，即授权助手和 MCP 检索其中的 Markdown，命中片段和相对路径可能发送给模型。"))
                .when(configured, |d| d.child(button("vault-disconnect", "断开仓库并撤销授权", Action::Disconnect, cx))));
        }
        if form.manage {
            let count = self.lib.as_ref().map_or(0, |l| l.papers.len());
            body = body.child(hint("全库导出包含文献信息、笔记、批注和主题索引。问答需另行选择。"))
                .child(div().flex().flex_wrap().gap(px(8.)).items_center()
                    .child(button("vault-sync", "同步已关联笔记", Action::Sync, cx))
                    .child(button("vault-all", "导出整个文献库", Action::All, cx))
                    .child(div().text_size(text_px(12.)).child(tf!("共 {count} 篇", "{count} papers"))));
        } else {
            body = body.child(div().flex().gap(px(8.)).child(button("vault-preview", "预览 Markdown", Action::Preview, cx))
                .when(panel.advanced, |d| d.child(button("vault-settings", "保存设置", Action::Settings, cx))));
        }
        body.when(!panel.preview.is_empty(), |d| d.child(div().id("vault-preview-text").max_h(px(240.)).overflow_y_scroll().p(px(10.)).bg(Theme::bg_sunken()).rounded(px(8.)).text_size(text_px(12.)).child(panel.preview.clone())))
    }
}
