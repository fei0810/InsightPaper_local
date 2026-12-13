//! A handwritten signature taken off a picture of it: a photograph of a sheet of paper, a scan, or a picture somebody
//! has already, with or without a background. What is kept is how much ink is where (`annotpdf::Signature`), nothing
//! of the paper. The phone apps do the same to what their cameras take (`Ink.extract` in Swift and in Kotlin): the
//! steps and the numbers are these, and a change here goes into both.
//!
//! The paper round a pixel is what is left when everything thin and dark is filled in (a closing: the brightest within
//! reach, then the darkest of those), so a shadow across the sheet, the edge of the paper and the table beyond it are
//! paper too, however dark, and only a line is ink. How much ink is the part of the paper's light that is missing, so a
//! line in the shade counts as one in the light does. It is done twice: on the picture made small, to find the
//! signature, and on that piece of the picture as it was taken, so the lines are as sharp as the photograph has them.

use crate::annotpdf::Signature;
use anyhow::{Result, bail};

/// The most a signature is kept at, in pixels.
const MOST: (usize, usize) = (640, 360);
/// The longer side of the picture the signature is looked for in, and how far round a pixel of it the paper is read.
const LOOK: usize = 800;
const REACH: usize = 12;
/// The part of the light missing (of 255) that is taken for a line, and the fewest pixels a line and all of them have.
const LINE: u8 = 41;
const SPECK: usize = 12;
const FEWEST: usize = 24;

/// The signature in a picture of `width` by `height` brightnesses, rows from the top. With `clear` the picture had no
/// background (it was transparent there): all that is dark is ink, however broad.
pub fn taken(gray: &[u8], width: usize, height: usize, clear: bool) -> Result<Signature> {
    const NONE: &str = "没有识别到笔迹。请换一张白纸黑字、拍得清楚的图片。";
    if width == 0 || height == 0 || gray.len() != width * height { bail!(NONE) }
    let ink = |gray: &[u8], w: usize, h: usize, reach: usize| if clear { gray.iter().map(|g| 255 - g).collect() } else { missing(gray, w, h, reach) };
    let scale = (LOOK as f32 / width.max(height) as f32).min(1.);
    let (w, h) = (((width as f32 * scale) as usize).max(1), ((height as f32 * scale) as usize).max(1));
    let small = shrunk(gray, width, [0., 0., width as f32, height as f32], w, h);
    let seen = ink(&small, w, h, REACH);
    // What is much fainter than the pen (a ruled line, the grain of the paper) is none of it.
    let Some([left, top, right, bottom]) = found(&seen, w, h, LINE.max((0.35 * pen(&seen)) as u8)) else { bail!(NONE) };
    let room = 8.;
    let area = [((left as f32 - room) / scale).max(0.), ((top as f32 - room) / scale).max(0.), ((right as f32 + room) / scale).min(width as f32), ((bottom as f32 + room) / scale).min(height as f32)];
    let (across, down) = (area[2] - area[0], area[3] - area[1]);
    let fit = (MOST.0 as f32 / across).min(MOST.1 as f32 / down).min(1.);
    let (w, h) = (((across * fit) as usize).clamp(1, MOST.0), ((down * fit) as usize).clamp(1, MOST.1));
    let piece = shrunk(gray, width, area, w, h);
    let mut ink = ink(&piece, w, h, ((REACH as f32 * fit / scale).ceil() as usize).clamp(REACH, 60));
    // A faint pen is made as black as any.
    let pen = pen(&ink);
    for i in &mut ink { *i = ((*i as f32 - 0.35 * pen) / (0.4 * pen) * 255.).clamp(0., 255.) as u8 }
    let mut edge = [w, h, 0, 0];
    for (at, _) in ink.iter().enumerate().filter(|(_, i)| **i > 76) { edge = around(edge, at % w, at / w) }
    let [left, top, right, bottom] = edge;
    if right <= left || bottom <= top { bail!(NONE) }
    let mask: Vec<u8> = (top..bottom).flat_map(|y| ink[y * w + left..y * w + right].iter().copied()).collect();
    Signature::new((right - left) as u64, (bottom - top) as u64, &mask)
}

