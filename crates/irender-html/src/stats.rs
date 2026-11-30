//! What a render did: the tree as rendered (after `each` and `if` against the data)
//! and what the page's bytes are made of. Collected only when [`Engine::stats`]
//! (crate::Engine) is on.

use indexmap::IndexMap;
use std::time::{Duration, Instant};

/// Counts for one render, in [`Page::stats`](crate::Page).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderStats {
    /// Nodes rendered, with lists and conditions expanded against the data. A list the
    /// browser rebuilds counts its item template once.
    pub nodes_rendered: u64,
    /// The deepest node, the root being 1.
    pub max_depth: u64,
    /// Each component kind, in the order first rendered. See
    /// [`RenderStats::kinds_by_bytes`] for the heaviest first.
    pub by_kind: IndexMap<String, KindStats>,
    /// The page's parts, as [`Page::fragment`](crate::Page::fragment) writes them:
    /// the root's markup, the `<style>`s, the scripts (the runtime included when the
    /// page needs it) and the state and labels JSON.
    pub markup_bytes: u64,
    pub css_bytes: u64,
    pub script_bytes: u64,
    pub state_bytes: u64,
    /// The files the page links instead, with [`Engine::assets`](crate::Engine): a
    /// browser reads them once for every page.
    pub linked_bytes: u64,
    /// The whole render, as [`Engine::render`](crate::Engine::render) took it. Zero on
    /// `wasm32-unknown-unknown`, which has no clock.
    pub time: Duration,
}

/// One component kind's share of a render.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct KindStats {
    /// How many nodes of this kind were rendered.
    pub count: u64,
    /// Markup the kind wrote itself, leaving out its children's. Every kind's `bytes`
    /// add up to [`RenderStats::markup_bytes`].
    pub bytes: u64,
    /// Markup with its children's. A kind inside one of its own kind (a `stack` in a
    /// `stack`) counts the inner one's twice.
    pub total_bytes: u64,
    /// Time spent in the kind itself, leaving out its children. With the `parallel`
    /// feature, a large list's items add up their time on every thread.
    pub time: Duration,
    /// Time with its children's, counted twice when nested in its own kind like
    /// `total_bytes`.
    pub total_time: Duration,
}

impl RenderStats {
    /// The kinds, those that wrote the most markup themselves first.
    pub fn kinds_by_bytes(&self) -> Vec<(&str, &KindStats)> {
        let mut kinds: Vec<_> = self.by_kind.iter().map(|(k, s)| (k.as_str(), s)).collect();
        kinds.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes).then(a.0.cmp(b.0)));
        kinds
    }

    /// The kinds, those that took the longest themselves first.
    pub fn kinds_by_time(&self) -> Vec<(&str, &KindStats)> {
        let mut kinds: Vec<_> = self.by_kind.iter().map(|(k, s)| (k.as_str(), s)).collect();
        kinds.sort_by(|a, b| b.1.time.cmp(&a.1.time).then(a.0.cmp(b.0)));
        kinds
    }
}

/// The clock, where there is one: `Instant::now` panics on `wasm32-unknown-unknown`.
pub(crate) fn now() -> Option<Instant> {
    if cfg!(all(target_arch = "wasm32", target_os = "unknown")) { None } else { Some(Instant::now()) }
}

fn since(start: Option<Instant>) -> Duration {
    start.map(|s| s.elapsed()).unwrap_or_default()
}

/// A node being rendered.
struct Frame {
    out_len: usize,
    start: Option<Instant>,
    /// What its children wrote and took, with their own children.
    child_bytes: usize,
    child_time: Duration,
}

/// Collects [`RenderStats`] as a render goes.
pub(crate) struct Collector {
    pub(crate) stats: RenderStats,
    frames: Vec<Frame>,
    /// How deep the render already was where this collector starts (a parallel
    /// list's chunk).
    base_depth: usize,
}

impl Collector {
    pub(crate) fn new(base_depth: usize) -> Self {
        Self { stats: RenderStats::default(), frames: Vec::new(), base_depth }
    }

    /// How deep the render is.
    pub(crate) fn depth(&self) -> usize {
        self.base_depth + self.frames.len()
    }

    pub(crate) fn enter(&mut self, out_len: usize) {
        self.frames.push(Frame { out_len, start: now(), child_bytes: 0, child_time: Duration::ZERO });
        self.stats.nodes_rendered += 1;
        self.stats.max_depth = self.stats.max_depth.max(self.depth() as u64);
    }

    pub(crate) fn exit(&mut self, kind: &str, out_len: usize) {
        let Some(frame) = self.frames.pop() else { return };
        let total_bytes = out_len.saturating_sub(frame.out_len);
        let total_time = since(frame.start);
        self.child_done(total_bytes, total_time);
        let s = match self.stats.by_kind.get_mut(kind) {
            Some(s) => s,
            None => self.stats.by_kind.entry(kind.to_string()).or_default(),
        };
        s.count += 1;
        s.bytes += total_bytes.saturating_sub(frame.child_bytes) as u64;
        s.total_bytes += total_bytes as u64;
        s.time += total_time.saturating_sub(frame.child_time);
        s.total_time += total_time;
    }

    /// Tells the node being rendered that one of its children wrote `bytes` in `time`.
    fn child_done(&mut self, bytes: usize, time: Duration) {
        if let Some(parent) = self.frames.last_mut() {
            parent.child_bytes += bytes;
            parent.child_time += time;
        }
    }

    /// Adds a parallel list chunk's counts: its nodes are children of the node being
    /// rendered here, which wrote their `bytes` and waited `time` for them.
    #[cfg_attr(not(feature = "parallel"), allow(dead_code))]
    pub(crate) fn merge(&mut self, chunk: RenderStats, bytes: usize, time: Duration) {
        self.child_done(bytes, time);
        self.stats.nodes_rendered += chunk.nodes_rendered;
        self.stats.max_depth = self.stats.max_depth.max(chunk.max_depth);
        for (kind, k) in chunk.by_kind {
            let s = self.stats.by_kind.entry(kind).or_default();
            s.count += k.count;
            s.bytes += k.bytes;
            s.total_bytes += k.total_bytes;
            s.time += k.time;
            s.total_time += k.total_time;
        }
    }
}
