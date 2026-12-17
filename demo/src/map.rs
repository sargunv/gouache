//! The map in a Web Worker of its own: a single-owner `mln_engine::Map` on an
//! `mln_engine::Context` that presents to the page's canvas (an
//! `OffscreenCanvas`), with the browser's WebGPU or, in the `webgl` build of
//! the module, its WebGL2. Its tile workers are in nested Web Workers, and the
//! page's input moves it through a gesture recognizer (`mln_engine::gestures`).
//!
//! Background fetches and local pool jobs run on this Web Worker's one thread
//! in the slices of `mln_engine::web::pump`, while map commands and frame
//! rendering execute directly on the worker thread. The page's animation
//! frames step gestures, drain map events, and render when the map has
//! something new to draw.

use std::sync::Arc;
use std::time::Duration;

use mln_engine::camera::{
    AnimationOptions, CameraOptions, CameraSettingsOptions, CameraUpdate, CameraUpdateMode,
    GesturePhase, LogicalExtent, PitchLimit,
};
use mln_engine::geo::ScreenCoordinate;
use mln_engine::gestures::{
    DragAction, GestureCamera, GestureRecognizer, Input, Modes, NextTick, PointerFlags, PointerKind,
};
use mln_engine::map::MapEvent;
use mln_engine::target::{DemandMode, FrameDisposition, Surface};
use mln_engine::{Context, ContextOptions, Map, MapOptions, MapTarget};
use mln_style::error::{Error, ErrorKind};
use mln_style::geo::LatLng;
use mln_style::size::Size;
use mln_style::time::Instant;
use wasm_bindgen::prelude::*;

use crate::js_error;

/// Hands this instance's fetches the responses its Web Worker fetched ahead
/// (web/map-worker.ts): `take(url)` returns a promise of the response
/// fetched for exactly `url`, once, or undefined
/// (`ContextOptions::fetch_preloads`).
#[wasm_bindgen]
pub fn set_preloads(take: js_sys::Function) {
    PRELOADS.with(|preloads| *preloads.borrow_mut() = Some(take));
}

thread_local! {
    /// What `set_preloads` set, for the contexts made after.
    static PRELOADS: std::cell::RefCell<Option<js_sys::Function>> = const { std::cell::RefCell::new(None) };
    /// The `wake` callback of this Web Worker's map (`WebMap::set_wake`).
    static ON_WAKE: std::cell::RefCell<Option<js_sys::Function>> = const { std::cell::RefCell::new(None) };
}

/// How far the demo lets the camera tilt, in degrees; gljs.ts tilts as far.
const MAX_PITCH: f64 = 85.0;

/// A continuous map in an `OffscreenCanvas`, in the Web Worker that runs it
/// (web/map-worker.ts).
#[wasm_bindgen]
pub struct WebMap {
    // Dropped first, before `_context`, so the map tears down its GPU target
    // while the shared context is still alive.
    gestures: GestureRecognizer<Map>,
    _context: Context,
    /// The map finished loading its style and resources.
    loaded: bool,
    /// The style's attributions and name, as `read_style_info` last read them.
    attributions: Vec<String>,
    style_name: String,
    /// Reference pair `(Instant::now(), now_ms)` from the latest `frame(now)`,
    /// used to map `Map::repaint_at()` onto `performance.now()`'s clock.
    clock_ref: Option<(Instant, f64)>,
    /// CSS pixels, and device pixels per CSS pixel.
    size: Size,
    pixel_ratio: f64,
    /// The pointers that went down on the map and haven't lifted.
    pointers: Vec<u32>,
    /// Whether a gesture reached a notch since `take_notch`.
    notched: bool,
}

