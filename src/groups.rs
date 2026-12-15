//! 文库组: the home page's libraries put together under a name. A shelf with many libraries is read group by group:
//! those in no group first, as the page was before there were groups, then every group under a quiet heading that
//! folds it to one line. A group is a place on the shelf and nothing more: it has no topic, no criteria and no
//! assistant, and every library in it is the library it was (`wisp_core::libraries::Group`).
//!
//! Which library is in which group is `Settings::library_groups`, kept as the shelf's order is; the lists of the window
//! read it through `Settings::shelf` and `Settings::sections`. A library comes into a group from its card's menu, or
//! dragged onto the group's heading or onto a card of the group; dragged onto a card in no group, it leaves its own.

use crate::app::{Cmd, MenuKind, Modal, Workspace};
use crate::home::LibraryDrag;
use crate::i18n::t;
use crate::theme::{Theme, text_px};
use crate::ui;
use gpui::{prelude::FluentBuilder, *};
use wisp_core::libraries::{self, Group};

#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    /// The dialog that names a new group, these libraries to be taken into it.
    New(Vec<String>),
    /// The dialog that gives a group another name.
    Rename(String),
    /// A library put into a group, or with None taken out of the one it is in.
    Put(String, Option<String>),
    /// A group folded to its heading, or opened again.
    Fold(String),
    /// A group (the first) dragged onto another: it takes that place.
    Move(String, String),
    /// A group taken apart: its libraries stay on the shelf, in no group.
    Disband(String),
    /// A group taken apart put back where it was (the toast's 撤销).
    Back(Group, usize),
}

/// A group's heading on its way to another's place: what is drawn under the pointer meanwhile.
#[derive(Clone)]
pub struct GroupDrag {
    id: String,
    name: String,
}

impl Render for GroupDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().flex().items_center().gap(px(6.)).h(text_px(28.)).px(px(10.)).rounded(px(8.)).bg(Theme::bg_body()).border_1().border_color(Theme::line_strong()).shadow(crate::theme::shadow_panel()).child(ui::icon("folder-open", 14., Theme::text_secondary())).child(div().font_weight(FontWeight::SEMIBOLD).child(self.name.clone()))
    }
}

