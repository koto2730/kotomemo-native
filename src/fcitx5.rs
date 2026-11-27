//! Direct client of the Fcitx5 D-Bus frontend (`org.fcitx.Fcitx.InputMethod1` /
//! `org.fcitx.Fcitx.InputContext1`), the protocol GTK, Qt and SDL use.
//!
//! `winit` only talks to an input method through Wayland's `zwp_text_input_v3`
//! or X11's XIM. On many desktops neither of them reaches Fcitx5 (the former is
//! bound to IBus or the on-screen keyboard), so key presses are forwarded over
//! D-Bus here, and the composed text comes back as D-Bus signals.
//!
//! Each window has its own bridge, i.e. its own input context.

#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::ops::Range;

/// Fcitx5 modifier bits (`fcitx::KeyState`).
const STATE_SHIFT: u32 = 1 << 0;
const STATE_CTRL: u32 = 1 << 2;
const STATE_ALT: u32 = 1 << 3;
const STATE_SUPER: u32 = 1 << 6;

const KEYSYM_ZENKAKU_HANKAKU: u32 = 0xff2a;

fn modifier_state(modifiers: egui::Modifiers, super_down: bool) -> u32 {
    [
        (modifiers.shift, STATE_SHIFT),
        (modifiers.ctrl, STATE_CTRL),
        (modifiers.alt, STATE_ALT),
        (super_down, STATE_SUPER),
    ]
    .iter()
    .filter(|(down, _)| *down)
    .fold(0, |state, (_, bit)| state | bit)
}

/// X11 KeySym for an egui key, or 0 if there is none. `text` is what the key
/// typed, which gives the layout-dependent symbol (e.g. on a Japanese layout).
fn keysym(key: egui::Key, shift: bool, text: Option<&str>) -> u32 {
    use egui::Key;

    let name = key.name();
    if let [letter @ b'A'..=b'Z'] = name.as_bytes() {
        let letter = if shift {
            *letter
        } else {
            letter.to_ascii_lowercase()
        };
        return u32::from(letter);
    }
    // F1..F35 are consecutive from XK_F1.
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        return 0xffbe + n - 1;
    }

    let symbol = |plain: char, shifted: char| {
        let mut chars = text.unwrap_or_default().chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_graphic() => u32::from(c),
            _ => u32::from(if shift { shifted } else { plain }),
        }
    };

    match key {
        Key::Num0 => symbol('0', ')'),
        Key::Num1 => symbol('1', '!'),
        Key::Num2 => symbol('2', '@'),
        Key::Num3 => symbol('3', '#'),
        Key::Num4 => symbol('4', '$'),
        Key::Num5 => symbol('5', '%'),
        Key::Num6 => symbol('6', '^'),
        Key::Num7 => symbol('7', '&'),
        Key::Num8 => symbol('8', '*'),
        Key::Num9 => symbol('9', '('),

        Key::Space => 0x20,
        Key::Minus => symbol('-', '_'),
        Key::Equals => symbol('=', '+'),
        Key::OpenBracket => symbol('[', '{'),
        Key::CloseBracket => symbol(']', '}'),
        Key::Backslash | Key::IntlBackslash => symbol('\\', '|'),
        Key::Semicolon => symbol(';', ':'),
        Key::Quote => symbol('\'', '"'),
        Key::Backtick => symbol('`', '~'),
        Key::Comma => symbol(',', '<'),
        Key::Period => symbol('.', '>'),
        Key::Slash => symbol('/', '?'),
        Key::Plus => u32::from('+'),
        Key::Colon => u32::from(':'),
        Key::Pipe => u32::from('|'),
        Key::Questionmark => u32::from('?'),
        Key::Exclamationmark => u32::from('!'),
        Key::OpenCurlyBracket => u32::from('{'),
        Key::CloseCurlyBracket => u32::from('}'),

        Key::Backspace => 0xff08,
        // XK_ISO_Left_Tab when shifted.
        Key::Tab => {
            if shift {
                0xfe20
            } else {
                0xff09
            }
        }
        Key::Enter => 0xff0d,
        Key::Escape => 0xff1b,
        Key::Insert => 0xff63,
        Key::Delete => 0xffff,
        Key::Home => 0xff50,
        Key::ArrowLeft => 0xff51,
        Key::ArrowUp => 0xff52,
        Key::ArrowRight => 0xff53,
        Key::ArrowDown => 0xff54,
        Key::PageUp => 0xff55,
        Key::PageDown => 0xff56,
        Key::End => 0xff57,

        Key::ShiftLeft => 0xffe1,
        Key::ShiftRight => 0xffe2,
        Key::ControlLeft => 0xffe3,
        Key::ControlRight => 0xffe4,
        Key::AltLeft => 0xffe9,
        Key::AltRight => 0xffea,
        Key::SuperLeft => 0xffeb,
        Key::SuperRight => 0xffec,

        _ => 0,
    }
}

