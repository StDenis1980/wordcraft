//! `cargo xtask visual-diff REF.pdf TEST.pdf OUTDIR [--private] [--dpi N]`: page-by-page
//! comparison of two PDFs of the same document — a reference the user exported themselves (never
//! committed: files produced by other word processors stay out of the repo) and WordCraft's export.
//!
//! Lines are rebuilt from the word boxes and matched by their text without spaces, so the two
//! producers' text order and symbol-font codes don't count as differences.
//!
//! Per page: SSIM of the greyscale raster (8×8 windows), share of pixels differing by more than 64
//! levels, lines in each, share of the reference's lines found with the same text in WordCraft
//! (same line break), median |Δy| and max |Δx| of the matched lines, whether the page starts with
//! the same line. Writes `OUTDIR/result.json` and, unless `--private`, `diff_pNNN.ppm` maps
//! (reference red, WordCraft blue, shared ink black). `--private` writes numbers and line hashes
//! only, for confidential documents.
//!
//! Needs poppler's `pdftoppm` and `pdftotext` on PATH.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

struct Gray {
    w: usize,
    h: usize,
    px: Vec<u8>,
}

/// One text line: page (0-based), top y, left x, text.
struct Line {
    page: usize,
    y: f64,
    x: f64,
    text: String,
}

