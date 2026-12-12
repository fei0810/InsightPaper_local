//! One paper as a line to hand to somebody (#749): whole, as a publisher's page says how to cite the article
//! (`full`), and as short as a slide has room for (`brief`). Both are for the clipboard, so they are plain text
//! and one line each. A manuscript's citations are `cite`'s and `csl`'s: those follow the journal it goes to.

use crate::cite::{authors_shown, families, found_at};
use crate::journals;
use crate::model::Paper;

/// How many authors `full` names before `et al.`, when there are more.
const NAMED: usize = 3;

/// Whether a name is written in Chinese characters, kana or hangul: its list is closed with 「等」.
fn eastern(name: &str) -> bool {
    name.chars().any(|c| matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ac00}'..='\u{d7af}'))
}

/// `A`, `A & B`, `A, B & C`; of more than `most`, the first of them and `et al.` (「等」 after Chinese names).
fn listed(names: &[String], first: usize, most: usize) -> String {
    let east = names.first().is_some_and(|name| eastern(name));
    match names {
        [] => String::new(),
        many if many.len() > most => format!("{}{}", many[..first].join(", "), if east { ", 等" } else { " et al" }),
        [one] => one.clone(),
        many if east => many.join(", "),
        [rest @ .., last] => format!("{} & {last}", rest.join(", ")),
    }
}

/// A sentence of the line with its full stop, unless it ends one of its own.
fn stopped(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() || text.ends_with(['.', '?', '!', '。', '？', '！']) { text.to_string() } else { format!("{text}.") }
}

/// Everything the record has to find the paper by, the journal's name cut short where it can be:
/// `Sakornsakolpat, P., Prokopenko, D., Lamontagne, M. et al. Genetic landscape of …. Nat Genet 51, 494–505 (2019).
/// https://doi.org/10.1038/s41588-018-0342-2`. A part the record lacks is left out.
pub fn full(paper: &Paper) -> String {
    let journal = match paper.journal.trim() {
        "" if paper.publication_status == "preprint" => "Preprint".to_string(),
        journal => journals::short(journal),
    };
    // The volume names the place; without one, the issue does (`2019, (3)` of a journal numbered by the year).
    let place = if paper.volume.trim().is_empty() { paper.placed() } else { Paper { issue: String::new(), ..paper.clone() }.placed() };
    let year = paper.year.map(|year| format!("({year})")).unwrap_or_default();
    let published = [journal, place, year].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    [stopped(&listed(&authors_shown(&paper.authors), NAMED, NAMED)), stopped(&paper.title), stopped(&published), found_at(paper)].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ")
}

/// Who, where and when, for a slide: `Sakornsakolpat, et al. Nat Genet. 2019`. Two authors are both named; a paper
/// without authors goes by its title.
pub fn brief(paper: &Paper) -> String {
    let names = families(&paper.authors);
    let who = match names.as_slice() {
        [] => paper.title.trim().trim_end_matches('.').to_string(),
        [one, _, _, ..] if !eastern(one) => format!("{one}, et al"),
        names => listed(names, 1, 2),
    };
    [who, journals::short(&paper.journal), paper.year.map(|year| year.to_string()).unwrap_or_default()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(". ")
}

#[cfg(test)]
mod tests {
    use super::{brief, full};
    use crate::model::Paper;

    fn paper() -> Paper {
        Paper {
            title: "Genetic landscape of chronic obstructive pulmonary disease identifies heterogeneous cell-type and phenotype associations".into(),
            authors: "Phuwanat Sakornsakolpat; Dmitry Prokopenko; Maxime Lamontagne; Nicola F. Reeve".into(),
            journal: "Nature Genetics".into(),
            volume: "51".into(),
            issue: "3".into(),
            pages: "494-505".into(),
            year: Some(2019),
            doi: "10.1038/s41588-018-0342-2".into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_paper_to_hand_over_and_to_put_on_a_slide() {
        // The two forms of #749.
        assert_eq!(full(&paper()), "Sakornsakolpat, P., Prokopenko, D., Lamontagne, M. et al. Genetic landscape of chronic obstructive pulmonary disease identifies heterogeneous cell-type and phenotype associations. Nat Genet 51, 494–505 (2019). https://doi.org/10.1038/s41588-018-0342-2");
        assert_eq!(brief(&paper()), "Sakornsakolpat, et al. Nat Genet. 2019");
    }

    #[test]
    fn few_authors_are_all_named() {
        let by = |authors: &str| Paper { title: "T?".into(), authors: authors.into(), ..paper() };
        let (one, two, three) = (by("Zhang, Wei"), by("Zhang, Wei; Li, Qi"), by("Zhang, Wei; Li, Qi; Wang, Fang"));
        assert!(full(&one).starts_with("Zhang, W. T? Nat Genet 51"), "{}", full(&one));
        assert!(full(&two).starts_with("Zhang, W. & Li, Q. T? "));
        assert!(full(&three).starts_with("Zhang, W., Li, Q. & Wang, F. T? "));
        assert_eq!([brief(&one), brief(&two), brief(&three)], ["Zhang. Nat Genet. 2019", "Zhang & Li. Nat Genet. 2019", "Zhang, et al. Nat Genet. 2019"]);
    }

    #[test]
    fn chinese_papers() {
        let paper = Paper { title: "水稻根系的单细胞图谱".into(), authors: "张三; 李四; 王五; 赵六".into(), journal: "中国科学".into(), issue: "3".into(), pages: "1-9".into(), year: Some(2021), ..Default::default() };
        assert_eq!(full(&paper), "张三, 李四, 王五, 等. 水稻根系的单细胞图谱. 中国科学 (3), 1–9 (2021).");
        assert_eq!(brief(&paper), "张三, 等. 中国科学. 2021");
        assert_eq!(brief(&Paper { authors: "张三; 李四".into(), ..paper }), "张三, 李四. 中国科学. 2021");
    }

    #[test]
    fn what_the_record_lacks_is_left_out() {
        let bare = Paper { title: "A title.".into(), ..Default::default() };
        assert_eq!((full(&bare), brief(&bare)), ("A title.".into(), "A title".into()));
        let preprint = Paper { title: "A title".into(), authors: "Zhang, Wei".into(), publication_status: "preprint".into(), year: Some(2024), pmid: "123".into(), ..Default::default() };
        assert_eq!((full(&preprint), brief(&preprint)), ("Zhang, W. A title. Preprint (2024). PMID: 123".into(), "Zhang. 2024".into()));
    }
}
