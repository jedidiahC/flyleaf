//! PDFium is not thread-safe, so exactly one thread ever touches it. Everyone else sends jobs.
use anyhow::{Context as _, Result, anyhow};
use pdfium_render::prelude::*;
use std::{collections::{HashMap, VecDeque}, path::Path, sync::mpsc::{Sender, channel}};

/// Pixels in the BGRA order the GPU wants.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub struct Opened {
    /// Page sizes in points.
    pub sizes: Vec<(f32, f32)>,
    /// Chapters as (title, depth, page).
    pub outline: Vec<(String, usize, usize)>,
}

type Reply<T> = async_channel::Sender<Result<T>>;

enum Job {
    Open { doc: u64, bytes: Vec<u8>, reply: Reply<Opened> },
    Page { doc: u64, index: usize, width: u32, reply: Reply<Bitmap> },
    Text { doc: u64, index: usize, reply: Reply<String> },
    Cover { bytes: Vec<u8>, width: u32, reply: Reply<Bitmap> },
    Close { doc: u64 },
}

#[derive(Clone)]
pub struct PdfEngine(Sender<Job>);

impl PdfEngine {
    pub fn start() -> Self {
        let (tx, rx) = channel::<Job>();
        std::thread::Builder::new()
            .name("pdfium".into())
            .spawn(move || {
                let pdfium: Result<&'static Pdfium> = bind().map(|p| &*Box::leak(Box::new(p)));
                let mut open: HashMap<u64, PdfDocument<'static>> = HashMap::new();
                let ready = || pdfium.as_ref().map_err(|e| anyhow!("{e:#}")).copied();
                // Covers come in by the dozen. Pages of the book you're reading go ahead of them.
                let mut covers = VecDeque::new();
                loop {
                    let next = if covers.is_empty() { rx.recv().ok() } else { rx.try_recv().ok() };
                    let job = match next {
                        Some(job @ Job::Cover { .. }) => {
                            covers.push_back(job);
                            continue;
                        }
                        Some(job) => job,
                        None => match covers.pop_front() {
                            Some(job) => job,
                            None => break,
                        },
                    };
                    match job {
                        Job::Open { doc: id, bytes, reply } => {
                            let result = ready().and_then(|p| {
                                let doc = p.load_pdf_from_byte_vec(bytes, None)?;
                                let sizes = doc
                                    .pages()
                                    .iter()
                                    .map(|p| (p.width().value, p.height().value))
                                    .collect();
                                let outline = outline(&doc);
                                open.insert(id, doc);
                                Ok(Opened { sizes, outline })
                            });
                            let _ = reply.send_blocking(result);
                        }
                        // A closed reply means the page scrolled away; don't draw it.
                        Job::Page { reply, .. } | Job::Cover { reply, .. } if reply.is_closed() => {}
                        Job::Page { doc, index, width, reply } => {
                            let result = open
                                .get(&doc)
                                .context("the book was closed")
                                .and_then(|d| draw(d, index, width));
                            let _ = reply.send_blocking(result);
                        }
                        Job::Text { doc, index, reply } => {
                            let result = open.get(&doc).context("the book was closed").and_then(|d| text(d, index));
                            let _ = reply.send_blocking(result);
                        }
                        Job::Cover { bytes, width, reply } => {
                            let result = ready().and_then(|p| {
                                draw(&p.load_pdf_from_byte_vec(bytes, None)?, 0, width)
                            });
                            let _ = reply.send_blocking(result);
                        }
                        Job::Close { doc } => drop(open.remove(&doc)),
                    }
                }
            })
            .expect("spawn pdfium thread");
        Self(tx)
    }

    async fn ask<T>(&self, job: impl FnOnce(Reply<T>) -> Job) -> Result<T> {
        let (tx, rx) = async_channel::bounded(1);
        self.0.send(job(tx)).map_err(|_| anyhow!("pdf engine stopped"))?;
        rx.recv().await.context("pdf engine stopped")?
    }

