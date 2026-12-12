//! The agent locates the ticks and the source ranges. Re-read the original pixels and cells here.
//! Neither a fitted error bar nor the smallest of several P values selects the experimental design.
use super::*;
use crate::audit::{cells::{beta_i, t_ppf, t_sf}, stats::{StudentRange, average, variance, t_paired, t_pooled, t_welch}};
use image::RgbImage;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Source {
    pub file: String,
    pub groups: Vec<Group>,
    pub axis: Option<Axis>,
    pub quote: String,
    pub error: String,
    pub selection: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Group {
    pub range: String,
    pub ids: String,
    pub x: Option<f64>,
    pub expected: Option<usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Axis {
    pub pixels: [f64; 2],
    pub values: [f64; 2],
}

fn cell(name: &str) -> Option<(usize, usize)> {
    let name = name.trim();
    let split = name.find(|c: char| c.is_ascii_digit())?;
    let (letters, digits) = name.split_at(split);
    if letters.len() > 3 || !letters.chars().all(|c| c.is_ascii_alphabetic()) { return None }
    let col = letters.bytes().fold(0usize, |a, b| a * 26 + usize::from(b.to_ascii_uppercase() - b'A') + 1);
    Some((digits.parse::<usize>().ok()?.checked_sub(1)?, col.checked_sub(1)?))
}

fn range<'a>(rows: &'a [Vec<String>], name: &str) -> Option<Vec<&'a str>> {
    let (a, b) = name.split_once(':')?;
    let ((r, c), (last, end)) = (cell(a)?, cell(b)?);
    if r > last || c > end || (r != last && c != end) || last >= rows.len() || end >= 16384 || last - r >= 100_000 { return None }
    Some(rows[r..=last].iter().flat_map(|row| (c..=end).map(move |i| row.get(i).map_or("", |s| s.trim()))).collect())
}

struct Sample<'a> {
    values: Vec<f64>,
    ids: Vec<&'a str>,
}

impl Group {
    fn sample<'a>(&self, rows: &'a [Vec<String>]) -> Option<Sample<'a>> {
        let numbers = range(rows, &self.range)?;
        let values: Vec<_> = numbers.iter().map(|s| crate::audit::cells::number(s)).collect::<Option<_>>()?;
        if values.len() < 2 || !variance(&values).is_finite() { return None }
        let ids = if self.ids.is_empty() { vec![] } else { range(rows, &self.ids).filter(|v| v.len() == values.len())? };
        Some(Sample { values, ids })
    }
}

// All distances below are in the image's original pixels. Use the same tolerance for every
// candidate. The tolerance is a resolution gate, not a statistical confidence interval.
const TOL: f64 = 1.6;
const MAX_GROUPS: usize = 24;

#[derive(Clone, Copy)]
struct Stroke { first: u32, last: u32 }

impl Stroke {
    fn y(self) -> f64 { (f64::from(self.first) + f64::from(self.last))/2. }
    fn width(self) -> u32 { self.last - self.first + 1 }
}

impl Axis {
    // Look for a single pair of end caps, optionally with the top edge of a bar between them.
    // That edge is often drawn inside the bar, so allow half its stroke width at the midpoint.
    // Do not search around the sheet mean: it is a separate check after reading the image.
    // An ambiguous column is a veto at every strip width. A missing reading (e.g. a
    // narrow cap lost by averaging) just removes that one scan from consideration.
    fn read(&self, picture: &RgbImage, x: u32, radius: u32, threshold: u8) -> Result<Option<[f64; 2]>, ()> {
        let [a, b] = self.pixels;
        let (first, last) = (a.min(b).ceil() as u32, a.max(b).floor() as u32);
        let mut lines: Vec<Stroke> = vec![];
        for y in first..=last {
            // The brightest channel keeps saturated scatter markers from reading as black ink.
            let light: u32 = (x-radius..=x+radius).map(|x| u32::from(*picture.get_pixel(x, y).0.iter().max().unwrap())).sum();
            if light >= u32::from(threshold)*(2*radius+1) { continue }
            if let Some(line) = lines.last_mut() && y == line.last + 1 { line.last = y }
            else { lines.push(Stroke { first: y, last: y }) }
        }
        lines.retain(|s| s.first > first+1 && s.last+1 < last);
        let pair = |top: Stroke, bottom: Stroke| {
            let width = top.width().max(bottom.width());
            let gap = bottom.y() - top.y();
            (width <= 8 && gap >= 6. && gap >= 3.*f64::from(width)).then_some([top.y(), bottom.y()])
        };
        // Labels and significance letters above a bar can themselves give horizontal strokes.
        // Across a cluttered column require a connecting stem. Coloured dots may cover it.
        let connected = |a: &Stroke, b: &Stroke| {
            let gap = a.last+1..b.first;
            let ink = gap.clone().filter(|&y| (x-1..=x+1).any(|x| picture.get_pixel(x, y).0.iter().any(|&c| c < 145))).count();
            ink * 4 >= gap.len() * 3
        };
        let mut found = None;
        let mut obscured = false;
        for strokes in lines.chunk_by(connected) {
            if strokes.len() < 2 { continue }
            let candidate = match *strokes {
                [top, bottom] => pair(top, bottom),
                [top, middle, bottom] => {
                    let offset = (middle.y()-(top.y()+bottom.y())/2.).abs();
                    let width = middle.width().max(top.width()).max(bottom.width());
                    pair(top, bottom).filter(|_| middle.width() <= 12 && offset <= TOL+f64::from(width)/2.)
                }
                _ => None,
            };
            let Some(caps) = candidate else { obscured = true; continue };
            if found.replace(caps).is_some() { return Err(()) }
        }
        Ok(if obscured { None } else { found })
    }