pub fn run(args: &[&str]) -> Result<(), String> {
    let private = args.contains(&"--private");
    let dpi = match args.iter().position(|a| *a == "--dpi") {
        Some(i) => args.get(i + 1).and_then(|v| v.parse::<u32>().ok()).filter(|d| (36..=300).contains(d)).ok_or("--dpi takes 36..=300")?,
        None => 100,
    };
    let pos: Vec<&str> =
        args.iter().enumerate().filter(|(i, a)| !(a.starts_with("--") || *i > 0 && args[i - 1] == "--dpi")).map(|(_, a)| *a).collect();
    let [reference, test, out] = pos.as_slice() else {
        return Err("usage: cargo xtask visual-diff REF.pdf TEST.pdf OUTDIR [--private] [--dpi N]".into());
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let tmp = out.join(".visual-diff-tmp");
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let result = compare(Path::new(reference), Path::new(test), &out, &tmp, dpi, private);
    let _ = std::fs::remove_dir_all(&tmp);
    let report = result?;
    std::fs::write(out.join("result.json"), serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    println!("{}", report["summary"]);
    Ok(())
}

fn compare(reference: &Path, test: &Path, out: &Path, tmp: &Path, dpi: u32, private: bool) -> Result<Value, String> {
    let rp = rasterize(reference, dpi, tmp, "r")?;
    let tp = rasterize(test, dpi, tmp, "t")?;
    let l1 = lines_of(reference)?;
    let l2 = lines_of(test)?;
    let t1: Vec<String> = l1.iter().map(|l| norm(&l.text)).collect();
    let t2: Vec<String> = l2.iter().map(|l| norm(&l.text)).collect();
    let matched = match_lines(&l1, &l2);
    let label = |t: &str| if private { hash(t) } else { t.chars().take(70).collect() };
    let mut pages = Vec::new();
    let mut dx_diffs = Vec::new();
    let mut ssims = Vec::new();
    for p in 0..rp.len().max(tp.len()) {
        let mut row = json!({"page": p + 1});
        if let (Some(a), Some(b)) = (rp.get(p), tp.get(p)) {
            let (ga, gb) = (read_pgm(a)?, read_pgm(b)?);
            let s = ssim(&ga, &gb);
            ssims.push(s);
            row["ssim"] = json!(round(s, 4));
            row["diff_px"] = json!(round(diff_share(&ga, &gb) * 100.0, 2));
            if !private {
                write_diff_map(&ga, &gb, &out.join(format!("diff_p{:03}.ppm", p + 1)))?;
            }
        }
        let ref_ix: Vec<usize> = (0..l1.len()).filter(|&i| l1[i].page == p).collect();
        row["lines"] = json!([ref_ix.len(), l2.iter().filter(|l| l.page == p).count()]);
        let same: Vec<(usize, usize)> = ref_ix.iter().filter_map(|&i| matched[i].map(|j| (i, j))).collect();
        if !ref_ix.is_empty() {
            row["same_break"] = json!(round(100.0 * same.len() as f64 / ref_ix.len() as f64, 1));
        }
        let mut dys: Vec<f64> = same.iter().filter(|&&(_, j)| l2[j].page == p).map(|&(i, j)| (l1[i].y - l2[j].y).abs()).collect();
        dys.sort_by(f64::total_cmp);
        if let Some(m) = dys.get(dys.len() / 2) {
            row["dy"] = json!(round(*m, 1));
        }
        let mut max_dx = 0.0f64;
        for &(i, j) in &same {
            let dx = l2[j].x - l1[i].x;
            max_dx = max_dx.max(dx.abs());
            if dx.abs() > 6.0 {
                dx_diffs.push(json!({"page": p + 1, "kind": "dx", "value": round(dx, 1), "line": label(&t1[i])}));
            }
        }
        row["dx"] = json!(round(max_dx, 1));
        if let Some(&first) = ref_ix.first() {
            // The same line, at the top of the same page.
            let top = l2.iter().filter(|l| l.page == p).map(|l| l.y).fold(f64::INFINITY, f64::min);
            let starts = matched[first].is_some_and(|j| l2[j].page == p && l2[j].y <= top + 2.0);
            row["page_start_same"] = json!(starts);
        }
        pages.push(row);
    }
    // The lines of each page that only one side has: different line breaks (first 40 pages).
    let used: HashSet<usize> = matched.iter().flatten().copied().collect();
    let mut breaks = Vec::new();
    for p in 0..rp.len().max(tp.len()) {
        let a: Vec<usize> = (0..l1.len()).filter(|&i| l1[i].page == p && matched[i].is_none()).collect();
        let b: Vec<usize> = (0..l2.len()).filter(|&j| l2[j].page == p && !used.contains(&j)).collect();
        if (!a.is_empty() || !b.is_empty()) && breaks.len() < 40 {
            breaks.push(json!({
                "ref_page": p + 1,
                "ref_lines": a.len(),
                "test_lines": b.len(),
                "ref": a.iter().take(3).map(|&i| label(&t1[i])).collect::<Vec<_>>(),
                "test": b.iter().take(3).map(|&j| label(&t2[j])).collect::<Vec<_>>(),
            }));
        }
    }
    dx_diffs.sort_by(|a, b| b["value"].as_f64().unwrap_or(0.0).abs().total_cmp(&a["value"].as_f64().unwrap_or(0.0).abs()));
    dx_diffs.truncate(50);
    let summary = json!({
        "pages": [rp.len(), tp.len()],
        "ssim_mean": round(if ssims.is_empty() { 0.0 } else { ssims.iter().sum::<f64>() / ssims.len() as f64 }, 4),
        "same_break_pct": round(100.0 * used.len() as f64 / l1.len().max(1) as f64, 1),
        "page_starts_same": pages.iter().filter(|r| r["page_start_same"] == true).count(),
        "lines": [l1.len(), l2.len()],
    });
    Ok(json!({"summary": summary, "pages": pages, "dx_diffs": dx_diffs, "break_diffs": breaks}))
}

fn tool(name: &str, args: &[&std::ffi::OsStr]) -> Result<Vec<u8>, String> {
    let o = Command::new(name).args(args).output().map_err(|e| format!("{name} (poppler) not found: {e}"))?;
    if !o.status.success() {
        return Err(format!("{name} failed: {}", String::from_utf8_lossy(&o.stderr).trim()));
    }
    Ok(o.stdout)
}

/// Page images as greyscale PGM files, in page order.
fn rasterize(pdf: &Path, dpi: u32, tmp: &Path, tag: &str) -> Result<Vec<PathBuf>, String> {
    let prefix = tmp.join(tag);
    let dpi = dpi.to_string();
    tool("pdftoppm", &["-r".as_ref(), dpi.as_ref(), "-gray".as_ref(), pdf.as_os_str(), prefix.as_os_str()])?;
    let mut files: Vec<(usize, PathBuf)> = std::fs::read_dir(tmp)
        .map_err(|e| e.to_string())?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n = name.strip_prefix(&format!("{tag}-"))?.strip_suffix(".pgm")?.parse().ok()?;
            Some((n, e.path()))
        })
        .collect();
    files.sort();
    Ok(files.into_iter().map(|(_, p)| p).collect())
}

