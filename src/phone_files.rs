//! PDFs left for one phone to fetch into its 待读, and the handwritten signature a phone sent, as 设置 › 手机 shows them;
//! a PDF is also sent from its paper's and its file's menu. Putting the signature on a page is PDF 模式's
//! (`pdf_mode.rs`), which no library has to do with.
use crate::app::{Choose, Cmd, MenuItem, Modal, Pick, Workspace};
use crate::i18n::t;
use crate::settings::{button, row, row_lines};
use crate::theme::{Theme, text_px};
use crate::ui;
use gpui::*;
use wisp_core::annotpdf::Signature;
use wisp_core::delivery;
use wisp_core::remote::Phone;

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// A PDF for the phone of this secret: the file of this id, or one chosen in the system's panel.
    Send(String, Option<String>),
    /// What still waits for the phone taken back.
    Withdraw(String),
    AskRemoveInk,
    RemoveInk,
}

impl Workspace {
    /// 发送到…待读 for the PDF `id`, one for each phone that takes them.
    pub(crate) fn phone_file_items(&self, id: &str) -> Vec<MenuItem> {
        if !self.settings.phone_on { return vec![] }
        let phones = crate::remote::paired(&self.settings.phones);
        phones.iter().enumerate().filter(|(_, phone)| phone.reading).map(|(i, phone)| {
            let name = crate::remote::destination(&phones, i);
            MenuItem { label: tf!("发送到「{name}」待读", "Send to {name} to read").into(), checked: false, note: None, cmd: Cmd::PhoneFile(Do::Send(phone.secret.clone(), Some(id.into()))) }
        }).collect()
    }

