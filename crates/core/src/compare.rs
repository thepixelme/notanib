//! An old text beside the one there is now, paragraph by paragraph, and how to
//! bring one back.

use crate::diff::{by_paragraph, by_word, paragraphs};
use std::collections::HashSet;
use std::ops::Range;

/// One paragraph then and now. Either may be missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Row {
    /// With the empty lines after it.
    pub old: Option<Range<usize>>,
    pub new: Option<Range<usize>>,
    /// The old one is nowhere in the new text with the same words, so it can be
    /// brought back.
    pub changed: bool,
    /// Words that are only in the old one, and only in the new one.
    pub gone: Vec<Range<usize>>,
    pub came: Vec<Range<usize>>,
}

/// Text to put in a place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restored {
    pub range: Range<usize>,
    pub text: String,
}

/// More pairs than this aren't tried when many paragraphs changed at once.
const MOST: usize = 10_000;
/// The share of their words that two paragraphs must have in common to be the
/// same one, changed.
const ALIKE: f32 = 0.34;

/// Without the space around it.
fn words_of(text: &str, range: &Range<usize>) -> Range<usize> {
    let part = &text[range.clone()];
    let start = range.start + part.len() - part.trim_start().len();
    start..(range.start + part.trim_end().len()).max(start)
}

fn within(range: &Range<usize>, pieces: &[Range<usize>]) -> Vec<Range<usize>> {
    let first = pieces.partition_point(|it| it.start < range.start);
    let last = pieces.partition_point(|it| it.start < range.end);
    pieces[first..last].to_vec()
}

/// How much two paragraphs have in common, from 0 to 1.
fn likeness(a: &HashSet<&str>, b: &HashSet<&str>) -> f32 {
    if a.is_empty() || b.is_empty() {
        return 0.;
    }
    2. * a.intersection(b).count() as f32 / (a.len() + b.len()) as f32
}

/// Which of the old paragraphs became which of the new ones, both in order.
fn pairs(old: &str, a: &[Range<usize>], new: &str, b: &[Range<usize>]) -> Vec<(usize, usize)> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    if a.len() * b.len() > MOST {
        return (0..a.len().min(b.len())).map(|ix| (ix, ix)).collect();
    }
    fn words<'a>(text: &'a str, pieces: &[Range<usize>]) -> Vec<HashSet<&'a str>> {
        let words = |it: &Range<usize>| text[it.clone()].split_whitespace().collect();
        pieces.iter().map(words).collect()
    }
    let (a, b) = (words(old, a), words(new, b));
    // The best sum for what is left of both, from each place in them.
    let wide = b.len() + 1;
    let mut best = vec![0_f32; (a.len() + 1) * wide];
    let mut like = vec![0_f32; a.len() * b.len()];
    for x in (0..a.len()).rev() {
        for y in (0..b.len()).rev() {
            let alike = likeness(&a[x], &b[y]);
            like[x * b.len() + y] = alike;
            let skip = best[(x + 1) * wide + y].max(best[x * wide + y + 1]);
            let pair = if alike >= ALIKE {
                alike + best[(x + 1) * wide + y + 1]
            } else {
                0.
            };
            best[x * wide + y] = skip.max(pair);
        }
    }
    let (mut x, mut y) = (0, 0);
    let mut found = Vec::new();
    while x < a.len() && y < b.len() {
        let here = best[x * wide + y];
        let alike = like[x * b.len() + y];
        if alike >= ALIKE && here == alike + best[(x + 1) * wide + y + 1] {
            found.push((x, y));
            x += 1;
            y += 1;
        } else if here == best[(x + 1) * wide + y] {
            x += 1;
        } else {
            y += 1;
        }
    }
    found
}

