//! ions in a page's `<canvas>`, drawn with WebGPU where the browser has it and WebGL 2 elsewhere.
//! The canvas is drawn at the screen's pixel density, sized by its CSS box. The cursor and clicks
//! anywhere on the page reach the particles, so the canvas can sit behind the page's content.

#![cfg(target_arch = "wasm32")]

use std::cell::RefCell;
use std::rc::Rc;

use ions::{Config, Shape, TICK_MS};
use ions_gpu::Painter;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;
use web_sys::{EventTarget, HtmlCanvasElement, MouseEvent, ResizeObserver};

#[wasm_bindgen(typescript_custom_section)]
const CONFIG: &str = r##"
/** What a page sets. Leave a field out for its default. */
export interface IonsConfig {
    /** The background: a CSS colour as #rgb, #rrggbb, rgb() or rgba(), as getComputedStyle gives. Default "#000". */
    background?: string;
    /** Past positions drawn behind each particle. Default 30. */
    trailLength?: number;
    /** The farthest a line between two particles reaches, in CSS pixels. Default 200. */
    connectionReach?: number;
    /** The cursor's charge: it pushes particles of its charge away and pulls the others in. Default 1. */
    cursorCharge?: -1 | 0 | 1;
    /** The circle around the cursor no particle enters, in CSS pixels. Default 50. */
    cursorRadius?: number;
}
"##;

struct State {
    ions: ions::Ionosphere,
    painter: Painter,
    canvas: HtmlCanvasElement,
    shapes: Vec<Shape>,
    /// Device pixels per CSS pixel.
    scale: f32,
    /// The frame asked for, while running.
    frame: Option<i32>,
    /// When the last frame was drawn (ms), to step by the time since.
    last: Option<f64>,
}

impl State {
    /// Matches the canvas's pixels to its CSS box at the screen's density.
    fn fit(&mut self) {
        let scale = web_sys::window().map_or(1.0, |w| w.device_pixel_ratio()) as f32;
        let rect = self.canvas.get_bounding_client_rect();
        let css = [rect.width() as f32, rect.height() as f32];
        let pixels = css.map(|c| (c * scale).round().max(1.0) as u32);
        self.canvas.set_width(pixels[0]);
        self.canvas.set_height(pixels[1]);
        self.scale = scale;
        self.painter.resize(pixels);
        self.ions.resize(css);
    }

    fn draw(&mut self, now: f64) {
        let ticks = self.last.map_or(0.0, |last| (now - last) / TICK_MS) as f32;
        self.last = Some(now);
        self.ions.step(ticks);
        self.ions.draw(&mut self.shapes);
        self.painter.paint(&self.shapes, self.ions.background(), self.scale);
    }

    /// Where [event] is on the canvas, in CSS pixels.
    fn at(&self, event: &MouseEvent) -> [f32; 2] {
        let rect = self.canvas.get_bounding_client_rect();
        [(f64::from(event.client_x()) - rect.left()) as f32, (f64::from(event.client_y()) - rect.top()) as f32]
    }
}

type Callback<T> = Closure<dyn FnMut(T)>;
type Handler = Box<dyn Fn(&mut State, MouseEvent)>;