#[wasm_bindgen]
impl WebMap {
    /// Starts an engine context and map at `width` x `height` CSS pixels, and
    /// attaches a surface target presenting to `canvas` (the page's canvas,
    /// transferred to this worker) with the build's backend: the browser's
    /// WebGPU, or WebGL2 in the `webgl` build. The tiles' workers run in the
    /// nested Web Workers that `mlnWebConfigureTileWorkers` set up.
    ///
    /// Rejects with an error named `NotSupportedError` when the browser's
    /// API can't draw the map.
    pub async fn create(
        canvas: web_sys::OffscreenCanvas,
        width: u32,
        height: u32,
        pixel_ratio: f64,
    ) -> Result<WebMap, JsValue> {
        let options = ContextOptions {
            fetch_preloads: PRELOADS.with(|preloads| preloads.borrow().clone()),
            ..ContextOptions::default()
        };
        let context = Context::with_registry(&options, crate::registry()).map_err(js_error)?;

        let size = Size::new(width.max(1), height.max(1));
        let options = MapOptions {
            size,
            scale_factor: pixel_ratio,
            ..Default::default()
        };
        let mut map = context.create_map(options).map_err(js_error)?;
        // Past the map's default of 60°, to look across terrain and buildings:
        // 0° at orbital zoom rising smoothly to 85° by street zoom.
        sent(map.set_camera_settings(&CameraSettingsOptions {
            max_pitch: Some(PitchLimit::default_with_max(MAX_PITCH)),
            ..Default::default()
        }));
        map.set_waker(Some(Arc::new(wake_host)));

        let surface = Surface::web_canvas(canvas.into(), None).map_err(js_error)?;
        map.set_target_async(MapTarget::Surface {
            size,
            surface,
            device: None,
        })
        .await
        .map_err(|error| not_supported(&error))?;

        Ok(WebMap {
            gestures: GestureRecognizer::new(map),
            _context: context,
            loaded: false,
            attributions: Vec::new(),
            style_name: String::new(),
            clock_ref: None,
            size,
            pixel_ratio,
            pointers: Vec::new(),
            notched: false,
        })
    }

    /// Loads a style from a URL.
    pub fn set_style_url(&mut self, url: &str) {
        self.loaded = false;
        self.gestures.camera_mut().set_style_url(url);
    }

    /// Moves the camera.
    pub fn jump_to(&mut self, latitude: f64, longitude: f64, zoom: f64, bearing: f64, pitch: f64) {
        let update = CameraUpdate {
            mode: CameraUpdateMode::Jump,
            camera: camera_options(latitude, longitude, zoom, bearing, pitch),
            animation: AnimationOptions::default(),
            phase: GesturePhase::None,
        };
        self.gestures.camera_mut().update_camera(&update);
    }

    /// The camera as `[latitude, longitude, zoom, bearing, pitch]`, in
    /// degrees but for the zoom.
    #[must_use]
    pub fn camera(&self) -> Vec<f64> {
        let camera = CameraOptions::from(self.gestures.camera().camera());
        let center = camera.center.unwrap_or_default();
        vec![
            center.latitude(),
            center.longitude(),
            camera.zoom.unwrap_or_default(),
            camera.bearing.unwrap_or_default(),
            camera.pitch.unwrap_or_default(),
        ]
    }

    /// Eases the bearing and pitch back to zero, as a step of the page's
    /// input.
    pub fn reset_north(&mut self) {
        let converter = self.gestures.camera().view_converter();
        let target_bearing = converter
            .bearing_for_heading_at(&converter.camera().center, 0.0)
            .unwrap_or(0.0);
        let update = CameraUpdate {
            mode: CameraUpdateMode::Ease,
            camera: CameraOptions {
                bearing: Some(target_bearing),
                pitch: Some(0.0),
                roll: Some(0.0),
                ..Default::default()
            },
            animation: AnimationOptions::new(Duration::from_millis(500)),
            phase: GesturePhase::None,
        };
        self.gestures.step_to(&update);
    }

    /// Reads the style's attributions and name for `attributions` and
    /// `style_name`.
    pub fn read_style_info(&mut self) {
        let core = self.gestures.camera();
        let style = core.style();
        self.attributions = style
            .sources()
            .iter()
            .filter_map(|source| {
                core.registry()
                    .source_attribution(source)
                    .filter(|a| !a.is_empty())
            })
            .collect();
        self.style_name = style.name().to_owned();
    }

    /// The attributions of the style's sources that have one, as HTML, as
    /// `read_style_info` last read them. A source that links a TileJSON has
    /// one once the TileJSON loads.
    #[must_use]
    pub fn attributions(&self) -> Vec<String> {
        self.attributions.clone()
    }

    /// The style's `name`, or an empty string, as `read_style_info` last
    /// read it.
    #[must_use]
    pub fn style_name(&self) -> String {
        self.style_name.clone()
    }

