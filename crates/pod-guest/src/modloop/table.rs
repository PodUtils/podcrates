//! The table of `modules.dep`: the paths of the modules, the dependencies of
//! each, and the load order of a set. The modloop ([`super::modules`]) and a
//! module tree ([`super::Tree`]) share it.

use std::collections::HashMap;

use super::Fault;

/// Whether `s` is one part of a path: not empty, `.` or `..`, and with no
/// `/` and no NUL.
pub(crate) fn is_part(s: &str) -> bool {
    !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\0'])
}

/// The suffixes of a module file: plain, or compressed for kmod.
pub const SUFFIXES: [&str; 4] = [".ko", ".ko.gz", ".ko.xz", ".ko.zst"];

/// The name of a module from its path: the file name with no suffix of
/// [`SUFFIXES`], with `_` for `-`, as kmod compares names.
pub fn name_of(path: &str) -> String {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = SUFFIXES.iter().find_map(|s| file.strip_suffix(s)).unwrap_or(file);
    stem.replace('-', "_")
}

/// The table of `modules.dep`: each path, its dependencies by index, and
/// the index of each name. A dependency with no line of its own is a module
/// with no dependency, as modprobe reads it.
#[derive(Debug, Default)]
pub(crate) struct Table {
    pub(crate) paths: Vec<String>,
    pub(crate) deps: Vec<Vec<usize>>,
    /// Whether the path has a line of its own.
    lined: Vec<bool>,
    by_path: HashMap<String, usize>,
    pub(crate) by_name: HashMap<String, usize>,
}

impl Table {
    pub(crate) fn parse(text: &str) -> std::result::Result<Table, Fault> {
        let mut t = Table::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let Some((path, rest)) = line.split_once(':') else {
                return Err(Fault::Dep { line: n + 1, why: "no colon" });
            };
            let i = t.index(path.trim())?;
            if std::mem::replace(&mut t.lined[i], true) {
                return Err(Fault::Dep { line: n + 1, why: "a second line of one module" });
            }
            let deps = rest.split_ascii_whitespace().map(|d| t.index(d)).collect::<std::result::Result<Vec<_>, _>>()?;
            t.deps[i] = deps;
        }
        Ok(t)
    }

    /// The index of `path`, new or known. The first path of a name keeps
    /// the name.
    fn index(&mut self, path: &str) -> std::result::Result<usize, Fault> {
        if let Some(&i) = self.by_path.get(path) {
            return Ok(i);
        }
        if path.starts_with('/') || !path.split('/').all(is_part) {
            return Err(Fault::Path(path.to_string()));
        }
        let i = self.paths.len();
        self.paths.push(path.to_string());
        self.deps.push(Vec::new());
        self.lined.push(false);
        self.by_path.insert(path.to_string(), i);
        self.by_name.entry(name_of(path)).or_insert(i);
        Ok(i)
    }

    /// The load order of `roots` and of their dependencies: a walk in depth
    /// with a stack of its own, so that a long chain does not exhaust the
    /// stack of the thread. The dependencies of a line are taken from its
    /// end, as modprobe loads them.
    pub(crate) fn order(&self, roots: &[usize]) -> std::result::Result<Vec<usize>, Fault> {
        const NEW: u8 = 0;
        const OPEN: u8 = 1;
        const DONE: u8 = 2;
        let mut state = vec![NEW; self.paths.len()];
        let mut order = Vec::new();
        for &root in roots {
            if state[root] == DONE {
                continue;
            }
            state[root] = OPEN;
            let mut stack = vec![(root, 0usize)];
            while let Some((node, k)) = stack.last_mut() {
                let deps = &self.deps[*node];
                if *k < deps.len() {
                    let d = deps[deps.len() - 1 - *k];
                    *k += 1;
                    match state[d] {
                        NEW => {
                            state[d] = OPEN;
                            stack.push((d, 0));
                        }
                        OPEN => return Err(Fault::Loop(self.paths[d].clone())),
                        _ => {}
                    }
                } else {
                    state[*node] = DONE;
                    order.push(*node);
                    stack.pop();
                }
            }
        }
        Ok(order)
    }
}