impl Workspace {
    pub(crate) fn groups_do(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Do::New(libraries) => self.group_dialog(None, libraries, window, cx),
            Do::Rename(id) => self.group_dialog(Some(id), vec![], window, cx),
            Do::Put(library, group) => {
                libraries::put_in_group(&mut self.settings.library_groups, &library, group.as_deref());
                // Put into a folded group it would be gone from the page without a word: the group is opened.
                if let Some(group) = self.settings.library_groups.iter_mut().find(|one| Some(&one.id) == group.as_ref()) { group.folded = false }
                self.save_settings(cx);
            }
            Do::Fold(id) => {
                let Some(group) = self.settings.library_groups.iter_mut().find(|group| group.id == id) else { return };
                group.folded = !group.folded;
                self.save_settings(cx);
            }
            Do::Move(moved, onto) => {
                if moved == onto { return }
                libraries::move_group(&mut self.settings.library_groups, &moved, &onto);
                self.save_settings(cx);
            }
            Do::Disband(id) => {
                let Some(at) = self.settings.library_groups.iter().position(|group| group.id == id) else { return };
                let Some(group) = libraries::disband_group(&mut self.settings.library_groups, &id) else { return };
                self.save_settings(cx);
                let said = tf!("已解散「{}」：里面的文献库回到书架上。", "“{}” was taken apart: its libraries are back on the shelf.", group.name);
                self.say_with(said, t("撤销"), Cmd::Groups(Do::Back(group, at)), cx);
            }
            Do::Back(group, at) => {
                if self.settings.library_groups.iter().any(|one| one.id == group.id) { return }
                // A library put into another group since stays there.
                let mut group = group;
                group.libraries.retain(|library| libraries::group_of(&self.settings.library_groups, library).is_none());
                let at = at.min(self.settings.library_groups.len());
                self.settings.library_groups.insert(at, group);
                self.save_settings(cx);
            }
        }
        cx.notify();
    }

    fn group_dialog(&mut self, id: Option<String>, libraries: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let name = match &id {
            Some(id) => match self.settings.library_groups.iter().find(|group| group.id == *id) {
                Some(group) => group.name.clone(),
                None => return,
            },
            None => String::new(),
        };
        self.modal_subscriptions.clear();
        self.modal_error.clear();
        let name = self.modal_input("例如：根系发育", &name, false, window, cx);
        name.read(cx).focus(window);
        self.modal = Some(Modal::Group { id, libraries, name });
    }

    /// The dialog's button: the group is made, with the libraries it was asked for, or renamed.
    pub(crate) fn group_submit(&mut self, id: Option<String>, libraries: Vec<String>, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let done = match &id {
            Some(id) => libraries::rename_group(&mut self.settings.library_groups, id, &name),
            None => libraries::add_group(&mut self.settings.library_groups, &name, &libraries).map(|_| ()),
        };
        match done {
            Ok(()) => {
                self.save_settings(cx);
                self.run(Cmd::CloseModal, window, cx);
            }
            Err(err) => self.modal_error = format!("{err:#}"),
        }
    }

    /// What a library's menu offers about groups: every group it is not in, the way out of the one it is in, and a new
    /// group begun with it.
    pub(crate) fn group_items(&self, library: &str) -> Vec<(SharedString, Cmd)> {
        let own = libraries::group_of(&self.settings.library_groups, library).map(|group| group.id.clone());
        let mut items: Vec<(SharedString, Cmd)> = vec![];
        for group in self.settings.library_groups.iter().filter(|group| Some(&group.id) != own.as_ref() && !self.settings.hides_group(group, &self.libraries)) {
            items.push((tf!("放进「{}」", "Move to “{}”", group.name).into(), Cmd::Groups(Do::Put(library.into(), Some(group.id.clone())))));
        }
        if own.is_some() { items.push((t("移出这一组").into(), Cmd::Groups(Do::Put(library.into(), None)))) }
        items.push((t("新建文库组…").into(), Cmd::Groups(Do::New(vec![library.into()]))));
        items
    }

    /// A group's heading on the home page: its name and how many libraries it holds. A click folds it or opens it, the
    /// right button and ⋯ have its menu; a library dropped on it joins the group, a heading dropped on it takes its place.
    pub(crate) fn group_heading(&self, group: &Group, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let hover = SharedString::from(format!("group-{}", group.id));
        let tip = if group.folded { t("展开这一组") } else { t("折叠这一组") };
        div()
            .id(SharedString::from(format!("group-{}", group.id)))
            .group(hover.clone())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .w_full()
            .h(text_px(30.))
            .pl(px(4.))
            .pr(px(2.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|s| s.bg(Theme::hover()))
            .tooltip(ui::tip(tip))
            .on_click(self.on(Cmd::Groups(Do::Fold(group.id.clone())), cx))
            .on_mouse_down(MouseButton::Right, self.on_context(MenuKind::Group(group.id.clone()), cx))
            .on_drag(GroupDrag { id: group.id.clone(), name: group.name.clone() }, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<LibraryDrag>(|style, _, _, _| style.bg(Theme::accent_soft()))
            .on_drop(cx.listener({
                let id = group.id.clone();
                move |this, drag: &LibraryDrag, window, cx| this.run(Cmd::Groups(Do::Put(drag.id().to_string(), Some(id.clone()))), window, cx)
            }))
            .drag_over::<GroupDrag>(|style, _, _, _| style.bg(Theme::accent_soft()))
            .on_drop(cx.listener({
                let id = group.id.clone();
                move |this, drag: &GroupDrag, window, cx| this.run(Cmd::Groups(Do::Move(drag.id.clone(), id.clone())), window, cx)
            }))
            .child(div().flex().flex_none().items_center().justify_center().size(px(16.)).child(ui::icon(if group.folded { "chevron-right" } else { "chevron-down" }, 14., Theme::text_tertiary())))
            .child(div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(Theme::text_secondary()).child(ui::one_line(&group.name)))
            // An empty group says so underneath; folded, here.
            .when(count > 0 || group.folded, |d| d.child(div().flex_none().text_size(text_px(12.)).text_color(Theme::text_tertiary()).child(tn!("{n} 个文献库", "{n}", count, "library"))))
            .child(div().flex_1())
            // Quiet until the pointer is on the heading.
            .child(div().flex_none().invisible().group_hover(hover, |s| s.visible()).child(ui::ghost_button(SharedString::from(format!("group-menu-{}", group.id)), Some("ellipsis"), None).on_click({
                let open = self.on_menu(MenuKind::Group(group.id.clone()), cx);
                move |ev, window, cx| {
                    cx.stop_propagation();
                    open(ev, window, cx);
                }
            })))
            .into_any_element()
    }

    /// In the place of an open group's libraries while it has none: where a card can be dropped, and what else brings one in.
    pub(crate) fn group_empty(&self, group: &Group, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(SharedString::from(format!("group-empty-{}", group.id)))
            .flex()
            .items_center()
            .w_full()
            .h(text_px(46.))
            .px(px(16.))
            .rounded(px(12.))
            .border_1()
            .border_dashed()
            .border_color(Theme::line_strong())
            .text_size(text_px(12.))
            .text_color(Theme::text_tertiary())
            .drag_over::<LibraryDrag>(|style, _, _, _| style.bg(Theme::accent_soft()))
            .on_drop(cx.listener({
                let id = group.id.clone();
                move |this, drag: &LibraryDrag, window, cx| this.run(Cmd::Groups(Do::Put(drag.id().to_string(), Some(id.clone()))), window, cx)
            }))
            .child(div().flex_1().min_w_0().child(t("这一组还没有文献库。把文献库拖到这里，或者在它的菜单里选这一组。")))
            .into_any_element()
    }
}
