//! A plugin's settings, under its switch. The plugin says what they are in plugin.json and flyleaf draws
//! them, keeping what you choose in the plugin's settings.json. What isn't chosen is left to the plugin.
use crate::{
    app::Flyleaf,
    plugins::{self, Field, Kind, Reply},
    store,
    ui::{icons, input::TextInput, motion::tip, widgets::icon_button},
};
use anyhow::{Context as _, Result};
use gpui::{
    ClickEvent, Context, Div, Entity, FontWeight, PathPromptOptions, SharedString, Subscription, div,
    prelude::*, px,
};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, path::Path, time::Duration};

const PATIENCE: Duration = Duration::from_secs(15);

#[derive(Default)]
pub struct Settings {
    chosen: Map<String, Value>,
    /// What the plugin uses for anything not chosen.
    defaults: Map<String, Value>,
    error: Option<SharedString>,
    /// The latest question to the plugin, until it's answered.
    waiting: Option<u64>,
    inputs: HashMap<String, (Entity<TextInput>, Subscription)>,
}

impl Settings {
    fn value(&self, key: &str) -> Option<&str> {
        self.chosen.get(key).or_else(|| self.defaults.get(key))?.as_str()
    }
}

fn read(id: &str) -> Result<Map<String, Value>> {
    let path = plugins::own_folder().join(id).join("settings.json");
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).with_context(|| format!("There\u{2019}s a mistake in {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
        Err(e) => Err(e).with_context(|| format!("Couldn\u{2019}t read {}", path.display())),
    }
}

/// `path` as seen from `base`, with forward slashes. `None` if it's somewhere else.
fn inside(base: &str, path: &Path) -> Option<String> {
    let parts = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>();
    let (base, path) = (parts(Path::new(base)), parts(path));
    let within = base.len() <= path.len() && base.iter().zip(&path).all(|(a, b)| a.to_lowercase() == b.to_lowercase());
    within.then(|| path[base.len()..].join("/"))
}

/// The end of a path says which folder it is, so that's what a long one keeps.
fn ending(path: &str) -> String {
    const ROOM: usize = 32;
    let n = path.chars().count();
    if n <= ROOM {
        return path.into();
    }
    let tail: String = path.chars().skip(n - ROOM + 1).collect();
    // From a whole name if there is one.
    let from = tail.find(['/', '\\']).unwrap_or(0);
    format!("\u{2026}{}", &tail[from..])
}

impl Flyleaf {
    fn fields(&self, id: &str) -> Vec<Field> {
        let plugin = self.plugins.iter().find(|p| p.id == id);
        plugin.and_then(|p| Some(p.manifest.as_ref().ok()?.settings.clone())).unwrap_or_default()
    }

    /// Get a plugin's settings ready to show.
    pub fn load_settings(&mut self, id: &str, cx: &mut Context<Self>) {
        let fields = self.fields(id);
        if fields.is_empty() {
            return;
        }
        let mut s = Settings::default();
        match read(id) {
            Ok(chosen) => s.chosen = chosen,
            Err(e) => s.error = Some(format!("{e:#}").into()),
        }
        for f in fields.iter().filter(|f| f.kind == Kind::Text) {
            let input = cx.new(|cx| TextInput::new("", cx));
            let text = s.chosen.get(&f.key).and_then(Value::as_str).unwrap_or_default().to_string();
            input.update(cx, |i, cx| i.set(text, cx));
            let (plugin, key) = (id.to_string(), f.key.clone());
            let sub = cx.observe(&input, move |this, input, cx| {
                let text = input.read(cx).text().to_string();
                let now = this.settings.get(&plugin).and_then(|s| s.chosen.get(&key)?.as_str()).unwrap_or_default();
                if now != text {
                    this.choose(&plugin, &key, Some(text).filter(|t| !t.is_empty()), cx);
                }
            });
            s.inputs.insert(f.key.clone(), (input, sub));
        }
        self.settings.insert(id.into(), s);
        self.ask_settings(id, cx);
    }