/// A running ionosphere on a canvas, from [create_ionosphere].
#[wasm_bindgen]
pub struct Ionosphere {
    state: Rc<RefCell<State>>,
    /// The frame callback, which asks for the next frame itself.
    tick: Rc<RefCell<Option<Callback<f64>>>>,
    listeners: Vec<(EventTarget, &'static str, Callback<MouseEvent>)>,
    resizes: ResizeObserver,
    _on_resize: Callback<JsValue>,
}

/// Draws an ionosphere on the canvas with the id [canvas_id]: call `start()` to set it going.
#[wasm_bindgen(js_name = createIonosphere)]
pub async fn create_ionosphere(
    #[wasm_bindgen(js_name = canvasId)] canvas_id: String,
    #[wasm_bindgen(unchecked_param_type = "IonsConfig")] config: JsValue,
) -> Result<Ionosphere, JsError> {
    let window = web_sys::window().ok_or_else(|| JsError::new("not in a page"))?;
    let document = window.document().ok_or_else(|| JsError::new("not in a page"))?;
    let canvas: HtmlCanvasElement = document
        .get_element_by_id(&canvas_id)
        .ok_or_else(|| JsError::new(&format!("no element with the id {canvas_id}")))?
        .dyn_into()
        .map_err(|_| JsError::new(&format!("#{canvas_id} isn't a canvas")))?;
    let config = merged(&Config::default(), &config)?;

    let descriptor = wgpu::InstanceDescriptor {
        backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    };
    let instance = wgpu::util::new_instance_with_webgpu_detection(descriptor).await;
    let surface = instance.create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone())).map_err(|e| JsError::new(&e.to_string()))?;
    let painter = Painter::new(&instance, surface, [canvas.width(), canvas.height()]).await.map_err(|e| JsError::new(&e))?;
    let seed = (js_sys::Math::random() * 2f64.powi(53)) as u64;
    let ions = ions::Ionosphere::new(config, [1.0, 1.0], seed);
    let state = Rc::new(RefCell::new(State { ions, painter, canvas: canvas.clone(), shapes: Vec::new(), scale: 1.0, frame: None, last: None }));
    state.borrow_mut().fit();

    let on_resize: Callback<JsValue> = {
        let state = state.clone();
        Closure::new(move |_| state.borrow_mut().fit())
    };
    let resizes = ResizeObserver::new(on_resize.as_ref().unchecked_ref()).map_err(|_| JsError::new("no ResizeObserver"))?;
    resizes.observe(&canvas);

    let mut listeners = Vec::new();
    let mut listen = |target: &EventTarget, event: &'static str, f: Handler| {
        let state = state.clone();
        let callback: Callback<MouseEvent> = Closure::new(move |e| f(&mut state.borrow_mut(), e));
        let _ = target.add_event_listener_with_callback(event, callback.as_ref().unchecked_ref());
        listeners.push((target.clone(), event, callback));
    };
    listen(&window, "mousemove", Box::new(|s, e| s.ions.set_pointer(Some(s.at(&e)))));
    listen(&document, "mouseleave", Box::new(|s, _| s.ions.set_pointer(None)));
    listen(&window, "click", Box::new(|s, e| s.ions.burst(s.at(&e))));

    let tick: Rc<RefCell<Option<Callback<f64>>>> = Rc::default();
    *tick.borrow_mut() = Some({
        let (state, tick) = (state.clone(), tick.clone());
        Closure::new(move |now| {
            let mut s = state.borrow_mut();
            s.draw(now);
            s.frame = tick.borrow().as_ref().and_then(request_frame);
        })
    });
    Ok(Ionosphere { state, tick, listeners, resizes, _on_resize: on_resize })
}

#[wasm_bindgen]
impl Ionosphere {
    pub fn start(&self) {
        let mut s = self.state.borrow_mut();
        if s.frame.is_none() {
            // Picks up from now, not from when it stopped.
            s.last = None;
            s.frame = self.tick.borrow().as_ref().and_then(request_frame);
        }
    }

    pub fn stop(&self) {
        if let (Some(frame), Some(window)) = (self.state.borrow_mut().frame.take(), web_sys::window()) {
            let _ = window.cancel_animation_frame(frame);
        }
    }

    /// Changes the fields [config] has; the rest stay as they are.
    #[wasm_bindgen(js_name = updateConfig)]
    pub fn update_config(&self, #[wasm_bindgen(unchecked_param_type = "IonsConfig")] config: JsValue) -> Result<(), JsError> {
        let mut s = self.state.borrow_mut();
        let config = merged(s.ions.config(), &config)?;
        s.ions.set_config(config);
        Ok(())
    }

    /// Stops, clears the canvas and lets go of it, the page's events and the GPU.
    pub fn destroy(self) {
        self.stop();
        for (target, event, callback) in &self.listeners {
            let _ = target.remove_event_listener_with_callback(event, callback.as_ref().unchecked_ref());
        }
        self.resizes.disconnect();
        // The frame callback holds itself; letting it go ends the cycle.
        self.tick.borrow_mut().take();
        let mut s = self.state.borrow_mut();
        let scale = s.scale;
        s.painter.paint(&[], ions::Rgba([0.0; 4]), scale);
    }
}

fn request_frame(callback: &Callback<f64>) -> Option<i32> {
    web_sys::window()?.request_animation_frame(callback.as_ref().unchecked_ref()).ok()
}

/// [config] with the fields [update] (a JS object, or nothing) sets.
fn merged(config: &Config, update: &JsValue) -> Result<Config, JsError> {
    if update.is_undefined() || update.is_null() {
        return Ok(config.clone());
    }
    let serializer = serde_wasm_bindgen::Serializer::json_compatible();
    let current = serde::Serialize::serialize(config, &serializer).map_err(|e| JsError::new(&e.to_string()))?;
    let update: &js_sys::Object = update.dyn_ref().ok_or_else(|| JsError::new("the config isn't an object"))?;
    let combined = js_sys::Object::assign(current.unchecked_ref(), update);
    serde_wasm_bindgen::from_value(combined.into()).map_err(|e| JsError::new(&format!("bad config: {e}")))
}
