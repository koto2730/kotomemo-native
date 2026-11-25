//! Workarounds for keyboard input and the on-screen keyboard (OSK),
//! mainly for Japanese input on Linux. State is kept per window.

use egui::{Event, Key};

#[derive(Debug, Default)]
pub struct ImeState {
    super_left_down: bool,
    super_right_down: bool,
    /// While true, the OS is not asked for IME/OSK even though the editor
    /// keeps its focus.
    pub osk_hidden: bool,
}

impl ImeState {
    /// `egui-winit` on Linux does not reflect the Super key in
    /// `egui::Modifiers`, so e.g. `Super+Space` arrives as a plain key press
    /// plus `Event::Text`. Drop those events while Super is held.
    pub fn filter_super_key_events(&mut self, events: &mut Vec<Event>, focused: bool) {
        if !focused {
            self.super_left_down = false;
            self.super_right_down = false;
        }
        let is_left = |key: &Key, physical: &Option<Key>| {
            *key == Key::SuperLeft || *physical == Some(Key::SuperLeft)
        };
        let is_right = |key: &Key, physical: &Option<Key>| {
            *key == Key::SuperRight || *physical == Some(Key::SuperRight)
        };

        let mut super_held_in_batch = self.super_left_down
            || self.super_right_down
            || events.iter().any(|event| {
                matches!(event, Event::Key { key, physical_key, pressed: true, .. }
                    if is_left(key, physical_key) || is_right(key, physical_key))
            });

        events.retain(|event| match event {
            Event::WindowFocused(false) => {
                self.super_left_down = false;
                self.super_right_down = false;
                super_held_in_batch = false;
                true
            }
            Event::Key {
                key,
                physical_key,
                pressed,
                ..
            } => {
                if is_left(key, physical_key) {
                    self.super_left_down = *pressed;
                    super_held_in_batch |= *pressed;
                    return true;
                }
                if is_right(key, physical_key) {
                    self.super_right_down = *pressed;
                    super_held_in_batch |= *pressed;
                    return true;
                }
                let is_other_modifier = matches!(
                    *key,
                    Key::ShiftLeft
                        | Key::ShiftRight
                        | Key::ControlLeft
                        | Key::ControlRight
                        | Key::AltLeft
                        | Key::AltRight
                );
                is_other_modifier
                    || !(self.super_left_down || self.super_right_down || super_held_in_batch)
            }
            Event::Text(_) => {
                !(self.super_left_down || self.super_right_down || super_held_in_batch)
            }
            _ => true,
        });
    }

    /// Must be called after all widgets of the current viewport were drawn.
    ///
    /// - OSK hidden: withdraw the IME request (and the AccessKit text role)
    ///   while egui keeps the widget focused.
    /// - Otherwise: report the cursor rect as the IME rect, so it only changes
    ///   when the cursor actually moves.
    ///
    /// On Linux the processed events are also cleared, because `egui-winit`
    /// re-sends the IME cursor area on every frame that has events, which
    /// loops endlessly on Wayland.
    pub fn finalize_output(&self, ctx: &egui::Context) {
        if !cfg!(target_os = "linux") {
            return;
        }
        if self.osk_hidden {
            ctx.output_mut(|o| o.ime = None);
            if let Some(focused_id) = ctx.memory(|m| m.focused()) {
                ctx.accesskit_node_builder(focused_id, |node| {
                    node.set_role(egui::accesskit::Role::GenericContainer);
                });
            }
        } else {
            ctx.output_mut(|o| {
                if let Some(ime) = &mut o.ime {
                    ime.rect = ime.cursor_rect;
                }
            });
        }
        ctx.input_mut(|i| i.events.clear());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(key: Key, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn drops_keys_and_text_while_super_is_held() {
        let mut state = ImeState::default();
        let mut events = vec![
            key(Key::SuperLeft, true),
            key(Key::Space, true),
            Event::Text(" ".to_string()),
        ];
        state.filter_super_key_events(&mut events, true);
        assert_eq!(events, vec![key(Key::SuperLeft, true)]);

        // Still held in the next batch.
        let mut events = vec![Event::Text("a".to_string())];
        state.filter_super_key_events(&mut events, true);
        assert!(events.is_empty());

        // Released: later input passes through again.
        let mut events = vec![key(Key::SuperLeft, false)];
        state.filter_super_key_events(&mut events, true);
        let mut events = vec![key(Key::A, true), Event::Text("a".to_string())];
        state.filter_super_key_events(&mut events, true);
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn losing_focus_releases_super() {
        let mut state = ImeState::default();
        state.filter_super_key_events(&mut vec![key(Key::SuperRight, true)], true);
        let mut events = vec![Event::Text("a".to_string())];
        state.filter_super_key_events(&mut events, false);
        assert_eq!(events.len(), 1);
    }
}
