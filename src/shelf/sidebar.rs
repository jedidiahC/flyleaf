//! Folders down the left, with Settings and the light at the foot.
use crate::{
    app::Flyleaf,
    books::library::is_below,
    shelf::STATUS,
    ui::{motion::{along, glide, tip, within}, theme::{Mode, Tint}, widgets::{commas, icon_button}},
};
use gpui::{
    AnimationExt, ClickEvent, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px, relative,
    rgb,
};

const SIDEBAR: f32 = 232.;

impl Flyleaf {
    pub fn sidebar_width(&self, window: &Window) -> f32 {
        if window.viewport_size().width.as_f32() < 1180. { 216. } else { SIDEBAR }
    }

    pub fn sidebar(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = self.theme;
        let row = |id: usize, on: bool| {
            div()
                .id(("folder", id))
                .flex()
                .items_center()
                .h(px(32.))
                .flex_none()
                .px(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.sel).text_color(t.sel_ink).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
        };
        let books = |n: usize, on: bool| {
            div()
                .flex_none()
                .pl(px(8.))
                .text_size(px(13.))
                .text_color(if on { t.sel_ink } else { t.ink3 })
                .child(commas(n))
        };
        let guide = self.galleries.guide;
        let browsing = self.galleries.open.is_none() && !guide;
        let galleries = self.galleries.all.iter().enumerate().map(|(i, g)| {
            let on = self.galleries.open.as_ref() == Some(&g.id);
            let id = g.id.clone();
            div()
                .id(("gallery", i))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(10.))
                .h(px(32.))
                .px(px(10.))
                .rounded(px(6.))
                .cursor_pointer()
                .when(on, |d| d.bg(t.sel).text_color(t.sel_ink).font_weight(FontWeight::MEDIUM))
                .when(!on, |d| d.hover(|s| s.bg(t.hover)))
                .child(div().flex_none().size(px(12.)).rounded(px(3.)).bg(Tint::cover(g.letter()).ground))
                .child(div().min_w_0().truncate().child(g.title.clone()))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.show_gallery(Some(id.clone()));
                    cx.notify();
                }))
        });
        // Always here, so you can find out about galleries before you have one.
        let new_gallery = row(self.folders.len() + 2, guide)
            .gap(px(10.))
            .when(!guide, |d| d.text_color(t.ink2))
            .child(
                div().flex_none().w(px(12.)).font_family("Segoe Fluent Icons").text_size(px(12.)).child("\u{E710}"),
            )
            .child(div().min_w_0().truncate().child("New gallery"))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.show_guide();
                cx.notify();
            }));
        let label = |s: &'static str| {
            div().flex_none().px(px(10.)).pt(px(16.)).pb(px(4.)).text_size(px(13.)).text_color(t.ink3).child(s)
        };
        let open = &self.state.open_folders;
        let mut folded: Option<&str> = None;
        let mut folders = Vec::new();
        for (i, (name, n)) in self.folders.iter().enumerate() {
            // Skip everything below a folded folder; the tree lists it straight after.
            if folded.is_some_and(|f| is_below(name, f)) {
                continue;
            }
            let has_more = self.folders.get(i + 1).is_some_and(|next| is_below(&next.0, name));
            let unfolded = has_more && open.contains(name);
            folded = (has_more && !unfolded).then_some(name.as_str());
            let on = browsing && self.folder.as_ref() == Some(name);
            // Folded away over the folder on show: hint at where you are.
            let holds = browsing && folded.is_some() && self.folder.as_ref().is_some_and(|f| is_below(f, name));
            let depth = name.matches('/').count();
            let label: SharedString = match name.rsplit('/').next() {
                Some("") | None => "Not in a folder".into(),
                Some(leaf) => leaf.to_string().into(),
            };
            let (to, fold) = (name.clone(), name.clone());
            let slide = match &self.unfolded {
                Some((f, at)) if is_below(name, f) && within(*at, 160) && !cx.reduce_motion() => along(*at, 160),
                _ => 1.,
            };
            if slide < 1. {
                window.request_animation_frame();
            }
            let arrow = div()
                .id(("fold", i))
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(px(22.))
                .h(px(32.))
                .when(has_more, |d| {
                    d.font_family("Segoe Fluent Icons")
                        .text_size(px(10.))
                        .text_color(if on { t.sel_ink } else { t.ink3 })
                        .child(if unfolded { "\u{E70D}" } else { "\u{E76C}" })
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                            // Only the arrow: the row underneath would open the folder too.
                            cx.stop_propagation();
                            this.fold(&fold, !unfolded, cx);
                        }))
                });
            folders.push(
                row(i + 1, on)
                    .pl(px(2. + 14. * depth as f32))
                    .when(slide < 1., |d| d.h(px(32. * slide)).opacity(slide).overflow_hidden())
                    .when(holds, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(arrow)
                    .child(div().flex_1().min_w_0().truncate().child(label))
                    .child(books(*n, on))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.show_gallery(None);
                        // A second click on the folder you're in folds it again.
                        this.fold(&to, has_more && !(on && unfolded), cx);
                        this.show_folder(Some(to.clone()), cx);
                    })),
            );
        }
        let all_on = browsing && self.folder.is_none();
        let all = row(0, all_on)
            .child(div().flex_1().min_w_0().truncate().child("All books"))
            .child(books(self.books.len(), all_on))
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.show_gallery(None);
                this.show_folder(None, cx);
            }));
        div()
            .flex_none()
            .w(px(self.sidebar_width(window)))
            .h_full()
            .bg(t.sunk)
            .p(px(8.))
            .pb(px((STATUS - 32.) / 2.))
            .flex()
            .flex_col()
            .child(all)
            .child(
                div()
                    .id("folders")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(label("Galleries"))
                    .children(galleries)
                    .child(new_gallery)
                    .child(label("Folders"))
                    .children(folders),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .pt(px(8.))
                    .child(
                        row(self.folders.len() + 1, false)
                            .flex_1()
                            .gap(px(10.))
                            .text_color(t.ink2)
                            // Not a place you're in, so it doesn't look like the folder that is.
                            .when(self.managing, |d| d.bg(t.hover).text_color(t.ink))
                            .child(div().flex_none().font_family("Segoe Fluent Icons").text_size(px(14.)).child("\u{E713}"))
                            .child("Settings")
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.open_settings(cx))),
                    )
                    .child(
                        icon_button("light", "\u{E793}", t.ink2, t.hover)
                            .tooltip(tip("Change the light", "", t))
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.set_mode(this.theme.mode.next(), cx))),
                    ),
            )
    }

    /// Day, Dusk or Night, with a thumb that slides to the one you pick.
    pub fn light_switch(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let modes = Mode::ALL.iter().enumerate().map(|(i, &(mode, name))| {
            let on = t.mode == mode;
            let swatch = [rgb(0xFFFFFF), rgb(0xF6E1D4), rgb(0x141416)][i];
            div()
                .id(("mode", i))
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .h(px(32.))
                .rounded(px(6.))
                .text_size(px(13.))
                .cursor_pointer()
                .when(on, |d| d.font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(t.ink2).hover(|s| s.text_color(t.ink)))
                .child(div().size(px(13.)).rounded_full().bg(swatch).border_1().border_color(t.ink3))
                .child(name)
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.set_mode(mode, cx)))
        });
        div()
            .relative()
            .flex()
            .child(
                div().absolute().top_0().h_full().w(relative(1. / 3.)).rounded(px(6.)).bg(t.hover).with_spring(
                    "mode",
                    glide(Mode::ALL.iter().position(|m| m.0 == t.mode).unwrap_or(0) as f32),
                    |d, i| d.left(relative(i / 3.)),
                ),
            )
            .children(modes)
    }
}
