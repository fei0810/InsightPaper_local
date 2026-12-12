//! Coverage is keyed by file, sheet and panel, never by the number of model assertions.
use super::*;
use sha2::{Digest, Sha256};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Evidence {
    pub page: usize,
    pub legend: String,
    pub statistics: String,
    pub context: String,
    pub model: String,
    pub hashes: Vec<(String, String)>,
    pub review: String,
}

pub fn fingerprint(path: &Path) -> Result<String, String> {
    let mut hash = Sha256::new();
    let mut file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    std::io::copy(&mut file, &mut hash).map_err(|e| e.to_string())?;
    Ok(format!("{:x}", hash.finalize()))
}

/// Only these names can be interpreted as images, including in records read back from another library.
pub fn artifact(name: &str) -> bool {
    name.len() < 128 && name.ends_with(".png") && name.starts_with("replot_")
        && name[..name.len()-4].chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
}

fn letters(s: &str) -> Vec<char> {
    let mut out = vec![];
    for part in s.split(',') {
        let mut chars = part.chars().filter(char::is_ascii_alphabetic);
        if let (Some(a), Some(b)) = (chars.next(), chars.next()) && part.contains('-') && a <= b {
            out.extend(a..=b);
        } else {
            out.extend(part.chars().filter(char::is_ascii_alphabetic));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

impl Panel {
    fn letter(&self) -> Option<char> {
        let name = self.panel.trim().to_ascii_lowercase();
        let suffix = named(&name).map(|(_, s)| s).unwrap_or_else(|| name.trim_start_matches("panel").trim().trim_matches(['(', ')']).into());
        suffix.chars().next().filter(|c| c.is_ascii_alphabetic() && suffix.len() == 1)
    }

    pub(super) fn matches(&self, sheet: &Sheet) -> bool {
        (sheet.panels.is_empty() || self.letter().is_some_and(|c| letters(&sheet.panels).contains(&c)))
            && (self.sheet == sheet.sheet || sheet.sheet.is_empty())
            && (self.source.file.is_empty() || self.source.file == sheet.file_name)
    }

    pub fn sheet_of<'a>(&self, pair: &'a Pair) -> Option<&'a Sheet> {
        let mut choices = pair.sheets.iter().filter(|s| self.matches(s));
        choices.next().filter(|_| choices.next().is_none())
    }
}

impl Figured {
    pub fn intact(&self) -> bool {
        !self.answer.panels.iter().flat_map(|p| &p.checks).any(|c| c.cut)
    }

    pub fn gaps(&self, pair: &Pair) -> Vec<String> {
        let mut missing = vec![];
        if self.evidence.legend.is_empty() { missing.push("图注".into()) }
        for sheet in &pair.sheets {
            let paired: Vec<_> = self.answer.panels.iter().filter(|p| p.sheet_of(pair) == Some(sheet)).collect();
            let mut expected = letters(&sheet.panels);
            let name = format!("{} / {}", sheet.file_name, sheet.sheet);
            if expected.is_empty() && paired.is_empty() { missing.push(name.clone()) }
            for panel in paired {
                if let Some(c) = panel.letter() { expected.retain(|letter| *letter != c) }
                let name = format!("{name} {}", panel.panel);
                if !self.ran.iter().any(|r| !r.failed && r.pictures.contains(&panel.replot)) || !artifact(&panel.replot) {
                    missing.push(format!("{name} · PNG"));
                }
                if panel.bad_range || (panel.source.groups.is_empty() && panel.source.selection.trim().is_empty()) { missing.push(format!("{name} · A1")) }
                for about in [About::Legend, About::Figure].into_iter().chain(panel.needs_sheet.then_some(About::Sheet)) {
                    if !panel.checks.iter().any(|c| !c.cut && c.about == about && c.verdict != Verdict::Unclear) {
                        missing.push(format!("{name} · {}", about.label()));
                    }
                }
            }
            missing.extend(expected.into_iter().map(|c| format!("{name} {c}")));
        }
        missing
    }
}

impl Record {
    pub fn unpair(&mut self, at: usize, index: usize) {
        if !self.id.is_empty() { return }
        let Some(pair) = self.pairs.get_mut(at).filter(|pair| index < pair.sheets.len()) else { return };
        self.unpaired.push(pair.sheets.remove(index));
        if pair.sheets.is_empty() { self.pairs.remove(at); self.results.remove(at); }
    }

    pub fn assign(&mut self, index: usize, figure: Figure) {
        if !self.id.is_empty() || index >= self.unpaired.len() { return }
        let mut sheet = self.unpaired.remove(index);
        sheet.panels = named(&sheet.sheet).filter(|(of, _)| *of == key(&figure.label)).map(|(_, panels)| panels).unwrap_or_default();
        if let Some(pair) = self.pairs.iter_mut().find(|pair| pair.figure == figure.id) {
            pair.sheets.push(sheet);
        } else {
            self.pairs.push(Pair { figure: figure.id, label: figure.label, sheets: vec![sheet] });
            self.results.push(Figured::default());
        }
    }

    /// A separate report, never implicitly included in a question to a service.
    pub fn report(&self) -> String {
        let mut report = self.in_words();
        for (pair, result) in self.pairs.iter().zip(&self.results) {
            let ev = &result.evidence;
            report.push_str(&format!("\n## {} · p.{} · {} · {}\n{}\n{}\n{}\n", pair.label, ev.page, ev.model, self.created_at, ev.legend, ev.statistics, ev.context));
            for (name, hash) in &ev.hashes { report.push_str(&format!("SHA-256 {hash}  {name}\n")) }
            for panel in &result.answer.panels {
                report.push_str(&format!("\n### {} / {} / {}\n{}\n", panel.panel, panel.sheet, panel.replot, serde_json::to_string(&panel.source).unwrap_or_default()));
                report.push_str(&panel.trace.join("\n"));
                report.push('\n');
                for check in &panel.checks {
                    let status = if check.cut { "已划去" } else { check.verdict.label() };
                    report.push_str(&format!("- [{status}] {} · {} | {} | {} | {}\n", check.about.label(), check.item, check.paper, check.data, check.note));
                }
            }
            for ran in &result.ran {
                report.push_str(&format!("\n### {} · {} · {}\n{}\n\n{}\n", ran.language, if ran.failed { "×" } else { "✓" }, ran.pictures.join(", "), ran.code, ran.output));
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_captions_keep_the_second_column() {
        let text = "Fig. 2 | See next page for caption.\n\nFig. 2 | A long caption interrupted by a column break. a, Three groups of\n\nsamples.\n\nb, Means.\n\nValues are means ± SD (n = 3).\n\nMethods\nAnalysis";
        let found = legend(text, "Fig. 2").unwrap();
        assert!(found.contains("n = 3") && !found.contains("Methods"));
    }

    #[test]
    fn manual_mapping_is_only_editable_before_start() {
        let sheet = Sheet { file:"F1".into(), sheet:"measurements".into(), ..Default::default() };
        let mut run = Record::new("", "", "t", "f", vec![], vec![sheet.clone()], "中文");
        let fig = Figure { id: 4, label: "Fig. 3".into() };
        run.assign(0, fig.clone());
        assert_eq!((run.pairs[0].figure, run.results.len(), run.unpaired.len()), (4,1,0));
        run.unpair(0, 0);
        assert_eq!(run.unpaired, vec![sheet]);
        assert!(run.pairs.is_empty() && run.results.is_empty());
        run.assign(0, fig);
        run.id = "R1".into();
        run.unpair(0, 0);
        assert_eq!(run.results.len(), 1);
    }

    #[test]
    fn struck_out_opinions_stay_out_of_the_short_report() {
        let mut run = Record::new("R1", "", "t", "f", vec![Pair::default()], vec![], "中文");
        let result = &mut run.results[0];
        result.state = State::Done;
        result.answer.summary = "old opinion".into();
        result.evidence.review = "old opinion".into();
        result.answer.panels.push(Panel { checks: vec![Check { item: "disputed".into(), cut: true, ..Default::default() }], ..Default::default() });
        assert!(!run.in_words().contains("old opinion") && !run.in_words().contains("disputed"));
        assert!(run.report().contains("[已划去] 图注 · disputed"));
    }

    #[test]
    fn ambiguous_labels_and_disjoint_panels() {
        let figures = [Figure { id: 1, label: "Fig. 3".into() }, Figure { id: 2, label: "Fig. 3".into() }];
        let sheet = Sheet { file_name: "s.xlsx".into(), sheet: "Fig. 3a,c".into(), ..Default::default() };
        assert_eq!(pair(&figures, vec![sheet.clone()]).1.len(), 1);
        let pair = pair(&figures[..1], vec![sheet.clone()]).0.remove(0);
        let mut result = Figured::default();
        result.answer.panels.push(Panel { panel: "panel b".into(), sheet: sheet.sheet.clone(), ..Default::default() });
        assert_eq!(result.gaps(&pair), ["图注", "s.xlsx / Fig. 3a,c a", "s.xlsx / Fig. 3a,c c"]);
        assert!(!artifact("replot_../bad.png") && !artifact("figure.png") && artifact("replot_c.png"));
    }
}