    pub async fn open(&self, doc: u64, bytes: Vec<u8>) -> Result<Opened> {
        self.ask(|reply| Job::Open { doc, bytes, reply }).await
    }
    pub async fn page(&self, doc: u64, index: usize, width: u32) -> Result<Bitmap> {
        self.ask(|reply| Job::Page { doc, index, width, reply }).await
    }
    pub async fn text(&self, doc: u64, index: usize) -> Result<String> {
        self.ask(|reply| Job::Text { doc, index, reply }).await
    }
    /// Waits for the answer, so not for the window's own thread.
    pub fn cover(&self, bytes: Vec<u8>, width: u32) -> Result<Bitmap> {
        let (reply, rx) = async_channel::bounded(1);
        self.0.send(Job::Cover { bytes, width, reply }).map_err(|_| anyhow!("pdf engine stopped"))?;
        rx.recv_blocking().context("pdf engine stopped")?
    }
    pub fn close(&self, doc: u64) {
        let _ = self.0.send(Job::Close { doc });
    }
}

/// Bookmarks, flattened in reading order. Capped, because broken files can link in circles.
fn outline(doc: &PdfDocument) -> Vec<(String, usize, usize)> {
    let mut out: Vec<(String, usize, usize)> = Vec::new();
    let mut stack: Vec<_> = doc.bookmarks().root().map(|b| (b, 0)).into_iter().collect();
    let mut seen = 0;
    while let Some((mark, depth)) = stack.pop() {
        seen += 1;
        if seen > 3000 {
            break;
        }
        let title = mark.title().unwrap_or_default();
        let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(Ok(page)) = mark.destination().map(|d| d.page_index())
            && !title.is_empty()
            // Scan sites like to sign their work.
            && !title.starts_with("http")
        {
            out.push((title, depth, page.max(0) as usize));
        }
        stack.extend(mark.next_sibling().map(|b| (b, depth)));
        if depth < 8 {
            stack.extend(mark.first_child().map(|b| (b, depth + 1)));
        }
    }
    // Some files hang everything off one bookmark holding the book's name.
    if out.iter().filter(|o| o.1 == 0).count() == 1 && out.len() > 1 {
        out.iter_mut().for_each(|o| o.1 = o.1.saturating_sub(1));
    }
    out
}

fn text(doc: &PdfDocument, index: usize) -> Result<String> {
    let page = doc.pages().get(index as _)?;
    let words = page.text()?.all().replace("\r\n", "\n");
    // PDFium marks a word split over two lines with one of these.
    Ok(words.replace("\u{2}\n", "").replace(['\u{2}', '\u{fffe}', '\0'], ""))
}

fn draw(doc: &PdfDocument, index: usize, width: u32) -> Result<Bitmap> {
    let page = doc.pages().get(index as _)?;
    let ratio = page.height().value / page.width().value.max(1.0);
    // Odd pages (posters, till receipts) shouldn't be able to ask for gigabytes.
    let height = ((width as f32 * ratio) as u32).clamp(1, 12_000);
    let config = PdfRenderConfig::new().set_fixed_size(width as _, height as _);
    let bitmap = page.render_with_config(&config)?;
    let mut data = bitmap.as_rgba_bytes();
    data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p.swap(0, 2));
    Ok(Bitmap { width: bitmap.width() as u32, height: bitmap.height() as u32, bgra: data })
}

fn bind() -> Result<Pdfium> {
    let name = Pdfium::pdfium_platform_library_name();
    let library = platform::shipped(&name, Path::new("vendor/pdfium/bin").join(&name))
        .with_context(|| format!("{} is missing", name.display()))?;
    Ok(Pdfium::new(Pdfium::bind_to_library(library)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The library has to be there, be for this system, and be the version the bindings expect.
    #[test]
    fn draws_a_page() {
        let mut pdf = b"%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n\
            3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 100]/Contents 4 0 R>>endobj\n\
            4 0 obj<</Length 25>>stream\n1 0 0 rg 0 0 200 100 re f\nendstream endobj\n"
            .to_vec();
        pdf.extend(b"trailer<</Root 1 0 R>>\n%%EOF");
        let page = PdfEngine::start().cover(pdf, 40).unwrap();
        assert_eq!((page.width, page.height), (40, 20));
        assert_eq!(&page.bgra[..4], &[0, 0, 255, 255]);
    }
}