    fn caps(&self, picture: &RgbImage, x: f64) -> Option<([f64; 2], f64)> {
        let [a, b] = self.pixels;
        let [u, v] = self.values;
        let scale = (b-a)/(v-u);
        if ![a,b,x,scale].iter().all(|n| n.is_finite()) || scale == 0. || (a-b).abs() < 24.
            || a.min(b) < 0. || a.max(b) >= picture.height() as f64 || x < 5. || x >= picture.width() as f64 { return None }
        let x = x.round() as u32;
        // Vary both the extent of the central strip and the darkness cutoff. Do not pick a
        // reading by how well it matches a candidate. Reject unstable or competing readings.
        let mut found: Option<[f64; 2]> = None;
        for r in [5, 8, 11, 16] {
            if x < r || x.saturating_add(r) >= picture.width() { continue }
            // A faint cap can disappear entirely at one cutoff. Require both endpoints to
            // survive together at two cutoffs. Any competing stable pair vetoes the reading.
            let mut scans = [None; 3];
            for (slot, threshold) in scans.iter_mut().zip([119,136,153]) {
                *slot = self.read(picture, x, r, threshold).ok()?;
            }
            for (i, j) in [(0,1), (1,2), (0,2)] {
                let (Some(left), Some(right)) = (scans[i], scans[j]) else { continue };
                if (0..2).any(|k| (left[k]-right[k]).abs() > TOL) { continue }
                let previous = found.get_or_insert([(left[0]+right[0])/2., (left[1]+right[1])/2.]);
                if (0..2).any(|k| (left[k]-previous[k]).abs() > TOL || (right[k]-previous[k]).abs() > TOL) { return None }
            }
        }
        Some((found?, scale))
    }
}

fn claimed(source: &Source, legend: &str) -> Option<&'static str> {
    static SD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(s\.?\s*d|standard\s+deviations?)\b|标准差").unwrap());
    static SEM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(s\.?\s*e(?:\.?\s*m)?|standard\s+errors?)\b|标准误").unwrap());
    static CI: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\b(c\.?\s*i|confidence\s+intervals?)\b|置信区间").unwrap());
    let normalize = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let quote = normalize(&source.quote);
    if quote.is_empty() || !normalize(legend).contains(&quote) { return None }
    let kind = match (SD.is_match(&quote), SEM.is_match(&quote), CI.is_match(&quote)) {
        (true, false, false) => "SD",
        (false, true, false) => "SEM",
        (false, false, true) if quote.replace(' ', "").contains("95%") => "CI",
        _ => return None,
    };
    kind.eq_ignore_ascii_case(source.error.trim()).then_some(kind)
}

