//! What differs between two texts, by paragraph or by word.

use std::collections::HashMap;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

/// A place where two texts differ, in bytes. One side may be empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub old: Range<usize>,
    pub new: Range<usize>,
}

/// Beyond this many differences, what is between the first and the last of them
/// counts as one.
const MOST: usize = 1500;
/// A longer paragraph is taken in parts, ending with a line.
const LONGEST: usize = 2000;

/// The paragraphs of a text, each with the line break and empty lines after it.
/// An item of a list, a heading and a row of a table are each one of their own.
pub fn paragraphs(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut start = 0;
    let mut at = 0;
    let mut empty_before = false;
    for line in text.split_inclusive('\n') {
        let empty = line.trim().is_empty();
        let new = !empty && (empty_before || at - start > LONGEST || stands_alone(line));
        if new && at > start {
            found.push(start..at);
            start = at;
        }
        empty_before = empty;
        at += line.len();
    }
    if at > start {
        found.push(start..at);
    }
    found
}

fn stands_alone(line: &str) -> bool {
    let line = line.trim_start();
    if line.starts_with(['#', '|', '>']) {
        return true;
    }
    let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let marks: &[&str] = if number.len() < line.len() {
        &[". ", ") "]
    } else {
        &["- ", "* ", "+ "]
    };
    marks.iter().any(|mark| number.starts_with(mark))
}

/// Which paragraphs differ, in order.
pub fn by_paragraph(old: &str, new: &str) -> Vec<Change> {
    changes(old, &paragraphs(old), new, &paragraphs(new))
}

/// Which words differ. For two versions of a paragraph, not for a whole note.
pub fn by_word(old: &str, new: &str) -> Vec<Change> {
    let words = |text: &str| -> Vec<Range<usize>> {
        let words = text.split_word_bound_indices();
        words.map(|(at, word)| at..at + word.len()).collect()
    };
    let mut found: Vec<Change> = Vec::new();
    for change in changes(old, &words(old), new, &words(new)) {
        // Words with only a space between them read as one change.
        if let Some(last) = found.last_mut()
            && !old[last.old.end..change.old.start].contains(|c: char| !c.is_whitespace())
        {
            last.old.end = change.old.end;
            last.new.end = change.new.end;
        } else {
            found.push(change);
        }
    }
    found
}

/// How many letters of `old` are gone from `new`. Moving a paragraph loses none.
pub fn lost(old: &str, new: &str) -> usize {
    let changes = by_paragraph(old, new);
    let mut added: Vec<&str> = Vec::new();
    for change in &changes {
        let part = &new[change.new.clone()];
        added.extend(paragraphs(part).into_iter().map(|it| part[it].trim()));
    }
    let mut lost = 0;
    for change in &changes {
        let (before, after) = (&old[change.old.clone()], &new[change.new.clone()]);
        let gone: String = paragraphs(before)
            .into_iter()
            .map(|it| &before[it])
            .filter(|paragraph| !added.contains(&paragraph.trim()))
            .collect();
        let words = by_word(&gone, after).into_iter();
        let letters = words.map(|it| {
            let gone = gone[it.old].chars();
            gone.filter(|c| c.is_alphanumeric()).count()
        });
        lost += letters.sum::<usize>();
    }
    lost
}

fn changes(old: &str, a: &[Range<usize>], new: &str, b: &[Range<usize>]) -> Vec<Change> {
    // Numbers are quicker to compare than words.
    let mut known: HashMap<&str, u32> = HashMap::new();
    let mut number = |piece| {
        let next = known.len() as u32;
        *known.entry(piece).or_insert(next)
    };
    let left: Vec<u32> = a.iter().map(|it| number(&old[it.clone()])).collect();
    let right: Vec<u32> = b.iter().map(|it| number(&new[it.clone()])).collect();
    let place = |pieces: &[Range<usize>], from: usize, to: usize, len: usize| {
        let start = pieces.get(from).map_or(len, |it| it.start);
        let end = if to > from { pieces[to - 1].end } else { start };
        start..end
    };
    runs(&left, &right)
        .into_iter()
        .map(|(x, y)| Change {
            old: place(a, x.start, x.end, old.len()),
            new: place(b, y.start, y.end, new.len()),
        })
        .collect()
}

type Run = (Range<usize>, Range<usize>);