fn around([left, top, right, bottom]: [usize; 4], x: usize, y: usize) -> [usize; 4] {
    [left.min(x), top.min(y), right.max(x + 1), bottom.max(y + 1)]
}

/// How dark the pen is where it is darkest, which is not a matter of how much of it there is.
fn pen(ink: &[u8]) -> f32 {
    share(ink.iter().copied().filter(|i| *i > LINE), 0.95).unwrap_or(255) as f32
}

/// The value with `part` of them at or under it.
fn share(values: impl Iterator<Item = u8>, part: f32) -> Option<u8> {
    let mut counts = [0usize; 256];
    for value in values { counts[value as usize] += 1 }
    let mut left = (counts.iter().sum::<usize>() as f32 * part) as usize;
    counts.iter().position(|count| { let here = *count > 0 && left <= *count; left = left.saturating_sub(*count); here }).map(|value| value as u8)
}

/// A piece of a picture at `w` by `h`, each pixel the mean of what it stands for.
fn shrunk(gray: &[u8], width: usize, [left, top, right, bottom]: [f32; 4], w: usize, h: usize) -> Vec<u8> {
    let height = gray.len() / width;
    let cut = |from: f32, to: f32, n: usize, most: usize| -> Vec<(usize, usize)> {
        let step = (to - from) / n as f32;
        (0..n).map(|i| { let a = ((from + i as f32 * step).round() as usize).min(most - 1); (a, ((from + (i + 1) as f32 * step).round() as usize).clamp(a + 1, most)) }).collect()
    };
    let (columns, rows) = (cut(left, right, w, width), cut(top, bottom, h, height));
    rows.iter().flat_map(|&(y0, y1)| columns.iter().map(move |&(x0, x1)| {
        let sum: usize = (y0..y1).map(|y| gray[y * width + x0..y * width + x1].iter().map(|g| *g as usize).sum::<usize>()).sum();
        (sum / ((y1 - y0) * (x1 - x0))) as u8
    })).collect()
}

/// The part of the paper's light missing at each pixel, of 255.
fn missing(gray: &[u8], w: usize, h: usize, reach: usize) -> Vec<u8> {
    // Each pass goes along the rows and turns the picture over, so two of them go both ways.
    let light = across(gray, w, reach, true);
    let light = across(&light, h, reach, true);
    let paper = across(&light, w + 2 * reach, reach, false);
    let paper = across(&paper, h + 2 * reach, reach, false);
    let lit = share(paper.iter().copied(), 0.95).unwrap_or(255) as f32;
    gray.iter().zip(&paper).map(|(&g, &p)| if (p as f32) < 0.3 * lit || g >= p { 0 } else { ((p - g) as usize * 255 / p as usize) as u8 }).collect()
}

/// Along each row the brightest within `reach` (the row going on past its ends as it ends, the result longer by `reach`
/// at both), or the darkest of those (shorter by as much), the rows written as columns.
fn across(gray: &[u8], w: usize, reach: usize, light: bool) -> Vec<u8> {
    let h = gray.len() / w;
    let (window, pad) = (2 * reach + 1, if light { 2 * reach } else { 0 });
    let length = w + 2 * pad + 1 - window;
    let mut out = vec![0; length * h];
    // The places of those that may still be the most, the best first.
    let mut best = std::collections::VecDeque::new();
    for y in 0..h {
        let row = &gray[y * w..(y + 1) * w];
        let at = |i: usize| row[i.saturating_sub(pad).min(w - 1)];
        best.clear();
        for i in 0..w + 2 * pad {
            while best.back().is_some_and(|&last| if light { at(last) <= at(i) } else { at(last) >= at(i) }) { best.pop_back(); }
            best.push_back(i);
            if best[0] + window <= i { best.pop_front(); }
            if i + 1 >= window { out[(i + 1 - window) * h + y] = at(best[0]) }
        }
    }
    out
}

