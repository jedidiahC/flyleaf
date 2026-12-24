//! Where you are, the search, and the format switch.
use crate::{
    app::Flyleaf,
    books::library::{Format, parent},
    shelf::{Grid, TOOLBAR},
    ui::{icons, motion::{glide, tip}, widgets::{count, icon_button}},
};
use gpui::{
    AnimationExt, ClickEvent, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px,
};

impl Flyleaf {
    pub fn toolbar(&self, g: &Grid, window: &Window, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let title: SharedString = match &self.folder {
            None => "All books".into(),
            Some(f) if f.is_empty() => "Not in a folder".into(),
            Some(f) => f.rsplit('/').next().unwrap_or(f).to_string().into(),
        };
        // The folders above this one, each a way back up.
        let mut above = Vec::new();
        let mut up = self.folder.as_deref().and_then(parent);
        while let Some(f) = up {
            up = parent(&f);
            above.insert(0, f);
        }
        let trail = (!above.is_empty()).then(|| {
            div().flex().min_w_0().overflow_hidden().text_size(px(13.)).line_height(px(18.)).text_color(t.ink3).children(
                above.into_iter().enumerate().map(|(i, f)| {
                    let leaf = f.rsplit('/').next().unwrap_or(&f).to_string();
                    div()
                        .flex()
                        .min_w_0()
                        .when(i > 0, |d| d.child(div().flex_none().px(px(6.)).child("/")))
                        .child(
                            div()
                                .id(("above", i))
                                .min_w_0()
                                .truncate()
                                .cursor_pointer()
                                .hover(|s| s.text_color(t.ink))
                                .child(leaf)
                                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                    this.show_folder(Some(f.clone()), cx)
                                })),
                        )
                }),
            )
        });
        let focused = gpui::Focusable::focus_handle(self.search.read(cx), cx).is_focused(window);
        let searching = self.searching(cx);
        const FORMATS: [f32; 3] = [44., 48., 54.];
        let at = match self.format {
            None => 0,
            Some(Format::Pdf) => 1,
            Some(Format::Epub) => 2,
        };
        // The switch slides to what you picked, and stretches to fit it.
        let thumb = div()
            .absolute()
            .top(px(3.))
            .h(px(30.))
            .rounded(px(4.))
            .bg(t.hover)
            .with_spring("format-left", glide(FORMATS[..at].iter().sum()), |d, x| d.left(px(3. + x)))
            .with_spring("format-width", glide(FORMATS[at]), |d, w| d.map_element(|d| d.w(px(w))));
        let formats = [("All", None), ("PDF", Some(Format::Pdf)), ("EPUB", Some(Format::Epub))];
        div()
            .w_full()
            .h(px(TOOLBAR))
            .px(px(g.inset))
            .flex()
            .items_center()
            .gap(px(12.))
            .bg(t.bg)
            .child(
                div().flex_1().min_w_0().children(trail).child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_size(px(24.))
                                .line_height(px(30.))
                                .font_weight(FontWeight::BOLD)
                                .child(title),
                        )
                        .child(div().flex_none().text_color(t.ink3).child(count(self.shown.len()))),
                ),
            )
            .child(
                div()
                    .id("search")
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .w(px(240.))
                    .h(px(36.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .bg(t.sunk)
                    .border_2()
                    .border_color(if focused { t.ink } else { t.sunk })
                    .child(
                        div()
                            .font_family(icons::FONT)
                            .text_color(t.ink3)
                            .child(icons::SEARCH),
                    )
                    .child(div().flex_1().min_w_0().overflow_hidden().child(self.search.clone()))
                    .when(!searching && !focused, |d| {
                        d.child(
                            div()
                                .px(px(6.))
                                .rounded(px(4.))
                                .bg(t.hover)
                                .text_size(px(12.))
                                .text_color(t.ink2)
                                .child(format!("{}K", platform::COMMAND)),
                        )
                    })
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        let handle = gpui::Focusable::focus_handle(this.search.read(cx), cx);
                        window.focus(&handle, cx);
                    })),
            )
            .child(
                div().relative().flex().flex_none().p(px(3.)).rounded(px(6.)).bg(t.sunk).child(thumb).children(
                    formats.into_iter().enumerate().map(|(i, (label, format))| {
                        let on = self.format == format;
                        div()
                            .id(("format", i))
                            .w(px(FORMATS[i]))
                            .h(px(30.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(4.))
                            .text_size(px(13.))
                            .cursor_pointer()
                            .text_color(if on { t.ink } else { t.ink2 })
                            .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .when(!on, |d| d.hover(|s| s.text_color(t.ink)))
                            .child(label)
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                                this.format = format;
                                this.refilter(cx);
                            }))
                    }),
                ),
            )
            .child(
                icon_button("refresh", icons::REFRESH, t.ink2, t.hover)
                    .tooltip(tip("Look for new books", "", t))
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh(cx))),
            )
    }
}
