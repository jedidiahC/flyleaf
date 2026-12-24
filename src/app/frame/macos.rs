use crate::ui::input::{Copy, Cut, Paste, SelectAll};
use gpui::{
    App, Div, KeyBinding, Menu, MenuItem, MouseButton, MouseDownEvent, OsAction, Rgba, Stateful, SystemMenuType, Window,
    actions, div, prelude::*,
};

actions!(flyleaf, [Quit, Hide, HideOthers, ShowAll, Minimize, Zoom, FullScreen]);

/// The menu bar, and the keys every Mac app answers to.
pub fn set_up(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Minimize, cx| in_front(cx, Window::minimize_window));
    cx.on_action(|_: &Zoom, cx| in_front(cx, Window::zoom_window));
    cx.on_action(|_: &FullScreen, cx| in_front(cx, Window::toggle_fullscreen));
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
    ]);
    cx.set_menus([
        Menu::new("flyleaf").items([
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide flyleaf", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit flyleaf", Quit),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([MenuItem::action("Enter Full Screen", FullScreen)]),
        Menu::new("Window").items([MenuItem::action("Minimize", Minimize), MenuItem::action("Zoom", Zoom)]),
    ]);
}

/// The menu is worked from inside the window that's in front, so wait until it's free.
fn in_front(cx: &mut App, act: fn(&Window)) {
    cx.defer(move |cx| {
        if let Some(window) = cx.active_window() {
            window.update(cx, |_, window, _| act(window)).ok();
        }
    });
}

/// Room to leave at the left of the bar for the traffic lights. Full screen puts them away.
pub fn margin(window: &Window) -> f32 {
    if window.is_fullscreen() { 0. } else { 74. }
}

/// The empty stretch of the bar, to drag the window by. Double-clicking does whatever's chosen in
/// System Settings.
pub fn handle() -> Stateful<Div> {
    div().id("handle").on_mouse_down(MouseButton::Left, |e: &MouseDownEvent, window, _| {
        if e.click_count == 2 {
            window.titlebar_double_click();
        } else {
            window.start_window_move();
        }
    })
}

/// macOS draws its own.
pub fn buttons(_: &Window, _: Rgba) -> Option<Div> {
    None
}
