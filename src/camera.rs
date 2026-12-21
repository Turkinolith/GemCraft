use eframe::egui::{Event, PointerButton, Pos2, Rect};
use gemcraft::geometry::Vec3;
use serde::{Deserialize, Serialize};

/// Consume ordered pointer events, including a press/move/release in one frame.
/// Frame-level pointer deltas alone can lose quick drags when release clears
/// egui's `dragged` state before the widget is evaluated.
#[derive(Default)]
pub struct OrbitGesture {
    previous: Option<Pos2>,
    last_frame: Option<u64>,
}
impl OrbitGesture {
    pub fn update_ui(&mut self, camera: &mut Camera, rect: Rect, ui: &eframe::egui::Ui) {
        let events=ui.input(|i|i.events.clone()).into_iter().filter(|event|{
            !matches!(event,Event::PointerButton{pos,pressed:true,..} if ui.ctx().layer_id_at(*pos)!=Some(ui.layer_id()))
        }).collect::<Vec<_>>();
        self.update(
            camera,
            rect,
            &events,
            ui.is_enabled(),
            ui.ctx().cumulative_frame_nr(),
        );
    }
    pub fn update(
        &mut self,
        camera: &mut Camera,
        rect: Rect,
        events: &[Event],
        enabled: bool,
        frame: u64,
    ) {
        if !enabled {
            self.previous = None;
            return;
        }
        if self.last_frame == Some(frame) {
            return;
        }
        self.last_frame = Some(frame);
        for event in events {
            match *event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } => {
                    self.previous = rect.contains(pos).then_some(pos);
                }
                Event::PointerMoved(pos) => {
                    if let Some(previous) = self.previous {
                        let delta = pos - previous;
                        camera.orbit(delta.x, delta.y);
                        self.previous = Some(pos);
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } => {
                    if let Some(previous) = self.previous.take() {
                        let delta = pos - previous;
                        camera.orbit(delta.x, delta.y);
                    }
                }
                Event::WindowFocused(false) => self.previous = None,
                _ => {}
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Camera {
    pub yaw: f64,
    pub elevation: f64,
    pub zoom: f64,
    pub extent: f64,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            yaw: 0.62,
            elevation: 0.44,
            zoom: 1.0,
            extent: 1.0,
        }
    }
}
impl Camera {
    pub fn axes(self) -> (Vec3, Vec3, Vec3) {
        let right = Vec3::new(self.yaw.cos(), self.yaw.sin(), 0.0);
        let eye = Vec3::new(
            self.yaw.sin() * self.elevation.cos(),
            -self.yaw.cos() * self.elevation.cos(),
            self.elevation.sin(),
        );
        (right, eye.cross(right), eye)
    }
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw = (self.yaw - dx as f64 * 0.007).rem_euclid(std::f64::consts::TAU);
        self.elevation = (self.elevation + dy as f64 * 0.007).clamp(-1.56, 1.56)
    }
    pub fn zoom_by(&mut self, delta: f32) {
        self.zoom = (self.zoom * (delta as f64 * 0.002).exp()).clamp(0.35, 4.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Modifiers;
    fn button(x: f32, y: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: Pos2::new(x, y),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }
    #[test]
    fn batched_and_multiframe_drags_have_identical_camera_motion() {
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(500.0, 500.0));
        let events = [
            button(100.0, 100.0, true),
            Event::PointerMoved(Pos2::new(150.0, 120.0)),
            button(180.0, 140.0, false),
        ];
        let mut batched = Camera::default();
        let mut gesture = OrbitGesture::default();
        gesture.update(&mut batched, rect, &events, true, 0);
        let mut split = Camera::default();
        let mut split_gesture = OrbitGesture::default();
        for (frame, event) in events.iter().enumerate() {
            split_gesture.update(
                &mut split,
                rect,
                std::slice::from_ref(event),
                true,
                frame as u64,
            );
        }
        assert!((batched.yaw - split.yaw).abs() < 1e-12);
        assert!((batched.elevation - 0.72).abs() < 1e-12);
        assert!((batched.elevation - split.elevation).abs() < 1e-12);
        let saved = batched;
        gesture.update(&mut batched, rect, &events, true, 0);
        assert_eq!(
            batched.yaw, saved.yaw,
            "A layout re-pass must not replay input"
        );
    }
    #[test]
    fn outside_disabled_and_released_drags_do_not_move_camera() {
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(500.0, 500.0));
        let mut camera = Camera::default();
        let original = camera;
        let mut gesture = OrbitGesture::default();
        gesture.update(
            &mut camera,
            rect,
            &[
                button(-10.0, 100.0, true),
                Event::PointerMoved(Pos2::new(100.0, 100.0)),
            ],
            true,
            0,
        );
        gesture.update(&mut camera, rect, &[button(100.0, 100.0, true)], false, 1);
        gesture.update(
            &mut camera,
            rect,
            &[Event::PointerMoved(Pos2::new(200.0, 200.0))],
            true,
            2,
        );
        assert_eq!(camera.yaw, original.yaw);
        assert_eq!(camera.elevation, original.elevation);
    }
    #[test]
    fn orbit_continues_beyond_window_until_release_or_focus_loss() {
        let rect = Rect::from_min_max(Pos2::ZERO, Pos2::new(100., 100.));
        let mut c = Camera::default();
        let mut g = OrbitGesture::default();
        let start = c;
        g.update(
            &mut c,
            rect,
            &[button(50., 50., true), Event::PointerGone],
            true,
            0,
        );
        g.update(
            &mut c,
            rect,
            &[Event::PointerMoved(Pos2::new(-150., 65.))],
            true,
            1,
        );
        assert!((c.yaw - (start.yaw + 1.4)).abs() < 1e-10);
        g.update(&mut c, rect, &[button(-160., 65., false)], true, 2);
        let released = c;
        g.update(
            &mut c,
            rect,
            &[Event::PointerMoved(Pos2::new(-200., 65.))],
            true,
            3,
        );
        assert_eq!(c.yaw, released.yaw);
        g.update(
            &mut c,
            rect,
            &[
                button(50., 50., true),
                Event::WindowFocused(false),
                Event::PointerMoved(Pos2::new(70., 50.)),
            ],
            true,
            4,
        );
        assert_eq!(c.yaw, released.yaw);
    }
}
