//! Several books open at once. One is on show; the rest wait with their place kept.
use crate::{
    app::{Flyleaf, Screen},
    books::library::Book,
    reader::timeline::Nav,
    ui::{icons, motion::ease, theme::{Tint, alpha}},
};
use gpui::{
    AnimationExt, ClickEvent, Context, Div, FontWeight, KeyDownEvent, ListOffset, MouseButton, MouseDownEvent,
    Rgba, Window, div, prelude::*, px,
};
use std::{sync::atomic::Ordering::Relaxed, time::Duration};

pub struct Tab {
    /// Also names the document inside the PDF engine.
    pub id: u64,
    pub book: Book,
    pub screen: Screen,
    pub nav: Nav,
    /// Where to open it, if not where you left off.
    pub start: Option<usize>,
}

impl Flyleaf {
    /// The PDF engine's name for the book on show.
    pub fn doc(&self) -> u64 {
        self.active.map_or(0, |i| self.tabs[i].id)
    }

    pub fn screen_of(&self, id: u64) -> Option<&Screen> {
        let i = self.tabs.iter().position(|t| t.id == id)?;
        Some(if self.active == Some(i) { &self.screen } else { &self.tabs[i].screen })
    }

    /// A book finished loading. You may have moved to another tab since you asked for it.
    pub fn arrive(&mut self, id: u64, screen: Screen, left_off: Option<usize>, title: Option<String>) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        let front = self.active == Some(i);
        let tab = &mut self.tabs[i];
        let (place, nav) =
            if front { (&mut self.screen, &mut self.nav) } else { (&mut tab.screen, &mut tab.nav) };
        *place = screen;
        // Opened somewhere else on purpose: Ctrl-O still goes back to your own place.
        nav.back.extend(left_off.map(|item_ix| ListOffset { item_ix, offset_in_item: px(0.) }));
        if let Some(title) = title {
            tab.book.title = title.clone();
            if front && let Some(b) = &mut self.book {
                b.title = title;
            }
        }
    }

    /// Put the book on show back in its tab, leaving the library.
    pub fn park(&mut self, cx: &mut Context<Self>) {
        self.remember_place();
        self.close_panel(cx);
        self.managing = false;
        let Some(i) = self.active.take() else { return };
        self.nav.rest(cx);
        let mut screen = std::mem::replace(&mut self.screen, Screen::Library);
        match &mut screen {
            Screen::Pdf(r) => r.rest(cx),
            Screen::Epub(r) => r.rest(),
            _ => {}
        }
        self.tabs[i].screen = screen;
        self.tabs[i].nav = std::mem::take(&mut self.nav);
        self.book = None;
        // Progress has moved on, and galleries show it.
        self.resolve_gallery();
    }

    pub fn show_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.active == Some(i) || i >= self.tabs.len() {
            return;
        }
        self.park(cx);
        let tab = &mut self.tabs[i];
        self.screen = std::mem::replace(&mut tab.screen, Screen::Asleep);
        self.nav = std::mem::take(&mut tab.nav);
        self.book = Some(tab.book.clone());
        self.active = Some(i);
        let start = tab.start.take();
        if matches!(self.screen, Screen::Asleep) {
            self.load(start, cx);
        }
        self.save_state();
        cx.notify();
    }

    pub fn next_tab(&mut self, forward: bool, cx: &mut Context<Self>) {
        let n = self.tabs.len();
        if n == 0 {
            return;
        }
        let to = match (self.active, forward) {
            (Some(i), true) => (i + 1) % n,
            (Some(i), false) => (i + n - 1) % n,
            (None, true) => 0,
            (None, false) => n - 1,
        };
        self.show_tab(to, cx);
    }

    pub fn close_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        let front = self.active == Some(i);
        if front {
            self.park(cx);
        }
        let tab = self.tabs.remove(i);
        tab.nav.release(cx);
        match tab.screen {
            Screen::Pdf(r) => {
                r.release(cx);
                self.engine.close(tab.id);
            }
            Screen::Epub(r) => r.release(cx),
            Screen::Fetching(f) => f.cancel.store(true, Relaxed),
            _ => {}
        }
        if front {
            if self.tabs.is_empty() {
                window.focus(&self.focus, cx);
            } else {
                self.show_tab(i.min(self.tabs.len() - 1), cx);
            }
        } else if let Some(a) = self.active.filter(|a| *a > i) {
            self.active = Some(a - 1);
        }
        self.save_state();
        cx.notify();
    }

    pub fn close_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.active {
            self.close_tab(i, window, cx);
        }
    }

    /// Back to the shelf with every book still open.
    pub fn to_library(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.park(cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Put last session's tabs back. Only the one you were reading is loaded.
    pub fn restore_tabs(&mut self, show: bool, cx: &mut Context<Self>) {
        let last = self.state.last_tab.clone();
        let visitors: Vec<Book> =
            std::mem::take(&mut self.state.visitors).iter().filter_map(|path| Book::from_file(path)).collect();
        for key in std::mem::take(&mut self.state.tabs) {
            // Renamed or gone since: nothing to reopen.
            let Some(book) = self.books.iter().chain(&visitors).find(|b| b.key() == key).cloned() else { continue };
            // A file opened before the shelf was ready may be one of them.
            if self.tabs.iter().any(|t| t.book.key() == key) {
                continue;
            }
            let id = self.next_tab;
            self.next_tab += 1;
            self.tabs.push(Tab { id, book, screen: Screen::Asleep, nav: Nav::default(), start: None });
        }
        let front = self.tabs.iter().position(|t| Some(t.book.key()) == last);
        if show && !self.tabs.is_empty() {
            self.show_tab(front.unwrap_or(self.tabs.len() - 1), cx);
        }
    }

    /// Keys that work wherever you are.
    pub fn tab_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &e.keystroke;
        let command = k.modifiers.secondary(cx);
        match k.key.as_str() {
            // Ctrl Tab everywhere: Cmd Tab belongs to macOS.
            "tab" if k.modifiers.control => self.next_tab(!k.modifiers.shift, cx),
            _ if !command => return false,
            "w" => self.close_active(window, cx),
            "t" => self.to_library(window, cx),
            n if n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9') => {
                self.show_tab((n.as_bytes()[0] - b'1') as usize, cx)
            }
            _ => return false,
        }
        true
    }

    pub fn tab_strip(&self, ink: Rgba, cx: &mut Context<Self>) -> Div {
        let tabs = self.tabs.iter().enumerate().map(|(i, tab)| {
            let on = self.active == Some(i);
            let group = format!("tab-{}", tab.id);
            div()
                .id(("tab", tab.id as usize))
                .group(group.clone())
                .relative()
                .occlude()
                .w(px(208.))
                .min_w(px(44.))
                .h(px(32.))
                .pl(px(10.))
                .pr(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .overflow_hidden()
                .rounded(px(6.))
                .text_size(px(13.))
                .cursor_pointer()
                .when(on, |d| d.bg(alpha(ink, 0.13)).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.text_color(alpha(ink, 0.72)).hover(move |s| s.bg(alpha(ink, 0.07))))
                .child(div().flex_none().size(px(10.)).rounded(px(3.)).bg(Tint::cover(tab.book.letter()).ground))
                .child(div().flex_1().min_w_0().truncate().child(tab.book.title.clone()))
                .child(
                    div()
                        .id(("close-tab", tab.id as usize))
                        .flex_none()
                        .size(px(22.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .font_family(icons::FONT)
                        .text_size(px(9.))
                        .when(!on, |d| d.opacity(0.).group_hover(group, |s| s.opacity(1.)))
                        .hover(move |s| s.bg(alpha(ink, 0.16)))
                        .child(icons::CLOSE)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            cx.stop_propagation();
                            this.close_tab(i, window, cx);
                        })),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| this.close_tab(i, window, cx)),
                )
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.show_tab(i, cx);
                    window.focus(&this.focus, cx);
                }))
                // Opens out from its narrowest, and nudges the others along.
                .with_animation(
                    ("tab-in", tab.id as usize),
                    gpui::Animation::new(Duration::from_millis(180)).with_easing(ease),
                    |d, p| d.w(px(44. + 164. * p)),
                )
        });
        div().min_w_0().flex().items_center().gap(px(4.)).ml(px(6.)).children(tabs)
    }
}
