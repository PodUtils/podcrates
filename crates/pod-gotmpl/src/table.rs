//! docker's `table` prefix of `--format`:
//! a header line from the names of the fields, and the columns aligned at
//! each tab as Go's `tabwriter` aligns them in docker's CLI (a minimum
//! width of 10, a padding of 3 spaces).

use crate::Bad;
use crate::eval::MAX_OUTPUT;

/// The smallest width of a column.
pub const MIN_WIDTH: usize = 10;
/// The spaces after the widest cell of a column.
pub const PADDING: usize = 3;

/// The column name of a field: the name of the verb's own table where it
/// has one (`overrides`), else each word of the name in capitals, as docker
/// writes them (`CreatedAt` is `CREATED AT`).
pub fn header(chain: &[String], overrides: &[(&str, &str)]) -> String {
    let name = chain.join(".");
    if let Some((_, h)) = overrides.iter().find(|(k, _)| *k == name) {
        return h.to_string();
    }
    chain.iter().map(|part| words(part).join(" ")).collect::<Vec<_>>().join(" ").to_uppercase()
}

/// The words of a name in camel case: `CreatedAt` gives `Created`, `At`;
/// `ID` stays one word; `IDName` gives `ID`, `Name`.
fn words(name: &str) -> Vec<String> {
    let c: Vec<char> = name.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for i in 0..c.len() {
        let starts = i > 0
            && c[i].is_uppercase()
            && (c[i - 1].is_lowercase()
                || c[i - 1].is_ascii_digit()
                || (c[i - 1].is_uppercase() && c.get(i + 1).is_some_and(|n| n.is_lowercase())));
        if starts && !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(c[i]);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Align `text` at its tabs. A cell is the text before a tab; the text after
/// the last tab of a line is not a cell. The cells of one column in
/// consecutive lines have one width: the widest plus [`PADDING`], and at
/// least [`MIN_WIDTH`]. An aligned text larger than [`MAX_OUTPUT`] is
/// refused: one wide cell over many short lines pads each of them.
pub fn align(text: &str) -> Result<String, Bad> {
    let lines: Vec<Vec<&str>> = text.split('\n').map(|l| l.split('\t').collect()).collect();
    // The count of cells of each line: each part but the last.
    let cells = |l: &Vec<&str>| l.len() - 1;
    // One width for each cell, not a square of lines and columns: one line
    // with many tabs and many lines with none stay in the size of the text.
    let mut width: Vec<Vec<usize>> = lines.iter().map(|l| vec![0; cells(l)]).collect();
    // The lines with a cell in the column, in order; each pass drops the
    // lines that end before the next column, so the work is the count of
    // cells.
    let mut active: Vec<usize> = (0..lines.len()).filter(|&i| cells(&lines[i]) > 0).collect();
    let mut col = 0;
    while !active.is_empty() {
        let mut at = 0;
        while at < active.len() {
            // A block: the consecutive lines with a cell in this column.
            let start = at;
            at += 1;
            while at < active.len() && active[at] == active[at - 1] + 1 {
                at += 1;
            }
            let block = &active[start..at];
            let w = block.iter().map(|&i| lines[i][col].chars().count() + PADDING).max().unwrap_or(0).max(MIN_WIDTH);
            for &i in block {
                width[i][col] = w;
            }
        }
        col += 1;
        active.retain(|&i| cells(&lines[i]) > col);
    }
    let pad = |i: usize, col: usize, cell: &str| width[i][col].saturating_sub(cell.chars().count());
    let mut size = text.len();
    for (i, l) in lines.iter().enumerate() {
        for (col, cell) in l.iter().take(cells(l)).enumerate() {
            size = size.saturating_add(pad(i, col, cell));
        }
    }
    if size > MAX_OUTPUT {
        return Err(Bad::TooLarge(format!("the aligned table has {size} bytes; the limit is {MAX_OUTPUT}")));
    }
    let mut out = String::with_capacity(size);
    for (i, l) in lines.iter().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        for (col, cell) in l.iter().enumerate() {
            out.push_str(cell);
            if col < cells(l) {
                out.extend(std::iter::repeat_n(' ', pad(i, col, cell)));
            }
        }
    }
    Ok(out)
}