/// Both texts from start to end, with what belongs together in one row.
pub fn side_by_side(old: &str, new: &str) -> Vec<Row> {
    let (a, b) = (paragraphs(old), paragraphs(new));
    let said = |text: &'_ str, pieces: &[Range<usize>]| -> HashSet<String> {
        let words = |it: &Range<usize>| text[it.clone()].trim().to_owned();
        pieces.iter().map(words).collect()
    };
    let (before, now) = (said(old, &a), said(new, &b));
    let row = |x: Option<&Range<usize>>, y: Option<&Range<usize>>| {
        let mut row = Row {
            old: x.cloned(),
            new: y.cloned(),
            ..Row::default()
        };
        let one = x.map(|it| words_of(old, it)).unwrap_or_default();
        let other = y.map(|it| words_of(new, it)).unwrap_or_default();
        let (was, is) = (&old[one.clone()], &new[other.clone()]);
        if was == is {
            return row;
        }
        row.changed = !was.is_empty() && !now.contains(was);
        // One that only went elsewhere has nothing of its own.
        let (lost, new) = (!now.contains(was), !before.contains(is));
        for change in by_word(was, is) {
            let gone = words_of(was, &change.old);
            let came = words_of(is, &change.new);
            if lost && !gone.is_empty() {
                row.gone.push(one.start + gone.start..one.start + gone.end);
            }
            if new && !came.is_empty() {
                row.came
                    .push(other.start + came.start..other.start + came.end);
            }
        }
        row
    };
    let mut rows = Vec::new();
    let (mut x, mut y) = (0, 0);
    for change in by_paragraph(old, new) {
        while x < a.len() && a[x].start < change.old.start {
            rows.push(row(Some(&a[x]), b.get(y)));
            (x, y) = (x + 1, y + 1);
        }
        let (went, came) = (within(&change.old, &a), within(&change.new, &b));
        let (mut i, mut j) = (0, 0);
        let end = (went.len(), came.len());
        for (p, q) in pairs(old, &went, new, &came).into_iter().chain([end]) {
            rows.extend(went[i..p].iter().map(|it| row(Some(it), None)));
            rows.extend(came[j..q].iter().map(|it| row(None, Some(it))));
            if (p, q) != end {
                rows.push(row(Some(&went[p]), Some(&came[q])));
            }
            (i, j) = (p + 1, q + 1);
        }
        (x, y) = (x + went.len(), y + came.len());
    }
    while x < a.len() {
        rows.push(row(Some(&a[x]), b.get(y)));
        (x, y) = (x + 1, y + 1);
    }
    rows
}

