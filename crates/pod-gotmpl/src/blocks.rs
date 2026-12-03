//! The open blocks of the parser: `range`, `if` and `with`, each with its
//! body, its `else` part and its `end`.
//!
//! `{{else if P}}` in an `if` and `{{else with P}}` in a `with` are Go's
//! short forms of `{{else}}{{if P}}` ... `{{end}}{{end}}`: the parser opens
//! a chained block in the `else` part, and one `end` closes the chain.

use crate::Bad;
use crate::parse::{Block, Kind, Node, Pipe, parse_bad};

/// One open block.
struct Frame {
    kind: Kind,
    pipe: Pipe,
    body: Vec<Node>,
    /// The `else` part, from its `{{else}}`.
    other: Option<Vec<Node>>,
    /// Opened by `else if` or `else with`: its `end` closes its parent too.
    chained: bool,
}

/// The nodes of the template and its open blocks.
#[derive(Default)]
pub(crate) struct Stack {
    frames: Vec<Frame>,
    top: Vec<Node>,
}

impl Stack {
    /// The count of open blocks, for the bound of the nesting.
    pub(crate) fn depth(&self) -> usize {
        self.frames.len()
    }

    /// The kind of the innermost open block.
    pub(crate) fn kind(&self) -> Option<Kind> {
        self.frames.last().map(|f| f.kind)
    }

    /// Add `n` to the innermost part that is open. An empty text adds
    /// nothing.
    pub(crate) fn push(&mut self, n: Node) {
        if matches!(&n, Node::Text(t) if t.is_empty()) {
            return;
        }
        match self.frames.last_mut() {
            Some(Frame { other: Some(other), .. }) => other.push(n),
            Some(f) => f.body.push(n),
            None => self.top.push(n),
        }
    }

    /// Open a block; `chained` for `else if` and `else with`.
    pub(crate) fn open(&mut self, kind: Kind, pipe: Pipe, chained: bool) {
        self.frames.push(Frame { kind, pipe, body: Vec::new(), other: None, chained });
    }

    /// `{{else}}`: the innermost block starts its `else` part.
    pub(crate) fn other(&mut self, src: &str) -> Result<(), Bad> {
        let Some(f) = self.frames.last_mut() else {
            return Err(parse_bad(src, "an `else` with no `range`, `if` or `with` before it"));
        };
        if f.other.is_some() {
            return Err(parse_bad(src, &format!("the `{}` has a second `else`", f.kind.word())));
        }
        f.other = Some(Vec::new());
        Ok(())
    }

    /// `{{end}}`: close the innermost block, and each block of its chain.
    pub(crate) fn end(&mut self, src: &str) -> Result<(), Bad> {
        if self.frames.is_empty() {
            return Err(parse_bad(src, "an `end` with no `range`, `if` or `with` before it"));
        }
        while let Some(f) = self.frames.pop() {
            let block = Block { kind: f.kind, pipe: f.pipe, body: f.body, other: f.other.unwrap_or_default() };
            self.push(Node::Block(Box::new(block)));
            if !f.chained {
                break;
            }
        }
        Ok(())
    }

    /// The nodes of the template; Err where a block has no `end`.
    pub(crate) fn finish(self) -> Result<Vec<Node>, Bad> {
        match self.frames.last() {
            Some(f) => Err(parse_bad(&f.pipe.src, &format!("the `{}` has no `{{{{end}}}}`", f.kind.word()))),
            None => Ok(self.top),
        }
    }
}
