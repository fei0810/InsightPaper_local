//! 提问目录: the questions of a conversation as a list, to go back to one (#791). An answer is many times as long as
//! what it answers, so the place where something was asked is hard to find by scrolling: the conversation's head has
//! a button that counts its questions, and the menu under it lists them, one to a line, the one being read ticked.
//! A click stands the conversation at that question (`Workspace::chat_stand`), as a search does that found its words
//! there. Nothing is kept for it: the list is read off the conversation when the menu opens.

use crate::app::{Chat, ChatItem, Cmd, MenuItem, MenuKind, Talk, Workspace};
use crate::chat::HeadButton;
use crate::i18n::t;
use gpui::*;

/// From how many questions on a conversation has the list: with one there is nowhere to go back to.
const FROM: usize = 2;
/// How far under the view's top a question may begin and still be the one read: the margin a question gone to is
/// given (`Workspace::chat_measured`), and a line more.
const SLACK: f32 = 40.;
/// How wide the list is: a menu's own width is for names, and a question is a sentence.
pub(crate) const WIDTH: f32 = 420.;
/// How much of a question a line of the list holds at most: the menu shows what its width has room for.
const WORDS: usize = 120;

/// The questions of a conversation, by their places among its items.
pub(crate) fn asked(messages: &[ChatItem]) -> Vec<usize> {
    messages.iter().enumerate().filter(|(_, item)| matches!(item, ChatItem::User { .. })).map(|(i, _)| i).collect()
}

/// A question as one line of the list: the person's own words (the passages quoted over them left out, `quoting`),
/// its line breaks gone. One that is only pictures or files says so; one that is only a quotation is that.
pub(crate) fn line(shown: &str, pictures: usize, files: usize) -> String {
    let brief = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(WORDS).collect::<String>();
    let own = brief(&shown[wisp_core::quoting::read(shown).rest..]);
    if !own.is_empty() { return own }
    if pictures > 0 { return t("只有图片").to_string() }
    if files > 0 { return t("只有附件").to_string() }
    brief(shown)
}

/// Which of the questions is being read, by where each begins in the scrolled page (`None`: not drawn yet), how
/// far down the page is and how far it goes (`most`): the last that begins at the view's top or over it. Under a
/// long answer that is the question it answers, though the question itself is out of sight. At the page's end it is
/// the last one: a short answer leaves its question in the middle of the view, under the end of the answer before.
pub(crate) fn now(tops: &[Option<f32>], seen: f32, most: f32) -> usize {
    if seen >= most - 1. { return tops.len().saturating_sub(1) }
    tops.iter().rposition(|top| top.is_some_and(|top| top <= seen + SLACK)).unwrap_or(0)
}

impl Workspace {
    /// The button in a conversation's head that opens the list: how many questions there are, beside a mark. Not
    /// in a conversation with one question or none.
    pub(crate) fn asked_button(&self, talk: Talk, chat: &Chat, cx: &mut Context<Self>) -> Option<HeadButton> {
        let count = chat.messages.iter().filter(|item| matches!(item, ChatItem::User { .. })).count();
        if count < FROM { return None }
        let open = self.menu.as_ref().is_some_and(|menu| menu.kind == MenuKind::Asked(talk));
        Some(HeadButton::new(format!("chat-asked-{}", talk.side()), "message-square", count.to_string(), self.on_menu(MenuKind::Asked(talk), cx)).counting(t("这次对话的提问，点一条回到那里"), open))
    }

    /// The list itself: a row for each question, and which of them is being read (ticked, and where the arrow keys
    /// begin).
    pub(crate) fn asked_menu(&self, talk: Talk) -> (Vec<MenuItem>, Option<usize>) {
        let Some(lib) = self.lib.as_ref() else { return (vec![], None) };
        let chat = lib.chat(talk);
        let asked = asked(&chat.messages);
        if asked.len() < FROM { return (vec![], None) }
        let reading = self.asked_now(talk, chat, &asked);
        let items = asked.iter().enumerate().map(|(k, &at)| {
            let label = match &chat.messages[at] {
                ChatItem::User { text, images, files, .. } => line(&self.mention_shown(talk, text).0, images.len(), files.len()),
                _ => String::new(),
            };
            MenuItem { label: label.into(), checked: k == reading, note: None, cmd: Cmd::AskedGo(talk, at) }
        }).collect();
        (items, Some(reading))
    }

