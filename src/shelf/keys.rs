//! Keys on the library screen.
use crate::{
    app::Flyleaf,
    books::library::parent,
    shelf::TOOLBAR,
};
use gpui::{Context, ListOffset, Window, px};

impl Flyleaf {
    /// Bring a row to just under the toolbar.
    pub fn scroll_to_row(&mut self, row: usize, row_h: f32) {
        let place = |row: usize| {
            if row == 0 {
                ListOffset { item_ix: 1, offset_in_item: px(0.) }
            } else {
                ListOffset { item_ix: row + 1, offset_in_item: px(row_h - TOOLBAR) }
            }
        };
        // Down from the bottom of the band, whose height only the list knows.
        let depth = |at: ListOffset| {
            let into = at.offset_in_item.as_f32();
            match at.item_ix {
                0 => self.grid.bounds_for_item(0).map(|b| into - b.size.height.as_f32()),
                1 => Some(into),
                ix => Some(TOOLBAR + (ix - 2) as f32 * row_h + into),
            }
        };
        let to = row as f32 * row_h;
        let Some(mut from) = depth(self.grid.logical_scroll_top()) else {
            self.grid_scroll.stop();
            return self.grid.scroll_to(place(row));
        };
        // From one end of the shelf to the other, skip most of the way and slide the last stretch.
        if (to - from).abs() > row_h * 5. {
            let near = if to > from { row - 2 } else { row + 2 };
            self.grid.scroll_to(place(near));
            self.grid_scroll.settle(1.);
            from = near as f32 * row_h;
        }
        self.grid_scroll.to(row, place(row), to - from);
    }

    pub fn library_key(
        &mut self,
        key: &str,
        ctrl: bool,
        shift: bool,
        typing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let was_g = std::mem::take(&mut self.shelf_g);
        let g = self.grid(window);
        let last = self.shown.len().saturating_sub(1);
        let step = |c: Option<usize>, d: isize| match c {
            None => 0,
            Some(c) => c.saturating_add_signed(d).min(last),
        };
        if self.galleries.open.is_some() || self.galleries.guide {
            let find = key == "/" || (ctrl && matches!(key, "k" | "f"));
            if !find && key != "escape" {
                return !ctrl && !self.galleries.guide && self.gallery_key(key, shift, was_g, window);
            }
            self.show_gallery(None);
            if !find {
                return true;
            }
        }
        match key {
            "k" | "f" if ctrl => {
                let handle = gpui::Focusable::focus_handle(self.search.read(cx), cx);
                window.focus(&handle, cx);
                return true;
            }
            "/" if !typing => {
                let handle = gpui::Focusable::focus_handle(self.search.read(cx), cx);
                window.focus(&handle, cx);
                return true;
            }
            "escape" => {
                if self.searching(cx) {
                    self.search.update(cx, |s, cx| s.clear(cx));
                } else if !typing && let Some(f) = &self.folder {
                    // Up one level at a time.
                    let up = parent(f);
                    self.show_folder(up, cx);
                }
                window.focus(&self.focus, cx);
                return true;
            }
            "enter" => {
                let slot = self.cursor.or(typing.then_some(0));
                if let Some(&i) = slot.and_then(|s| self.shown.get(s)) {
                    window.focus(&self.focus, cx);
                    self.open(self.books[i].clone(), cx);
                }
                return true;
            }
            _ => {}
        }
        if self.shown.is_empty() {
            return false;
        }
        // Vim: hjkl move, gg and G go to the ends, d and u move by three rows.
        let key = match key {
            _ if typing || ctrl => key,
            "h" => "left",
            "j" => "down",
            "k" => "up",
            "l" => "right",
            _ => key,
        };
        let to = match key {
            "g" if !typing && !ctrl && shift => last,
            "g" if !typing && !ctrl && was_g => 0,
            "g" if !typing && !ctrl => {
                self.shelf_g = true;
                return true;
            }
            "d" if !typing => step(self.cursor, 3 * g.cols as isize),
            "u" if !typing => step(self.cursor, -3 * g.cols as isize),
            "down" if typing => 0,
            "down" => step(self.cursor, g.cols as isize),
            "up" if !typing => step(self.cursor, -(g.cols as isize)),
            "left" if !typing => step(self.cursor, -1),
            "right" if !typing => step(self.cursor, 1),
            _ => return false,
        };
        if typing {
            window.focus(&self.focus, cx);
        }
        self.cursor = Some(to);
        self.scroll_to_row(to / g.cols, g.row());
        true
    }
}
