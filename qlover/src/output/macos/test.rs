use super::*;

#[test]
fn ansi_keycode_finds_both_levels() {
    assert_eq!(ansi_keycode('c'), Some((KeyCode::ANSI_C, false)));
    assert_eq!(ansi_keycode('C'), Some((KeyCode::ANSI_C, true)));
    assert_eq!(ansi_keycode('/'), Some((KeyCode::ANSI_SLASH, false)));
    assert_eq!(ansi_keycode('?'), Some((KeyCode::ANSI_SLASH, true)));
    assert_eq!(ansi_keycode('é'), None);
}

#[test]
fn event_flags_maps_each_modifier() {
    assert_eq!(
        event_flags(Modifiers::empty()),
        CGEventFlags::CGEventFlagNull
    );
    assert_eq!(
        event_flags(Modifiers::SUPER | Modifiers::SHIFT),
        CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagShift
    );
}
