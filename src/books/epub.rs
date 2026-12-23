//! EPUB → a flat list of blocks the reader can lay out itself. Publisher CSS is ignored on purpose:
//! the reader's typography is the product.
use anyhow::Result;
use ego_tree::NodeRef;
use rbook::Epub;
use scraper::{Html, Node};
use std::{collections::HashMap, ops::Range};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub code: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Heading(u8),
    Para,
    Quote,
    Item,
    Code,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    Text { kind: Kind, text: String, spans: Vec<(Range<usize>, Style)> },
    /// Path inside the EPUB.
    Image(String),
    Rule,
}

pub struct Chapter {
    pub label: String,
    pub depth: usize,
    pub block: usize,
}

pub struct EpubBook {
    epub: Epub,
    pub names: Option<Names>,
    pub blocks: Vec<Block>,
    pub toc: Vec<Chapter>,
}

/// Title and author as the publisher wrote them.
pub type Names = (String, Option<String>);

fn names(epub: &Epub) -> Option<Names> {
    let title = squash(epub.metadata().title()?.value());
    let (title, _) = crate::books::library::clean_name(&title);
    let author = epub.metadata().creators().next().map(|c| squash(c.value()));
    (!title.is_empty()).then_some((title, author.filter(|a| !a.is_empty())))
}

pub fn cover(bytes: Vec<u8>) -> Result<(Option<Vec<u8>>, Option<Names>)> {
    let epub = Epub::options().skip_toc(true).read(std::io::Cursor::new(bytes))?;
    let manifest = epub.manifest();
    let found = manifest.cover_image().or_else(|| {
        manifest.images().find(|i| i.href().as_str().to_lowercase().contains("cover"))
    });
    let image = match found {
        Some(image) => Some(image.read_bytes()?),
        None => None,
    };
    Ok((image, names(&epub)))
}

impl EpubBook {
    pub fn read(bytes: Vec<u8>) -> Result<Self> {
        let epub = Epub::read(std::io::Cursor::new(bytes))?;
        let mut blocks = Vec::new();
        let mut places = HashMap::new();
        for data in epub.reader() {
            // One broken chapter shouldn't cost you the rest of the book.
            let Ok(data) = data else { continue };
            let entry = data.manifest_entry();
            let href = entry.href().path().decode().into_owned();
            places.insert(href.clone(), blocks.len());
            parse(data.content(), &href, &mut blocks, &mut places);
        }
        let last = blocks.len().saturating_sub(1);
        let mut toc = Vec::new();
        if let Some(contents) = epub.toc().contents() {
            for entry in contents.flatten() {
                let Some(href) = entry.href() else { continue };
                let file = href.path().decode().into_owned();
                let block = href
                    .fragment()
                    .and_then(|f| places.get(&format!("{file}#{f}")))
                    .or_else(|| places.get(&file));
                if let Some(&block) = block {
                    let label = squash(entry.label());
                    toc.push(Chapter {
                        label,
                        depth: entry.depth().saturating_sub(1),
                        block: block.min(last),
                    });
                }
            }
        }
        Ok(Self { names: names(&epub), epub, blocks, toc })
    }

    pub fn image(&self, path: &str) -> Result<Vec<u8>> {
        Ok(self.epub.read_resource_bytes(path)?)
    }
}