/// A binary (P5) 8-bit PGM.
fn read_pgm(path: &Path) -> Result<Gray, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut fields = Vec::new();
    let mut i = 0;
    while fields.len() < 4 && i < data.len() {
        if data[i] == b'#' {
            while i < data.len() && data[i] != b'\n' {
                i += 1;
            }
        } else if data[i].is_ascii_whitespace() {
            i += 1;
        } else {
            let start = i;
            while i < data.len() && !data[i].is_ascii_whitespace() {
                i += 1;
            }
            fields.push(String::from_utf8_lossy(&data[start..i]).into_owned());
        }
    }
    let bad = || format!("{}: not an 8-bit P5 PGM", path.display());
    let [magic, w, h, max] = fields.as_slice() else { return Err(bad()) };
    let (w, h): (usize, usize) = (w.parse().map_err(|_| bad())?, h.parse().map_err(|_| bad())?);
    if magic != "P5" || max != "255" {
        return Err(bad());
    }
    let px = data.get(i + 1..i + 1 + w * h).ok_or_else(bad)?.to_vec();
    Ok(Gray { w, h, px })
}

/// Mean SSIM over non-overlapping 8×8 windows of the common area.
fn ssim(a: &Gray, b: &Gray) -> f64 {
    const WIN: usize = 8;
    let (w, h) = ((a.w.min(b.w) / WIN) * WIN, (a.h.min(b.h) / WIN) * WIN);
    let (c1, c2) = ((0.01f64 * 255.0).powi(2), (0.03f64 * 255.0).powi(2));
    let (mut sum, mut n) = (0.0, 0usize);
    for by in (0..h).step_by(WIN) {
        for bx in (0..w).step_by(WIN) {
            let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for y in by..by + WIN {
                for x in bx..bx + WIN {
                    let (p, q) = (f64::from(a.px[y * a.w + x]), f64::from(b.px[y * b.w + x]));
                    (sa, sb, saa, sbb, sab) = (sa + p, sb + q, saa + p * p, sbb + q * q, sab + p * q);
                }
            }
            let k = (WIN * WIN) as f64;
            let (ma, mb) = (sa / k, sb / k);
            let (va, vb, cov) = (saa / k - ma * ma, sbb / k - mb * mb, sab / k - ma * mb);
            sum += ((2.0 * ma * mb + c1) * (2.0 * cov + c2)) / ((ma * ma + mb * mb + c1) * (va + vb + c2));
            n += 1;
        }
    }
    if n == 0 { 0.0 } else { sum / n as f64 }
}

fn diff_share(a: &Gray, b: &Gray) -> f64 {
    let (w, h) = (a.w.min(b.w), a.h.min(b.h));
    let mut n = 0usize;
    for y in 0..h {
        for x in 0..w {
            if a.px[y * a.w + x].abs_diff(b.px[y * b.w + x]) > 64 {
                n += 1;
            }
        }
    }
    if w * h == 0 { 0.0 } else { n as f64 / (w * h) as f64 }
}

/// Reference ink red, WordCraft ink blue, both black (binary PPM).
fn write_diff_map(a: &Gray, b: &Gray, path: &Path) -> Result<(), String> {
    let (w, h) = (a.w.min(b.w), a.h.min(b.h));
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for y in 0..h {
        for x in 0..w {
            let (p, q) = (a.px[y * a.w + x], b.px[y * b.w + x]);
            out.extend_from_slice(&[q, p.min(q), p]);
        }
    }
    std::fs::write(path, out).map_err(|e| format!("{}: {e}", path.display()))
}

