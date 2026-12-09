//! A line diff with no dependency: the longest common subsequence of the
//! lines of two texts, after their common head and tail are set aside. It
//! gives each unchanged old line its new number; `remap` moves citations by
//! it. A middle above `MAX_CELLS` splits first at the lines that are unique
//! in both texts (the patience method).

use std::collections::HashMap;

/// Above this many cells (old lines times new lines of a piece), the table
/// would need more than 64 MiB: the piece splits at anchors, and a piece
/// with no anchor is not aligned and counts as changed.
const MAX_CELLS: usize = 16 * 1024 * 1024;

/// For each line of `old` (index 0 is line 1), its line number in `new`, or
/// `None` when the edit removed or changed it.
pub fn line_map(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    let mut map = vec![None; old.len()];
    // Pieces to align, as half-open ranges of `old` and `new`. A piece above
    // `MAX_CELLS` splits at anchors; a piece with no anchor stays `None`.
    let mut work = vec![(0, old.len(), 0, new.len())];
    while let Some((mut a0, mut a1, mut b0, mut b1)) = work.pop() {
        while a0 < a1 && b0 < b1 && old[a0] == new[b0] {
            map[a0] = Some(b0 + 1);
            a0 += 1;
            b0 += 1;
        }
        while a0 < a1 && b0 < b1 && old[a1 - 1] == new[b1 - 1] {
            map[a1 - 1] = Some(b1);
            a1 -= 1;
            b1 -= 1;
        }
        if a0 == a1 || b0 == b1 {
            continue;
        }
        if (a1 - a0).saturating_mul(b1 - b0) <= MAX_CELLS {
            table(&old[a0..a1], &new[b0..b1], a0, b0, &mut map);
            continue;
        }
        let (mut pa, mut pb) = (a0, b0);
        for (ia, ib) in anchors(&old[a0..a1], &new[b0..b1]) {
            let (ia, ib) = (a0 + ia, b0 + ib);
            map[ia] = Some(ib + 1);
            work.push((pa, ia, pb, ib));
            (pa, pb) = (ia + 1, ib + 1);
        }
        // With no anchor the piece is the same as before and stays `None`.
        if (pa, pb) != (a0, b0) {
            work.push((pa, a1, pb, b1));
        }
    }
    slide_up(&mut map, new);
    map
}

/// Aligns one piece with a table of the longest common subsequence; `at` and
/// `bt` are the offsets of the piece.
fn table(a: &[&str], b: &[&str], at: usize, bt: usize, map: &mut [Option<usize>]) {
    // lcs[i * w + j] is the length of a longest common subsequence of a[i..]
    // and b[j..].
    let w = b.len() + 1;
    let mut lcs = vec![0u32; (a.len() + 1) * w];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            lcs[i * w + j] =
                if a[i] == b[j] { lcs[(i + 1) * w + j + 1] + 1 } else { lcs[(i + 1) * w + j].max(lcs[i * w + j + 1]) };
        }
    }
    // Two equal lines can always be matched: some longest subsequence does.
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i] == b[j] {
            map[at + i] = Some(bt + j + 1);
            i += 1;
            j += 1;
        } else if lcs[(i + 1) * w + j] >= lcs[i * w + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
}

/// The patience anchors: lines that occur once in `a` and once in `b`, as
/// the longest increasing subsequence of their positions, in order.
fn anchors(a: &[&str], b: &[&str]) -> Vec<(usize, usize)> {
    let mut seen: HashMap<&str, (u32, u32, usize, usize)> = HashMap::new();
    for (i, l) in a.iter().enumerate() {
        let e = seen.entry(l).or_insert((0, 0, i, 0));
        e.0 += 1;
    }
    for (j, l) in b.iter().enumerate() {
        if let Some(e) = seen.get_mut(l) {
            e.1 += 1;
            e.3 = j;
        }
    }
    let mut pairs: Vec<(usize, usize)> =
        seen.values().filter(|e| e.0 == 1 && e.1 == 1).map(|e| (e.2, e.3)).collect();
    pairs.sort_unstable();
    // tails[k] is the index in `pairs` that ends the best run of length k + 1.
    let mut tails: Vec<usize> = Vec::new();
    let mut prev = vec![usize::MAX; pairs.len()];
    for (k, p) in pairs.iter().enumerate() {
        let at = tails.partition_point(|&t| pairs[t].1 < p.1);
        if at > 0 {
            prev[k] = tails[at - 1];
        }
        if at == tails.len() {
            tails.push(k);
        } else {
            tails[at] = k;
        }
    }
    let mut out = Vec::with_capacity(tails.len());
    let mut k = tails.last().copied().unwrap_or(usize::MAX);
    while k != usize::MAX {
        out.push(pairs[k]);
        k = prev[k];
    }
    out.reverse();
    out
}