/// X11 keycode (Linux evdev scancode + 8) of a physical key, or 0.
fn keycode(key: egui::Key) -> u32 {
    use egui::Key;

    match key {
        Key::Escape => 9,
        Key::Num1 | Key::Exclamationmark => 10,
        Key::Num2 => 11,
        Key::Num3 => 12,
        Key::Num4 => 13,
        Key::Num5 => 14,
        Key::Num6 => 15,
        Key::Num7 => 16,
        Key::Num8 => 17,
        Key::Num9 => 18,
        Key::Num0 => 19,
        Key::Minus => 20,
        Key::Equals | Key::Plus => 21,
        Key::Backspace => 22,
        Key::Tab => 23,
        Key::Q => 24,
        Key::W => 25,
        Key::E => 26,
        Key::R => 27,
        Key::T => 28,
        Key::Y => 29,
        Key::U => 30,
        Key::I => 31,
        Key::O => 32,
        Key::P => 33,
        Key::OpenBracket | Key::OpenCurlyBracket => 34,
        Key::CloseBracket | Key::CloseCurlyBracket => 35,
        Key::Enter => 36,
        Key::ControlLeft => 37,
        Key::A => 38,
        Key::S => 39,
        Key::D => 40,
        Key::F => 41,
        Key::G => 42,
        Key::H => 43,
        Key::J => 44,
        Key::K => 45,
        Key::L => 46,
        Key::Semicolon | Key::Colon => 47,
        Key::Quote => 48,
        Key::Backtick => 49,
        Key::ShiftLeft => 50,
        Key::Backslash | Key::Pipe => 51,
        Key::Z => 52,
        Key::X => 53,
        Key::C => 54,
        Key::V => 55,
        Key::B => 56,
        Key::N => 57,
        Key::M => 58,
        Key::Comma => 59,
        Key::Period => 60,
        Key::Slash | Key::Questionmark => 61,
        Key::ShiftRight => 62,
        Key::AltLeft => 64,
        Key::Space => 65,
        Key::F1 => 67,
        Key::F2 => 68,
        Key::F3 => 69,
        Key::F4 => 70,
        Key::F5 => 71,
        Key::F6 => 72,
        Key::F7 => 73,
        Key::F8 => 74,
        Key::F9 => 75,
        Key::F10 => 76,
        Key::IntlBackslash => 94,
        Key::F11 => 95,
        Key::F12 => 96,
        Key::ControlRight => 105,
        Key::AltRight => 108,
        Key::Home => 110,
        Key::ArrowUp => 111,
        Key::PageUp => 112,
        Key::ArrowLeft => 113,
        Key::ArrowRight => 114,
        Key::End => 115,
        Key::ArrowDown => 116,
        Key::PageDown => 117,
        Key::Insert => 118,
        Key::Delete => 119,
        Key::SuperLeft => 133,
        Key::SuperRight => 134,
        _ => 0,
    }
}

/// Converts the payload of `UpdateFormattedPreedit` into the preedit text and
/// the cursor position in `char`s. Fcitx5 sends it as a byte offset, negative
/// for "no cursor".
fn parse_preedit(segments: &[(String, i32)], cursor_bytes: i32) -> (String, Option<Range<usize>>) {
    let text: String = segments.iter().map(|(s, _)| s.as_str()).collect();
    let cursor = usize::try_from(cursor_bytes)
        .ok()
        .filter(|_| !text.is_empty())
        .map(|byte| {
            let byte = byte.min(text.len());
            let chars = text
                .get(..byte)
                .map_or_else(|| text.chars().count(), |s| s.chars().count());
            chars..chars
        });
    (text, cursor)
}

