//! PDFium is not thread-safe, so exactly one thread ever touches it. Everyone else sends jobs.
use anyhow::{Context as _, Result, anyhow};
use pdfium_render::prelude::*;
use std::{
    path::PathBuf,
    sync::mpsc::{Sender, channel},
};

/// Pixels in the BGRA order the GPU wants.
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

type Reply<T> = async_channel::Sender<Result<T>>;

enum Job {
    Open { bytes: Vec<u8>, reply: Reply<Vec<(f32, f32)>> },
    Page { index: usize, width: u32, reply: Reply<Bitmap> },
    Cover { bytes: Vec<u8>, width: u32, reply: Reply<Bitmap> },
    Close,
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
                let mut open: Option<PdfDocument<'static>> = None;
                let ready = || pdfium.as_ref().map_err(|e| anyhow!("{e:#}")).copied();
                while let Ok(job) = rx.recv() {
                    match job {
                        Job::Open { bytes, reply } => {
                            open = None;
                            let result = ready().and_then(|p| {
                                let doc = p.load_pdf_from_byte_vec(bytes, None)?;
                                let sizes = doc
                                    .pages()
                                    .iter()
                                    .map(|p| (p.width().value, p.height().value))
                                    .collect();
                                open = Some(doc);
                                Ok(sizes)
                            });
                            let _ = reply.send_blocking(result);
                        }
                        // A closed reply means the page scrolled away; don't draw it.
                        Job::Page { reply, .. } | Job::Cover { reply, .. } if reply.is_closed() => {}
                        Job::Page { index, width, reply } => {
                            let result = open
                                .as_ref()
                                .context("no document open")
                                .and_then(|d| draw(d, index, width));
                            let _ = reply.send_blocking(result);
                        }
                        Job::Cover { bytes, width, reply } => {
                            let result = ready().and_then(|p| {
                                draw(&p.load_pdf_from_byte_vec(bytes, None)?, 0, width)
                            });
                            let _ = reply.send_blocking(result);
                        }
                        Job::Close => open = None,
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

    /// Returns every page's size in points.
    pub async fn open(&self, bytes: Vec<u8>) -> Result<Vec<(f32, f32)>> {
        self.ask(|reply| Job::Open { bytes, reply }).await
    }
    pub async fn page(&self, index: usize, width: u32) -> Result<Bitmap> {
        self.ask(|reply| Job::Page { index, width, reply }).await
    }
    pub async fn cover(&self, bytes: Vec<u8>, width: u32) -> Result<Bitmap> {
        self.ask(|reply| Job::Cover { bytes, width, reply }).await
    }
    pub fn close(&self) {
        let _ = self.0.send(Job::Close);
    }
}

fn draw(doc: &PdfDocument, index: usize, width: u32) -> Result<Bitmap> {
    let page = doc.pages().get(index as _)?;
    let ratio = page.height().value / page.width().value.max(1.0);
    // Odd pages (posters, till receipts) shouldn't be able to ask for gigabytes.
    let height = ((width as f32 * ratio) as u32).clamp(1, 12_000);
    let config = PdfRenderConfig::new().set_fixed_size(width as _, height as _);
    let bitmap = page.render_with_config(&config)?;
    let mut data = bitmap.as_rgba_bytes();
    data.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    Ok(Bitmap { width: bitmap.width() as u32, height: bitmap.height() as u32, bgra: data })
}

fn bind() -> Result<Pdfium> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(PathBuf::from)) {
        dirs.push(dir);
    }
    dirs.push(concat!(env!("CARGO_MANIFEST_DIR"), "/vendor/pdfium/bin").into());
    let dll = dirs
        .iter()
        .map(|d| Pdfium::pdfium_platform_library_name_at_path(d))
        .find(|p| p.exists())
        .context("pdfium.dll is missing")?;
    Ok(Pdfium::new(Pdfium::bind_to_library(dll)?))
}
