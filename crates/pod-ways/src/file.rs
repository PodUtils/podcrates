//! The private ways.json of a client or node.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

use serde_json::{Deserializer, Value};

use crate::measure::Permission;
use crate::{Facts, Road, Ways};
use std::sync::Arc;

/// The smallest byte limit of a road that a file takes, beside 0, which turns the
/// road off. With the default settings it holds the handshake, the reserve of the
/// close and some bytes each way: with less, a session can carry nothing.
pub const LEAST_BYTES: u64 = 1024;

#[derive(Clone, Debug, Default)]
struct Limit {
    bytes: Option<u64>,
    greeting: Option<Duration>,
}

/// A validated file or a set of command line options. Road names are ids.
/// Server lists name kinds so a caller can build several roads of one kind.
#[derive(Debug, Default)]
pub struct Rules {
    order: Option<Vec<String>>,
    forbid: Option<Vec<String>>,
    rescue: Option<Vec<String>>,
    servers: BTreeMap<String, Vec<String>>,
    limits: BTreeMap<String, Limit>,
    public: Option<bool>,
}

impl Rules {
    /// Read a private file. A missing file is an error. Pass the full inventory.
    pub fn read(path: &Path, known: &[Facts]) -> Result<Self, String> {
        Self::parse(&pod_core::files::read_private(path)?, known).map_err(|why| format!("{}: {why}", path.display()))
    }

    /// Check each source on its own before applying overrides.
    pub fn parse(text: &str, known: &[Facts]) -> Result<Self, String> {
        let mut rules = Self::default();
        let mut input = Input { rest: text, line: 1 };
        let road = |name: &str| known.iter().any(|f| f.id == name);
        input.object("ways.json", |input, key| {
            match key {
                "order" | "forbid" | "rescue_only" => {
                    let names = input.list(key, |name| {
                        if !road(name) {
                            return Err("unknown road");
                        }
                        let has = |list: &Option<Vec<String>>| list.iter().flatten().any(|id| id == name);
                        if key == "forbid"
                            && (has(&rules.order) || has(&rules.rescue) || rules.limits.contains_key(name))
                            || key != "forbid" && has(&rules.forbid)
                        {
                            return Err("conflict with forbid");
                        }
                        Ok(())
                    })?;
                    match key {
                        "order" => rules.order = Some(names),
                        "forbid" => rules.forbid = Some(names),
                        _ => rules.rescue = Some(names),
                    }
                }
                "servers" => input.object(key, |input, kind| {
                    let path = format!("servers.{kind}");
                    if !known.iter().any(|f| f.kind == kind) {
                        return Err(input.error(&path, "unknown road kind"));
                    }
                    let servers = input.list(&path, |_| Ok(()))?;
                    rules.servers.insert(kind.to_owned(), servers);
                    Ok(())
                })?,
                "limits" => input.object(key, |input, id| {
                    let path = format!("limits.{id}");
                    if !road(id) {
                        return Err(input.error(&path, "unknown road"));
                    }
                    if rules.forbid.iter().flatten().any(|name| name == id) {
                        return Err(input.error(&path, "conflict with forbid"));
                    }
                    let mut limit = Limit::default();
                    input.object(&path, |input, field| {
                        let path = format!("{path}.{field}");
                        let value = input.value(&path)?;
                        let n = value.as_u64().ok_or_else(|| input.error(&path, "expected an unsigned integer"))?;
                        match field {
                            "bytes" if n == 0 || n >= LEAST_BYTES => limit.bytes = Some(n),
                            "bytes" => {
                                let least = format!("expected {LEAST_BYTES} bytes or more, or 0 to turn the road off");
                                return Err(input.error(&path, &least));
                            }
                            "greeting_ms" if n > 0 => limit.greeting = Some(Duration::from_millis(n)),
                            "greeting_ms" => return Err(input.error(&path, "expected a positive time")),
                            _ => return Err(input.error(&path, "unknown key")),
                        }
                        Ok(())
                    })?;
                    rules.limits.insert(id.to_owned(), limit);
                    Ok(())
                })?,
                "public" => {
                    rules.public =
                        Some(input.value(key)?.as_bool().ok_or_else(|| input.error(key, "expected a boolean"))?);
                }
                _ => return Err(input.error(key, "unknown key")),
            }
            Ok(())
        })?;
        input.space();
        if !input.rest.is_empty() {
            return Err(input.error("ways.json", "expected one object"));
        }
        Ok(rules)
    }

    /// Apply only the options present on the command line. An explicit
    /// choice cancels a file ban. A command line ban excludes a file choice.
    pub fn with_flags(mut self, flags: Self) -> Self {
        let chosen = flags.order.iter().chain(&flags.rescue).flatten().chain(flags.limits.keys());
        for id in chosen {
            if let Some(banned) = &mut self.forbid {
                banned.retain(|name| name != id);
            }
        }
        self.order = flags.order.or(self.order);
        self.forbid = flags.forbid.or(self.forbid);
        self.rescue = flags.rescue.or(self.rescue);
        self.public = flags.public.or(self.public);
        self.servers.extend(flags.servers);
        for (id, limit) in flags.limits {
            let base = self.limits.entry(id).or_default();
            base.bytes = limit.bytes.or(base.bytes);
            base.greeting = limit.greeting.or(base.greeting);
        }
        self
    }