/// Myers' way of finding the fewest differences.
fn runs(a: &[u32], b: &[u32]) -> Vec<Run> {
    let first = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[first..], &b[first..]);
    let last = a.iter().rev().zip(b.iter().rev());
    let last = last.take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[..a.len() - last], &b[..b.len() - last]);
    if a.is_empty() && b.is_empty() {
        return Vec::new();
    }
    let whole = vec![(first..first + a.len(), first..first + b.len())];
    if a.is_empty() || b.is_empty() {
        return whole;
    }

    // How far along `a` each diagonal got, after each number of differences.
    let most = (a.len() + b.len()).min(MOST);
    let middle = most as isize + 1;
    let mut reach = vec![0_usize; 2 * most + 3];
    let mut trace: Vec<Vec<usize>> = Vec::new();
    let mut found = None;
    'all: for d in 0..=most as isize {
        trace.push(reach[(middle - d - 1) as usize..=(middle + d + 1) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let at = (middle + k) as usize;
            let down = k == -d || (k != d && reach[at - 1] < reach[at + 1]);
            let mut x = if down {
                reach[at + 1]
            } else {
                reach[at - 1] + 1
            };
            let mut y = (x as isize - k) as usize;
            while x < a.len() && y < b.len() && a[x] == b[y] {
                x += 1;
                y += 1;
            }
            reach[at] = x;
            if x >= a.len() && y >= b.len() {
                found = Some(d);
                break 'all;
            }
        }
    }
    let Some(found) = found else { return whole };

    // Back along the way that got there.
    let (mut x, mut y) = (a.len(), b.len());
    let mut steps: Vec<Run> = Vec::new();
    for d in (1..=found).rev() {
        let before = &trace[d as usize];
        let reach = |k: isize| before[(k + d + 1) as usize];
        let k = x as isize - y as isize;
        let down = k == -d || (k != d && reach(k - 1) < reach(k + 1));
        let from = if down { k + 1 } else { k - 1 };
        let old_x = reach(from);
        let old_y = (old_x as isize - from) as usize;
        steps.push(if down {
            (old_x..old_x, old_y..old_y + 1)
        } else {
            (old_x..old_x + 1, old_y..old_y)
        });
        (x, y) = (old_x, old_y);
    }
    let mut joined: Vec<Run> = Vec::new();
    for (x, y) in steps.into_iter().rev() {
        match joined.last_mut() {
            Some(last) if last.0.end == x.start && last.1.end == y.start => {
                last.0.end = x.end;
                last.1.end = y.end;
            }
            _ => joined.push((x, y)),
        }
    }
    for (x, y) in &mut joined {
        *x = x.start + first..x.end + first;
        *y = y.start + first..y.end + first;
    }
    joined
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn pieces(text: &str) -> Vec<&str> {
        paragraphs(text).into_iter().map(|it| &text[it]).collect()
    }

    /// `old` with the changes made to it.
    fn made(old: &str, new: &str, changes: &[Change]) -> String {
        let mut text = String::new();
        let mut at = 0;
        for change in changes {
            text += &old[at..change.old.start];
            text += &new[change.new.clone()];
            at = change.old.end;
        }
        text + &old[at..]
    }

    #[test]
    fn a_text_falls_into_paragraphs() {
        assert_eq!(
            pieces("# One\ntwo\nthree\n\n\nfour\n- a\n- b\n1. c\n"),
            [
                "# One\ntwo\nthree\n\n\n",
                "four\n",
                "- a\n",
                "- b\n",
                "1. c\n"
            ]
        );
        assert_eq!(pieces(""), [""; 0]);
        assert_eq!(pieces("\n\none"), ["\n\n", "one"]);
        assert!(pieces(&"line\n".repeat(5000)).len() > 10);
    }

    #[test]
    fn finds_what_differs() {
        let old = "One.\n\nTwo.\n\nThree.\n";
        let new = "One.\n\nThree.\n\nFour.\n";
        let changes = by_paragraph(old, new);
        assert_eq!(&old[changes[0].old.clone()], "Two.\n\nThree.\n");
        assert_eq!(made(old, new, &changes), new);
        assert_eq!(by_paragraph(old, old), []);

        let (old, new) = ("the old red pen", "the new blue pen");
        let words = by_word(old, new);
        assert_eq!(words.len(), 1);
        assert_eq!(&old[words[0].old.clone()], "old red");
        assert_eq!(&new[words[0].new.clone()], "new blue");
    }

    #[test]
    fn knows_what_is_lost() {
        assert_eq!(lost("one two", "one two three"), 0);
        assert_eq!(lost("one two", "**one** two"), 0);
        assert_eq!(lost("one two three", "one three"), 3);
        assert_eq!(lost("đẹp quá", ""), 6);
        // Moved, not lost.
        assert_eq!(
            lost("First one.\n\nSecond.\n", "Second.\n\nFirst one.\n"),
            0
        );
    }

    proptest! {
        #[test]
        fn changes_lead_from_one_text_to_the_other(
            old in "([ab #-]|\n|\n\n|đ){0,60}",
            new in "([ab #-]|\n|\n\n|đ){0,60}",
        ) {
            prop_assert_eq!(pieces(&old).concat(), old.clone());
            for changes in [by_paragraph(&old, &new), by_word(&old, &new)] {
                prop_assert_eq!(made(&old, &new, &changes), new.clone());
            }
            prop_assert_eq!(lost(&old, &old), 0);
        }
    }

    #[test]
    fn two_long_texts_with_nothing_in_common_are_quick() {
        let old: String = (0..40_000).map(|n| format!("old {n}\n\n")).collect();
        let new: String = (0..40_000).map(|n| format!("new {n}\n\n")).collect();
        let before = std::time::Instant::now();
        assert_eq!(by_paragraph(&old, &new).len(), 1);
        assert!(before.elapsed().as_secs() < 5);
    }
}