#[cfg(target_os = "linux")]
mod linux_dbus {
    use super::*;
    use egui::{Event, ImeEvent, Key};
    use std::sync::Mutex;
    use std::sync::mpsc::{self, Receiver};
    use std::time::{Duration, Instant};
    use zbus::MatchRule;
    use zbus::blocking::{Connection, MessageIterator, connection};
    use zbus::zvariant::OwnedObjectPath;

    const IM_IFACE: &str = "org.fcitx.Fcitx.InputMethod1";
    const IC_IFACE: &str = "org.fcitx.Fcitx.InputContext1";
    /// `Preedit` and `FormattedPreedit` of `fcitx::CapabilityFlag`. The
    /// candidate window stays Fcitx5's own.
    const CAPABILITIES: u64 = (1 << 1) | (1 << 4);
    /// `(service, input method object path)`
    const ENDPOINTS: &[(&str, &str)] = &[
        (
            "org.freedesktop.portal.Fcitx",
            "/org/freedesktop/portal/inputmethod",
        ),
        ("org.fcitx.Fcitx5", "/org/freedesktop/portal/inputmethod"),
        ("org.fcitx.Fcitx5", "/inputmethod"),
    ];
    const RETRY_INTERVAL: Duration = Duration::from_secs(3);
    /// Keeps a hung input method from freezing the editor.
    const CALL_TIMEOUT: Duration = Duration::from_millis(500);
    /// How long to wait for the signals a handled key produces.
    const SIGNAL_WAIT: Duration = Duration::from_millis(5);

    struct InputContext {
        conn: Connection,
        service: &'static str,
        path: String,
        signals: Mutex<Receiver<ImeEvent>>,
        focused: bool,
        cursor_rect: Option<(i32, i32, i32, i32)>,
        preedit_active: bool,
    }

    impl InputContext {
        /// `None` if Fcitx5 is not running.
        fn connect(ctx: &egui::Context, viewport: egui::ViewportId) -> Option<Self> {
            let conn = connection::Builder::session()
                .ok()?
                .method_timeout(CALL_TIMEOUT)
                .build()
                .ok()?;
            let display = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                "wayland:"
            } else {
                "x11:"
            };
            let args = [("program", "kotomemo"), ("display", display)];

            let (service, path) = ENDPOINTS.iter().find_map(|&(service, im_path)| {
                // Asking first avoids D-Bus activating a service nobody uses.
                let running: bool = conn
                    .call_method(
                        Some("org.freedesktop.DBus"),
                        "/org/freedesktop/DBus",
                        Some("org.freedesktop.DBus"),
                        "NameHasOwner",
                        &(service,),
                    )
                    .ok()?
                    .body()
                    .deserialize()
                    .ok()?;
                if !running {
                    return None;
                }
                let reply = conn
                    .call_method(
                        Some(service),
                        im_path,
                        Some(IM_IFACE),
                        "CreateInputContext",
                        &(&args[..],),
                    )
                    .ok()?;
                let (path, _uuid): (OwnedObjectPath, Vec<u8>) = reply.body().deserialize().ok()?;
                Some((service, path.to_string()))
            })?;

            let rule = MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(IC_IFACE)
                .ok()?
                .path(path.as_str())
                .ok()?
                .build();
            let signals = MessageIterator::for_match_rule(rule, &conn, Some(64)).ok()?;
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            // Ends when the connection is closed (see `Drop`).
            std::thread::spawn(move || {
                for message in signals {
                    let Ok(message) = message else {
                        break;
                    };
                    let header = message.header();
                    let body = message.body();
                    let event = match header.member().map(|m| m.as_str()) {
                        Some("CommitString") => {
                            body.deserialize::<String>().ok().map(ImeEvent::Commit)
                        }
                        Some("UpdateFormattedPreedit") => body
                            .deserialize::<(Vec<(String, i32)>, i32)>()
                            .ok()
                            .map(|(segments, cursor)| {
                                let (text, active_range_chars) = parse_preedit(&segments, cursor);
                                ImeEvent::Preedit {
                                    text,
                                    active_range_chars,
                                }
                            }),
                        _ => None,
                    };
                    if let Some(event) = event {
                        if tx.send(event).is_err() {
                            break;
                        }
                        ctx.request_repaint_of(viewport);
                    }
                }
            });

