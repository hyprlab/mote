//! The interface's input as RDP's fast-path input events. IronRDP's input
//! database turns each into the event the server expects; the interface
//! has already dropped what wouldn't change anything.

use ironrdp_input::{Database, MouseButton, MousePosition, Operation, Scancode, WheelRotations};
use ironrdp_pdu::input::fast_path::{FastPathInputEvent, KeyboardFlags};

use crate::remote::input::{Button, Input};

pub(super) fn events(database: &mut Database, input: Vec<Input>) -> Vec<FastPathInputEvent> {
    let mut events = Vec::new();
    for input in input {
        tracing::trace!(?input, "input");
        let operation = match input {
            Input::Key { key, down } => {
                let code = Scancode::from_u16(key.scancode);
                if down && database.is_key_pressed(code) {
                    // A held key's repeat is another press alone. The
                    // database would let go of the key first, and a held
                    // key would look tapped to a game or a button.
                    let (extended, code) = code.as_u8();
                    let mut flags = KeyboardFlags::empty();
                    flags.set(KeyboardFlags::EXTENDED, extended);
                    events.push(FastPathInputEvent::KeyboardEvent(flags, code));
                    continue;
                }
                if down {
                    Operation::KeyPressed(code)
                } else {
                    Operation::KeyReleased(code)
                }
            }
            Input::Pointer { x, y } => Operation::MouseMove(MousePosition { x, y }),
            Input::Button { button, down } => {
                let button = match button {
                    Button::Left => MouseButton::Left,
                    Button::Middle => MouseButton::Middle,
                    Button::Right => MouseButton::Right,
                    Button::Back => MouseButton::X1,
                    Button::Forward => MouseButton::X2,
                };
                if down {
                    Operation::MouseButtonPressed(button)
                } else {
                    Operation::MouseButtonReleased(button)
                }
            }
            Input::Wheel { vertical, units } => Operation::WheelRotations(WheelRotations {
                is_vertical: vertical,
                rotation_units: units,
            }),
            Input::Locks { caps, num, scroll } => {
                events.push(ironrdp_input::synchronize_event(scroll, num, caps, false));
                continue;
            }
        };
        events.extend(database.apply([operation]));
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::input::Key;

    #[test]
    fn a_held_key_repeats_without_being_let_go_of() {
        let mut database = Database::new();
        let mut sent = |scancode, down| {
            let key = Key {
                scancode,
                keysym: 0,
            };
            events(&mut database, vec![Input::Key { key, down }])
        };
        // Backspace, and Delete, an extended key.
        for (scancode, flags, code) in [
            (0x0E, KeyboardFlags::empty(), 0x0E),
            (0xE053, KeyboardFlags::EXTENDED, 0x53),
        ] {
            let press = [FastPathInputEvent::KeyboardEvent(flags, code)];
            assert_eq!(sent(scancode, true), press);
            assert_eq!(sent(scancode, true), press);
            assert_eq!(
                sent(scancode, false),
                [FastPathInputEvent::KeyboardEvent(
                    flags | KeyboardFlags::RELEASE,
                    code
                )]
            );
        }
    }
}
