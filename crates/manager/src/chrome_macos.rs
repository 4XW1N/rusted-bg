//! The window frame on macOS. The system draws the window buttons on top of our title bar and
//! handles resizing, so only moving the window is left to do.

use egui::*;

/// Room for the close, minimize and zoom buttons of the system.
pub const BUTTONS: f32 = 66.0;

/// Makes the title bar move the window; a double click zooms it.
pub fn drag_area(ui: &Ui, area: Rect, maximized: bool) {
    let response = ui.interact(area, Id::unique("title-bar"), Sense::click_and_drag());
    if response.double_clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized));
    } else if response.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
}