fn bars(source: &Source, group: &Group, values: &[f64], picture: &RgbImage, legend: &str) -> (Check, Option<&'static str>) {
    let n = values.len() as f64;
    let (mean, sd) = (average(values), variance(values).sqrt());
    let sem = sd / n.sqrt();
    let ci = sem * t_ppf(0.975, n-1.);
    let mut check = Check {
        about: About::Figure, item: format!("{} · 误差线", group.range), paper: source.quote.clone(),
        data: format!("{n} 个值 · mean {mean:.6} · SD {sd:.6} · SEM {sem:.6} · 95% t CI ±{ci:.6}"),
        note: "刻度或端帽不清晰，未获得稳定的双侧读数。".into(), ..Default::default()
    };
    let (Some(axis), Some(x)) = (&source.axis, group.x) else { return (check, None) };
    let Some(([top, bottom], scale)) = axis.caps(picture, x) else { return (check, None) };
    let offset = (top+bottom)/2. - (axis.pixels[0]+(mean-axis.values[0])*scale);
    let half = (bottom-top)/2.;
    let scale = scale.abs();
    check.paper.push_str(&format!(" · x={x}, y={top}–{bottom} px · 半长 {half:.2} px ≈ {:.6} (±{TOL} px)", half/scale));
    check.data.push_str(&format!(" · 半长预测 (px) SD {:.2}, SEM {:.2}, 95% t CI {:.2} · 中点偏差 {offset:.2} px", sd*scale, sem*scale, ci*scale));
    if !offset.is_finite() || offset.abs() > TOL || sd <= 0. {
        check.note = "中点与原表均值不符或无变异，请核对刻度、分组和端帽。".into();
        return (check, None);
    }
    let choices = [("SD", sd*scale), ("SEM", sem*scale), ("CI", ci*scale)];
    let hits: Vec<_> = choices.into_iter().filter(|(_, px)| (px-half).abs() <= TOL).collect();
    let &[(only, px)] = hits.as_slice() else {
        check.note = "读图容差内没有唯一的 SD、SEM 或 95% t 区间。".into();
        return (check, None);
    };
    if choices.iter().any(|&(name, value)| name != only && (value-px).abs() <= 2.*TOL) {
        check.note = "候选半长过近，当前分辨率不足以区分。".into();
        return (check, None);
    }
    check.note = format!("实测半长 / SD = {:.4}，1/√n = {:.4}，与 {only} 相符。", half/(sd*scale), 1./n.sqrt());
    if let Some(kind) = claimed(source, legend) {
        check.verdict = if only == kind { Verdict::Agrees } else { Verdict::Differs };
        check.note.push_str(" 需核对独立样本和区间定义。");
    } else { check.note.push_str(" 未核实唯一适用的图注声明。") }
    (check, Some(only))
}


fn tests(samples: &[Sample], trace: &mut Vec<String>, checks: &mut Vec<Check>) {
    let two = |name: &str, t: f64, df: f64| {
        if df <= 0. || !df.is_finite() || !t.is_finite() { return format!("{name} · 未定义") }
        let (lt, gt) = (t_sf(-t, df), t_sf(t, df));
        format!("{name} · t={t:.5}, df={df:.4}, P(≠)={:.6e}, P(<)={lt:.6e}, P(>)={gt:.6e}", 2.*lt.min(gt))
    };
    if samples.len() < 2 { return }
    trace.push("候选计算，独立性、单双尾和校正须以预先指定的设计为准。".into());
    for (i, left) in samples.iter().enumerate() {
        for (j, right) in samples.iter().enumerate().skip(i+1) {
            let (a, b) = (&left.ids, &right.ids);
            if a.is_empty() || b.is_empty() || a.iter().chain(b).any(|s| s.is_empty()) { continue }
            let (x, y): (BTreeSet<_>, BTreeSet<_>) = (a.iter().collect(), b.iter().collect());
            let shared = x.intersection(&y).count();
            if shared > 0 {
                let note = if x == y && a != b { "顺序不同，配对按标识重排。" } else if x != y { "仅部分重叠，不能直接逐行配对。" } else { "检查配对设计或共用对照。" };
                checks.push(Check { about: About::Sheet, item: format!("组 {} / {} · 样本标识", i+1, j+1), paper: "独立性 / 配对".into(), data: format!("共享 {shared}，各自独有 {} / {}", x.len()-shared, y.len()-shared), note: note.into(), ..Default::default() });
            }
        }
    }
    if let [a, b] = samples {
        let (x, y) = (&a.values, &b.values);
        let (n, m) = (x.len() as f64, y.len() as f64);
        let (v, w) = (variance(x)/n, variance(y)/m);
        trace.push(two("Student", t_pooled(x, y), n+m-2.));
        trace.push(two("Welch", t_welch(x, y), (v+w).powi(2)/(v*v/(n-1.)+w*w/(m-1.))));
        let by_id: std::collections::BTreeMap<_, _> = b.ids.iter().copied().zip(y.iter().copied()).collect();
        if by_id.len() == x.len() && x.len() == y.len() && !by_id.contains_key("")
            && a.ids.iter().collect::<BTreeSet<_>>().len() == x.len()
            && let Some(aligned) = a.ids.iter().map(|id| by_id.get(id).copied()).collect::<Option<Vec<_>>>() {
            trace.push(two("配对", t_paired(x, &aligned), n-1.));
        } else { trace.push("配对未算，缺少一一对应的样本标识。".into()) }
        return;
    }
    let k = samples.len();
    let n = samples.iter().map(|s| s.values.len()).sum::<usize>();
    let grand = samples.iter().flat_map(|s| &s.values).sum::<f64>() / n as f64;
    let df = (n-k) as f64;
    let mse = samples.iter().map(|s| variance(&s.values)*(s.values.len()-1) as f64).sum::<f64>() / df;
    if mse <= 0. || !mse.is_finite() { trace.push("ANOVA · 组内方差不可用".into()); return }
    let between = samples.iter().map(|s| (average(&s.values)-grand).powi(2)*s.values.len() as f64).sum::<f64>();
    let f = between / (k-1) as f64 / mse;
    trace.push(format!("ANOVA · F({},{df})={f:.5}, P={:.6e}", k-1, beta_i(df/(df+between/mse), df/2., (k-1) as f64/2.)));
    let family = StudentRange::new(k, df);
    for (i, a) in samples.iter().enumerate() {
        for (j, b) in samples.iter().enumerate().skip(i+1) {
            let error = (mse/2.*(1./a.values.len() as f64 + 1./b.values.len() as f64)).sqrt();
            trace.push(format!("Tukey–Kramer {} / {} · P(adj)={:.6e}", i+1, j+1, family.sf((average(&a.values)-average(&b.values)).abs()/error)));
        }
    }
}

