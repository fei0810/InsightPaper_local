//! Send a PDF to one phone, or sign a copy with ink explicitly sent from a phone.
use crate::app::{Choose, Cmd, MenuItem, Modal, Pick, Workspace};
use crate::i18n::t;
use crate::theme::{Theme, text_px};
use crate::ui;
use gpui::*;
use std::path::PathBuf;
use std::sync::Arc;
use wisp_core::annotpdf::Signature;

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    Send(String, Option<String>),
    Sign(Option<String>),
    Resize(f32),
    Page(isize),
    Save,
    AskRemove,
    Remove,
}

pub(crate) struct Signing {
    path: PathBuf,
    data: Arc<Vec<u8>>,
    ink: Signature,
    ink_image: Arc<RenderImage>,
    page: usize,
    count: usize,
    preview: Option<Arc<RenderImage>>,
    size: (f32, f32),
    centre: (f32, f32),
    fraction: f32,
}

impl Signing {
    fn rect(&self) -> [f32; 4] {
        let (w, h) = self.size;
        let (iw, ih) = self.ink.size();
        let ratio = ih as f32 / iw as f32;
        let width = (self.fraction * w).min(h / ratio);
        let height = width * ratio;
        let x = (self.centre.0 * w - width / 2.).clamp(0., (w - width).max(0.));
        let y = (self.centre.1 * h - height / 2.).clamp(0., (h - height).max(0.));
        [x, y, x + width, y + height]
    }
}

impl Workspace {
    pub(crate) fn clear_signing(&mut self, cx: &mut App) {
        if let Some(s) = self.phones.signing.take() { ui::let_go(s.preview.into_iter().chain([s.ink_image]), cx); }
    }

    pub(crate) fn phone_file_items(&self, id: &str) -> Vec<MenuItem> {
        let item = |label: String, what| MenuItem { label: label.into(), checked: false, note: None, cmd: Cmd::PhoneFile(what) };
        let mut items = vec![item(t("手写签名…").into(), Do::Sign(Some(id.into())))];
        if self.settings.phone_on {
            let phones = crate::remote::paired(&self.settings.phones);
            for (i, phone) in phones.iter().enumerate() {
                let name = crate::remote::destination(&phones, i);
                items.push(item(tf!("发送到「{name}」待读", "Send to {name} to read"), Do::Send(phone.secret.clone(), Some(id.into()))));
            }
        }
        items
    }

