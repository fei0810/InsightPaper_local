//! Keep a search over permutations and fitted equations out of the ordinary review queue. A search
//! result tells how many pairs can be made, without claiming that they are paired samples.

use super::{Lead, Sided, cells::{self, Dec}, copies, runs, screen, sheet::Table};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Exploration {
    pub leads: Vec<Lead>,
    pub compared: usize,
    pub limited: bool,
    pub left_out: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Match {
    pub columns: [String; 2],
    pub sizes: [usize; 2],
    pub distinct: usize,
    pub equation: String,
}

impl Exploration {
    pub fn empty(&self) -> bool {
        self.leads.is_empty() && self.compared == 0 && !self.limited && self.left_out == 0
    }

    pub fn record(&self) -> String {
        let mut words = format!("## 探索性线索\n\n{}\n", super::EXPLORATORY);
        if self.compared > 0 {
            words.push_str(&format!("重排搜索比较了 {} 对列，尝试斜率 ±1、±2、±0.5。每列取 8 至 64 个数，至少配成 8 对，覆盖两侧各一半，至少有 5 种不同的值。每对列保留同值及最佳公式，各类按不同取值数优先列出前 {KEEP} 条。\n", self.compared));
        }
        if self.limited { words.push_str("本次只搜索了部分列对。\n") }
        if self.left_out > 0 { words.push_str(&format!("另有 {} 条未列出。\n", self.left_out)) }
        for lead in self.leads.iter().filter(|l| !l.cut) {
            words.push_str(&format!("\n- T{} {} · {}。{}\n", lead.id, lead.table, lead.target, lead.detail));
            for [a, b] in &lead.pairs {
                words.push_str(&format!("  {}={} ↔ {}={}\n", a.0, a.1, b.0, b.1));
            }
        }
        words
    }
}

// Doubled slopes avoid rounding when testing halves. Per value, a fixed equation permits only one
// counterpart. The smaller multiplicity is the maximum number of distinct cell pairs for that value.
const SLOPES: [i128; 6] = [2, -2, 4, -4, 1, -1];
const MIN_PAIRS: usize = 8;
const MAX_VALUES: usize = 64;
const MAX_COLUMNS: usize = 512;
const MAX_TRIALS: usize = 100_000_000;
const KEEP: usize = 24;

struct Series {
    table: usize,
    column: usize,
    size: usize,
    scale: u32,
    // Distinct values and all original row numbers. Never collapse the multiplicities.
    values: Vec<(i128, Vec<usize>)>,
}

fn series(table: usize, column: usize, data: &cells::Column) -> Option<Series> {
    if data.cells.len() < MIN_PAIRS || data.cells.len() > 2 * MAX_VALUES || !runs::read(data) { return None }
    let mut read = vec![];
    for (row, text) in data.cells.iter().enumerate() {
        if cells::number(text).is_some() { read.push((Dec::read(text)?.reduced(), row)) }
    }
    let size = read.len();
    if !(MIN_PAIRS..=MAX_VALUES).contains(&size) || size * 2 < data.cells.len()
        || cells::ladder(&read.iter().map(|(v, _)| v.value()).collect::<Vec<_>>()) { return None }
    let scale = read.iter().map(|(v, _)| v.scale).max()?;
    let mut sorted: Vec<_> = read.into_iter().map(|(v, row)| Some((v.digits.checked_mul(10i128.pow(scale - v.scale))?, row))).collect::<Option<_>>()?;
    sorted.sort_unstable();
    let mut values: Vec<(i128, Vec<usize>)> = vec![];
    for (value, row) in sorted {
        if let Some((last, rows)) = values.last_mut() && *last == value { rows.push(row) }
        else { values.push((value, vec![row])) }
    }
    (values.len() >= 5).then_some(Series { table, column, size, scale, values })
}

#[derive(Clone, Copy)]
struct Hit {
    left: usize,
    right: usize,
    slope: i128,
    offset: i128,
    count: usize,
    distinct: usize,
    longest: usize,
}

impl Hit {
    fn rank(self) -> (usize, usize, usize, std::cmp::Reverse<u128>) {
        (self.count * 10_000 / self.longest, self.distinct, self.count, std::cmp::Reverse(self.offset.unsigned_abs()))
    }

    fn equation(self, scale: u32) -> String {
        let term = match self.slope {
            2 => "A", -2 => "−A", 4 => "2A", -4 => "−2A", 1 => "0.5A", _ => "−0.5A",
        };
        if self.offset == 0 { return format!("B = {term}") }
        let offset = Dec { digits: self.offset * 5, scale: scale + 1 }.reduced();
        format!("B = {term} {} {}", if offset.digits < 0 { "−" } else { "+" }, copies::magnitude(offset))
    }
}

fn units(a: &Series, b: &Series) -> (i128, i128) {
    let scale = a.scale.max(b.scale);
    (10i128.pow(scale - a.scale), 10i128.pow(scale - b.scale))
}

fn fits(series: &Series, unit: i128) -> bool {
    series.values.iter().all(|(x, _)| x.unsigned_abs() <= (i128::MAX / 32 / unit) as u128)
}

fn rows(a: &Series, b: &Series, hit: Hit) -> Vec<(usize, usize)> {
    let (ua, ub) = units(a, b);
    let mut pairs = vec![];
    for (x, left) in &a.values {
        if let Ok(i) = b.values.binary_search_by_key(&(hit.slope * x * ua + hit.offset), |(y, _)| 2 * y * ub) {
            pairs.extend(left.iter().copied().zip(b.values[i].1.iter().copied()));
        }
    }
    pairs.sort_unstable();
    pairs
}

fn materialise(hit: Hit, series: &[Series], tables: &[(usize, Table)]) -> Lead {
    let (a, b) = (&series[hit.left], &series[hit.right]);
    let pairs = rows(a, b, hit);
    let side = |s: &Series, right: bool| {
        let (file, table) = &tables[s.table];
        let marked: Vec<_> = pairs.iter().map(|(i, j)| (s.column, if right { *j } else { *i })).collect();
        let excerpt = screen::excerpt(&table.columns, &table.place, &marked, &[], &screen::label_columns(&table.columns));
        Sided { file: *file, table: table.name.clone(), excerpt }
    };
    let at = |s: &Series, row: usize| {
        let t = &tables[s.table].1;
        (t.place.cell(&t.columns, s.column, row), t.columns[s.column].cells[row].clone())
    };
    let column = |s: &Series| {
        let t = &tables[s.table].1;
        match t.place.across.get(s.column).filter(|name| !name.is_empty()) {
            Some(name) if t.place.sideways => format!("第 {name} 行"),
            Some(name) => name.clone(),
            None => t.columns[s.column].name.clone(),
        }
    };
    let spec = Match { columns: [column(a), column(b)], sizes: [a.size, b.size], distinct: hit.distinct, equation: hit.equation(a.scale.max(b.scale)) };
    let target = format!("{} {} ↔ {} {}", tables[a.table].1.name, spec.columns[0], tables[b.table].1.name, spec.columns[1]);
    let detail = format!("{}。允许重排和选取子集，左侧 {} 项、右侧 {} 项中可配成 {} 对，含 {} 种不同的左值。每格仅用一次，按读入的十进制值核对。", spec.equation, a.size, b.size, hit.count, hit.distinct);
    let sides = vec![side(a, false), side(b, true)];
    let pairs: Vec<_> = pairs.into_iter().map(|(i, j)| [at(a, i), at(b, j)]).collect();
    let evidence = pairs.iter().flat_map(|pair| pair.iter().enumerate().map(|(n, (pos, value))| (format!("{}!{pos}", sides[n].table), value.clone()))).collect();
    let kind = if hit.slope == 2 && hit.offset == 0 { "reordered" } else { "formula_search" };
    Lead { file: sides[0].file, table: sides[0].table.clone(), kind: kind.into(), target, detail, matched: Some(spec), sides, evidence, marked: 2 * pairs.len(), pairs, ..Default::default() }
}

/// At most one non-identity equation per column pair. Cap the two result lists independently so a
/// dense grid of equations cannot displace plain overlaps. Never make excerpts for discarded hits.
pub(super) fn search(tables: &[(usize, Table)], out: &mut Exploration) {
    let mut series_list = vec![];
    'collect: for (t, (_, table)) in tables.iter().enumerate() {
        for (c, column) in table.columns.iter().enumerate() {
            if let Some(s) = series(t, c, column) {
                if series_list.len() == MAX_COLUMNS { out.limited = true; break 'collect }
                series_list.push(s);
            }
        }
    }
    let mut budget = MAX_TRIALS;
    let mut bins: HashMap<i128, (usize, usize)> = HashMap::new();
    let mut results = [vec![], vec![]];
    'columns: for (i, a) in series_list.iter().enumerate() {
        for (j, b) in series_list.iter().enumerate().skip(i + 1) {
            let longest = a.size.max(b.size);
            let needed = MIN_PAIRS.max(longest.div_ceil(2));
            if a.size.min(b.size) < needed { continue }
            let (ua, ub) = units(a, b);
            if !fits(a, ua) || !fits(b, ub) { out.limited = true; continue }
            let cost = SLOPES.len() * a.values.len() * b.values.len();
            if cost > budget { out.limited = true; break 'columns }
            budget -= cost;
            out.compared += 1;
            let mut best: Option<Hit> = None;
            for slope in SLOPES {
                bins.clear();
                for (x, left) in &a.values {
                    for (y, right) in &b.values {
                        let offset = 2 * y * ub - slope * x * ua;
                        let (count, distinct) = bins.entry(offset).or_default();
                        *count += left.len().min(right.len());
                        *distinct += 1;
                        if *count < needed || *distinct < 5 { continue }
                        let hit = Hit { left: i, right: j, slope, offset, count: *count, distinct: *distinct, longest };
                        if slope == 2 && offset == 0 { continue }
                        if best.is_none_or(|old| hit.rank() > old.rank()) { best = Some(hit) }
                    }
                }
                if slope == 2 && let Some(&(count, distinct)) = bins.get(&0) && count >= needed && distinct >= 5 {
                    let hit = Hit { left: i, right: j, slope, offset: 0, count, distinct, longest };
                    // A single consecutive run is already covered by the ordered checks.
                    if !rows(a, b, hit).windows(2).all(|w| w[0].0 + 1 == w[1].0 && w[0].1 + 1 == w[1].1) { results[0].push(hit) }
                }
            }
            if let Some(hit) = best { results[1].push(hit) }
        }
    }
    let earlier = std::mem::take(&mut out.leads);
    for mut hits in results {
        // A large overlap from just a few possible scores should not hide a varied match.
        hits.sort_by_key(|h| std::cmp::Reverse((h.distinct, h.rank())));
        out.left_out += hits.len().saturating_sub(KEEP);
        out.leads.extend(hits.into_iter().take(KEEP).map(|h| materialise(h, &series_list, tables)));
    }
    out.leads.extend(earlier);
}

#[cfg(test)]
mod tests {
    use super::{Exploration, Table, search};
    use crate::audit::cells::{Column, Place};
    use std::collections::HashSet;

    fn compare(a: &[&str], b: &[&str]) -> Exploration {
        let table = Table {
            name: "data".into(),
            place: Place { across: vec!["X".into(), "Z".into()], along: (101..=200).map(|i| i.to_string()).collect(), ..Default::default() },
            columns: vec![Column::new("x", a), Column::new("y", b)],
            ..Default::default()
        };
        let mut out = Exploration::default();
        search(&[(0, table)], &mut out);
        out
    }

    #[test]
    fn a_subset_counts_each_occurrence_once_and_keeps_addresses_across_gaps() {
        let left = ["2.2", "3", "11", "3", "1.1", "7", "9", "19", "5", "3"];
        let right = ["7", "3", "9", "", "1.1", "5", "2.20", "11", "3", "38"];
        let out = compare(&left, &right);
        let shared = out.leads.iter().find(|l| l.kind == "reordered").unwrap();
        let spec = shared.matched.as_ref().unwrap();
        assert_eq!((spec.sizes, spec.distinct, shared.pairs.len()), ([10, 9], 7, 8));
        for side in 0..2 {
            assert_eq!(shared.pairs.iter().map(|p| &p[side].0).collect::<HashSet<_>>().len(), 8);
        }
        assert_eq!(shared.pairs[0], [("X101".to_string(), "2.2".to_string()), ("Z107".to_string(), "2.20".to_string())]);
        let reversed = compare(&left, &right.into_iter().rev().collect::<Vec<_>>());
        assert_eq!(reversed.leads[0].pairs.len(), shared.pairs.len());
        assert!(compare(&left, &left).leads.iter().all(|l| l.kind != "reordered"));
    }

    #[test]
    fn negative_half_slopes_are_exact_and_match_no_cell_twice() {
        let left = ["1.5", "2", "33", "17", "5", "11", "29", "41", "2.6"];
        let right = ["29.5", "49", "47.5", "49.25", "33.5", "44.5", "35.5", "41.5", "48.70000000000001"];
        let out = compare(&left, &right);
        let lead = out.leads.iter().find(|l| l.kind == "formula_search").unwrap();
        assert_eq!(lead.matched.as_ref().unwrap().equation, "B = −0.5A + 50");
        assert_eq!(lead.pairs.len(), 8);
        assert!(lead.pairs.iter().all(|[a, _]| a.0 != "X109"));
        assert_eq!(out, compare(&left, &right));
    }

    #[test]
    fn ladders_constant_columns_and_tiny_subsets_are_not_reported() {
        let left = ["3", "1", "5", "8", "2", "4", "7", "6"];
        assert!(compare(&left, &["3"; 8]).empty());
        assert!(compare(&left, &["1", "2", "3", "4", "5", "6", "7", "8"]).empty());
        assert!(compare(&left, &left[..7]).empty());
        let mut longer = left.to_vec();
        longer.extend(["47", "39", "83", "91", "67", "58", "70", "78", "73"]);
        assert!(compare(&left, &longer).leads.is_empty());
    }
}