/// How the old paragraph of a row comes back: over the one that took its place,
/// or else after the nearest one before it that is still there.
pub fn restored(old: &str, new: &str, rows: &[Row], at: usize) -> Option<Restored> {
    let row = rows.get(at)?;
    let words = words_of(old, row.old.as_ref()?);
    let text = &old[words.clone()];
    if let Some(now) = &row.new {
        return Some(Restored {
            range: words_of(new, now),
            text: text.to_owned(),
        });
    }
    let before = rows[..at].iter().rposition(|row| row.new.is_some());
    let place = before.and_then(|ix| rows[ix].new.as_ref());
    let Some(place) = place.map(|it| words_of(new, it).end) else {
        let rest = if new.trim().is_empty() { "" } else { "\n\n" };
        return Some(Restored {
            range: 0..0,
            text: format!("{text}{rest}"),
        });
    };
    // As far from it as it was, if they were next to each other.
    let next_to = rows[..at].iter().rposition(|row| row.old.is_some());
    let gap = next_to
        .filter(|ix| Some(*ix) == before)
        .and_then(|ix| rows[ix].old.as_ref())
        .map(|it| &old[words_of(old, it).end..words.start]);
    let gap = gap.filter(|gap| gap.contains('\n')).unwrap_or("\n\n");
    // What follows must not run into it.
    let rest = &new[place..];
    let space = &rest[..rest.len() - rest.trim_start().len()];
    let close = !rest.trim().is_empty() && space.matches('\n').count() < 2;
    let after = if close && gap.matches('\n').count() > 1 {
        "\n"
    } else {
        ""
    };
    Some(Restored {
        range: place..place,
        text: format!("{gap}{text}{after}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const OLD: &str = "# Ferry\n\nWe left early.\n\nThe pleasure of writing is slow.\n\n- salt\n- bread\n- a map\n\nLast words.\n";

    /// The two paragraphs, whether it changed, and the words on one side only.
    type Seen = (String, String, bool, Vec<String>, Vec<String>);

    fn seen(old: &str, new: &str) -> Vec<Seen> {
        let show = |text: &str, range: &Option<Range<usize>>| {
            range
                .clone()
                .map_or(String::from("-"), |it| text[it].trim().into())
        };
        let parts = |text: &str, ranges: &[Range<usize>]| {
            ranges.iter().map(|it| text[it.clone()].into()).collect()
        };
        side_by_side(old, new)
            .iter()
            .map(|row| {
                (
                    show(old, &row.old),
                    show(new, &row.new),
                    row.changed,
                    parts(old, &row.gone),
                    parts(new, &row.came),
                )
            })
            .collect()
    }

    fn bring_back(old: &str, new: &str, words: &str) -> String {
        let rows = side_by_side(old, new);
        let at = rows.iter().position(|row| {
            row.old
                .as_ref()
                .is_some_and(|it| old[it.clone()].trim() == words)
        });
        let back = restored(old, new, &rows, at.unwrap()).unwrap();
        let mut text = new.to_owned();
        text.replace_range(back.range, &back.text);
        text
    }

    #[test]
    fn what_belongs_together_is_in_one_row() {
        let new = "# Ferry\n\nWe left too early.\n\nSomething else entirely, about boats.\n\n- salt\n- a map\n\nLast words.\n";
        let rows = seen(OLD, new);
        let row = |old: &str, new: &str, changed, gone: &[&str], came: &[&str]| {
            let all = |it: &[&str]| it.iter().map(|it| (*it).into()).collect::<Vec<String>>();
            (old.into(), new.into(), changed, all(gone), all(came))
        };
        assert_eq!(
            rows,
            [
                row("# Ferry", "# Ferry", false, &[], &[]),
                row("We left early.", "We left too early.", true, &[], &["too"]),
                row(
                    "The pleasure of writing is slow.",
                    "-",
                    true,
                    &["The pleasure of writing is slow."],
                    &[]
                ),
                row(
                    "-",
                    "Something else entirely, about boats.",
                    false,
                    &[],
                    &["Something else entirely, about boats."]
                ),
                row("- salt", "- salt", false, &[], &[]),
                row("- bread", "-", true, &["- bread"], &[]),
                row("- a map", "- a map", false, &[], &[]),
                row("Last words.", "Last words.", false, &[], &[]),
            ]
        );
    }

    #[test]
    fn a_paragraph_that_only_moved_is_not_lost() {
        let rows = side_by_side(
            "One is here.\n\nTwo is not.\n",
            "Two is not.\n\nOne is here.\n",
        );
        assert!(rows.iter().all(|row| !row.changed && row.gone.is_empty()));
    }

    #[test]
    fn a_paragraph_comes_back_where_it_was() {
        let without = OLD.replace("The pleasure of writing is slow.\n\n", "");
        let words = "The pleasure of writing is slow.";
        assert_eq!(bring_back(OLD, &without, words), OLD);
        assert_eq!(
            bring_back(OLD, &OLD.replace("- bread\n", ""), "- bread"),
            OLD
        );
        assert_eq!(bring_back(OLD, &OLD.replace("slow", "quick"), words), OLD);
        assert_eq!(bring_back(OLD, "", words), words);
        assert_eq!(bring_back("One.", "Two!", "One."), "One.\n\nTwo!");
        // Between the lines of a list it stands on its own.
        assert_eq!(
            bring_back("- a\n\nWords.\n", "- a\n> more", "Words."),
            "- a\n\nWords.\n\n> more"
        );
    }

    fn text() -> impl Strategy<Value = String> {
        let line = "(# |- |> |1\\. )?[abé]{0,3}( [abc]{1,2}){0,4}(\n|\n\n|\r\n)";
        prop::collection::vec(line, 0..9).prop_map(|lines| lines.concat())
    }

    proptest! {
        #[test]
        fn every_paragraph_is_in_one_row(old in text(), new in text()) {
            let rows = side_by_side(&old, &new);
            let a: Vec<_> = rows.iter().filter_map(|row| row.old.clone()).collect();
            let b: Vec<_> = rows.iter().filter_map(|row| row.new.clone()).collect();
            prop_assert_eq!(a, paragraphs(&old));
            prop_assert_eq!(b, paragraphs(&new));
        }

        #[test]
        fn nothing_else_is_lost(old in text(), new in text()) {
            let rows = side_by_side(&old, &new);
            for (at, row) in rows.iter().enumerate() {
                if !row.changed { continue }
                let back = restored(&old, &new, &rows, at).unwrap();
                let words = old[row.old.clone().unwrap()].trim();
                let mut text = new.clone();
                text.replace_range(back.range, &back.text);
                prop_assert!(text.contains(words));
                let mut from = 0;
                for (ix, row) in rows.iter().enumerate() {
                    if let Some(new_at) = &row.new && ix != at {
                        let kept = new[new_at.clone()].trim();
                        let found = text[from..].find(kept);
                        prop_assert!(found.is_some(), "{:?} is gone from {:?}", kept, text);
                        from += found.unwrap() + kept.len();
                    }
                }
            }
        }
    }
}
