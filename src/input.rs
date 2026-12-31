//! Acceso a CoreGraphics: contadores de entrada (sin leer qué se teclea) y movimiento simulado.

use std::{ffi::c_void, ptr::null};

const HID_SYSTEM_STATE: i32 = 1;
const HID_EVENT_TAP: u32 = 0;

const LEFT_DOWN: u32 = 1;
const RIGHT_DOWN: u32 = 3;
const MOUSE_MOVED: u32 = 5;
const LEFT_DRAGGED: u32 = 6;
const KEY_DOWN: u32 = 10;
const SCROLL: u32 = 22;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    safe fn CGRequestPostEventAccess() -> bool;
    safe fn CGPreflightPostEventAccess() -> bool;
    safe fn AXIsProcessTrusted() -> u8;
    safe fn CGEventSourceCounterForEventType(state: i32, event_type: u32) -> u32;
    safe fn CGEventSourceFlagsState(state: i32) -> u64;
    fn CGEventCreate(source: *const c_void) -> *const c_void;
    fn CGEventGetLocation(event: *const c_void) -> CGPoint;
    fn CGEventCreateMouseEvent(source: *const c_void, kind: u32, at: CGPoint, button: u32) -> *const c_void;
    fn CGEventPost(tap: u32, event: *const c_void);
    fn CFRelease(object: *const c_void);
}

/// Agrega la app a la lista de Accesibilidad y muestra el aviso de macOS.
pub fn request_access() {
    CGRequestPostEventAccess();
}

/// Si este proceso puede simular entrada.
pub fn has_access() -> bool {
    CGPreflightPostEventAccess()
}

/// Si el permiso está concedido en Ajustes, aunque este proceso aún no se haya enterado.
pub fn is_trusted() -> bool {
    AXIsProcessTrusted() != 0
}

/// Shift, Control, Opción o Comando presionados: un evento simulado podría romper el atajo.
pub fn modifiers_held() -> bool {
    CGEventSourceFlagsState(HID_SYSTEM_STATE) & 0x1E_0000 != 0
}

fn count(kinds: &[u32]) -> u32 {
    kinds.iter().fold(0, |sum, &kind| {
        sum.wrapping_add(CGEventSourceCounterForEventType(HID_SYSTEM_STATE, kind))
    })
}

/// Totales acumulados de (pulsaciones y clics, movimientos y scroll).
pub fn counters() -> (u32, u32) {
    (count(&[KEY_DOWN, LEFT_DOWN, RIGHT_DOWN]), count(&[MOUSE_MOVED, LEFT_DRAGGED, SCROLL]))
}

/// Mueve el cursor 1 px y lo regresa a su lugar.
pub fn nudge_mouse() {
    unsafe {
        let current = CGEventCreate(null());
        if current.is_null() {
            return;
        }
        let origin = CGEventGetLocation(current);
        CFRelease(current);

        for at in [CGPoint { x: origin.x + 1.0, ..origin }, origin] {
            let event = CGEventCreateMouseEvent(null(), MOUSE_MOVED, at, 0);
            if !event.is_null() {
                CGEventPost(HID_EVENT_TAP, event);
                CFRelease(event);
            }
        }
    }
}