impl Panel {
    pub fn measure(&mut self, rows: &[Vec<String>], picture: &RgbImage, legend: &str) {
        self.trace.clear();
        self.bad_range = false;
        self.needs_sheet = rows.iter().flatten().take(50_000).any(|s| {
            let cell = s.trim().to_ascii_lowercase();
            ["adjusted p", "p value", "p-value", "p adj", "p.adj", "mean diff", "95% ci", "tukey"].iter().any(|label| cell.starts_with(label))
        });
        let mut samples = vec![];
        let groups = &self.source.groups;
        if groups.len() > MAX_GROUPS { self.bad_range = true; self.trace.push(format!("超过 {MAX_GROUPS} 组，未自动验算。")); return }
        let mut readings = std::collections::BTreeMap::<_, Vec<&str>>::new();
        for (at, group) in groups.iter().enumerate() {
            let Some(sample) = group.sample(rows) else {
                self.bad_range = true;
                self.checks.push(Check { about: About::Sheet, item: group.range.clone(), note: "范围无效、数值缺失或样本标识未对齐，未删行重算。".into(), ..Default::default() });
                continue;
            };
            let ids: BTreeSet<_> = sample.ids.iter().filter(|s| !s.is_empty()).collect();
            if let Some(expected) = group.expected {
                let cite = &self.source.quote;
                let verified = !cite.is_empty() && legend.contains(cite) && Regex::new(&format!(r"(?i)\bn\s*=\s*{expected}\b")).unwrap().is_match(cite);
                let n = sample.values.len();
                let verdict = if !verified || ids.len() != sample.ids.len() { Verdict::Unclear }
                    else if n == expected { Verdict::Agrees } else { Verdict::Differs };
                self.checks.push(Check { about: About::Legend, item: format!("{} · n", group.range), paper: cite.clone(),
                    data: format!("{n} 个观测值"), note: "只核对给定范围的观测数，仍需确认独立重复及排除规则。".into(), verdict, ..Default::default() });
            }
            if ids.len() < sample.ids.len() {
                self.checks.push(Check { about: About::Sheet, item: format!("{} · 重复或缺失标识", group.ids), data: format!("{} 行，{} 个不同标识", sample.values.len(), ids.len()), note: "核实生物学重复和技术重复，不能直接按行计 n。".into(), ..Default::default() });
            }
            self.trace.push(format!("{} · {} 个值 · {} 个不同标识 · mean {:.6} · SD {:.6}", group.range, sample.values.len(), ids.len(), average(&sample.values), variance(&sample.values).sqrt()));
            if !self.source.error.is_empty() || self.source.axis.is_some() {
                let (mut check, kind) = bars(&self.source, group, &sample.values, picture, legend);
                let repeated = groups.iter().enumerate().any(|(i, other)| i != at && (other.range.trim().eq_ignore_ascii_case(group.range.trim())
                    || other.x.zip(group.x).is_some_and(|(a,b)| (a-b).abs() < 1.)));
                if repeated || ids.len() != sample.ids.len() || group.expected.is_some_and(|n| n != sample.values.len()) {
                    check.verdict = Verdict::Unclear;
                    check.note.push_str(" 样本数、标识或组与图的对应关系待核实。");
                } else if let Some(kind) = kind {
                    readings.entry(kind).or_default().push(&group.range);
                }
                self.checks.push(check);
            }
            samples.push(sample);
        }
        if !readings.is_empty() {
            let mixed = if readings.len() > 1 { "各组对应不同尺度，需分组核查图注。" } else { "" };
            let read = readings.values().map(Vec::len).sum::<usize>();
            let detail = readings.iter().map(|(kind, ranges)| format!("{kind} [{}]", ranges.join(", "))).collect::<Vec<_>>().join(" · ");
            self.trace.push(format!("误差线 · {read}/{} 组可区分 · {detail}。{mixed}", groups.len()));
        }
        if samples.len() == groups.len() { tests(&samples, &mut self.trace, &mut self.checks) }
    }
}

