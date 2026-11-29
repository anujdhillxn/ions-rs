//! ions behind GNOME's lock screen, run by xsecurelock as its saver: xsecurelock owns the lock and
//! the password, and hands this the window to draw in ($XSCREENSAVER_WINDOW). Run by hand, it opens a
//! window of its own instead, where the cursor and clicks play with the particles.

use std::num::NonZeroU32;
use std::ptr::NonNull;
use std::time::Instant;

use ions::{Config, Ionosphere, TICK_MS};
use ions_gpu::Painter;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle, XcbDisplayHandle, XcbWindowHandle};
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt, CreateWindowAux, EventMask, PropMode, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;
use x11rb::xcb_ffi::XCBConnection;

fn main() {
    if let Err(e) = run() {
        eprintln!("ions-saver: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let (x, screen) = XCBConnection::connect(None)?;
    let (window, own) = match std::env::var("XSCREENSAVER_WINDOW") {
        Ok(id) => (parse_window(&id).ok_or_else(|| format!("XSCREENSAVER_WINDOW isn't a window: {id}"))?, false),
        Err(_) => (open_window(&x, screen)?, true),
    };
    // Its size changes; and, in a window of its own, the cursor plays with the particles.
    let mut events = EventMask::STRUCTURE_NOTIFY;
    if own {
        events |= EventMask::POINTER_MOTION | EventMask::BUTTON_PRESS | EventMask::LEAVE_WINDOW;
    }
    x.change_window_attributes(window, &ChangeWindowAttributesAux::new().event_mask(events))?;
    let geometry = x.get_geometry(window)?.reply()?;
    let mut size = [u32::from(geometry.width), u32::from(geometry.height)];

    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let target = wgpu::SurfaceTargetUnsafe::RawHandle {
        raw_display_handle: Some(RawDisplayHandle::Xcb(XcbDisplayHandle::new(
            NonNull::new(x.get_raw_xcb_connection()),
            screen as i32,
        ))),
        raw_window_handle: RawWindowHandle::Xcb(XcbWindowHandle::new(NonZeroU32::new(window).ok_or("window 0")?)),
    };
    // SAFETY: the connection and window outlive the surface: both last until the process exits.
    let surface = unsafe { instance.create_surface_unsafe(target)? };
    let mut painter = pollster::block_on(Painter::new(&instance, surface, size))?;

    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos() as u64;
    let mut ions = Ionosphere::new(Config::default(), size.map(|s| s as f32), seed);
    let delete = x.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    let mut shapes = Vec::new();
    let mut last = Instant::now();
    loop {
        while let Some(event) = x.poll_for_event()? {
            match event {
                Event::ConfigureNotify(e) if e.window == window => {
                    size = [u32::from(e.width), u32::from(e.height)];
                    painter.resize(size);
                    ions.resize(size.map(|s| s as f32));
                }
                Event::MotionNotify(e) => ions.set_pointer(Some([f32::from(e.event_x), f32::from(e.event_y)])),
                Event::LeaveNotify(_) => ions.set_pointer(None),
                Event::ButtonPress(e) => ions.burst([f32::from(e.event_x), f32::from(e.event_y)]),
                Event::ClientMessage(e) if e.data.as_data32()[0] == delete => return Ok(()),
                _ => {}
            }
        }
        let now = Instant::now();
        ions.step((now - last).as_secs_f64() as f32 * 1000.0 / TICK_MS as f32);
        last = now;
        ions.draw(&mut shapes);
        // Waits for the screen's next refresh, which paces the loop.
        painter.paint(&shapes, ions.background(), 1.0);
    }
}

/// xsecurelock gives the window as a decimal or 0x-prefixed hex number.
fn parse_window(id: &str) -> Option<u32> {
    match id.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => id.parse().ok(),
    }
}

fn open_window(x: &XCBConnection, screen: usize) -> Result<u32, Box<dyn std::error::Error>> {
    let root = &x.setup().roots[screen];
    let window = x.generate_id()?;
    x.create_window(
        x11rb::COPY_DEPTH_FROM_PARENT, window, root.root, 0, 0, 1280, 800, 0,
        WindowClass::INPUT_OUTPUT, 0, &CreateWindowAux::new().background_pixel(root.black_pixel),
    )?;
    x.change_property8(PropMode::REPLACE, window, AtomEnum::WM_NAME, AtomEnum::STRING, b"ions")?;
    let protocols = x.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
    let delete = x.intern_atom(false, b"WM_DELETE_WINDOW")?.reply()?.atom;
    x.change_property32(PropMode::REPLACE, window, protocols, AtomEnum::ATOM, &[delete])?;
    x.map_window(window)?;
    x.flush()?;
    Ok(window)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_xsecurelock_gives_in_either_base() {
        assert_eq!(parse_window("41943041"), Some(41943041));
        assert_eq!(parse_window("0x2800001"), Some(0x2800001));
        assert_eq!(parse_window("window"), None);
    }
}