/// Lines of the text layer, from `pdftotext -bbox-layout`.
fn lines_of(pdf: &Path) -> Result<Vec<Line>, String> {
    let xml = String::from_utf8_lossy(&tool("pdftotext", &["-bbox-layout".as_ref(), pdf.as_os_str(), "-".as_ref()])?).into_owned();
    Ok(parse_bbox(&xml))
}

fn attr(tag: &str, name: &str) -> Option<f64> {
    let at = tag.find(&format!(" {name}=\""))? + name.len() + 3;
    tag.get(at..)?.split('"').next()?.parse().ok()
}

/// One word of the text layer with its box.
struct Word {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    text: String,
}

fn parse_bbox(xml: &str) -> Vec<Line> {
    let mut lines = Vec::new();
    for (page, body) in xml.split("<page ").skip(1).enumerate() {
        let words = body
            .split("<word")
            .skip(1)
            .filter_map(|w| {
                let (tag, rest) = w.split_once('>')?;
                let text = unescape(rest.split("</word>").next().unwrap_or(""));
                let (x0, y0, x1, y1) = (attr(tag, "xMin")?, attr(tag, "yMin")?, attr(tag, "xMax")?, attr(tag, "yMax")?);
                Some(Word { x0, y0, x1, y1, text })
            })
            .collect();
        lines.extend(visual_lines(page, words));
    }
    lines
}

/// The page's lines as a reader sees them: words side by side at about the same height, with no
/// wide gap (another column or cell) between them. `pdftotext`'s own lines depend on the order
/// and spacing the producer wrote the text in: it splits a raised footnote number or a list
/// number from its line in one producer's file and not in another's.
fn visual_lines(page: usize, mut words: Vec<Word>) -> Vec<Line> {
    words.sort_by(|a, b| a.x0.total_cmp(&b.x0).then(a.y0.total_cmp(&b.y0)));
    // Each line with the box of its last word.
    let mut built: Vec<(Line, Word)> = Vec::new();
    for w in words {
        let next_to = built
            .iter_mut()
            .filter(|(_, last)| {
                let (h, tall) = ((w.y1 - w.y0).min(last.y1 - last.y0), (w.y1 - w.y0).max(last.y1 - last.y0));
                let level = ((w.y0 + w.y1) - (last.y0 + last.y1)).abs() / 2.0 <= 0.5 * h;
                level && (-2.0..=1.2 * tall).contains(&(w.x0 - last.x1))
            })
            .min_by(|a, b| (w.x0 - a.1.x1).total_cmp(&(w.x0 - b.1.x1)));
        match next_to {
            Some((line, last)) => {
                line.text.push(' ');
                line.text.push_str(&w.text);
                *last = w;
            }
            None => built.push((Line { page, y: w.y0, x: w.x0, text: w.text.clone() }, w)),
        }
    }
    let mut lines: Vec<Line> = built.into_iter().map(|(line, _)| line).collect();
    lines.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    lines
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What two lines are compared by: the text without spaces (a tab leaves none in one producer's
/// file and one in another's), every symbol-font code and box glyph as one box (Word writes the
/// symbol font's private code, WordCraft the Unicode equivalent).
fn key(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '\u{E000}'..='\u{F8FF}' | '\u{25A0}'..='\u{25FF}' | '\u{2610}'..='\u{2612}' | '\u{2B00}'..='\u{2BFF}' | '\u{1F780}'..='\u{1F7FF}' => {
                '\u{25A1}'
            }
            c => c,
        })
        .collect()
}

/// For each reference line, the test line with the same key: one on the nearest page, then at
/// the nearest height. Each test line is used once.
fn match_lines(reference: &[Line], test: &[Line]) -> Vec<Option<usize>> {
    let mut by_key: HashMap<String, Vec<usize>> = HashMap::new();
    for (j, l) in test.iter().enumerate() {
        by_key.entry(key(&l.text)).or_default().push(j);
    }
    reference
        .iter()
        .map(|r| {
            let same = by_key.get_mut(&key(&r.text))?;
            let near = |j: usize| (test[j].page.abs_diff(r.page), (test[j].y - r.y).abs());
            let at = (0..same.len()).min_by(|&a, &b| {
                let (a, b) = (near(same[a]), near(same[b]));
                a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
            })?;
            Some(same.remove(at))
        })
        .collect()
}