    pub(crate) fn phone_file(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Do::Sign(file) => self.choose_phone_pdf(file, None, cx),
            Do::Send(secret, file) => self.choose_phone_pdf(file, Some(secret), cx),
            Do::Page(by) => {
                let Some(s) = &mut self.phones.signing else { return };
                let page = s.page.saturating_add_signed(by).clamp(1, s.count);
                if page != s.page && s.preview.is_some() {
                    s.page = page;
                    ui::let_go(s.preview.take(), cx);
                    self.draw_signing_page(cx);
                }
            }
            Do::Resize(by) => if let Some(s) = &mut self.phones.signing { s.fraction = (s.fraction + by).clamp(0.05, 0.9) },
            Do::Save => self.save_signed(window, cx),
            Do::AskRemove => self.modal = Some(Modal::Confirm { title: t("删除电脑上的手写签名？").into(), message: t("手机上的签名和已签名的 PDF 都保留。").into(), action: t("删除").into(), cmd: Cmd::PhoneFile(Do::Remove) }),
            Do::Remove => {
                self.run(Cmd::CloseModal, window, cx);
                match Signature::remove(&self.root) {
                    Ok(()) => self.say(t("已删除电脑上的签名。"), cx),
                    Err(_) => self.fail(t("没有找到可删除的签名。"), cx),
                }
            }
        }
        cx.notify();
    }

    fn choose_phone_pdf(&mut self, file: Option<String>, secret: Option<String>, cx: &mut Context<Self>) {
        let root = self.root.clone();
        let mut page = 1;
        let mut source = None;
        if let Some(id) = file {
            let Some(lib) = &self.lib else { return };
            let Some(file) = lib.files.iter().find(|f| f.id == id && f.format == "pdf") else { return };
            if let Some(view) = lib.pdf.as_ref().map(|pdf| pdf.read(cx)).filter(|view| view.resource_id() == id) { page = view.current_page() }
            source = Some((lib.store.file_path(file), file.title.clone()));
        }
        let ink = if secret.is_some() { None } else {
            let Ok(ink) = Signature::load(&root) else { return self.say(t("请先在手机的「待读与签名」中扫描签名，再点「发到电脑」。"), cx) };
            Some(ink)
        };
        let pick = source.is_none().then(|| self.pick_paths(Pick::PdfPages, Choose::File, t("选择 PDF"), Some(vec!["pdf".into()]), cx));
        let library = self.lib.as_ref().map(|lib| lib.info.id.clone());
        cx.spawn(async move |this, cx| {
            let (path, title) = if let Some(pick) = pick {
                let Ok(Ok(Some(paths))) = pick.await else { return };
                let Some(path) = paths.into_iter().next() else { return };
                let title = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                (path, title)
            } else if let Some(pair) = source { pair } else { return };
            if let Some(secret) = secret {
                let Some(keys) = this.update(cx, |this, _| this.settings.phones.iter().find(|p| p.secret == secret && this.settings.phone_on && this.root == root).and_then(|p| p.keys())).ok().flatten() else { return };
                let folder = root.clone();
                let room = keys.room.clone();
                let sent = cx.background_executor().spawn(async move { wisp_core::delivery::stage(&folder, &room, &path, &title) }).await;
                this.update(cx, |this, cx| {
                    if !this.settings.phones.iter().any(|p| p.secret == secret) {
                        wisp_core::delivery::forget(&root, &keys.room);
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
                    this.say(t("PDF 已排队，手机连上后会自动收到并加入待读。"), cx);
                }).ok();
            } else if let Some(ink) = ink {
                let read = path.clone();
                let data = cx.background_executor().spawn(async move { std::fs::read(read) }).await;
                this.update(cx, |this, cx| {
                    if this.root != root || this.lib.as_ref().map(|lib| &lib.info.id) != library.as_ref() || this.modal.is_some() { return }
                    let Ok(data) = data else { return this.fail(t("读不到这个 PDF。"), cx) };
                    let (w, h) = ink.size();
                    let Some(buffer) = image::RgbaImage::from_raw(w, h, ink.pixels()) else { return };
                    this.phones.signing = Some(Signing { path, data: Arc::new(data), ink, ink_image: crate::loaded::render(buffer), page, count: 1, preview: None, size: (1., 1.), centre: (0.7, 0.8), fraction: 0.22 });
                    this.modal = Some(Modal::Sign);
                    this.draw_signing_page(cx);
                    cx.notify();
                }).ok();
            }
        }).detach();
    }

    fn draw_signing_page(&self, cx: &mut Context<Self>) {
        let Some(s) = &self.phones.signing else { return };
        let (data, page) = (s.data.clone(), s.page);
        cx.spawn(async move |this, cx| {
            let bytes = data.clone();
            let drawn = cx.background_executor().spawn(async move {
                let mut sheet = None;
                let count = wisp_net::pages::draw((*bytes).clone(), |i| i + 1 == page, 1, |w,h| 1600. / w.max(h).max(1.), &mut |_, mut pic| {
                    for pixel in pic.rgba.as_chunks_mut::<4>().0 { pixel.swap(0, 2) }
                    sheet = image::RgbaImage::from_raw(pic.width, pic.height, pic.rgba).map(|buf| (crate::loaded::render(buf), pic.size));
                    Ok(())
                });
                count.ok().zip(sheet)
            }).await;
            this.update(cx, |this, cx| {
                let Some(s) = this.phones.signing.as_mut().filter(|s| Arc::ptr_eq(&s.data, &data) && s.page == page) else { return };
                if let Some((count, (image, size))) = drawn && size.0 > 0. && size.1 > 0. {
                    s.count = count;
                    s.preview = Some(image);
                    s.size = size;
                } else {
                    this.modal = None;
                    this.clear_signing(cx);
                    this.fail(t("读不到这个 PDF。"), cx);
                }
                cx.notify();
            }).ok();
        }).detach();
    }

    fn save_signed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.phones.signing.as_ref().filter(|s| s.preview.is_some()) else { return };
        let (ink, data, page, rect, path) = (s.ink.clone(), s.data.clone(), s.page, s.rect(), s.path.clone());
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        let name = tf!("{stem}（已签名）.pdf", "{stem} (signed).pdf");
        let first = dirs::document_dir().unwrap_or_else(|| self.root.clone());
        let pick = self.pick_new_path(Pick::AnnotatedPdf, &first, &name, cx);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(mut target))) = pick.await else { return };
            if target.extension().is_none() { target.set_extension("pdf"); }
            let result = cx.background_executor().spawn(async move {
                if wisp_core::pdfpages::is_source(&target, &[path]) { anyhow::bail!("请另选文件名，保留原文件。") }
                wisp_core::pdfpages::write(&target, &ink.signed(&data, page, rect)?)
            }).await;
            this.update(cx, |this, cx| match result {
                Ok(()) => this.say(t("已另存签名副本。"), cx),
                Err(err) => this.fail(tf!("没有保存：{err}", "Could not save: {err}"), cx),
            }).ok();
        }).detach();
        self.run(Cmd::CloseModal, window, cx);
    }

    pub(crate) fn render_signing(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let mut dialog = ui::dialog(740.).child(ui::dialog_title(t("手写签名"))).child(div().px(px(20.)).text_color(Theme::text_secondary()).child(t("点击页面放置签名。签名是图像，另存为新 PDF。")));
        let Some(s) = &self.phones.signing else { return dialog };
        if let Some(preview) = &s.preview {
            let room = window.viewport_size();
            let (w,h) = s.size;
            let scale = ((f32::from(room.width) * 0.9 - 40.).clamp(120., 700.) / w).min((f32::from(room.height) * 0.88 - f32::from(text_px(148.))).max(100.) / h);
            let [x,y,right,bottom] = s.rect();
            let preview = div().id("sign-page").relative().w(px(w * scale)).h(px(h * scale)).cursor_crosshair()
                .child(img(preview.clone()).size_full())
                .child(img(s.ink_image.clone()).absolute().left(px(x * scale)).top(px(y * scale)).w(px((right - x) * scale)).h(px((bottom - y) * scale)))
                .on_click(cx.listener(|this, event: &ClickEvent, _, cx| {
                    let area = event.bounds();
                    let at = event.position() - area.origin;
                    if let Some(s) = &mut this.phones.signing {
                        s.centre = (at.x / area.size.width, at.y / area.size.height);
                        cx.notify();
                    }
                }));
            dialog = dialog.child(div().flex().justify_center().mt(px(8.)).bg(Theme::hover()).child(preview));
        }
        let mut step = |id, label, what| ui::secondary_button(id, label).on_click(self.on(Cmd::PhoneFile(what), cx));
        dialog.child(div().flex().flex_wrap().items_center().gap(px(8.)).p(px(12.))
            .child(step("sign-prev", "‹", Do::Page(-1))).child(format!("{} / {}", s.page, s.count)).child(step("sign-next", "›", Do::Page(1)))
            .child(step("sign-small", t("缩小签名"), Do::Resize(-0.025))).child(step("sign-large", t("放大签名"), Do::Resize(0.025)))
            .child(div().flex_1()).child(ui::secondary_button("sign-cancel", t("取消")).on_click(self.on(Cmd::CloseModal, cx)))
            .children(s.preview.as_ref().map(|_| ui::primary_button("sign-save", t("另存签名副本…")).on_click(self.on(Cmd::PhoneFile(Do::Save), cx)))))
    }
}