    /// Resizes the map and the canvas to `width` x `height` CSS pixels.
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), JsValue> {
        self.size = Size::new(width.max(1), height.max(1));
        self.resize_target()
    }

    /// Draws the map at `pixel_ratio` device pixels per CSS pixel from now
    /// on, as on a display of another density, keeping its tiles, and sizes
    /// the canvas for it.
    pub fn set_pixel_ratio(&mut self, pixel_ratio: f64) -> Result<(), JsValue> {
        self.pixel_ratio = pixel_ratio;
        self.resize_target()
    }

    /// One animation frame at `now` (milliseconds, the clock of the input
    /// methods' `time`): drains map events, ticks the gesture recognizer, and
    /// renders a frame if the map has something new to draw. Returns whether a
    /// frame was rendered.
    pub fn frame(&mut self, now: f64) -> Result<bool, JsValue> {
        self.clock_ref = Some((Instant::now(), now));
        self.process_map_events();
        self.gestures.tick(now);
        self.process_map_events();

        if !self.gestures.camera().has_pending_update() {
            return Ok(false);
        }
        let result = self
            .gestures
            .camera_mut()
            .render(DemandMode::IfChanged)
            .map_err(render_error)?;
        self.process_map_events();
        match result.disposition {
            FrameDisposition::Rendered => Ok(true),
            FrameDisposition::Failed => Err(js_error(Error::failed("the render target failed"))),
            FrameDisposition::TargetNotReady
            | FrameDisposition::NoUpdate
            | FrameDisposition::Superseded => Ok(false),
        }
    }

    /// When the page should next run [`frame`](Self::frame): `0` for its
    /// next animation frame, a time on `frame`'s clock for the next scheduled
    /// repaint or gesture tick, or undefined while the map waits only for what
    /// [`set_wake`](Self::set_wake)'s `wake` announces.
    #[must_use]
    pub fn next_frame(&self) -> Option<f64> {
        if self.gestures.camera().has_pending_update() {
            return Some(0.0);
        }
        let repaint = self.gestures.camera().repaint_at().map(|at| {
            let now = Instant::now();
            if at <= now {
                0.0
            } else if let Some((ref_instant, ref_now)) = self.clock_ref {
                ref_now + at.saturating_duration_since(ref_instant).as_secs_f64() * 1000.0
            } else {
                0.0
            }
        });
        let gesture = self.gestures.next_tick().map(|tick| match tick {
            NextTick::Frame => 0.0,
            NextTick::At(time) => time,
        });
        match (repaint, gesture) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Calls `wake()` when the map has new work for [`frame`](Self::frame)
    /// that [`next_frame`](Self::next_frame) didn't foresee: finished fetches,
    /// tile worker replies, or glyph loads.
    pub fn set_wake(&self, wake: js_sys::Function) {
        ON_WAKE.with(|slot| *slot.borrow_mut() = Some(wake));
    }

    /// A pointer went down on the canvas, at `x`, `y` CSS pixels from its
    /// top-left corner: `kind` is the DOM `pointerType` ("mouse", "touch" or
    /// "pen"), `button` the DOM `button` (0 primary, 1 middle, 2 secondary)
    /// and `modifiers` the bits of [`SHIFT`] and [`CTRL`]. `time` is in milliseconds
    /// on the clock `frame` gets. Returns whether the map used it.
    #[expect(
        clippy::too_many_arguments,
        reason = "JavaScript passes the DOM pointer event's fields positionally"
    )]
    pub fn pointer_down(
        &mut self,
        id: u32,
        kind: &str,
        button: i32,
        x: f64,
        y: f64,
        modifiers: u32,
        time: f64,
    ) -> bool {
        let kind = match kind {
            "touch" => PointerKind::Touch,
            "pen" => PointerKind::Pen,
            _ => PointerKind::Mouse,
        };
        // The secondary button rotates and tilts; the middle one means
        // nothing to the map.
        let drag_action = match button {
            0 => DragAction::Pan,
            2 => DragAction::Rotate,
            _ => return false,
        };
        self.gesture(Input::Modes(key_modes(modifiers)), time);
        self.pointers.push(id);
        self.gesture(
            Input::PointerDown {
                id,
                kind,
                position: ScreenCoordinate::new(x, y),
                drag_action,
                flags: PointerFlags::for_kind(kind),
            },
            time,
        )
    }

    /// A pointer moved (see `pointer_down`).
    pub fn pointer_move(&mut self, id: u32, x: f64, y: f64, time: f64) -> bool {
        self.gesture(
            Input::PointerMove {
                id,
                position: ScreenCoordinate::new(x, y),
            },
            time,
        )
    }

    /// A pointer went up (see `pointer_down`).
    pub fn pointer_up(&mut self, id: u32, x: f64, y: f64, time: f64) -> bool {
        self.pointers.retain(|&p| p != id);
        self.gesture(
            Input::PointerUp {
                id,
                position: ScreenCoordinate::new(x, y),
            },
            time,
        )
    }

    /// The browser took a pointer away (`pointercancel`).
    pub fn pointer_cancel(&mut self, id: u32, time: f64) -> bool {
        self.pointers.retain(|&p| p != id);
        self.gesture(Input::PointerCancel { id }, time)
    }

    /// A DOM `wheel` event, as the page classifies it (web/wheel.ts): at
    /// (`x`, `y`), `amount` detents of a mouse wheel when `kind` is
    /// [`WHEEL_NOTCHES`], a third of a level each and eased, or `amount`
    /// pixels of continuous scrolling when it is [`WHEEL_PIXELS`], 1/300
    /// level each; positive scrolls down, zooming out. With Ctrl, which
    /// browsers add to a trackpad pinch, pixels zoom 1/100 level each.
    pub fn wheel(
        &mut self,
        x: f64,
        y: f64,
        kind: u32,
        amount: f64,
        modifiers: u32,
        time: f64,
    ) -> bool {
        debug_assert!(
            kind == WHEEL_NOTCHES || kind == WHEEL_PIXELS,
            "wheel kind {kind}"
        );
        let (discrete, mut zoom) = match kind {
            WHEEL_NOTCHES => (true, -amount / 3.0),
            _ if modifiers & CTRL != 0 => (false, -amount / 100.0),
            _ => (false, -amount / 300.0),
        };
        if kind == WHEEL_PIXELS && modifiers & CTRL == 0 {
            let (min, max) = self.gestures.camera().zoom_headroom();
            zoom = zoom.clamp(min.min(0.0), max.max(0.0));
            if zoom == 0.0 {
                return true;
            }
        }
        let anchor = Some(ScreenCoordinate::new(x, y));
        let pan = ScreenCoordinate::default();
        self.gesture(
            Input::Delta {
                anchor,
                discrete,
                pan,
                zoom,
                bearing: 0.0,
                pitch: 0.0,
            },
            time,
        )
    }

    /// A DOM `keydown`, by its `key`, each repeating while held: the arrows
    /// pan 100 px (Shift: turn 15° and tilt 10°), `+`/`=` and `-`/`_` zoom a
    /// level (Shift: two), and Escape drops a drag; the map ignores the
    /// others and returns false.
    pub fn key(&mut self, key: &str, modifiers: u32, time: f64) -> bool {
        self.gesture(Input::Modes(key_modes(modifiers)), time);
        let shift = modifiers & SHIFT != 0;
        let levels = if shift { 2.0 } else { 1.0 };
        let (pan, zoom, bearing, pitch) = match (key, shift) {
            ("Escape", _) => return self.cancel_pointers(time),
            ("+" | "=", _) => ((0.0, 0.0), levels, 0.0, 0.0),
            ("-" | "_", _) => ((0.0, 0.0), -levels, 0.0, 0.0),
            ("ArrowLeft", true) => ((0.0, 0.0), 0.0, -15.0, 0.0),
            ("ArrowRight", true) => ((0.0, 0.0), 0.0, 15.0, 0.0),
            ("ArrowUp", true) => ((0.0, 0.0), 0.0, 0.0, 10.0),
            ("ArrowDown", true) => ((0.0, 0.0), 0.0, 0.0, -10.0),
            ("ArrowLeft", false) => ((100.0, 0.0), 0.0, 0.0, 0.0),
            ("ArrowRight", false) => ((-100.0, 0.0), 0.0, 0.0, 0.0),
            ("ArrowUp", false) => ((0.0, 100.0), 0.0, 0.0, 0.0),
            ("ArrowDown", false) => ((0.0, -100.0), 0.0, 0.0, 0.0),
            _ => return false,
        };
        let pan = ScreenCoordinate::new(pan.0, pan.1);
        self.gesture(
            Input::Delta {
                anchor: None,
                discrete: true,
                pan,
                zoom,
                bearing,
                pitch,
            },
            time,
        )
    }

    /// A modifier key went down or up: `modifiers` are the bits held now.
    pub fn modifiers(&mut self, modifiers: u32, time: f64) -> bool {
        self.gesture(Input::Modes(key_modes(modifiers)), time)
    }

    /// Whether a gesture reached a notch since the last call, for the page
    /// to play a haptic.
    pub fn take_notch(&mut self) -> bool {
        std::mem::take(&mut self.notched)
    }

    /// The canvas lost focus: its pointers and keys end here.
    pub fn blur(&mut self, time: f64) -> bool {
        self.gesture(Input::Modes(Modes::default()), time);
        self.cancel_pointers(time)
    }

    /// The box a box-zoom drag zooms to while it is drawn, as `[x0, y0, x1,
    /// y1]` in CSS pixels, for the page to show; otherwise undefined.
    #[must_use]
    pub fn box_zoom(&self) -> Option<Vec<f64>> {
        self.gestures
            .box_zoom()
            .map(|[a, b]| vec![a.x, a.y, b.x, b.y])
    }

    /// Whether the style loaded and every tile and resource the map needs is
    /// loaded and drawn.
    #[must_use]
    pub fn is_fully_loaded(&mut self) -> bool {
        self.process_map_events();
        self.loaded && self.gestures.camera().snapshot().fully_loaded
    }
}

