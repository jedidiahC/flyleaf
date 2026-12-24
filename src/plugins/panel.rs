//! A plugin's panel, over the page.
use crate::{
    app::{Flyleaf, Screen},
    plugins::{self, Plugin, Reply, Section},
    reader::timeline::RAIL,
    ui::{icons, motion::{Arrive, POPOVER, tip}, widgets::{icon_button, sheet}},
};
use anyhow::Result;
use gpui::{
    AnyElement, ClickEvent, Context, Div, Focusable, KeyDownEvent, Rgba, ScrollHandle, SharedString, Stateful,
    Window, div, prelude::*, px,
};
use serde_json::{Value, json};
use std::time::Duration;

/// Longer than this and a plugin is stuck, not slow.
const PATIENCE: Duration = Duration::from_secs(15);
/// Rows drawn, whatever a plugin sends.
const ROWS: usize = 100;

/// A plugin's panel, open over the book on show.
pub struct Panel {
    plugin: String,
    sections: Vec<Section>,
    error: Option<SharedString>,
    /// The latest question. Answers to earlier ones come too late to show.
    ticket: u64,
    waiting: bool,
    /// What the search said when we last asked.
    query: String,
    cursor: usize,
    scroll: ScrollHandle,
}

impl Panel {
    /// What each row you can choose does, in order.
    fn actions(&self) -> impl Iterator<Item = &Value> {
        self.sections.iter().flat_map(|s| &s.rows).take(ROWS).filter_map(|r| r.action.as_ref())
    }

    /// Bring the chosen row into view. Titles and notes are lines in the list too.
    fn follow(&self) {
        let (mut line, mut choice) = (0, 0);
        for s in &self.sections {
            line += s.title.is_some() as usize + s.note.is_some() as usize;
            for r in &s.rows {
                if r.action.is_some() {
                    if choice == self.cursor {
                        // From the very top, so the first title shows as well.
                        return self.scroll.scroll_to_item(if choice == 0 { 0 } else { line });
                    }
                    choice += 1;
                }
                line += 1;
            }
        }
    }
}

impl Flyleaf {
    pub fn plugins_on(&self) -> impl Iterator<Item = (&Plugin, &plugins::Manifest)> {
        self.plugins.iter().filter(|p| self.state.plugins.contains(&p.id)).filter_map(|p| Some((p, p.manifest.as_ref().ok()?)))
    }

    /// Keys for the help sheet.
    pub fn plugin_keys(&self) -> Vec<(String, String)> {
        self.plugins_on().filter_map(|(_, m)| Some((m.key?.to_string(), m.name.clone()))).collect()
    }