            let context = Self {
                conn,
                service,
                path,
                signals: Mutex::new(rx),
                focused: false,
                cursor_rect: None,
                preedit_active: false,
            };
            context.call("SetCapability", &(CAPABILITIES,)).ok()?;
            Some(context)
        }

        fn call<B>(&self, method: &str, body: &B) -> zbus::Result<zbus::Message>
        where
            B: serde::ser::Serialize + zbus::zvariant::DynamicType,
        {
            self.conn.call_method(
                Some(self.service),
                self.path.as_str(),
                Some(IC_IFACE),
                method,
                body,
            )
        }

        fn set_focused(&mut self, focused: bool) -> zbus::Result<()> {
            if self.focused != focused {
                self.call(if focused { "FocusIn" } else { "FocusOut" }, &())?;
                self.focused = focused;
            }
            Ok(())
        }

        /// Moves the received preedit/commit signals into `events`.
        fn drain_into(&mut self, events: &mut Vec<Event>, wait: Duration) {
            let Ok(signals) = self.signals.get_mut() else {
                return;
            };
            let mut next = signals.recv_timeout(wait).ok();
            while let Some(event) = next {
                let redundant = match &event {
                    ImeEvent::Preedit { text, .. } => {
                        let was_active = self.preedit_active;
                        self.preedit_active = !text.is_empty();
                        text.is_empty() && !was_active
                    }
                    _ => {
                        self.preedit_active = false;
                        false
                    }
                };
                if !redundant {
                    events.push(Event::Ime(event));
                }
                next = signals.try_recv().ok();
            }
        }
    }

    impl Drop for InputContext {
        fn drop(&mut self) {
            let _ = self.call("DestroyIC", &());
            let _ = self.conn.clone().close();
        }
    }

    #[derive(Default)]
    pub struct Fcitx5Bridge {
        context: Option<InputContext>,
        last_attempt: Option<Instant>,
        super_left_down: bool,
        super_right_down: bool,
        /// The Zenkaku/Hankaku key is held (see `process_input`).
        zenkaku_down: bool,
    }

    impl Fcitx5Bridge {
        fn connect_if_needed(&mut self, ctx: &egui::Context, viewport: egui::ViewportId) {
            let due = self
                .last_attempt
                .is_none_or(|last| last.elapsed() >= RETRY_INTERVAL);
            if self.context.is_none() && due {
                self.last_attempt = Some(Instant::now());
                self.context = InputContext::connect(ctx, viewport);
            }
        }

        /// Runs before egui sees the input: forwards the keys to Fcitx5, removes
        /// the ones it consumed (with the text they typed) and adds the
        /// preedit/commit events it sent. Does nothing without Fcitx5.
        ///
        /// `text_focused`: a text field of this window had the focus.
        pub fn process_input(
            &mut self,
            ctx: &egui::Context,
            input: &mut egui::RawInput,
            text_focused: bool,
        ) {
            self.connect_if_needed(ctx, input.viewport_id);
            let Some(context) = &mut self.context else {
                return;
            };
            let window_focused = input.focused;
            if !window_focused {
                self.super_left_down = false;
                self.super_right_down = false;
            }

            // A D-Bus error drops the context; the rest of the input then
            // passes through, and a later frame reconnects.
            let mut alive = context.set_focused(window_focused && text_focused).is_ok();

            let mut out = Vec::with_capacity(input.events.len());
            context.drain_into(&mut out, Duration::ZERO);

            let mut events = std::mem::take(&mut input.events).into_iter().peekable();
            while let Some(event) = events.next() {
                let Event::Key {
                    key,
                    physical_key,
                    pressed,
                    modifiers,
                    ..
                } = event
                else {
                    if event == Event::WindowFocused(false) {
                        self.super_left_down = false;
                        self.super_right_down = false;
                        alive = alive && context.set_focused(false).is_ok();
                    }
                    out.push(event);
                    continue;
                };

                // egui-winit puts the typed text right after its key press.
                let text = match events.peek() {
                    Some(Event::Text(text)) if pressed => Some(text.clone()),
                    _ => None,
                };
                let physical = physical_key.unwrap_or(key);
                let super_down = self.super_left_down || self.super_right_down;
                let is_super = matches!(physical, Key::SuperLeft | Key::SuperRight)
                    || matches!(key, Key::SuperLeft | Key::SuperRight);

                let mut handled = false;
                if alive && window_focused && (text_focused || super_down || is_super) {
                    // egui has no Zenkaku/Hankaku key: it arrives as the
                    // physical backtick key that types nothing.
                    if key == Key::Backtick && physical == Key::Backtick && pressed {
                        self.zenkaku_down = text.is_none() && modifiers.is_none();
                    }
                    let sym = if key == Key::Backtick && self.zenkaku_down {
                        KEYSYM_ZENKAKU_HANKAKU
                    } else {
                        keysym(key, modifiers.shift, text.as_deref())
                    };
                    if sym != 0 {
                        // Super shortcuts are sent even without a text field.
                        let body = (
                            sym,
                            keycode(physical),
                            modifier_state(modifiers, super_down),
                            !pressed,
                            0u32,
                        );
                        match context
                            .set_focused(true)
                            .and_then(|()| context.call("ProcessKeyEvent", &body))
                        {
                            Ok(reply) => handled = reply.body().deserialize().unwrap_or(false),
                            Err(_) => alive = false,
                        }
                    }
                }

                if matches!(physical, Key::SuperLeft) || key == Key::SuperLeft {
                    self.super_left_down = pressed;
                }
                if matches!(physical, Key::SuperRight) || key == Key::SuperRight {
                    self.super_right_down = pressed;
                }

                // The Super key itself stays, so that later filtering knows
                // that it is held.
                if handled && !is_super {
                    if text.is_some() {
                        events.next();
                    }
                } else {
                    out.push(event);
                }
                if handled {
                    context.drain_into(&mut out, SIGNAL_WAIT);
                }
            }

            context.drain_into(&mut out, Duration::ZERO);
            input.events = out;
            if !alive {
                self.context = None;
            }
        }

        /// Tells Fcitx5, at the end of a frame, whether a text field is focused
        /// and where its cursor is (to place the candidate window).
        /// `cursor` is in physical pixels.
        pub fn update(&mut self, focused: bool, cursor: Option<(i32, i32, i32, i32)>) {
            let Some(context) = &mut self.context else {
                return;
            };
            let mut result = context.set_focused(focused);
            if let Some(rect) = cursor
                && result.is_ok()
                && context.cursor_rect != Some(rect)
            {
                result = context.call("SetCursorRect", &rect).map(|_| ());
                context.cursor_rect = Some(rect);
            }
            if result.is_err() {
                self.context = None;
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux_dbus::Fcitx5Bridge;

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Key, Modifiers};

    #[test]
    fn modifier_state_has_the_super_bit() {
        assert_eq!(modifier_state(Modifiers::NONE, true), STATE_SUPER);
        assert_eq!(
            modifier_state(Modifiers::SHIFT, true),
            STATE_SUPER | STATE_SHIFT
        );
        assert_eq!(modifier_state(Modifiers::CTRL, false), STATE_CTRL);
    }

    #[test]
    fn keys_map_to_x11_keysyms_and_keycodes() {
        assert_eq!(keysym(Key::J, false, Some("j")), 0x6a);
        assert_eq!(keysym(Key::J, true, Some("J")), 0x4a);
        assert_eq!(keysym(Key::F, false, None), 0x66);
        assert_eq!(keysym(Key::F1, false, None), 0xffbe);
        assert_eq!(keysym(Key::F12, false, None), 0xffc9);
        assert_eq!(keysym(Key::Space, false, Some(" ")), 0x20);
        assert_eq!(keysym(Key::SuperLeft, false, None), 0xffeb);
        // Shift+2 types `"` on a Japanese layout.
        assert_eq!(keysym(Key::Num2, true, Some("\"")), 0x22);
        assert_eq!(keycode(Key::J), 44);
        assert_eq!(keycode(Key::Space), 65);
        assert_eq!(keycode(Key::SuperLeft), 133);
    }

    #[test]
    fn preedit_cursor_is_converted_from_bytes_to_chars() {
        let segments = vec![("にほ".to_string(), 0), ("んご".to_string(), 0)];
        assert_eq!(
            parse_preedit(&segments, 6),
            ("にほんご".to_string(), Some(2..2))
        );
        assert_eq!(parse_preedit(&segments, -1).1, None);
        assert_eq!(parse_preedit(&[], 0), (String::new(), None));
    }
}