impl Drop for WebMap {
    fn drop(&mut self) {
        let _ = ON_WAKE.try_with(|slot| *slot.borrow_mut() = None);
    }
}

/// `WebMap::wheel`'s `kind`, as web/protocol.ts's `WHEEL_PIXELS` and
/// `WHEEL_NOTCHES` send it.
const WHEEL_PIXELS: u32 = 0;
const WHEEL_NOTCHES: u32 = 1;

/// The input methods' `modifiers` bits: Shift 1, Ctrl 2, Alt 4, Meta 8.
const SHIFT: u32 = 1;
const CTRL: u32 = 2;

/// What held keys do: Ctrl rotates and tilts on a drag, and Shift zooms to a
/// box on a drag and out on a double click.
fn key_modes(modifiers: u32) -> Modes {
    let shift = modifiers & SHIFT != 0;
    Modes {
        rotate: modifiers & CTRL != 0,
        box_zoom: shift,
        zoom_out: shift,
    }
}

fn camera_options(
    latitude: f64,
    longitude: f64,
    zoom: f64,
    bearing: f64,
    pitch: f64,
) -> CameraOptions {
    CameraOptions {
        center: LatLng::new(latitude, longitude).ok(),
        zoom: Some(zoom),
        bearing: Some(bearing),
        pitch: Some(pitch),
        ..Default::default()
    }
}

