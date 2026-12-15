//! 助手's conversation over the pages that are not its own. Left while it
//! works, it comes along as a small window at the bottom right
//! (`Settings::follow_at_work`), stays there for the answer to be read once it
//! is done, and is gone with the next page; pinned (`Settings::following`,
//! `Floating::on`) it is over every page of the library, at work or not. The
//! window and the button it folds into are the paper's floating conversation's
//! (`floating.rs`), the rule of when it comes is `wisp_core::floating::follows`.

use crate::app::{Cmd, Page, Talk, Workspace};
use crate::floating::Over;
use crate::i18n::t;
use crate::theme::{Theme, text_px};
use crate::ui;
use gpui::{prelude::FluentBuilder, *};
use wisp_core::floating as geo;

/// The library's conversation away from its page, as the window last drew it.
#[derive(Clone, Debug, Default)]
pub struct Follow {
    /// It came along from its page, not pinned.
    on: bool,
    /// The page last drawn, and whether a paper had the window to itself over it; None before the first frame.
    place: Option<(Page, bool)>,
    /// Its window is open over the page on show (not folded into the button).
    pub shown: bool,
    /// Its button is there in the window's place.
    folded: bool,
    /// It was at work when last drawn, and came to an end while folded up: there is something to read.
    at_work: bool,
    news: bool,
    /// The room its window keeps within, as last drawn.
    pub area: (f32, f32),
}

/// What the window's bar, the head of 助手 and 设置 do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// Over every page from now on, or only while it works.
    Pin(bool),
    Fold(bool),
    /// Put away, and no longer pinned. What it is at goes on.
    Close,
    /// To its own page.
    Open,
    /// `Settings::follow_at_work`, on or off.
    Auto,
}

impl Do {
    /// The words of the debug step `follow`.
    #[cfg(debug_assertions)]
    pub fn from_key(key: &str) -> Option<Do> {
        Some(match key {
            "pin" => Do::Pin(true),
            "unpin" => Do::Pin(false),
            "fold" => Do::Fold(true),
            "unfold" => Do::Fold(false),
            "close" => Do::Close,
            "open" => Do::Open,
            "auto" => Do::Auto,
            _ => return None,
        })
    }
}

impl Workspace {
    /// Before a library is drawn: whether its conversation floats over the page that is about to be.
    pub(crate) fn follow_tend(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Asked about, or in reading mode, a paper has the window: 助手's page is behind it.
        let covered = self.asking(window) || self.lib.as_ref().is_some_and(|lib| lib.reading) && self.detail_width(window) > 0.;
        let (pinned, fold, auto) = (self.settings.following.on, self.settings.following.folded, self.settings.follow_at_work);
        let Some(lib) = self.lib.as_mut() else { return };
        let chat = &lib.library_chat;
        let at_work = chat.busy || chat.pending.is_some();
        let place = (lib.page, covered);
        let own = |(page, covered): (Page, bool)| page == Page::Ask && !covered;
        let follow = &mut lib.follow;
        let was_there = follow.shown;
        follow.on = geo::follows(follow.on, own(place), follow.place.is_some_and(own), follow.place.is_some_and(|last| last != place), at_work, auto);
        // A conversation not yet made a library has no page but its own.
        let floats = !own(place) && !lib.info.draft && (follow.on || pinned);
        (follow.shown, follow.folded) = (floats && !fold, floats && fold);
        if !follow.folded || at_work { follow.news = false } else if follow.at_work { follow.news = true }
        (follow.place, follow.at_work) = (Some(place), at_work);
        // Come along, its box does not keep the keyboard: the arrows are the page's that was gone to.
        if lib.follow.shown && !was_there && lib.focus_box != Some(Talk::Library) && lib.library_chat.input.focus_handle(cx).is_focused(window) { window.focus(&self.focus) }
    }