fn squash(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// XHTML allows `<a id="x"/>`; HTML parsers read that as "open and never close". Expand them.
fn expand_self_closing(src: &str) -> String {
    const VOID: [&str; 8] = ["br", "img", "hr", "image", "col", "input", "meta", "link"];
    let mut out = String::with_capacity(src.len() + 64);
    let mut rest = src;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..=end];
        let name: String =
            tag[1..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == ':').collect();
        if tag.ends_with("/>") && !name.is_empty() && !VOID.contains(&name.as_str()) {
            out.push_str(&tag[..tag.len() - 2]);
            out.push_str("></");
            out.push_str(&name);
            out.push('>');
        } else {
            out.push_str(tag);
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

struct Parser<'a> {
    href: &'a str,
    blocks: &'a mut Vec<Block>,
    places: &'a mut HashMap<String, usize>,
    kind: Kind,
    text: String,
    spans: Vec<(Range<usize>, Style)>,
}

pub fn parse(src: &str, href: &str, blocks: &mut Vec<Block>, places: &mut HashMap<String, usize>) {
    let html = Html::parse_document(&expand_self_closing(src));
    let mut p =
        Parser { href, blocks, places, kind: Kind::Para, text: String::new(), spans: Vec::new() };
    p.walk(html.tree.root(), Style::default());
    p.flush();
}

impl Parser<'_> {
    fn flush(&mut self) {
        let mut text = std::mem::take(&mut self.text);
        let mut spans = std::mem::take(&mut self.spans);
        text.truncate(text.trim_end().len());
        if text.is_empty() {
            return;
        }
        spans.retain_mut(|(r, _)| {
            r.end = r.end.min(text.len());
            r.start < r.end
        });
        self.blocks.push(Block::Text { kind: self.kind, text, spans });
    }

    fn push(&mut self, s: &str, style: Style) {
        let start = self.text.len();
        if self.kind == Kind::Code {
            self.text.push_str(s);
        } else {
            for c in s.chars() {
                // Collapse whitespace, but leave non-breaking spaces alone.
                if c.is_whitespace() && c != '\u{a0}' {
                    if !self.text.is_empty() && !self.text.ends_with([' ', '\n']) {
                        self.text.push(' ');
                    }
                } else {
                    self.text.push(c);
                }
            }
        }
        if style != Style::default() && self.text.len() > start {
            self.spans.push((start..self.text.len(), style));
        }
    }

    fn walk(&mut self, node: NodeRef<Node>, style: Style) {
        for child in node.children() {
            let el = match child.value() {
                Node::Text(t) => {
                    self.push(t, style);
                    continue;
                }
                Node::Element(el) => el,
                _ => continue,
            };
            let name = el.name();
            if matches!(name, "head" | "script" | "style" | "title") {
                continue;
            }
            let kind = match name {
                "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Some(Kind::Heading(name.as_bytes()[1] - b'0')),
                "pre" => Some(Kind::Code),
                "li" | "dd" => Some(Kind::Item),
                "blockquote" => Some(Kind::Quote),
                // A paragraph inside a quote or list item is still that thing.
                "p" | "div" | "section" | "article" | "body" | "ul" | "ol" | "dl" | "dt" | "table" | "tr"
                | "figure" | "figcaption" | "header" | "footer" | "aside" | "nav" | "main" => Some(self.kind),
                _ => None,
            };
            if kind.is_some() {
                self.flush();
            }
            if let Some(id) = el.attr("id") {
                // Mid-paragraph anchors belong to the block being built, which isn't pushed yet.
                self.places.entry(format!("{}#{id}", self.href)).or_insert(self.blocks.len());
            }
            match name {
                "br" => {
                    if !self.text.is_empty() {
                        self.text.push('\n');
                    }
                }
                "hr" => {
                    self.flush();
                    self.blocks.push(Block::Rule);
                }
                "img" | "image" => {
                    if let Some(src) = el.attr("src").or(el.attr("xlink:href")).or(el.attr("href")) {
                        self.flush();
                        self.blocks.push(Block::Image(resolve(self.href, src)));
                    }
                }
                _ => {
                    let mut s = style;
                    s.bold |= matches!(name, "b" | "strong" | "th" | "dt");
                    s.italic |= matches!(name, "i" | "em" | "cite" | "dfn" | "var");
                    s.code |= matches!(name, "code" | "tt" | "kbd" | "samp");
                    let outer = self.kind;
                    self.kind = kind.unwrap_or(outer);
                    self.walk(child, s);
                    if kind.is_some() {
                        self.flush();
                    }
                    self.kind = outer;
                    if matches!(name, "td" | "th") {
                        self.push(" ", Style::default());
                    }
                }
            }
        }
    }
}

/// `../img/a.png` relative to `/OEBPS/text/ch1.xhtml` → `/OEBPS/img/a.png`.
fn resolve(base: &str, src: &str) -> String {
    if src.starts_with('/') {
        return src.to_string();
    }
    let mut parts: Vec<&str> = base.split('/').collect();
    parts.pop();
    for part in src.split('/') {
        match part {
            "." => {}
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(src: &str) -> (Vec<Block>, HashMap<String, usize>) {
        let (mut b, mut p) = (Vec::new(), HashMap::new());
        parse(src, "/t/c.xhtml", &mut b, &mut p);
        (b, p)
    }

    #[test]
    fn self_closing_title_and_anchor_do_not_eat_the_chapter() {
        let (b, p) = blocks("<html><head><title/></head><body><h1>One</h1><p><a id=\"x\"/>Hello  <b>big</b>\n world</p></body></html>");
        assert_eq!(b.len(), 2);
        assert_eq!(p["/t/c.xhtml#x"], 1);
        let Block::Text { text, spans, .. } = &b[1] else { panic!() };
        assert_eq!(text, "Hello big world");
        assert_eq!(&text[spans[0].0.clone()], "big");
    }

    #[test]
    fn code_keeps_its_shape_and_images_resolve() {
        let (b, _) = blocks("<pre>a\n  b</pre><p><img src=\"../i/x.png\"/></p><hr/>");
        assert!(matches!(&b[0], Block::Text { kind: Kind::Code, text, .. } if text == "a\n  b"));
        assert_eq!(b[1], Block::Image("/i/x.png".into()));
        assert_eq!(b[2], Block::Rule);
    }
}