    /// The question of `asked` being read. One just gone to is that one while the page stays where the going left
    /// it: near the conversation's end a question cannot stand at the view's top, and the place alone would name
    /// the one before it.
    fn asked_now(&self, talk: Talk, chat: &Chat, asked: &[usize]) -> usize {
        let most = f32::from(chat.scroll.max_offset().height).max(0.);
        let seen = (-f32::from(chat.scroll.offset().y)).clamp(0., most);
        if let Some((at, stood)) = chat.stood && (stood - seen).abs() < 2. && let Some(k) = asked.iter().position(|i| *i == at) { return k }
        let side = talk.side();
        let tops: Vec<Option<f32>> = asked.iter().map(|at| chat.rows.top(crate::memo::key((side, *at)))).collect();
        now(&tops, seen, most)
    }
}

#[cfg(test)]
mod tests {
    use super::{asked, line, now};
    use crate::app::ChatItem;

    fn user(text: &str) -> ChatItem {
        ChatItem::User { text: text.into(), images: vec![], prompt: String::new(), files: vec![] }
    }

    #[test]
    fn the_questions_are_the_persons_items() {
        let tool = ChatItem::Tool { call: "检索全文：a".into(), result: None, images: vec![], input: String::new(), output: String::new() };
        let said = vec![user("一"), tool, ChatItem::Answer("答".into()), user("二"), ChatItem::Answer("答".into())];
        assert_eq!(asked(&said), [0, 3]);
        assert!(asked(&[]).is_empty());
    }

    #[test]
    fn a_line_is_the_persons_own_words_on_one_line() {
        assert_eq!(line("这篇的样本量\n  是多少？", 0, 0), "这篇的样本量 是多少？");
        // What was quoted over the question is not the question.
        assert_eq!(line("回答里说：\n> 样本量是 120\n\n为什么不是 150？", 0, 0), "为什么不是 150？");
        // Only a quotation, pictures or files: said as that.
        assert_eq!(line("> 样本量是 120", 0, 0), "> 样本量是 120");
        assert_eq!(line("", 2, 1), crate::i18n::t("只有图片"));
        assert_eq!(line("  \n", 0, 1), crate::i18n::t("只有附件"));
        assert_eq!(line(&"长".repeat(500), 0, 0).chars().count(), super::WORDS);
    }

    #[test]
    fn the_question_read_is_the_last_that_begins_at_the_top_or_over_it() {
        let (tops, most) = ([Some(14.), Some(900.), Some(2400.)], 3200.);
        assert_eq!(now(&tops, 0., most), 0);
        // Far down the first answer, the second question not yet reached.
        assert_eq!(now(&tops, 700., most), 0);
        // Gone to: it stands under the view's top by its margin.
        assert_eq!(now(&tops, 886., most), 1);
        assert_eq!(now(&tops, 2000., most), 1);
        assert_eq!(now(&tops, 3000., most), 2);
        // At the page's end it is the last one, though a short answer left it in the middle of the view.
        assert_eq!(now(&tops, 2100., 2100.), 2);
        // So it is in a conversation that fits its view.
        assert_eq!(now(&[Some(14.), Some(200.)], 0., 0.), 1);
        // A row not drawn yet says nothing; with none known it is the first.
        assert_eq!(now(&[Some(14.), None, Some(2400.)], 1000., most), 0);
        assert_eq!(now(&[None, None], 1000., most), 0);
        assert_eq!(now(&[], 0., 0.), 0);
    }
}