/// The box round every line in it, specks left out; none when there is too little to be a signature.
fn found(ink: &[u8], w: usize, h: usize, line: u8) -> Option<[usize; 4]> {
    let (mut seen, mut edge, mut all) = (vec![false; ink.len()], [w, h, 0, 0], 0);
    for start in 0..ink.len() {
        if seen[start] || ink[start] <= line { continue }
        seen[start] = true;
        let (mut waiting, mut piece) = (vec![start], vec![]);
        while let Some(at) = waiting.pop() {
            piece.push(at);
            for y in (at / w).saturating_sub(1)..(at / w + 2).min(h) {
                for x in (at % w).saturating_sub(1)..(at % w + 2).min(w) {
                    let next = y * w + x;
                    if !seen[next] && ink[next] > line { seen[next] = true; waiting.push(next) }
                }
            }
        }
        if piece.len() < SPECK { continue }
        all += piece.len();
        for at in piece { edge = around(edge, at % w, at / w) }
    }
    (all > FEWEST).then_some(edge)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A photograph of a sheet: `paper` is its brightness at a place, the pen a frame of lines `thick` wide in the box
    /// [600, 800, 1400, 1000].
    fn photo(paper: impl Fn(usize, usize) -> f32, pen: f32, thick: usize) -> (Vec<u8>, usize, usize) {
        let (w, h) = (2000, 2600);
        let gray = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
            let inside = (600..1400).contains(&x) && (800..1000).contains(&y) && !((600 + thick..1400 - thick).contains(&x) && (800 + thick..1000 - thick).contains(&y));
            // A grain that comes out the same every time.
            let grain = ((x * 7919 + y * 104729) % 13) as f32 / 13. * 0.04 - 0.02;
            ((paper(x, y) * if inside { pen } else { 1. } + grain) * 255.).clamp(0., 255.) as u8
        }).collect();
        (gray, w, h)
    }

    fn check(name: &str, (gray, w, h): (Vec<u8>, usize, usize)) {
        let ink = taken(&gray, w, h, false).unwrap_or_else(|err| panic!("{name}: {err}"));
        let (w, h) = ink.size();
        // The box of the ink alone, as sharp as the photograph lets it be: 800 by 200 at 640 wide, less the room round it.
        assert!(w > 580 && (w as f32 / h as f32 - 4.).abs() < 0.15, "{name}: {w} x {h}");
        let at = |x: f32, y: f32| ink.mask()[(y * h as f32) as usize * w as usize + (x * w as f32) as usize];
        // Black from one end to the other, and nothing at all between the lines.
        for x in [0.1, 0.3, 0.5, 0.7, 0.9] {
            assert!(at(x, 0.02) > 200, "{name}: the line at {x} is {}", at(x, 0.02));
            assert_eq!(at(x, 0.5), 0, "{name}: the paper at {x}");
        }
    }

    #[test]
    fn only_the_ink_is_taken() {
        check("even light", photo(|_, _| 0.92, 0.1, 14));
        check("a shadow across it", photo(|x, _| 0.9 - 0.5 / (1. + (-(x as f32 - 1000.) / 80.).exp()), 0.1, 14));
        check("a faint pen", photo(|_, _| 0.92, 0.7, 14));
        check("a sheet on a dark table", photo(|x, y| if (250..1750).contains(&x) && (300..2300).contains(&y) { 0.92 } else { 0.3 }, 0.1, 14));
        check("a strip of the table at the side", photo(|x, _| if x < 60 { 0.2 } else { 0.92 }, 0.1, 14));
        check("ruled paper", photo(|_, y| if y % 150 < 5 { 0.7 } else { 0.92 }, 0.1, 14));
    }

    #[test]
    fn a_sheet_with_nothing_on_it_gives_nothing() {
        let (gray, w, h) = photo(|x, _| 0.9 - 0.5 / (1. + (-(x as f32 - 1000.) / 80.).exp()), 1., 14);
        assert!(taken(&gray, w, h, false).is_err());
        assert!(taken(&[], 0, 0, false).is_err());
        assert!(taken(&[0; 9], 3, 3, true).is_err());
    }

    /// A picture without a background keeps what is broad, which on paper would be read as a shadow.
    #[test]
    fn a_picture_without_a_background_is_taken_as_it_is() {
        let gray: Vec<u8> = (0..400 * 200).map(|at| if (100..300).contains(&(at % 400)) && (50..150).contains(&(at / 400)) { 20 } else { 255 }).collect();
        let ink = taken(&gray, 400, 200, true).unwrap();
        assert_eq!(ink.size(), (200, 100));
        assert!(ink.mask().iter().all(|ink| *ink == 255));
    }
}
