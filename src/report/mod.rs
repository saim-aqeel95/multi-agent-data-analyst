//! Minimal dependency-free PDF report writer (text + tables).
//!
//! For production charts, generate PNGs (e.g. via `plotters`) and embed them
//! with an image-capable PDF crate such as `printpdf`. The layout engine
//! here (flowing text lines, wrapped to the page width) is fully usable.

use crate::agents::Analysis;
use anyhow::Result;
use std::fmt::Write as _;

const PAGE_W: f32 = 595.0; // A4 points
const PAGE_H: f32 = 842.0;
const MARGIN: f32 = 56.0;
const LINE_H: f32 = 16.0;
const CHAR_W: f32 = 5.6; // Helvetica ~11pt average char width
const MAX_CHARS: usize = ((PAGE_W - 2.0 * MARGIN) / CHAR_W) as usize;

/// A laid-out page: each line is (text, y_position, font_size).
#[derive(Default)]
struct Page {
    y: f32,
    ops: String,
}

impl Page {
    fn new() -> Self {
        let mut p = Self {
            y: PAGE_H - MARGIN,
            ops: String::new(),
        };
        p.text("AI Data Analyst Report", 18.0);
        p.gap();
        p
    }

    fn gap(&mut self) {
        self.y -= LINE_H / 2.0;
    }

    fn text(&mut self, s: &str, size: f32) {
        for wrapped in wrap(s, MAX_CHARS) {
            let escaped = pdf_escape(&wrapped);
            let _ = writeln!(
                self.ops,
                "BT /F1 {size} Tf {MARGIN} {:.2} Td ({escaped}) Tj ET",
                self.y
            );
            self.y -= LINE_H;
        }
    }

    fn section(&mut self, title: &str) {
        self.gap();
        self.text(title, 14.0);
    }
}

fn wrap(s: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for para in s.split('\n') {
        let mut line = String::new();
        for word in para.split_whitespace() {
            if line.len() + word.len() + 1 > width && !line.is_empty() {
                out.push(line.clone());
                line.clear();
            }
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
        out.push(line);
    }
    out
}

fn pdf_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

/// Render an analysis into a PDF file.
pub fn write_report(analysis: &Analysis, path: &str) -> Result<()> {
    let mut page = Page::new();

    page.section("Short Answer");
    page.text(&analysis.short_answer, 11.0);

    page.section("SQL Executed");
    page.text(&analysis.sql, 10.0);

    page.section("Results");
    let header: String = analysis.result_table.columns.join("  |  ");
    page.text(&header, 9.0);
    for row in &analysis.result_table.rows {
        page.text(&row.join("  |  "), 9.0);
    }

    page.section("Detailed Analysis");
    page.text(&analysis.detailed_narrative, 11.0);

    std::fs::write(path, build_pdf(&[page.ops]))?;
    Ok(())
}

/// Assemble a one-or-more-page PDF from raw content streams.
fn build_pdf(pages: &[String]) -> Vec<u8> {
    let mut objs: Vec<String> = Vec::new();
    // 1: catalog, 2: pages, 3: font
    objs.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    let kids: String = (0..pages.len())
        .map(|i| format!("{} 0 R", 4 + i * 2))
        .collect::<Vec<_>>()
        .join(" ");
    objs.push(format!(
        "<< /Type /Pages /Kids [{kids}] /Count {} >>",
        pages.len()
    ));
    objs.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());

    for (i, content) in pages.iter().enumerate() {
        let page_id = 4 + i * 2;
        let content_id = page_id + 1;
        objs.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {PAGE_W} {PAGE_H}] \
             /Resources << /Font << /F1 3 0 R >> >> /Contents {content_id} 0 R >>",
        ));
        objs.push(
            format!("<< /Length {} >>", content.len()) + "\nstream\n" + content + "endstream",
        );
    }

    let mut pdf = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, obj) in objs.iter().enumerate() {
        offsets.push(pdf.len());
        let _ = write!(pdf, "{} 0 obj\n{}\nendobj\n", i + 1, obj);
    }
    let xref_pos = pdf.len();
    let _ = write!(pdf, "xref\n0 {}\n", objs.len() + 1);
    pdf.push_str("0000000000 65535 f \n");
    for off in &offsets {
        let _ = writeln!(pdf, "{off:010} 00000 n ");
    }
    let _ = write!(
        pdf,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF",
        objs.len() + 1
    );
    pdf.into_bytes()
}