fn wake_host() {
    let wake = ON_WAKE
        .try_with(|slot| slot.try_borrow().ok()?.clone())
        .ok()
        .flatten();
    if let Some(wake) = wake {
        let _ = wake.call0(&JsValue::NULL);
    }
}

fn sent<T>(result: Result<T, Error>) -> Option<T> {
    result.map_err(|error| log_refused(&error)).ok()
}

fn log_refused(error: &Error) {
    tracing::error!(%error, "the map refused a command");
}

fn named_error(name: &str, message: &impl std::fmt::Display) -> JsValue {
    let error = js_sys::Error::new(&message.to_string());
    error.set_name(name);
    error.into()
}

fn not_supported(reason: &impl std::fmt::Display) -> JsValue {
    named_error(
        "NotSupportedError",
        &format!("the map can't draw: {reason}"),
    )
}

fn render_error(error: Error) -> JsValue {
    match error.kind {
        ErrorKind::TargetLost => named_error("DeviceLostError", &error),
        _ => js_error(error),
    }
}

impl WebMap {
    fn process_map_events(&mut self) {
        let events = self.gestures.camera_mut().drain_events();
        let _ = self.gestures.camera_mut().drain_command_ends();
        for event in events {
            match event {
                MapEvent::LoadingFinished => self.loaded = true,
                MapEvent::CameraNotch(_) => self.notched = true,
                MapEvent::LoadingFailed(error) => {
                    web_sys::console::error_1(&JsValue::from_str(&format!(
                        "map failed to load: {error:?}"
                    )));
                }
                _ => {}
            }
        }
    }

    fn gesture(&mut self, input: Input, time: f64) -> bool {
        let used = self.gestures.handle(input, time);
        let _ = self.gestures.take_events();
        used
    }

    /// Cancels every pointer down on the map; returns whether there was one.
    fn cancel_pointers(&mut self, time: f64) -> bool {
        let pointers = std::mem::take(&mut self.pointers);
        for &id in &pointers {
            self.gesture(Input::PointerCancel { id }, time);
        }
        !pointers.is_empty()
    }

    /// Sizes the map and canvas to the map's size and pixel ratio.
    fn resize_target(&mut self) -> Result<(), JsValue> {
        let extent = LogicalExtent {
            size: self.size,
            scale_factor: self.pixel_ratio,
        };
        self.gestures.camera_mut().resize(extent).map_err(js_error)
    }
}
