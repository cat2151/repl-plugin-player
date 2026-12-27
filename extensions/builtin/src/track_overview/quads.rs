//! Notes as quads of one mesh rather than a shape each: a zoomed-out song shows tens of
//! thousands of notes, and egui handles every shape again each frame.
use eframe::egui::{Color32, Mesh, Rect};

/// Adds `rect` in `color`. A mesh has no anti-aliasing, so a side shorter than a pixel is
/// drawn a pixel long and fainter by as much, as a shape's anti-aliasing would show it;
/// thinner, it could fall between pixel centers and vanish.
pub fn add(mesh: &mut Mesh, rect: Rect, color: Color32) {
    let mut rect = rect;
    let mut coverage = 1.0;
    for axis in 0..2 {
        let size = rect.size()[axis];
        if size < 1.0 {
            coverage *= size.max(0.0);
            let middle = rect.center()[axis];
            rect.min[axis] = middle - 0.5;
            rect.max[axis] = middle + 0.5;
        }
    }
    if coverage >= 1.0 {
        mesh.add_colored_rect(rect, color);
    } else if coverage > 0.0 {
        mesh.add_colored_rect(rect, color.gamma_multiply(coverage));
    }
}