/// Each unchanged line at the earliest place where the same text allows it.
/// The common tail is matched from the end, so new functions added after
/// the closing `}` of a cited one would take that `}` as theirs; when the
/// first added line has the same text as the line after the addition, the
/// addition can be read as coming after it, and the citation keeps its own
/// lines.
fn slide_up(map: &mut [Option<usize>], new: &[&str]) {
    let mut before = 0;
    for slot in map.iter_mut() {
        if let Some(at) = *slot {
            if at > before + 1 && new[before] == new[at - 1] {
                *slot = Some(before + 1);
            }
            before = slot.unwrap_or(at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(old: &str, new: &str) -> Vec<Option<usize>> {
        let o: Vec<&str> = old.lines().collect();
        let n: Vec<&str> = new.lines().collect();
        line_map(&o, &n)
    }

    #[test]
    fn an_unchanged_text_maps_to_itself() {
        assert_eq!(map("a\nb\nc\n", "a\nb\nc\n"), vec![Some(1), Some(2), Some(3)]);
        assert_eq!(map("", ""), Vec::<Option<usize>>::new());
    }

    #[test]
    fn a_line_added_above_moves_each_line_below() {
        assert_eq!(map("a\nb\nc\n", "new\na\nb\nc\n"), vec![Some(2), Some(3), Some(4)]);
        assert_eq!(map("a\nb\nc\n", "a\nnew\nnew\nb\nc\n"), vec![Some(1), Some(4), Some(5)]);
    }

    #[test]
    fn a_changed_or_removed_line_has_no_new_number() {
        assert_eq!(map("a\nb\nc\n", "a\nB\nc\n"), vec![Some(1), None, Some(3)]);
        assert_eq!(map("a\nb\nc\nd\n", "a\nd\n"), vec![Some(1), None, None, Some(2)]);
    }

    /// New code after a closing line, with a change above it: the old
    /// closing line stays with its own part, not with the new code.
    #[test]
    fn an_addition_after_a_closing_line_comes_after_it() {
        let old = "top\nfn a {\nx\n}\n}\n";
        let new = "TOP\nfn a {\nx\n}\nfn b {\ny\n}\n}\n";
        assert_eq!(map(old, new), vec![None, Some(2), Some(3), Some(4), Some(8)]);
    }

    #[test]
    fn the_middle_is_aligned_around_a_change() {
        let old = "h\nx\n1\n2\n3\ny\nt\n";
        let new = "h\nX\n0\n1\n2\n3\nY\nt\n";
        assert_eq!(map(old, new), vec![Some(1), None, Some(4), Some(5), Some(6), None, Some(8)]);
    }

    fn big(n: usize, edits: &[usize]) -> Vec<String> {
        (1..=n)
            .map(|i| match i % 50 {
                0 => String::new(),
                1 => "---".to_string(),
                _ if edits.contains(&i) => format!("edit {i}"),
                _ => format!("line {i}"),
            })
            .collect()
    }

    #[test]
    fn a_large_middle_is_aligned_between_far_changes() {
        let old = big(9000, &[]);
        // Changed at 584, 3573 and 8386; one line added after 3573.
        let mut new = big(9000, &[584, 3573, 8386]);
        new.insert(3573, "added".to_string());
        let (o, n): (Vec<&str>, Vec<&str>) =
            (old.iter().map(String::as_str).collect(), new.iter().map(String::as_str).collect());
        let m = line_map(&o, &n);
        for (i, at) in m.iter().enumerate() {
            let line = i + 1;
            if [584, 3573, 8386].contains(&line) {
                assert_eq!(*at, None, "line {line}");
            } else if line == 1 || line % 50 == 0 || line % 50 == 1 {
                // repeated lines: only the position after an anchor is certain
                assert!(at.is_some(), "line {line}");
            } else {
                assert_eq!(*at, Some(if line < 3573 { line } else { line + 1 }), "line {line}");
            }
        }
    }

    #[test]
    fn repeated_lines_between_anchors_are_aligned() {
        let mut old: Vec<String> = Vec::new();
        let mut new: Vec<String> = Vec::new();
        for k in 0..4000 {
            old.extend([format!("u{k}"), "x".into(), "x".into()]);
            new.extend([format!("u{k}"), "x".into(), "x".into()]);
        }
        new[1500] = "changed".into();
        new[10500] = "changed".into();
        let (o, n): (Vec<&str>, Vec<&str>) =
            (old.iter().map(String::as_str).collect(), new.iter().map(String::as_str).collect());
        let m = line_map(&o, &n);
        assert_eq!((m[1500], m[10500]), (None, None));
        assert_eq!((m[1501], m[1502], m[1503]), (Some(1502), Some(1503), Some(1504)));
        assert_eq!((m[6000], m[6001], m[11999]), (Some(6001), Some(6002), Some(12000)));
    }
}