    /// Ask what it uses when nothing is chosen, and whether what is chosen will do.
    fn ask_settings(&mut self, id: &str, cx: &mut Context<Self>) {
        self.plugin_ticket += 1;
        let ticket = self.plugin_ticket;
        let Some(plugin) = self.plugins.iter_mut().find(|p| p.id == id) else { return };
        let answer = plugin.ask(ticket, json!({ "ask": "settings" }));
        if let Some(s) = self.settings.get_mut(id) {
            s.waiting = Some(ticket);
        }
        let id = id.to_string();
        let late = id.clone();
        cx.spawn(async move |this, cx| {
            let reply = match answer {
                Ok(rx) => rx.recv().await.unwrap_or_else(|_| Err(anyhow::anyhow!("It stopped before answering."))),
                Err(e) => Err(e),
            };
            let reply = reply.unwrap_or_else(|e| Reply { error: Some(format!("{e:#}")), ..Default::default() });
            this.update(cx, |this, cx| {
                let Some(s) = this.settings.get_mut(&id).filter(|s| s.waiting == Some(ticket)) else { return };
                s.waiting = None;
                let unreadable = || read(&id).err().map(|e| format!("{e:#}"));
                s.error = reply.error.or_else(unreadable).map(SharedString::from);
                if let Some(defaults) = reply.defaults {
                    s.defaults = defaults;
                }
                for (key, (input, _)) in &s.inputs {
                    let hint = s.defaults.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
                    input.update(cx, |i, _| i.hint(hint));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            this.update(cx, |this, _| {
                if this.settings.get(&late).is_some_and(|s| s.waiting == Some(ticket))
                    && let Some(plugin) = this.plugins.iter_mut().find(|p| p.id == late)
                {
                    plugin.stop(true);
                }
            })
            .ok();
        })
        .detach();
    }

    /// Keep one choice, or with `None` go back to the plugin's own.
    fn choose(&mut self, id: &str, key: &str, value: Option<String>, cx: &mut Context<Self>) {
        // Read again first: the file is there to be edited by hand too, and a broken one isn't ours to replace.
        let saved = read(id).and_then(|mut all| {
            match value {
                Some(v) => all.insert(key.into(), v.into()),
                None => all.remove(key),
            };
            std::fs::create_dir_all(plugins::own_folder().join(id))?;
            store::save(&format!("plugins/{id}/settings.json"), &all)?;
            Ok(all)
        });
        let Some(s) = self.settings.get_mut(id) else { return };
        match saved {
            Ok(all) => {
                s.chosen = all;
                self.ask_settings(id, cx);
            }
            Err(e) => {
                s.waiting = None;
                s.error = Some(format!("{e:#}").into());
            }
        }
        cx.notify();
    }

    fn pick_folder(&mut self, id: String, field: Field, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Use this folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let Some(path) = paths.into_iter().next() else { return };
            this.update(cx, |this, cx| {
                let Some(s) = this.settings.get_mut(&id) else { return };
                let value = match &field.within {
                    None => Some(path.to_string_lossy().into_owned()),
                    Some(outer) => s.value(outer).and_then(|base| inside(base, &path)),
                };
                match value {
                    Some(value) => this.choose(&id, &field.key, Some(value), cx),
                    None => {
                        s.error = Some(format!("{} has to be inside {}.", field.label, s.outer_name(&field)).into());
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    /// What goes under a plugin's switch while it's on.
    pub fn settings_view(&self, id: &str, key: Option<char>, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let fields = self.fields(id);
        let shown = self.settings.get(id);
        let rows = fields.into_iter().enumerate().filter_map(|(n, f)| {
            let s = shown?;
            let chosen = s.chosen.contains_key(&f.key);
            let label = div().flex_none().w(px(84.)).text_color(t.ink3).child(f.label.clone());
            let row = div().flex().items_center().gap(px(8.)).h(px(32.)).child(label);
            if let Some((input, _)) = s.inputs.get(&f.key) {
                return Some(row.child(
                    div().flex_1().min_w_0().px(px(8.)).py(px(4.)).rounded(px(6.)).bg(t.bg).border_1().border_color(t.line).overflow_hidden().child(input.clone()),
                ));
            }
            let text = match s.value(&f.key) {
                Some("") => s.outer_name(&f),
                Some(v) => ending(v),
                None if s.waiting.is_some() => "Looking\u{2026}".into(),
                None => "Not chosen".into(),
            };
            let (plugin, name, back) = (id.to_string(), id.to_string(), f.key.clone());
            let button = SharedString::from(format!("pick-{id}-{n}"));
            Some(
                row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(if chosen { t.ink } else { t.ink2 })
                        .child(text),
                )
                .when(chosen, |d| {
                    d.child(
                        icon_button(SharedString::from(format!("unpick-{id}-{n}")), icons::CLOSE, t.ink3, t.hover)
                            .size(px(26.))
                            .text_size(px(11.))
                            .tooltip(tip("Use the default", "", t))
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.choose(&name, &back, None, cx))),
                    )
                })
                .child(
                    div()
                        .id(button)
                        .flex_none()
                        .px(px(10.))
                        .py(px(3.))
                        .rounded(px(6.))
                        .bg(t.hover)
                        .cursor_pointer()
                        .hover(|s| s.bg(t.line))
                        .child("Change")
                        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_folder(plugin.clone(), f.clone(), cx))),
                ),
            )
        });
        div()
            .pl(px(44.))
            .pr(px(12.))
            .pt(px(4.))
            .pb(px(12.))
            .text_size(px(13.))
            .children(rows)
            .children(shown.and_then(|s| s.error.clone()).map(|e| div().py(px(6.)).child(e)))
            .child(div().pt(px(6.)).flex().items_center().gap(px(5.)).text_color(t.ink2).map(|d| match key {
                Some(key) => d
                    .child("Press")
                    .child(
                        div()
                            .px(px(6.))
                            .rounded(px(4.))
                            .bg(t.hover)
                            .text_color(t.ink)
                            .font_weight(FontWeight::MEDIUM)
                            .child(key.to_string()),
                    )
                    .child("in a book to open it."),
                None => d.child("Its button is in the bar above a book."),
            }))
    }
}

impl Settings {
    /// The folder a field has to stay inside, by its own name.
    fn outer_name(&self, field: &Field) -> String {
        let outer = field.within.as_deref().and_then(|k| self.value(k)).unwrap_or_default();
        Path::new(outer).file_name().map_or(outer.to_string(), |n| n.to_string_lossy().into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_paths_keep_their_end() {
        assert_eq!(ending("C:\\vault"), "C:\\vault");
        assert_eq!(ending("C:/Users/someone/Documents/Notes/My vault"), "\u{2026}/Documents/Notes/My vault");
        assert_eq!(ending(&"\u{1F4D6}".repeat(40)).chars().count(), 32);
    }

    #[test]
    fn folders_inside_folders() {
        let at = |p: &str| inside("C:/Users/me/vault", Path::new(p));
        assert_eq!(at("c:/users/me/Vault/\u{1F4DA} Shelf/Notes").unwrap(), "\u{1F4DA} Shelf/Notes");
        assert_eq!(at("C:/Users/me/vault").unwrap(), "");
        assert_eq!(at("C:/Users/me/vault two/x"), None);
        assert_eq!(at("C:/Users"), None);
        #[cfg(windows)]
        assert_eq!(at("c:\\users\\me\\Vault\\Shelf\\Notes").unwrap(), "Shelf/Notes");
    }
}