#[cfg(test)]
mod regression {
    use super::*;

    #[test]
    fn measured_caps_are_independent_of_the_claim() {
        let mut picture = RgbImage::from_pixel(100, 201, image::Rgb([255; 3]));
        for i in [90,100,110] { for x in 44..=56 { picture.put_pixel(x, i, image::Rgb([0; 3])); } }
        for y in 90..=110 { picture.put_pixel(50,y,image::Rgb([0;3])) }
        let source = Source { axis: Some(Axis { pixels: [200.,0.], values: [0.,10.] }), quote: "mean ± SD".into(), error: "SD".into(), ..Default::default() };
        let group = Group { x: Some(50.), ..Default::default() };
        let check = |legend: &str| bars(&source, &group, &[4., 4., 5., 6., 6.], &picture, legend);
        assert_eq!(check("mean ± SD").0.verdict, Verdict::Differs);
        assert_eq!(check("mean ± SEM").0.verdict, Verdict::Unclear);
        assert_eq!(bars(&source, &group, &[4., 5., 6.], &RgbImage::new(3,3), "").0.verdict, Verdict::Unclear);
    }

    fn strokes(rows: &[(u32,u32)]) -> RgbImage {
        let mut pic = RgbImage::from_pixel(101, 201, image::Rgb([255;3]));
        for &(x,y) in rows { for i in x-6..=x+6 { pic.put_pixel(i, y, image::Rgb([0;3])) } }
        for pair in rows.as_chunks::<3>().0 {
            for y in pair[0].1..=pair[2].1 { pic.put_pixel(pair[0].0,y,image::Rgb([0;3])) }
        }
        pic
    }

    #[test]
    fn extra_pairs_and_invalid_coordinates_do_not_select_a_mean() {
        let axis = Axis { pixels: [200.,0.], values: [0.,10.] };
        let mut pic = strokes(&[(50,90),(50,100),(50,110),(50,140),(50,150),(50,160)]);
        assert!(axis.caps(&pic, 50.).is_none());
        for x in [f64::NAN, f64::INFINITY, -30., 100.] { assert!(axis.caps(&pic, x).is_none()) }
        pic = strokes(&[(50,90),(50,100),(50,110)]);
        // A second set of faint caps would disappear in a wider strip.
        for y in [140,150,160] { for x in 44..=56 { pic.put_pixel(x, y, image::Rgb([126;3])) } }
        for y in 140..=160 { pic.put_pixel(50,y,image::Rgb([0;3])) }
        assert!(axis.caps(&pic, 50.).is_none());
        let pic = strokes(&[(50,90),(50,100),(50,110)]);
        let src = Source { axis: Some(axis), quote: "mean ± SD".into(), error: "SD".into(), ..Default::default() };
        let group = Group { x: Some(50.), ..Default::default() };
        let (c, kind) = bars(&src, &group, &[5.,6.,7.], &pic, &src.quote);
        assert_eq!((c.verdict,kind), (Verdict::Unclear,None));
        assert!(c.data.contains("20.00 px"));
    }

