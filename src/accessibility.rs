//! Keyboard control and the contrast arithmetic for the editor (ADR 0019).

use egui::{Key, Ui};

/// The change in a control's normalized value for one arrow press.
pub const KEY_STEP: f32 = 0.01;

/// The change a focused knob or slider takes from the keyboard this frame, as a normalized
/// delta. Arrow keys step it, Page Up and Page Down step it ten times as far, and Shift steps
/// a tenth as far (the same fine steps the mouse gets from Shift). Callers check focus first.
pub fn key_step(ui: &Ui) -> f32 {
    ui.input(|i| {
        let mut steps = 0.0;
        if i.key_pressed(Key::ArrowUp) || i.key_pressed(Key::ArrowRight) {
            steps += 1.0;
        }
        if i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowLeft) {
            steps -= 1.0;
        }
        if i.key_pressed(Key::PageUp) {
            steps += 10.0;
        }
        if i.key_pressed(Key::PageDown) {
            steps -= 10.0;
        }
        let fine = if i.modifiers.shift { 0.1 } else { 1.0 };
        steps * KEY_STEP * fine
    })
}

/// WCAG 2.x relative luminance of an sRGB colour.
pub fn luminance(c: [u8; 3]) -> f64 {
    let lin = |v: u8| {
        let v = v as f64 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2])
}

/// WCAG contrast ratio between two colours, from 1 to 21.
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_on_white_is_21_to_1() {
        assert!((contrast([0, 0, 0], [255, 255, 255]) - 21.0).abs() < 0.01);
    }
}
