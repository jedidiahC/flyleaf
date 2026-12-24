//! The Settings sheet: the light, connecting an assistant, and turning plugins on and off.
use crate::{
    app::Flyleaf,
    plugins,
    ui::{icons, motion::{Arrive, POPOVER}, widgets::{sheet, switch}},
};
use gpui::{AnyElement, ClickEvent, Context, FontWeight, Window, div, prelude::*, px};

impl Flyleaf {
    pub fn open_settings(&mut self, cx: &mut Context<Self>) {
        // Look again, so one you've just added is there.
        self.plugins = plugins::find(std::mem::take(&mut self.plugins));
        self.managing = true;
        self.readers = platform::readers();
        let on: Vec<String> = self.plugins_on().map(|(p, _)| p.id.clone()).collect();
        for id in on {
            self.load_settings(&id, cx);
        }
        cx.notify();
    }

    fn turn_plugin(&mut self, id: &str, on: bool, cx: &mut Context<Self>) {
        if on {
            self.state.plugins.insert(id.into());
            self.load_settings(id, cx);
        } else {
            self.state.plugins.remove(id);
            self.settings.remove(id);
            if let Some(p) = self.plugins.iter_mut().find(|p| p.id == id) {
                p.stop(false);
            }
        }
        self.save_state();
        cx.notify();
    }

    /// Opens beside the row in the sidebar that you clicked.
    pub fn settings_sheet(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.managing {
            return None;
        }
        let t = self.theme;
        let rows: Vec<_> = self
            .plugins
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let on = self.state.plugins.contains(&p.id);
                let (name, about, (font, icon)) = match &p.manifest {
                    Ok(m) => (m.name.clone(), m.about.clone(), icons::from_plugin(&m.icon)),
                    Err(why) => (p.id.clone(), why.clone(), (icons::FONT, icons::WARNING.into())),
                };
                let more = p.manifest.as_ref().ok().filter(|_| on).map(|m| self.settings_view(&p.id, m.key, cx));
                let id = p.id.clone();
                let head = div()
                    .id(("plugin", i))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .p(px(12.))
                    .rounded(px(6.))
                    .child(div().flex_none().font_family(font).text_size(px(18.)).child(icon))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(name))
                            .child(div().text_size(px(13.)).text_color(t.ink2).child(about)),
                    )
                    .when(p.manifest.is_ok(), |d| {
                        d.cursor_pointer().hover(|s| s.bg(t.hover)).child(switch(on, t)).on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.turn_plugin(&id, !on, cx)),
                        )
                    });
                div().child(head).children(more)
            })
            .collect();
        let none = rows.is_empty();
        let label = |s: &'static str| {
            div().px(px(12.)).pt(px(12.)).pb(px(4.)).text_size(px(13.)).text_color(t.ink3).child(s)
        };
        let assistant = div()
            .id("assistant")
            .flex()
            .items_center()
            .gap(px(14.))
            .p(px(12.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|s| s.bg(t.hover))
            .child(div().flex_none().font_family(icons::FONT).text_size(px(18.)).child(icons::CHAT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child("Connect an assistant"))
                    .child(
                        div()
                            .text_size(px(13.))
                            .text_color(t.ink2)
                            .child("Let Claude, or any app that uses MCP, read along with you and build galleries."),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .font_family(icons::FONT)
                    .text_size(px(12.))
                    .text_color(t.ink3)
                    .child(icons::RIGHT),
            )
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.managing = false;
                this.show_guide();
                cx.notify();
            }));
        let opens = self.readers.as_deref().map(|readers| {
            let all = readers.iter().all(|r| r.ours);
            let line = readers
                .iter()
                .map(|r| match &r.app {
                    _ if r.ours => format!("{} open in flyleaf.", r.kind),
                    Some(app) => format!("{} open in {app}.", r.kind),
                    None => format!("Nothing opens {} yet.", r.kind),
                })
                .collect::<Vec<_>>()
                .join(" ");
            div()
                .id("opens")
                .flex()
                .items_center()
                .gap(px(14.))
                .p(px(12.))
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(t.hover))
                .child(
                    div()
                        .flex_none()
                        .font_family(icons::FONT)
                        .text_size(px(18.))
                        .child(if all { icons::TICK } else { icons::ONE_PAGE }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Open books with flyleaf"))
                        .child(div().text_size(px(13.)).text_color(t.ink2).child(line)),
                )
                .child(
                    div().flex_none().font_family(icons::FONT).text_size(px(12.)).text_color(t.ink3).child(icons::RIGHT),
                )
                .on_click(|_, _, _| platform::choose_reader())
        });
        let size = window.viewport_size();
        let close = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.managing = false;
            cx.notify();
        });
        Some(
            div()
                .id("plugins-away")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .on_click(close)
                .child(
                    sheet(t, 460.)
                        .id("plugins")
                        .bottom(px(8.))
                        .left(px(self.sidebar_width(window) + 8.))
                        .max_h(px(size.height.as_f32() - 56.))
                        .overflow_y_scroll()
                        .p(px(12.))
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(div().px(px(12.)).pt(px(12.)).text_size(px(18.)).font_weight(FontWeight::BOLD).child("Settings"))
                        .child(label("Light"))
                        .child(div().px(px(12.)).pb(px(8.)).child(self.light_switch(cx)))
                        .when_some(opens, |d, opens| d.child(label("Files")).child(opens))
                        .child(label("Assistants"))
                        .child(assistant)
                        .child(label("Plugins"))
                        .children(rows)
                        .when(none, |d| d.child(div().px(px(12.)).pb(px(8.)).text_color(t.ink2).child("None here yet.")))
                        .child(
                            div()
                                .p(px(12.))
                                .text_size(px(13.))
                                .text_color(t.ink3)
                                .child(format!("Plugins are programs that run on this {}, so only turn on ones you trust.", platform::COMPUTER))
                                .child(
                                    div().flex().child(
                                        div()
                                            .id("plugins-folder")
                                            .mt(px(8.))
                                            .text_color(t.ink2)
                                            .cursor_pointer()
                                            .hover(|s| s.text_color(t.ink))
                                            .child("Open the plugins folder")
                                            .on_click(|_, _, cx| {
                                                let dir = plugins::own_folder();
                                                match std::fs::create_dir_all(&dir) {
                                                    Ok(()) => cx.open_with_system(&dir),
                                                    Err(e) => eprintln!("plugins folder: {e}"),
                                                }
                                            }),
                                    ),
                                ),
                        ),
                )
                .arrive("plugins-in", POPOVER)
                .into_any_element(),
        )
    }
}
