//! The demo page's map, built for wasm32-unknown-unknown (no atomics) and
//! driven from JavaScript through wasm-bindgen. The page loads one wasm
//! module, and Web Workers instantiate it, each instance with its own memory:
//!
//! - In the map's Web Worker, `WebMap` (map.rs): an engine context and map
//!   (`mln_engine`) that presents to the page's canvas, an `OffscreenCanvas`,
//!   with the browser's WebGPU, or its WebGL2 in the `webgl` build.
//! - In each tile worker's Web Worker, `serve_tile_worker`: the tiles' jobs
//!   (layouts, and raster and raster-dem image decodes), multiplexed over
//!   `Worker.postMessage`. Both sides make their registry with `registry`.
//!
//! The page's thread runs no wasm: it only starts the map's Web Worker and
//! forwards input to it. An instance has no threads, so background work runs
//! in the slices of `mln_engine::web::pump` when its Web Worker's event loop
//! runs them.

#![cfg(target_arch = "wasm32")]

mod map;

use std::sync::Arc;

pub use map::{WebMap, set_preloads};
use mln_builtins::register_builtins;
use mln_engine::{Registry, RegistryBuilder};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record as SpanRecord};
use tracing::{Event, Level, Metadata, Subscriber};
use tracing_log::NormalizeEvent as _;
use wasm_bindgen::prelude::*;

/// Runs when an instance starts, in each Web Worker, before any map exists.
#[wasm_bindgen(start)]
fn start() {
    // The Web Worker's script reads a panic's message from `mlnPanic`.
    mln_engine::web::set_panic_hook();
    if tracing::subscriber::set_global_default(ConsoleLog).is_ok() {
        let _ = tracing_log::LogTracer::init_with_filter(tracing_log::log::LevelFilter::Info);
    }
}

/// The registrations of the map's context and of the tile workers, which must
/// agree.
fn registry() -> Arc<Registry> {
    let mut builder = RegistryBuilder::new();
    register_builtins(&mut builder).expect("the built-ins register into no registrations");
    builder.build()
}

/// Runs tile workers for multiplexed map `session`, until it disconnects.
/// web/tile-worker.ts calls it for each session that the map's Web Worker
/// opens.
#[wasm_bindgen(js_name = mlnWebServeTileWorker)]
pub fn serve_tile_worker(session: u32, data_cache_bytes: Option<u32>) {
    mln_engine::web::tile_worker::serve_with_cache_bytes(
        session,
        registry(),
        None,
        data_cache_bytes,
    );
}

/// The library's events, and wgpu's `log` records, go to the console.
struct ConsoleLog;

impl Subscriber for ConsoleLog {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        *metadata.level() <= Level::INFO
    }

    fn event(&self, event: &Event<'_>) {
        let normalized = event.normalized_metadata();
        let metadata = normalized.as_ref().unwrap_or_else(|| event.metadata());
        let mut message = Message(String::new());
        event.record(&mut message);
        let line = JsValue::from_str(&format!("[{}] {}", metadata.target(), message.0));
        match *metadata.level() {
            Level::ERROR => web_sys::console::error_1(&line),
            Level::WARN => web_sys::console::warn_1(&line),
            _ => web_sys::console::log_1(&line),
        }
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &SpanRecord<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        if field.name() == "message" {
            use std::fmt::Write as _;
            let _ = write!(self.0, "{value:?}");
        } else {
            use std::fmt::Write as _;
            let _ = write!(self.0, "{}={value:?}", field.name());
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if !self.0.is_empty() {
            self.0.push(' ');
        }
        if field.name() == "message" {
            self.0.push_str(value);
        } else {
            use std::fmt::Write as _;
            let _ = write!(self.0, "{}={value}", field.name());
        }
    }
}

fn js_error(message: impl std::fmt::Display) -> JsValue {
    js_sys::Error::new(&message.to_string()).into()
}
