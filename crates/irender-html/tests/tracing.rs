//! The `tracing` feature's spans.
#![cfg(feature = "tracing")]

mod support;

use irender_core::Format;
use irender_html::Engine;
use serde_json::{Value as Json, json};
use std::sync::{Arc, Mutex};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber, field::Visit};

fn render(engine: &Engine, doc: Json, data: Json) -> irender_html::Page {
    let ir = engine.load(&doc.to_string(), Format::Json).unwrap_or_else(|d| panic!("{d}"));
    engine.render(&ir, &data).unwrap()
}

/// Records each span's name and `kind` field.
#[derive(Default, Clone)]
struct Spans(Arc<Mutex<Vec<(String, String)>>>);

struct Kind(String);
impl Visit for Kind {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        if field.name() == "kind" {
            self.0 = format!("{value:?}");
        }
    }
}

impl Subscriber for Spans {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, span: &Attributes<'_>) -> Id {
        let mut kind = Kind(String::new());
        span.record(&mut kind);
        let mut spans = self.0.lock().unwrap();
        spans.push((span.metadata().name().to_string(), kind.0));
        Id::from_u64(spans.len() as u64)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, _: &Event<'_>) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

// One test, so no other test's render meets the spans while a subscriber is set: a
// scoped subscriber and the callsites' cached interest race across test threads.
#[test]
fn spans() {
    loading_and_each_node_have_spans();
    #[cfg(feature = "parallel")]
    parallel_lists_keep_their_node_spans();
}

fn loading_and_each_node_have_spans() {
    let spans = Spans::default();
    tracing::subscriber::with_default(spans.clone(), || {
        render(
            &Engine::new(),
            json!({ "version": 1, "root": { "type": "stack", "children": [{ "type": "text", "props": { "value": "Hi" } }] } }),
            json!({}),
        );
    });
    let spans = spans.0.lock().unwrap();
    let names: Vec<&str> = spans.iter().map(|(n, _)| n.as_str()).collect();
    for name in ["irender.parse", "irender.resolve", "irender.resolve.theme", "irender.resolve.tree", "irender.render", "irender.render.tree"] {
        assert!(names.contains(&name), "{name} in {names:?}");
    }
    let nodes: Vec<&str> = spans.iter().filter(|(n, _)| n == "irender.render.node").map(|(_, k)| k.as_str()).collect();
    assert_eq!(nodes, ["stack", "text"]);
}

#[cfg(feature = "parallel")]
fn parallel_lists_keep_their_node_spans() {
    let (src, data) = support::table(200);
    let engine = Engine { parallel_min_items: Some(1), stats: true, ..Engine::new() };
    let ir = engine.load(&src, Format::Json).unwrap_or_else(|d| panic!("{d}"));
    let spans = Spans::default();
    let page = tracing::subscriber::with_default(spans.clone(), || engine.render(&ir, &data).unwrap());
    let spans = spans.0.lock().unwrap();
    let nodes = spans.iter().filter(|(n, _)| n == "irender.render.node").count() as u64;
    assert_eq!(nodes, page.stats.unwrap().nodes_rendered);
    assert!(spans.iter().any(|(n, _)| n == "irender.render.chunk"));
}