    /// Its window or its button, over the page on show and under whatever is opened over that. None over 设置.
    pub(crate) fn render_follow(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.settings_view.is_some() { return None }
        // The strip at the top is the window's own: it is moved by it, and on Windows has its buttons.
        let top = ui::strip_h();
        let size = window.viewport_size();
        let area = (f32::from(size.width), f32::from(size.height) - top);
        let lib = self.lib.as_mut()?;
        lib.follow.area = area;
        let over = if lib.follow.folded {
            let chat = &lib.library_chat;
            let (busy, waiting) = (chat.busy && chat.pending.is_none(), chat.pending.is_some() || lib.follow.news);
            let at = self.follow_button(area);
            self.render_float_button(Over::Page, at, busy, waiting, cx)
        } else if lib.follow.shown {
            let chat = self.render_chat(Talk::Library, window, cx);
            let button = |id: &'static str, icon: &'static str, tip: &'static str, what: Do, this: &Self, cx: &mut Context<Self>| ui::ghost_button(id, Some(icon), None).h(text_px(26.)).min_w(px(26.)).tooltip(ui::tip(tip)).on_click(this.on(Cmd::Follow(what), cx)).into_any_element();
            let buttons = vec![
                ui::ghost_button("follow-chat-open", None, Some(t("回到助手页").into())).h(text_px(26.)).text_size(text_px(12.)).on_click(self.on(Cmd::Follow(Do::Open), cx)).into_any_element(),
                self.follow_pin("follow-chat-pin", cx).h(text_px(26.)).min_w(px(26.)).into_any_element(),
                button("follow-chat-fold", "minus", t("收起成一个按钮，点它再展开"), Do::Fold(true), self, cx),
                button("follow-chat-close", "x", t("关掉小窗，助手在做的事不受影响"), Do::Close, self, cx),
            ];
            self.float_window(Over::Page, self.follow_rect(area), t("助手"), buttons, chat, cx)
        } else {
            return None;
        };
        Some(div().absolute().top(px(top)).left_0().right_0().bottom_0().child(over).into_any_element())
    }

    /// The pin, the same in the window's bar and in the head of 助手's own page: lit while the conversation is kept over every page.
    pub(crate) fn follow_pin(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        let pinned = self.settings.following.on;
        let tip = if pinned { t("已钉住：在别的页面上对话一直开着。再点一下取消") } else { t("钉住：在别的页面上对话也一直开着，浮在右下角") };
        // An id of each state: the tooltip under the pointer is made anew after the click.
        ui::ghost_button(SharedString::from(format!("{id}-{pinned}")), None, None).child(ui::icon("pin", 16., if pinned { Theme::accent() } else { Theme::text_secondary() })).when(pinned, |d| d.bg(Theme::accent_soft())).tooltip(ui::tip(tip)).on_click(self.on(Cmd::Follow(Do::Pin(!pinned)), cx))
    }

    /// How far from the right edge it stands until it is moved, beyond the margin: clear of a paper's own conversation
    /// floating there (its window or its button, where the person has not moved it away).
    fn follow_clear(&self) -> f32 {
        let floating = &self.settings.floating;
        let talking = floating.on && self.lib.as_ref().is_some_and(|lib| lib.selected.is_some() && lib.tab == crate::app::Tab::Ask && lib.split && !lib.reading);
        match floating.folded {
            _ if !talking => 0.,
            true if floating.button.is_none() => geo::BUTTON + geo::MARGIN,
            false if floating.rect.is_none() => geo::OPEN_WIDTH + geo::MARGIN,
            _ => 0.,
        }
    }

    /// Where its button is: where it was left, or in the corner.
    pub(crate) fn follow_button(&self, area: (f32, f32)) -> (f32, f32) {
        geo::button_at(self.settings.following.button.or_else(|| Some(geo::button_at(None, area)).map(|(x, y)| (x - self.follow_clear(), y))), area)
    }

    /// Where its window is: where it was left, or in the corner.
    pub(crate) fn follow_rect(&self, area: (f32, f32)) -> geo::Rect {
        let rect = geo::shown_low(self.settings.following.rect, area);
        if self.settings.following.rect.is_some() { return rect }
        geo::fit(geo::Rect { x: rect.x - self.follow_clear(), ..rect }, area)
    }

    pub(crate) fn follow_do(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        match what {
            Do::Pin(on) => {
                self.settings.following.on = on;
                // Let go of, it does not vanish from under the pointer: it goes as one that came along does.
                if let Some(lib) = self.lib.as_mut() { lib.follow.on = lib.follow.shown || lib.follow.folded }
            }
            Do::Fold(fold) => {
                self.settings.following.folded = fold;
                if let Some(lib) = self.lib.as_ref() { if fold { window.focus(&self.focus) } else { lib.library_chat.input.read(cx).focus(window) } }
            }
            Do::Close => {
                self.settings.following.on = false;
                if let Some(lib) = self.lib.as_mut() { lib.follow.on = false }
                window.focus(&self.focus);
            }
            Do::Open => {
                if self.asking(window) { self.run(Cmd::LeaveAsk, window, cx) }
                return self.run(Cmd::SetPage(Page::Ask), window, cx);
            }
            Do::Auto => self.settings.follow_at_work = !self.settings.follow_at_work,
        }
        self.save_settings(cx);
        cx.notify();
    }
}