/// A short stable hash of a line, for `--private` (FNV-1a, 64 bit).
fn hash(s: &str) -> String {
    let h = s.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{h:016x}")[..10].to_string()
}

fn round(v: f64, places: i32) -> f64 {
    let k = 10f64.powi(places);
    (v * k).round() / k
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gray(w: usize, h: usize, f: impl Fn(usize, usize) -> u8) -> Gray {
        Gray { w, h, px: (0..w * h).map(|i| f(i % w, i / w)).collect() }
    }

    #[test]
    fn ssim_is_one_for_the_same_image_and_lower_for_a_shifted_one() {
        let a = gray(64, 64, |x, y| if (x / 4 + y / 4) % 2 == 0 { 0 } else { 255 });
        let b = gray(64, 64, |x, y| if ((x + 2) / 4 + y / 4) % 2 == 0 { 0 } else { 255 });
        assert!((ssim(&a, &a) - 1.0).abs() < 1e-9);
        assert!(ssim(&a, &b) < 0.9);
        assert_eq!(diff_share(&a, &a), 0.0);
    }

    #[test]
    fn lines_match_by_text_whatever_their_order_spacing_and_box_glyphs() {
        let line = |page: usize, y: f64, text: &str| Line { page, y, x: 0.0, text: text.into() };
        let a = [line(0, 10.0, "ii. Share files"), line(0, 20.0, "\u{F063} Other"), line(0, 30.0, "one two"), line(0, 40.0, "three")];
        let b = [line(0, 20.0, "\u{2B1C} Other"), line(0, 10.0, "ii.Share files"), line(0, 30.0, "one"), line(0, 40.0, "two three")];
        assert_eq!(match_lines(&a, &b), vec![Some(1), Some(0), None, None]);
    }

    #[test]
    fn a_raised_number_joins_its_line_and_another_cell_does_not() {
        let word = |x0: f64, y0: f64, x1: f64, text: &str| Word { x0, y0, x1, y1: y0 + 10.0, text: text.into() };
        let lines = visual_lines(0, vec![word(200.0, 100.0, 230.0, "cell"), word(50.0, 100.0, 90.0, "Code"), word(90.5, 96.0, 94.0, "1")]);
        let text: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(text, vec!["Code 1", "cell"]);
    }

    #[test]
    fn bbox_layout_lines_keep_page_position_and_text() {
        let xml = r#"<doc><page width="595" height="842"><flow><block><line xMin="72" yMin="80" xMax="200" yMax="92">
<word xMin="72.0" yMin="80.5" xMax="100" yMax="92">Tom</word><word xMin="104" yMin="80.5" xMax="200" yMax="92">&amp; Jerry</word>
</line></block></flow></page><page width="595" height="842"><flow><block><line><word xMin="90" yMin="100" xMax="120" yMax="110">Two</word></line></block></flow></page></doc>"#;
        let l = parse_bbox(xml);
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].page, l[0].x, l[0].y, l[0].text.as_str()), (0, 72.0, 80.5, "Tom & Jerry"));
        assert_eq!((l[1].page, l[1].text.as_str()), (1, "Two"));
    }

    #[test]
    fn pgm_header_with_a_comment_is_read() {
        let dir = std::env::temp_dir().join(format!("wc-vd-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("a.pgm");
        let mut data = b"P5\n# made by test\n2 2\n255\n".to_vec();
        data.extend_from_slice(&[0, 64, 128, 255]);
        std::fs::write(&p, data).unwrap();
        let g = read_pgm(&p).unwrap();
        assert_eq!((g.w, g.h, g.px.clone()), (2, 2, vec![0, 64, 128, 255]));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