    /// One button for each plugin that's on, for the bars over a book.
    pub fn plugin_buttons(&self, ink: Rgba, hover: Rgba, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        let open = self.panel.as_ref().map(|p| p.plugin.as_str());
        self.plugins_on()
            .map(|(p, m)| {
                let id = p.id.clone();
                let key = m.key.map(String::from).unwrap_or_default();
                let (font, icon) = icons::from_plugin(&m.icon);
                icon_button(SharedString::from(format!("plugin-{id}")), icon, ink, hover)
                    .font_family(font)
                    .when(open == Some(&id), |d| d.bg(hover))
                    .tooltip(tip(m.name.clone(), key, self.theme))
                    .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| this.toggle_panel(&id, window, cx)))
            })
            .collect()
    }

    fn toggle_panel(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let same = self.panel.as_ref().is_some_and(|p| p.plugin == id);
        self.close_panel(cx);
        if same {
            window.focus(&self.focus, cx);
            return;
        }
        let Some((_, m)) = self.plugins_on().find(|(p, _)| p.id == id) else { return };
        let hint = m.search.clone();
        self.nav.contents = false;
        self.nav.help = false;
        self.panel = Some(Panel {
            plugin: id.into(),
            sections: Vec::new(),
            error: None,
            ticket: 0,
            waiting: false,
            query: String::new(),
            cursor: 0,
            scroll: ScrollHandle::new(),
        });
        self.panel_search.update(cx, |s, _| s.hint(hint));
        window.focus(&self.panel_search.read(cx).focus_handle(cx), cx);
        self.ask_plugin(None, cx);
    }

    /// The window takes the keys back when it next draws.
    pub fn close_panel(&mut self, cx: &mut Context<Self>) {
        if self.panel.take().is_some() {
            self.panel_search.update(cx, |s, cx| s.clear(cx));
            cx.notify();
        }
    }

    /// The search field changed somehow. Ask again if its words did.
    pub fn panel_typed(&mut self, cx: &mut Context<Self>) {
        let text = self.panel_search.read(cx).text();
        if self.panel.as_ref().is_some_and(|p| p.query != text) {
            self.ask_plugin(None, cx);
        }
    }

    /// What a plugin is told: the book, where you are in it, and what's typed.
    fn question(&self, action: Option<&Value>, query: &str) -> Option<Value> {
        let book = self.book.as_ref()?;
        let root = self.state.root.clone().unwrap_or_default();
        let file = book.path.strip_prefix(&root).unwrap_or(&book.path).to_string_lossy().replace('\\', "/");
        let at = self.place();
        let chapter = self.chapters().iter().rfind(|c| c.2 <= at).map(|c| c.0.to_string());
        let mut out = json!({
            "ask": if action.is_some() { "act" } else { "panel" },
            "query": query,
            "library": root,
            "book": {
                "file": file,
                "title": book.title,
                "author": book.author,
                "format": book.format,
            },
            "place": {
                "unit": if matches!(self.screen, Screen::Pdf(_)) { "page" } else { "paragraph" },
                "position": at + 1,
                "total": self.last_item() + 1,
                "chapter": chapter,
            },
        });
        if let Some(action) = action {
            out["action"] = action.clone();
        }
        Some(out)
    }

    fn ask_plugin(&mut self, action: Option<Value>, cx: &mut Context<Self>) {
        let query = self.panel_search.read(cx).text().to_string();
        let Some(question) = self.question(action.as_ref(), &query) else { return };
        self.plugin_ticket += 1;
        let ticket = self.plugin_ticket;
        let Some(panel) = &mut self.panel else { return };
        panel.ticket = ticket;
        panel.waiting = true;
        panel.query = query;
        let id = panel.plugin.clone();
        let Some(plugin) = self.plugins.iter_mut().find(|p| p.id == id) else { return };
        let answer = plugin.ask(ticket, question);
        cx.spawn(async move |this, cx| {
            let reply = match answer {
                Ok(rx) => rx.recv().await.unwrap_or_else(|_| Err(anyhow::anyhow!("It stopped before answering."))),
                Err(e) => Err(e),
            };
            this.update(cx, |this, cx| this.plugin_said(ticket, action.is_some(), reply, cx)).ok();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            this.update(cx, |this, _| {
                if this.panel.as_ref().is_some_and(|p| p.ticket == ticket && p.waiting)
                    && let Some(plugin) = this.plugins.iter_mut().find(|p| p.id == id)
                {
                    // Its answer arrives as "stopped", and the next question starts it afresh.
                    plugin.stop(true);
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn plugin_said(&mut self, ticket: u64, acted: bool, reply: Result<Reply>, cx: &mut Context<Self>) {
        let reply = reply.unwrap_or_else(|e| Reply { error: Some(format!("{e:#}")), ..Default::default() });
        // Something you chose still happens if you've typed or moved on since.
        if acted && let Some(link) = &reply.open {
            cx.open_url(link);
        }
        let Some(panel) = self.panel.as_mut().filter(|p| p.ticket == ticket) else { return };
        panel.waiting = false;
        panel.error = reply.error.map(SharedString::from);
        if let Some(sections) = reply.panel {
            panel.sections = sections;
            panel.cursor = 0;
            panel.follow();
            if acted {
                panel.query.clear();
                self.panel_search.update(cx, |s, cx| s.clear(cx));
            }
        }
        cx.notify();
    }

    /// Keys while a panel is open. `None` leaves them to the reader; `Some(false)` to the search field.
    pub fn panel_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> Option<bool> {
        let panel = self.panel.as_mut()?;
        let key = e.keystroke.key.as_str();
        if key == "escape" {
            self.close_panel(cx);
            window.focus(&self.focus, cx);
            return Some(true);
        }
        if !self.panel_search.read(cx).focus_handle(cx).is_focused(window) {
            return None;
        }
        let rows = panel.actions().count();
        match key {
            "down" => panel.cursor = (panel.cursor + 1).min(rows.saturating_sub(1)),
            "up" => panel.cursor = panel.cursor.saturating_sub(1),
            // What's listed answers an older question until the new answer is in.
            "enter" if !panel.waiting => {
                let action = panel.actions().nth(panel.cursor).cloned();
                if action.is_some() {
                    self.ask_plugin(action, cx);
                }
            }
            "enter" => {}
            _ => return Some(false),
        }
        if let Some(panel) = &self.panel {
            panel.follow();
        }
        Some(true)
    }

    /// A key no reader wanted may belong to a plugin.
    pub fn plugin_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let k = &e.keystroke;
        if k.modifiers.control {
            return false;
        }
        let typed = k.key_char.as_deref().unwrap_or(&k.key);
        let id = self.plugins_on().find(|(_, m)| m.key.is_some_and(|c| typed == c.to_string())).map(|(p, _)| p.id.clone());
        if let Some(id) = &id {
            self.toggle_panel(id, window, cx);
        }
        id.is_some()
    }

    pub fn panel_view(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let panel = self.panel.as_ref()?;
        let t = self.theme;
        let icon = |glyph: &str| {
            let (font, icon) = icons::from_plugin(glyph);
            div().flex_none().font_family(font).text_size(px(14.)).child(icon)
        };
        let focused = self.panel_search.read(cx).focus_handle(cx).is_focused(window);
        let mut body: Vec<AnyElement> = Vec::new();
        let (mut n, mut choice) = (0, 0);
        for section in &panel.sections {
            if let Some(title) = &section.title {
                body.push(
                    div().px(px(10.)).pt(px(12.)).pb(px(4.)).text_size(px(13.)).text_color(t.ink3).child(title.clone()).into_any_element(),
                );
            }
            if let Some(note) = &section.note {
                body.push(div().px(px(10.)).py(px(8.)).text_color(t.ink2).child(note.clone()).into_any_element());
            }
            for row in &section.rows {
                if n == ROWS {
                    break;
                }
                let on = focused && row.action.is_some() && choice == panel.cursor;
                choice += row.action.is_some() as usize;
                let faint = if on { t.sel_ink } else { t.ink3 };
                let side = row.side.as_ref().map(|s| {
                    let action = s.action.clone();
                    let (font, icon) = icons::from_plugin(&s.icon);
                    icon_button(("panel-side", n), icon, faint, if on { t.ink2 } else { t.line })
                        .font_family(font)
                        .size(px(26.))
                        .text_size(px(11.))
                        .tooltip(tip(s.label.clone(), "", t))
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            // Only the button: the row underneath does something else.
                            cx.stop_propagation();
                            this.ask_plugin(Some(action.clone()), cx);
                        }))
                });
                body.push(
                    div()
                        .id(("panel-row", n))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(10.))
                        .px(px(10.))
                        .py(px(6.))
                        .rounded(px(6.))
                        .when(on, |d| d.bg(t.sel).text_color(t.sel_ink))
                        .children(row.icon.as_deref().map(|i| icon(i).text_color(faint)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(row.title.clone()))
                                .children(row.detail.clone().filter(|d| !d.is_empty()).map(|d| {
                                    div().truncate().text_size(px(12.)).line_height(px(16.)).text_color(faint).child(d)
                                })),
                        )
                        .children(side)
                        .when_some(row.action.clone(), |d, action| {
                            d.cursor_pointer().when(!on, |d| d.hover(|s| s.bg(t.hover))).on_click(cx.listener(
                                move |this, _: &ClickEvent, _, cx| this.ask_plugin(Some(action.clone()), cx),
                            ))
                        })
                        .into_any_element(),
                );
                n += 1;
            }
        }
        if panel.waiting && panel.sections.is_empty() && panel.error.is_none() {
            // Slow to appear: most answers are here before you'd read it.
            body.push(div().px(px(10.)).py(px(8.)).text_color(t.ink3).child("Looking\u{2026}").arrive("panel-wait", 900).into_any_element());
        }
        let bar = if matches!(self.screen, Screen::Pdf(_)) { 52. } else { 48. };
        let tall = window.viewport_size().height.as_f32() - 40. - bar - 24.;
        Some(
            sheet(t, 340.)
                .top(px(bar + 8.))
                .right(px(RAIL + 12.))
                .max_h(px(tall.max(200.)))
                .flex()
                .flex_col()
                .p(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(8.))
                        .h(px(36.))
                        .px(px(10.))
                        .rounded(px(6.))
                        .bg(t.bg)
                        .border_2()
                        .border_color(if focused { t.ink } else { t.line })
                        .child(icon(icons::SEARCH).text_color(t.ink3))
                        .child(div().flex_1().min_w_0().overflow_hidden().child(self.panel_search.clone())),
                )
                .children(panel.error.clone().map(|e| div().flex_none().px(px(10.)).pt(px(10.)).child(e)))
                .child(
                    div()
                        .id(SharedString::from(format!("panel-{}", panel.plugin)))
                        .flex()
                        .flex_col()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&panel.scroll)
                        .mt(px(4.))
                        .children(body),
                )
                .arrive(SharedString::from(format!("panel-in-{}", panel.plugin)), POPOVER)
                .into_any_element(),
        )
    }
}