    pub(crate) fn phone_file(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Do::Send(secret, file) => self.send_phone_pdf(secret, file, cx),
            Do::Withdraw(secret) => {
                let Some(keys) = self.settings.phones.iter().find(|phone| phone.secret == secret).and_then(Phone::keys) else { return };
                match delivery::forget(&self.root, &keys.room) {
                    Ok(()) => self.say(t("已撤回还没收取的 PDF。"), cx),
                    Err(err) => self.fail(tf!("没有撤回：{err}", "Could not take them back: {err}"), cx),
                }
                self.phone_files_read(cx);
            }
            Do::AskRemoveInk => self.modal = Some(Modal::Confirm { title: t("删除电脑上的手写签名？").into(), message: t("手机上的签名和已签名的 PDF 都保留。").into(), action: t("删除").into(), cmd: Cmd::PhoneFile(Do::RemoveInk) }),
            Do::RemoveInk => {
                self.run(Cmd::CloseModal, window, cx);
                match Signature::remove(&self.root) {
                    Ok(()) => self.say(t("已删除电脑上的签名。"), cx),
                    Err(err) => self.fail(tf!("没有删除：{err}", "Could not delete it: {err}"), cx),
                }
                self.phone_files_read(cx);
            }
        }
        cx.notify();
    }

    /// What the page shows of these read off the disk: how many PDFs wait for each phone, and the signature. On
    /// opening the page and whenever either changed, never while drawing.
    pub(crate) fn phone_files_read(&mut self, cx: &mut Context<Self>) {
        self.phones.queued = self.settings.phones.iter().filter_map(|phone| Some((phone.secret.clone(), delivery::count(&self.root, &phone.keys()?.room)))).filter(|(_, count)| *count > 0).collect();
        let ink = Signature::load(&self.root).ok();
        if self.phones.ink.as_ref().map(|(kept, _)| kept) != ink.as_ref() {
            ui::let_go(self.phones.ink.take().map(|(_, picture)| picture), cx);
            self.phones.ink = ink.and_then(|ink| {
                let (width, height) = ink.size();
                let picture = image::RgbaImage::from_raw(width, height, ink.pixels())?;
                Some((ink, crate::loaded::render(picture)))
            });
        }
        cx.notify();
    }

    fn send_phone_pdf(&mut self, secret: String, file: Option<String>, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let source = match file {
            Some(id) => {
                let Some(lib) = &self.lib else { return };
                let Some(file) = lib.files.iter().find(|file| file.id == id && file.format == "pdf") else { return };
                Ok((lib.store.file_path(file), file.title.clone()))
            }
            None => Err(self.pick_paths(Pick::PdfPages, Choose::File, t("选择 PDF"), Some(vec!["pdf".into()]), cx)),
        };
        cx.spawn(async move |this, cx| {
            let (path, title) = match source {
                Ok(source) => source,
                Err(pick) => {
                    let Ok(Ok(Some(paths))) = pick.await else { return };
                    let Some(path) = paths.into_iter().next() else { return };
                    let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    (path, title)
                }
            };
            // The phone may have been unpaired while the panel was open.
            let Some(keys) = this.update(cx, |this, _| this.settings.phones.iter().find(|phone| phone.secret == secret && this.settings.phone_on && this.root == root).and_then(Phone::keys)).ok().flatten() else { return };
            let (folder, room) = (root.clone(), keys.room.clone());
            let sent = cx.background_executor().spawn(async move { delivery::stage(&folder, &room, &path, &title) }).await;
            this.update(cx, |this, cx| {
                if !this.settings.phones.iter().any(|phone| phone.secret == secret) {
                    let _ = delivery::forget(&root, &keys.room);
                    return;
                }
                if let Err(err) = sent { return this.fail(tf!("没有发送：{err}", "Could not send: {err}"), cx) }
                if let Some(desk) = this.phones.desk() {
                    desk.reading(&secret);
                } else {
                    for (_, workspace) in crate::windows::others(cx.entity_id(), cx) {
                        if let Some(desk) = workspace.read(cx).phones.desk() { desk.reading(&secret); break }
                    }
                }
                this.phone_files_read(cx);
                this.say(t("PDF 已排队，手机连上后会自动收到并加入待读。"), cx);
            }).ok();
        }).detach();
    }

    /// What a phone's row says of 待读, and its buttons: nothing while 手机连接 is off.
    pub(crate) fn phone_file_controls(&self, phone: &Phone, at: usize, cx: &mut Context<Self>) -> (Option<SharedString>, Vec<AnyElement>) {
        if !self.settings.phone_on { return (None, vec![]) }
        let count = self.phones.queued.get(&phone.secret).copied().unwrap_or(0);
        let mut buttons = vec![];
        if count > 0 { buttons.push(button(("phone-withdraw", at), t("撤回")).tooltip(ui::tip(t("撤回还没收取的 PDF"))).on_click(self.on(Cmd::PhoneFile(Do::Withdraw(phone.secret.clone())), cx)).into_any_element()) }
        if !phone.reading { return (Some(t("更新手机上的 Wisp Study 并打开一次，就能把 PDF 发给它。").into()), buttons) }
        buttons.push(button(("phone-send", at), t("发送 PDF…")).on_click(self.on(Cmd::PhoneFile(Do::Send(phone.secret.clone(), None)), cx)).into_any_element());
        ((count > 0).then(|| tn!("{n} 份 PDF 等手机来取。", "{n} waiting for the phone.", count, "PDF").into()), buttons)
    }

    /// 手写签名's one row: how to get one here, or the one there is with what can be done with it.
    pub(crate) fn ink_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some((ink, picture)) = &self.phones.ink else {
            return row(t("还没有签名"), Some(t("选一张签名的图片，或者在手机的「待读与签名」里扫描，再点「发到电脑」。").into()), button("ink-pick", t("选择图片…")).on_click(self.on(Cmd::PdfMode(crate::pdf_mode::Do::PickInk), cx))).into_any_element();
        };
        let (width, height) = ink.size();
        let scale = (200. / width as f32).min(64. / height as f32).min(1.);
        let shown = div().flex().mt(px(4.)).child(div().p(px(8.)).rounded(px(8.)).bg(gpui::white()).border_1().border_color(Theme::line()).child(img(picture.clone()).w(px(width as f32 * scale)).h(px(height as f32 * scale))));
        let said = div().text_size(text_px(12.)).line_height(text_px(17.)).text_color(Theme::text_tertiary()).child(t("在首页的「PDF」里选中页面，点「签名…」来用。在手机的「手写签名」里点「从电脑取」，手机上也存一份。"));
        let controls = div().flex().flex_wrap().gap(px(6.))
            .child(button("ink-use", t("打开「PDF」")).on_click(self.on(Cmd::PdfMode(crate::pdf_mode::Do::Open), cx)))
            .child(button("ink-pick", t("换签名…")).on_click(self.on(Cmd::PdfMode(crate::pdf_mode::Do::PickInk), cx)))
            .child(button("ink-remove", t("删除…")).on_click(self.on(Cmd::PhoneFile(Do::AskRemoveInk), cx)));
        row_lines(t("电脑上的签名"), vec![said.into_any_element(), shown.into_any_element()], controls).into_any_element()
    }
}