    /// Whether third-party servers are allowed. The default is true.
    pub fn public(&self) -> bool {
        self.public.unwrap_or(true)
    }

    /// The user's own servers. Add third-party lists only when public is on.
    pub fn servers(&self, kind: &str) -> &[String] {
        self.servers.get(kind).map_or(&[], Vec::as_slice)
    }

    /// Pass this order to Ways::new so that equal-cost peers stay peers.
    pub fn order(&self) -> &[String] {
        self.order.as_deref().unwrap_or_default()
    }

    fn excluded(&self, road: &Facts) -> Option<Permission> {
        if self.forbid.iter().flatten().any(|id| id == &road.id) {
            Some(Permission::Forbidden)
        } else {
            (road.public && !self.public()).then_some(Permission::Off)
        }
    }

    /// Build roads from the configured facts. Return None for a disabled carrier.
    /// Excluded roads keep a place in the measurement report.
    pub fn ways(
        &self,
        inventory: &[Facts],
        mut build: impl FnMut(Facts) -> Option<Arc<dyn Road>>,
        events: Arc<dyn pod_core::Events>,
    ) -> Ways {
        let mut skipped: Vec<_> = inventory.iter().filter_map(|f| Some((f.clone(), self.excluded(f)?))).collect();
        let mut roads = Vec::new();
        for facts in self.facts(inventory) {
            if let Some(road) = build(facts.clone()) {
                roads.push(road);
            } else {
                skipped.push((facts, Permission::Off));
            }
        }
        let mut ways = Ways::new(roads, self.order(), events);
        ways.skipped = skipped;
        ways
    }

    /// The roads in race order, with the carrier's cost and link cap intact.
    pub fn facts(&self, roads: &[Facts]) -> Vec<Facts> {
        let mut result = Vec::new();
        for mut road in roads.iter().cloned() {
            if self.excluded(&road).is_some() {
                continue;
            }
            if let Some(rescue) = &self.rescue {
                road.rescue_only = rescue.contains(&road.id);
            }
            if let Some(limit) = self.limits.get(&road.id) {
                road.session_bytes = limit.bytes.or(road.session_bytes);
                road.greeting_limit = limit.greeting.or(road.greeting_limit);
            }
            result.push(road);
        }
        result.sort_by_key(|road| road.rank(self.order()));
        result
    }
}

// Keep the position of each member and reject duplicate keys before a
// JSON map can discard them. The JSON reader decodes each scalar.
struct Input<'a> {
    rest: &'a str,
    line: usize,
}

impl Input<'_> {
    fn error(&self, key: &str, why: &str) -> String {
        // The file can come from another place: its words must not move the cursor.
        pod_core::text::one_line(&format!("line {}, {key}: {why}", self.line))
    }

    fn space(&mut self) {
        let rest = self.rest.trim_start_matches([' ', '\n', '\t', '\r']);
        self.line += self.rest[..self.rest.len() - rest.len()].bytes().filter(|b| *b == b'\n').count();
        self.rest = rest;
    }

    fn take(&mut self, token: char) -> bool {
        self.space();
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn need(&mut self, token: char, key: &str) -> Result<(), String> {
        if self.take(token) { Ok(()) } else { Err(self.error(key, &format!("expected {token}"))) }
    }

    fn value(&mut self, key: &str) -> Result<Value, String> {
        self.space();
        let mut stream = Deserializer::from_str(self.rest).into_iter::<Value>();
        let value = stream.next().and_then(Result::ok).ok_or_else(|| self.error(key, "invalid JSON value"))?;
        self.rest = &self.rest[stream.byte_offset()..];
        Ok(value)
    }

    fn object(
        &mut self,
        key: &str,
        mut field: impl FnMut(&mut Self, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        self.need('{', key)?;
        let mut seen = BTreeSet::new();
        if self.take('}') {
            return Ok(());
        }
        loop {
            let value = self.value(key)?;
            let name = value.as_str().ok_or_else(|| self.error(key, "expected a key"))?;
            if !seen.insert(name.to_owned()) {
                return Err(self.error(name, "duplicate key"));
            }
            self.need(':', name)?;
            field(self, name)?;
            if self.take('}') {
                return Ok(());
            }
            self.need(',', key)?;
        }
    }

    fn list(&mut self, key: &str, check: impl Fn(&str) -> Result<(), &'static str>) -> Result<Vec<String>, String> {
        self.need('[', key)?;
        let mut names = Vec::new();
        if self.take(']') {
            return Ok(names);
        }
        loop {
            let Value::String(name) = self.value(key)? else {
                return Err(self.error(key, "expected a string"));
            };
            if name.trim().is_empty() || name.chars().any(char::is_control) || names.contains(&name) {
                return Err(self.error(key, "empty, invalid or repeated name"));
            }
            check(&name).map_err(|why| self.error(key, &format!("{name}: {why}")))?;
            names.push(name);
            if self.take(']') {
                return Ok(names);
            }
            self.need(',', key)?;
        }
    }
}
