use gpui::{App, Div, Rgba, Stateful, Window, WindowControlArea, div, prelude::*, px, rgb};

/// There's no menu bar to fill.
pub fn set_up(_: &mut App) {}

/// Room to leave at the left of the bar.
pub fn margin(_: &Window) -> f32 {
    0.
}

/// The empty stretch of the bar, to drag the window by.
pub fn handle() -> Stateful<Div> {
    div().id("handle").window_control_area(WindowControlArea::Drag)
}

/// Minimise, maximise and close, drawn the way Windows 11 does. Windows works them.
pub fn buttons(window: &Window, ink: Rgba) -> Option<Div> {
    let hover = Rgba { a: 0.12, ..ink };
    let button = |id: &'static str, icon: &'static str, area: WindowControlArea, hover: Rgba| {
        div()
            .id(id)
            .w(px(46.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .font_family("Segoe Fluent Icons")
            .occlude()
            .window_control_area(area)
            .hover(move |s| s.bg(hover))
            .child(icon)
    };
    let max = if window.is_maximized() { "\u{E923}" } else { "\u{E922}" };
    Some(
        div()
            .flex()
            .flex_none()
            .h_full()
            .child(button("min", "\u{E921}", WindowControlArea::Min, hover))
            .when(window.is_resizable(), |d| d.child(button("max", max, WindowControlArea::Max, hover)))
            .child(button("close", "\u{E8BB}", WindowControlArea::Close, rgb(0xC42B1C))),
    )
}