    #[test]
    fn ambiguous_or_unquoted_error_types_are_not_adjudicated() {
        for (quote,error,expected) in [
            ("Means ± s.d.", "SD", Some("SD")), ("standard error of the mean", "SEM", Some("SEM")),
            ("Values determined independently", "SD", None), ("SD or s.e.m.", "SD", None),
            ("95% confidence intervals", "CI", Some("CI")), ("95% CI and SD", "CI", None),
            ("standard deviation", "SEM", None), ("90% CI", "CI", None),
        ] {
            let src = Source { quote: quote.into(), error: error.into(), ..Default::default() };
            assert_eq!(claimed(&src, quote),expected, "{quote}");
        }
    }

    #[test]
    fn a_panel_with_mixed_scales_keeps_the_groups_separate() {
        let rows = [["4","6"],["5","7"],["6","8"]].map(|r| r.map(String::from).to_vec());
        let source = Source { axis: Some(Axis { pixels: [200.,0.], values: [0.,10.] }),
            quote: "mean ± SD".into(), error: "SD".into(), ..Default::default() };
        let mut panel = Panel { source, ..Default::default() };
        for (range, x) in [("A1:A3",25.), ("B1:B3",75.)] {
            panel.source.groups.push(Group { range: range.into(), x: Some(x), ..Default::default() });
        }
        let pic = strokes(&[(25,80),(25,100),(25,120),(75,48),(75,60),(75,72)]);
        panel.measure(&rows,&pic,"mean ± SD");
        assert_eq!(panel.checks[0].verdict,Verdict::Agrees);
        assert_eq!(panel.checks[1].verdict,Verdict::Differs);
        assert!(panel.trace.iter().any(|line| line.contains("SD [A1:A3]") && line.contains("SEM [B1:B3]")));
    }

    #[test]
    fn wide_panels_keep_every_pair_in_the_same_family() {
        let mut p = Panel::default();
        for c in 'A'..='N' { p.source.groups.push(Group { range: format!("{c}1:{c}3"), ..Default::default() }) }
        let rows: Vec<Vec<String>> = (0..3).map(|i| (0..14).map(|j| (i+j).to_string()).collect()).collect();
        p.measure(&rows, &RgbImage::default(), "");
        assert!(!p.bad_range);
        assert_eq!(p.trace.iter().filter(|s| s.starts_with("Tukey")).count(),91);
    }

    #[test]
    fn n_is_checked_against_a_quote_and_repeated_ids_need_review() {
        let rows = [["p","1"],["p","2"],["r","3"]].map(|a| a.map(String::from).to_vec());
        for (ids, quote, verdict) in [("", "n = 4", Verdict::Differs), ("A1:A3", "n = 4", Verdict::Unclear), ("", "n = 5", Verdict::Unclear)] {
            let mut p = Panel::default();
            p.source.quote = quote.into();
            p.source.groups.push(Group { range: "B1:B3".into(), ids: ids.into(), expected: Some(4), ..Default::default() });
            p.measure(&rows, &RgbImage::default(), "n = 4 per arm.");
            assert_eq!(p.checks[0].verdict, verdict);
        }
    }

    #[test]
    fn all_the_pairs_of_a_family_are_reported() {
        let rows = [["1","3","5"], ["2","4","6"], ["3","5","7"]].map(|a| a.map(String::from).to_vec());
        let mut p = Panel::default();
        p.source.groups = ["A1:A3","B1:B3","C1:C3"].map(|range| Group { range: range.into(), ..Default::default() }).to_vec();
        p.measure(&rows, &RgbImage::default(), "");
        assert!(p.trace.iter().any(|s| s.contains("F(2,6)=12.00000")));
        assert_eq!(p.trace.iter().filter(|s| s.contains("Tukey")).count(), 3);
    }

    #[test]
    fn pairs_are_matched_by_id_and_missing_values_not_dropped() {
        let rows: Vec<Vec<String>> = ["a 2 c 5", "b 5 a 1", "c 8 b 3"].iter().map(|s| s.split_whitespace().map(String::from).collect()).collect();
        let mut p = Panel::default();
        for (r, ids) in [("B1:B3","A1:A3"), ("D1:D3","C1:C3")] {
            p.source.groups.push(Group { range: r.into(), ids: ids.into(), ..Default::default() });
        }
        p.measure(&rows, &RgbImage::default(), "");
        assert!(p.trace.iter().any(|s| s.starts_with("配对 · t=3.46410")));
        assert!(p.checks[0].note.contains("重排"));
        assert!(range(&rows, "A0:A3").is_none() && range(&rows, "A1:B3").is_none());
        assert!(Group { range: "E1:E3".into(), ..Default::default() }.sample(&rows).is_none());
    }
}
