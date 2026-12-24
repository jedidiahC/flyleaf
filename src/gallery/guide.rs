//! The page behind New gallery: what galleries are, and how to connect an assistant that can make one.
use crate::{
    app::Flyleaf,
    ui::{icons, cover::motif, theme::Theme, widgets::heading},
};
use gpui::{
    AnyElement, ClickEvent, ClipboardItem, Context, Div, FontWeight, SharedString, Stateful, Window, div, prelude::*, px,
};
use std::path::{Path, PathBuf};

const MEASURE: f32 = 680.;
/// Galleries is a G, so its page is yellow.
const LETTER: usize = 6;
const ASKS: [(&str, &str); 3] = [
    (
        "A course",
        "Build me a course in flyleaf from books I own, with readings I can tick off. Ask me what I want to learn first.",
    ),
    (
        "A reading list",
        "Look through my flyleaf library and make a gallery of ten books I haven\u{2019}t started that belong together. Say why you picked each one.",
    ),
    (
        "A shelf that fills itself",
        "Make a flyleaf gallery for a subject I have a lot of books on, using searches so new books turn up in it.",
    ),
];

/// The server comes in the same folder as the app.
fn server() -> Option<PathBuf> {
    platform::sibling("flyleaf-mcp").ok().filter(|path| path.exists())
}

fn claude_command(server: &Path) -> String {
    format!("claude mcp add --scope user flyleaf -- \"{}\"", server.display())
}

fn small(t: Theme, words: impl Into<SharedString>) -> Div {
    div().max_w(px(MEASURE)).text_size(px(13.)).line_height(px(20.)).text_color(t.ink2).child(words.into())
}

impl Flyleaf {
    pub fn show_guide(&mut self) {
        self.show_gallery(None);
        self.galleries.guide = true;
    }

    /// A box of words that copies them when clicked. `n` tells the boxes on the page apart.
    fn copies(&self, n: usize, words: String, code: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = self.theme;
        let copied = self.galleries.copied == Some(n);
        let text = words.clone();
        div()
            .id(("copy", n))
            .max_w(px(MEASURE))
            .flex()
            .items_center()
            .gap(px(16.))
            .px(px(16.))
            .py(px(12.))
            .rounded(px(8.))
            .bg(t.sunk)
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .line_height(px(21.))
                    .when(code, |d| d.font_family(platform::MONOSPACE).text_size(px(13.)))
                    .child(words),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(52.))
                    .text_right()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if copied { t.ink } else { t.ink2 })
                    .child(if copied { "Copied" } else { "Copy" }),
            )
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                this.galleries.copied = Some(n);
                cx.notify();
            }))
    }

    pub fn guide_view(&self, inset: f32, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let t = self.theme;
        let tint = self.field(LETTER);
        let wide = window.viewport_size().width.as_f32() >= 1100.;
        let header = div()
            .relative()
            .flex_none()
            .w_full()
            .min_h(px(260.))
            .flex()
            .flex_col()
            .justify_end()
            .overflow_hidden()
            .bg(tint.ground)
            .text_color(tint.ink)
            .px(px(inset))
            .py(px(36.))
            .when(wide, |d| d.child(div().absolute().right_0().bottom_0().child(motif("Galleries", tint, 347.))))
            .child(
                div()
                    .max_w(px(MEASURE))
                    .when(wide, |d| d.mr(px(347.)))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div().text_size(px(44.)).line_height(px(48.)).font_weight(FontWeight::BOLD).child("Galleries"),
                    )
                    .child(div().text_size(px(17.)).line_height(px(26.)).child(
                        "Library pages made for you: a course to work through, a reading list with notes, a shelf for one \
                         idea. Your AI assistant picks from the books you own and lays out the page.",
                    )),
            );

        let connect = div().flex().flex_col().gap(px(12.)).child(heading("Connect your assistant"));
        let connect = match server() {
            Some(path) if platform::will_move(&path) => connect.child(small(
                t,
                "Move flyleaf to your Applications folder and open it from there first. The command to connect depends on \
                 where flyleaf is.",
            )),
            Some(path) => connect
                .child(small(t, "flyleaf comes with an MCP server. To add it to Claude Code, run this in a terminal:"))
                .child(self.copies(0, claude_command(&path), true, cx))
                .child(small(t, "In any other app that runs local MCP servers, add one with this as its command:"))
                .child(self.copies(1, path.display().to_string(), true, cx)),
            None => connect.child(small(
                t,
                "The program that connects assistants is missing. It comes with flyleaf, so get the download again and keep its \
                 files together.",
            )),
        };
        let met = self.state.assistant;
        let connect = connect
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_size(px(13.))
                    .text_color(if met { t.ink } else { t.ink3 })
                    .when(met, |d| {
                        d.child(div().font_family(icons::FONT).text_size(px(12.)).child(icons::TICK))
                    })
                    .child(if met {
                        format!("An assistant has used flyleaf on this {}.", platform::COMPUTER)
                    } else {
                        "No assistant has used flyleaf yet. This changes when one does.".into()
                    }),
            )
            .child(small(
                t,
                "An assistant can also search your library, open books, turn pages and read along with you. It can\u{2019}t change your \
                 book files. What it reads goes to the assistant you use.",
            ));

        let asks: Vec<_> = ASKS
            .iter()
            .enumerate()
            .map(|(i, (name, ask))| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(*name))
                    .child(self.copies(i + 2, ask.to_string(), false, cx))
            })
            .collect();
        let ask = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .child(heading("Then ask for one"))
            .child(small(t, "Paste one of these to your assistant, or use your own words. If you leave this page open, the gallery appears here when it\u{2019}s made."))
            .children(asks);

        div()
            .id("guide")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .child(header)
            .child(
                div().flex_none().px(px(inset)).pt(px(40.)).pb(px(64.)).flex().flex_col().gap(px(56.)).child(connect).child(ask),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_with_spaces_stay_in_one_piece() {
        let command = claude_command(Path::new(r"C:\My Apps\flyleaf-mcp.exe"));
        assert!(command.ends_with(r#" -- "C:\My Apps\flyleaf-mcp.exe""#));
    }
}
