//! The drawing of the tray icon: two blades that pass each other. The numbers
//! come from the drawing of 16 x 16 in `DESIGN.md`, section 9.

use crate::popup_model::TrayState;

/// The size of the drawing.
const DRAWING: f32 = 16.0;
/// The blade that comes in.
const BLADE_IN: [(f32, f32); 3] = [(14.0, 0.5), (10.5, 13.0), (7.5, 11.0)];
/// The blade that goes out.
const BLADE_OUT: [(f32, f32); 3] = [(2.0, 15.5), (5.5, 3.0), (8.5, 5.0)];
/// The opacity of the blade that goes out while a switch runs.
const BUSY: f32 = 0.35;
/// The centre and the radius of the attention dot, and the space around it.
const DOT_CENTRE: f32 = 13.0;
const DOT_RADIUS: f32 = 3.0;
const DOT_SPACE: f32 = 1.0;

const ON_DARK: [u8; 3] = [0xEC, 0xEE, 0xF1];
const ON_LIGHT: [u8; 3] = [0x1A, 0x1B, 0x1E];
const DOT_ON_DARK: [u8; 3] = [0xF5, 0x84, 0x78];
const DOT_ON_LIGHT: [u8; 3] = [0xC4, 0x2B, 0x1C];

/// Each pixel has this many points in each direction, for smooth edges.
const POINTS: u32 = 8;

/// Tell if a point is in a triangle.
fn is_inside(triangle: &[(f32, f32); 3], x: f32, y: f32) -> bool {
    let side = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
    let [a, b, c] = *triangle;
    let sides = [side(a, b), side(b, c), side(c, a)];
    sides.iter().all(|side| *side >= 0.0) || sides.iter().all(|side| *side <= 0.0)
}

/// Draw the icon as RGBA, `size` x `size` pixels.
pub fn draw(size: u32, state: TrayState, is_light: bool) -> Vec<u8> {
    let (mark, dot) = if is_light {
        (ON_LIGHT, DOT_ON_LIGHT)
    } else {
        (ON_DARK, DOT_ON_DARK)
    };
    let blade_out = if state == TrayState::Busy { BUSY } else { 1.0 };
    let has_dot = state == TrayState::Attention;

    // The colour and the opacity of one point of the drawing.
    let look = |x: f32, y: f32| -> ([u8; 3], f32) {
        if has_dot {
            let distance = (x - DOT_CENTRE).hypot(y - DOT_CENTRE);
            if distance <= DOT_RADIUS {
                return (dot, 1.0);
            }
            if distance <= DOT_RADIUS + DOT_SPACE {
                return (dot, 0.0);
            }
        }
        if is_inside(&BLADE_IN, x, y) {
            (mark, 1.0)
        } else if is_inside(&BLADE_OUT, x, y) {
            (mark, blade_out)
        } else {
            (mark, 0.0)
        }
    };

    let step = DRAWING / (size * POINTS) as f32;
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for row in 0..size {
        for column in 0..size {
            let mut colour = [0.0_f32; 3];
            let mut opacity = 0.0_f32;
            for point in 0..POINTS * POINTS {
                let x = ((column * POINTS + point % POINTS) as f32 + 0.5) * step;
                let y = ((row * POINTS + point / POINTS) as f32 + 0.5) * step;
                let (now, alpha) = look(x, y);
                opacity += alpha;
                for (sum, part) in colour.iter_mut().zip(now) {
                    *sum += f32::from(part) * alpha;
                }
            }
            let weight = opacity.max(f32::EPSILON);
            rgba.extend(colour.map(|sum| (sum / weight).round() as u8));
            rgba.push((opacity / (POINTS * POINTS) as f32 * 255.0).round() as u8);
        }
    }
    rgba
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel(icon: &[u8], size: u32, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * size + x) * 4) as usize;
        icon[at..at + 4].try_into().expect("pixel")
    }

    #[test]
    fn the_icon_has_the_size_and_clear_corners() {
        for size in [16, 20, 24, 32] {
            let icon = draw(size, TrayState::Normal, false);
            assert_eq!(icon.len(), (size * size * 4) as usize);
            assert_eq!(pixel(&icon, size, 0, 0)[3], 0);
            assert_eq!(pixel(&icon, size, size - 1, size - 1)[3], 0);
        }
    }

    #[test]
    fn the_mark_is_light_on_a_dark_taskbar_and_dark_on_a_light_one() {
        // A point in the middle of the blade that comes in.
        let [r, g, b, a] = pixel(&draw(32, TrayState::Normal, false), 32, 21, 17);
        assert_eq!(([r, g, b], a), (ON_DARK, 255));
        let [r, g, b, a] = pixel(&draw(32, TrayState::Normal, true), 32, 21, 17);
        assert_eq!(([r, g, b], a), (ON_LIGHT, 255));
    }

    #[test]
    fn one_blade_is_dim_while_a_switch_runs() {
        let icon = draw(32, TrayState::Busy, false);
        assert_eq!(pixel(&icon, 32, 21, 17)[3], 255);
        assert_eq!(pixel(&icon, 32, 11, 14)[3], (BUSY * 255.0).round() as u8);
    }

    #[test]
    fn a_problem_shows_the_red_dot() {
        let icon = draw(32, TrayState::Attention, false);
        let [r, g, b, a] = pixel(&icon, 32, 26, 26);
        assert_eq!(([r, g, b], a), (DOT_ON_DARK, 255));
    }
}
