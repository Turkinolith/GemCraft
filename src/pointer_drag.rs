//! Preserve native mouse capture across CursorLeft; never grab or warp the cursor.
use eframe::egui::{Event, PointerButton, Pos2, RawInput};
#[derive(Default)]
pub struct PointerDrag {
    held: bool,
    position: Option<Pos2>,
    outside: bool,
    modifiers: eframe::egui::Modifiers,
}
impl PointerDrag {
    pub fn process(&mut self, input: &mut RawInput, physical_down: Option<bool>) {
        let mut events = Vec::with_capacity(input.events.len() + 2);
        for event in std::mem::take(&mut input.events) {
            match &event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    ..
                } => {
                    self.position = Some(*pos);
                    self.held = *pressed;
                }
                Event::PointerMoved(pos) => {
                    self.position = Some(*pos);
                    self.outside = input.screen_rect.is_some_and(|r| !r.contains(*pos));
                }
                Event::PointerGone => {
                    self.outside = true;
                    if self.held {
                        continue;
                    }
                }
                Event::ModifiersChanged(modifiers) => self.modifiers = *modifiers,
                Event::WindowFocused(false) => {
                    self.finish(&mut events, self.modifiers);
                }
                _ => {}
            }
            events.push(event);
        }
        if self.held && (!input.focused || physical_down == Some(false)) {
            self.finish(&mut events, self.modifiers);
        }
        input.events = events;
    }
    fn finish(&mut self, events: &mut Vec<Event>, modifiers: eframe::egui::Modifiers) {
        if self.held
            && let Some(pos) = self.position
        {
            events.push(Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: false,
                modifiers,
            });
            if self.outside {
                events.push(Event::PointerGone);
            }
        }
        self.held = false;
    }
    pub fn active(&self) -> bool {
        self.held
    }
}
#[cfg(windows)]
pub fn primary_down() -> Option<bool> {
    // Read only while our app owns an active drag. winit already calls SetCapture
    // on button-down; this recovers a release dropped by egui-winit after CursorLeft.
    Some(
        unsafe {
            windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(i32::from(
                windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON,
            ))
        } < 0,
    )
}
#[cfg(not(windows))]
pub fn primary_down() -> Option<bool> {
    None
}
#[cfg(test)]
mod tests {
    use super::*;
    fn event(pressed: bool) -> Event {
        Event::PointerButton {
            pos: Pos2::new(50., 50.),
            button: PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }
    #[test]
    fn exit_keeps_capture_and_a_dropped_outside_release_is_recovered() {
        let mut d = PointerDrag::default();
        let mut i = RawInput {
            events: vec![event(true), Event::PointerGone],
            ..Default::default()
        };
        d.process(&mut i, Some(true));
        assert!(d.active());
        assert!(!i.events.iter().any(|e| matches!(e, Event::PointerGone)));
        i.events = vec![Event::PointerMoved(Pos2::new(-200., 100.))];
        d.process(&mut i, Some(true));
        assert!(d.active());
        assert_eq!(i.events.len(), 1);
        i.events.clear();
        d.process(&mut i, Some(false));
        assert!(!d.active());
        assert!(
            matches!(i.events.first(),Some(Event::PointerButton{pos,pressed:false,..})if *pos==Pos2::new(-200.,100.))
        );
        d.process(&mut RawInput::default(), Some(true));
        assert!(!d.active());
    }
    #[test]
    fn normal_release_and_focus_loss_end_capture() {
        let mut d = PointerDrag::default();
        let mut i = RawInput {
            events: vec![event(true), event(false), Event::PointerGone],
            ..Default::default()
        };
        d.process(&mut i, Some(false));
        assert!(!d.active());
        assert_eq!(i.events.len(), 3);
        i.events = vec![event(true), Event::WindowFocused(false)];
        d.process(&mut i, Some(true));
        assert!(!d.active());
        assert!(
            i.events
                .iter()
                .any(|e| matches!(e, Event::PointerButton { pressed: false, .. }))
        );
    }
}
