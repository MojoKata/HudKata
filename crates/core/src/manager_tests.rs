//! The manager's tests, on the fake driver.

use std::time::Duration;

use crate::driver::{
    Choice, Driver, Event, Key, KeyPress, MenuEntry, PressTarget, Timer, WindowRef,
};
use crate::fake::{Fake, Holder, US};
use crate::geometry::Rect;
use crate::id::HudId;
use crate::manager::{Away, Manager};
use crate::places::Display;
use crate::prefix::Modifiers;
use crate::slide::Edge;

const TEXT: i32 = 10;
const OTHER: i32 = 20;
const AT: Rect = Rect::new(100.0, 100.0, 600.0, 400.0);

fn id(c: char) -> HudId {
    HudId::from_char(c).unwrap()
}

/// TextEdit with one window, focused; another app with one; HudKata started.
fn setup() -> (Manager<Fake>, WindowRef, WindowRef) {
    let mut f = Fake::new();
    f.app(OTHER, "Finder");
    let other = f.add_window(OTHER, "Finder", Rect::new(800.0, 300.0, 500.0, 400.0));
    f.app(TEXT, "TextEdit");
    let note = f.add_window(TEXT, "note", AT);
    f.focus(TEXT, Some(note));
    let mut m = Manager::new(f);
    m.start();
    (m, note, other)
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Lets `n` ms go by, firing the timers that come due, in order.
fn wait(m: &mut Manager<Fake>, n: u64) {
    let end = m.driver().now + ms(n);
    loop {
        let due = m.driver_mut().due();
        if due.is_empty() {
            if m.driver().now >= end {
                break;
            }
            m.driver_mut().now += ms(10);
            continue;
        }
        for t in due {
            m.handle(Event::Timer(t));
        }
    }
}

fn prefix(m: &mut Manager<Fake>) {
    for _ in 0..2 {
        m.handle(Event::Flags(Modifiers::CMD));
        m.driver_mut().now += ms(50);
        m.handle(Event::Flags(Modifiers::NONE));
        m.driver_mut().now += ms(100);
    }
}

fn key(m: &mut Manager<Fake>, k: Key) {
    m.handle(Event::ModeKey(KeyPress::plain(k)));
}

/// The prefix, then `k`.
fn press(m: &mut Manager<Fake>, k: Key) {
    prefix(m);
    assert!(m.mode_open(), "HUD mode opened");
    key(m, k);
}

/// The focused window bound on the top, the picker closed.
fn bind(m: &mut Manager<Fake>) {
    press(m, Key::Up);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
}

fn hud(m: &Manager<Fake>, c: char) -> &crate::manager::Hud {
    m.hud(id(c)).expect("a HUD")
}

fn frame(m: &Manager<Fake>, w: WindowRef) -> Rect {
    m.driver().win(w).w.frame
}

#[test]
fn starting_places_the_hud_window_and_the_menu() {
    let (m, _, _) = setup();
    assert_eq!(
        m.driver().hud_window,
        Some((Rect::new(1376.0, 792.0, 64.0, 108.0), true))
    );
    let titles: Vec<_> = m
        .driver()
        .status
        .iter()
        .filter_map(|e| match e {
            MenuEntry::Item { title, .. } => Some(title.clone()),
            MenuEntry::Separator => None,
        })
        .collect();
    assert_eq!(
        titles,
        vec!["Make the front window a HUD", "Settings…", "Quit"]
    );
}

/// R3.1, R10.2, R10.5: the prefix opens HUD mode, remembering the focused window; Esc closes it.
#[test]
fn the_prefix_opens_hud_mode_and_esc_closes_it() {
    let (mut m, note, _) = setup();
    prefix(&mut m);
    assert!(m.mode_open() && m.driver().mode.is_some());
    key(&mut m, Key::Escape);
    assert!(!m.mode_open());
    assert!(
        m.driver().calls.contains(&format!("raise {}", note.0)),
        "the focus back"
    );
    // The prefix again while open closes it.
    prefix(&mut m);
    prefix(&mut m);
    assert!(!m.mode_open());
}

/// R2.1, R2.2, R3.4, R4.4: an arrow binds the focused window, docked at once on its display's usable
/// area.
#[test]
fn an_arrow_binds_the_window_docked_at_once() {
    let (mut m, note, _) = setup();
    press(&mut m, Key::Up);
    let h = hud(&m, '1');
    assert_eq!((h.edge, h.shown, h.original), (Edge::Top, true, Some(AT)));
    assert_eq!(frame(&m, note), Rect::new(420.0, 25.0, 600.0, 400.0));
    assert!(m.driver().frames.contains_key(&id('1')), "framed");
    assert_eq!(
        m.driver().picker.as_ref().map(|p| p.current),
        Some(id('1')),
        "the id picker on it"
    );
    assert!(
        m.driver().saved.as_deref().unwrap().contains("\"note\""),
        "kept"
    );
    assert!(m.driver().status.len() > 3, "in the menu bar item's menu");
    // R10.6: it closes by itself after 5 seconds.
    wait(&mut m, 5100);
    assert!(m.driver().picker.is_none());
}

/// R10.6: the mouse near it keeps it open; Enter closes it.
#[test]
fn the_picker_stays_for_the_mouse() {
    let (mut m, _, _) = setup();
    press(&mut m, Key::Up);
    m.handle(Event::PickerNear);
    wait(&mut m, 6000);
    assert!(m.driver().picker.is_some());
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    assert!(m.driver().picker.is_none() && m.picking().is_none());
}

/// R10.6: an id's key or click gives the HUD that id; a taken one can't be picked.
#[test]
fn the_picker_changes_the_id() {
    let (mut m, _, _) = setup();
    press(&mut m, Key::Up);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Char('q'))));
    assert!(m.hud(id('Q')).is_some() && m.hud(id('1')).is_none());
    assert!(m.driver().frames.contains_key(&id('Q')));
    // A second HUD can't take Q.
    let note2 = m
        .driver_mut()
        .add_window(TEXT, "second", Rect::new(50.0, 300.0, 400.0, 300.0));
    m.driver_mut().focus(TEXT, Some(note2));
    press(&mut m, Key::Down);
    m.handle(Event::PickerClick(id('Q')));
    assert_eq!(m.picking(), Some(id('1')), "Q is taken");
    m.handle(Event::PickerKey(KeyPress {
        key: Key::Char('5'),
        mods: Modifiers::CMD,
    }));
    assert_eq!(m.picking(), Some(id('1')), "with Cmd it isn't an id");
    m.handle(Event::PickerKey(KeyPress::plain(Key::Other)));
    m.handle(Event::PickerClick(id('5')));
    assert!(m.hud(id('5')).is_some());
    assert_eq!(
        m.huds().iter().map(|h| h.id).collect::<Vec<_>>(),
        vec![id('5'), id('Q')],
        "in id order"
    );
    m.handle(Event::Chose(Choice::ChangeId(id('5'))));
    m.handle(Event::PickerKey(KeyPress::plain(Key::Escape)));
    assert!(m.picking().is_none());
}

/// R3.2, R5.2, R5.3: an only window slides out with its app hidden, and back in.
#[test]
fn an_only_window_slides_out_and_in() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    let h = hud(&m, '1');
    assert!(!h.shown && h.away == Away::AppHidden);
    assert!(m.driver().out_of_sight(note) && m.driver().overlay.is_none());
    assert!(m.driver().calls.iter().any(|c| c.starts_with("slide Out")));
    assert!(!m.driver().frames.contains_key(&id('1')));
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert!(m.driver().calls.iter().any(|c| c.starts_with("slide In")));
    assert_eq!(m.driver().frontmost, Some(TEXT));
}

/// R5.2: a window with others in its app is parked in the corner, and back at its frame.
#[test]
fn a_window_with_others_is_parked() {
    let (mut m, note, _) = setup();
    m.driver_mut()
        .add_window(TEXT, "second", Rect::new(50.0, 300.0, 400.0, 300.0));
    m.driver_mut().focus(TEXT, Some(note));
    bind(&mut m);
    let docked = frame(&m, note);
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').away, Away::Parked);
    assert_eq!((frame(&m, note).x, frame(&m, note).y), (1440.0, 900.0));
    assert!(!m.driver().app_hidden(TEXT));
    // The system moves it: put back once still (R5.2).
    m.driver_mut().set_position(note, 1000.0, 500.0);
    m.handle(Event::Moved(note));
    wait(&mut m, 600);
    assert_eq!((frame(&m, note).x, frame(&m, note).y), (1440.0, 900.0));
    press(&mut m, Key::Char('1'));
    assert_eq!(frame(&m, note), docked);
}

/// R5.1: a capture that fails is tried once more; failing twice, the HUD hides at once.
#[test]
fn a_failed_picture_is_tried_again_then_hides_at_once() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.driver_mut().fail_pictures = 1;
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown);
    assert!(
        m.driver().calls.iter().any(|c| c.starts_with("slide Out")),
        "slid, the second time"
    );
    press(&mut m, Key::Char('1'));
    let slides = m
        .driver()
        .calls
        .iter()
        .filter(|c| c.starts_with("slide"))
        .count();
    m.driver_mut().fail_pictures = 2;
    press(&mut m, Key::Char('1'));
    assert!(
        !hud(&m, '1').shown && m.driver().out_of_sight(note),
        "out, at once"
    );
    assert_eq!(
        m.driver()
            .calls
            .iter()
            .filter(|c| c.starts_with("slide"))
            .count(),
        slides,
        "no slide"
    );
}

/// R3.3: sliding out gives the focus back to exactly the window that had it before the slide in.
#[test]
fn the_focus_goes_back_to_the_window_that_had_it() {
    let (mut m, note, other) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Char('1'));
    assert_eq!(m.driver().frontmost, Some(TEXT));
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('1'));
    assert_eq!(m.driver().frontmost, Some(OTHER));
    assert!(m.driver().calls.contains(&format!("raise {}", other.0)));
    assert!(m.driver().out_of_sight(note));
}

/// R3.2: a shown HUD without the focus (pinned) gets it from its id, without moving.
#[test]
fn a_pinned_hud_without_the_focus_gets_it() {
    let (mut m, note, other) = setup();
    bind(&mut m);
    m.handle(Event::TabClick(id('1')));
    assert!(hud(&m, '1').pinned);
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert_eq!(m.driver().frontmost, Some(TEXT));
    // With the focus, its id slides it out.
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown);
}

/// R4.7: the focus leaving a shown HUD slides it out once settled; not in the first 600 ms.
#[test]
fn the_focus_leaving_slides_it_out() {
    let (mut m, note, other) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    // Just after the slide in: the focus moving doesn't count.
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::FocusMoved(TEXT));
    wait(&mut m, 300);
    assert!(hud(&m, '1').shown, "too early");
    m.driver_mut().focus(TEXT, Some(note));
    wait(&mut m, 600);
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::FocusMoved(TEXT));
    assert!(
        !m.driver().frames.contains_key(&id('1')),
        "its frame goes at once"
    );
    wait(&mut m, 600);
    assert!(!hud(&m, '1').shown, "slid out once settled");
}

/// R4.7, R4.9: pinned, it stays, its frame just above its window.
#[test]
fn pinned_it_stays_when_the_focus_leaves() {
    let (mut m, note, other) = setup();
    bind(&mut m);
    m.handle(Event::Chose(Choice::Pin(id('1'))));
    wait(&mut m, 700);
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::FocusMoved(TEXT));
    wait(&mut m, 300);
    assert!(hud(&m, '1').shown);
    assert_eq!(m.driver().frames[&id('1')].above, Some(note), "lowered");
    // R4.9: a click on its tab takes the pin away and slides it out.
    m.handle(Event::TabClick(id('1')));
    assert!(!hud(&m, '1').pinned && !hud(&m, '1').shown);
}

/// R4.7: another app's panel taking the keyboard slides a shown HUD out (R5.2: parked, its app hidden
/// once the panel lets go).
#[test]
fn a_panel_taking_the_keyboard_slides_it_out_parked() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().keyboard = Some(OTHER);
    wait(&mut m, 600);
    let h = hud(&m, '1');
    assert!(
        !h.shown && h.away == Away::Parked,
        "parked, as the panel holds the keyboard"
    );
    assert!(!m.driver().app_hidden(TEXT));
    m.driver_mut().keyboard = Some(TEXT + 100);
    wait(&mut m, 300);
    assert!(m.driver().app_hidden(TEXT), "hidden once the panel let go");
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
}

/// R10.4: an id with no HUD leaves HUD mode open; R10.5: five seconds since the last key close it.
#[test]
fn hud_mode_stays_for_the_right_id_and_closes_after_a_pause() {
    let (mut m, _, _) = setup();
    prefix(&mut m);
    wait(&mut m, 4000);
    key(&mut m, Key::Char('7'));
    assert!(m.mode_open(), "no HUD 7: still open");
    wait(&mut m, 4000);
    assert!(m.mode_open(), "the pause restarted with the key");
    key(&mut m, Key::Other);
    key(&mut m, Key::Char('!'));
    key(&mut m, Key::Return);
    m.handle(Event::ModeKey(KeyPress {
        key: Key::Char('1'),
        mods: Modifiers::CTRL,
    }));
    assert!(m.mode_open());
    wait(&mut m, 5100);
    assert!(!m.mode_open());
}

/// R10.5: a click outside closes HUD mode, the focus staying where the click put it.
#[test]
fn a_click_outside_closes_hud_mode_without_moving_the_focus() {
    let (mut m, _, other) = setup();
    prefix(&mut m);
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::HudWindowResigned);
    assert!(!m.mode_open());
    assert_eq!(m.driver().frontmost, Some(OTHER));
    m.handle(Event::HudWindowResigned);
}

/// R10.1: the HUD window clicked opens HUD mode, and again closes it; its menu has Quit.
#[test]
fn the_hud_window_opens_hud_mode_and_has_quit() {
    let (mut m, _, _) = setup();
    m.handle(Event::HudWindowClick);
    assert!(m.mode_open());
    m.handle(Event::HudWindowClick);
    assert!(!m.mode_open());
    m.handle(Event::HudWindowClick);
    m.handle(Event::HudWindowMenu);
    assert!(!m.mode_open(), "its menu closes HUD mode first");
    let settings = MenuEntry::Item {
        title: "Settings…".into(),
        checked: false,
        choice: Choice::Settings,
    };
    let quit = MenuEntry::Item {
        title: "Quit HudKata".into(),
        checked: false,
        choice: Choice::Quit,
    };
    assert_eq!(m.driver().menu, Some(vec![settings, quit]));
    m.handle(Event::Chose(Choice::Settings));
    assert!(m.driver().calls.iter().any(|c| c == "settings"));
}

/// R2.5, R8.4: ⌫ gives the HUD back, its window where it was before, its picture let go.
#[test]
fn delete_gives_the_hud_back() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert!(!m.driver().pictures.is_empty());
    press(&mut m, Key::Delete);
    assert!(m.huds().is_empty());
    assert_eq!(frame(&m, note), AT);
    assert!(m.driver().pictures.is_empty(), "no picture kept");
    assert!(!m.driver().watched.contains(&note));
    // ⌦ on a window that isn't a HUD does nothing.
    press(&mut m, Key::ForwardDelete);
    assert!(m.huds().is_empty());
}

/// R10.4: an arrow on a HUD's window moves it to that edge.
#[test]
fn an_arrow_on_a_hud_moves_it() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Left);
    assert_eq!(hud(&m, '1').edge, Edge::Left);
    assert_eq!(frame(&m, note), Rect::new(0.0, 263.0, 600.0, 400.0));
    m.handle(Event::Chose(Choice::Edge(id('1'), Edge::Bottom)));
    assert_eq!(frame(&m, note), Rect::new(420.0, 500.0, 600.0, 400.0));
    press(&mut m, Key::Right);
    assert_eq!(frame(&m, note).x, 840.0);
}

/// R4.1: moved out of sight, it slides in first; too big, capped to 90% of its display.
#[test]
fn moving_an_out_of_sight_hud_brings_it_in_capped() {
    let (mut m, note, _) = setup();
    m.driver_mut().win_mut(note).w.frame = Rect::new(0.0, 25.0, 1440.0, 875.0);
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.handle(Event::Chose(Choice::Edge(id('1'), Edge::Left)));
    let f = frame(&m, note);
    assert!(hud(&m, '1').shown);
    assert_eq!((f.w, f.h), (1296.0, 810.0));
}

/// R2.6: the tab resizes, the window staying docked and centered; at least 160 × 120.
#[test]
fn the_tab_resizes_the_window_docked() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.handle(Event::TabGrab(id('1'), true));
    m.handle(Event::TabDrag(id('1'), 50.0, 30.0));
    assert_eq!(frame(&m, note), Rect::new(370.0, 25.0, 700.0, 430.0));
    m.handle(Event::Moved(note));
    m.handle(Event::TabDrag(id('1'), -2000.0, -2000.0));
    assert_eq!((frame(&m, note).w, frame(&m, note).h), (160.0, 120.0));
    m.handle(Event::TabGrab(id('1'), false));
    m.handle(Event::TabDrag(id('1'), 50.0, 30.0));
    assert_eq!(
        (frame(&m, note).w, frame(&m, note).h),
        (160.0, 120.0),
        "let go: no more"
    );
}

/// R2.6, R4.1: a bottom HUD grows taller by its tab, though its app holds a window's size to what
/// fits below it; no more than 90% of its display either way.
#[test]
fn a_bottom_hud_grows_by_its_tab_up_to_90_percent() {
    let (mut m, note, _) = setup();
    m.driver_mut().holds_to_display = true;
    press(&mut m, Key::Down);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    let before = frame(&m, note);
    assert_eq!(before.y + before.h, 900.0, "docked at the bottom");
    m.handle(Event::TabGrab(id('1'), true));
    m.handle(Event::TabDrag(id('1'), 0.0, -150.0));
    let f = frame(&m, note);
    assert_eq!((f.w, f.h), (600.0, 550.0), "taller by the drag");
    assert_eq!(f.y + f.h, 900.0, "still docked");
    m.handle(Event::TabDrag(id('1'), 2000.0, -2000.0));
    let f = frame(&m, note);
    assert_eq!((f.w, f.h), (1296.0, 810.0), "90% of 1440 × 900");
    assert_eq!(f.y + f.h, 900.0);
    m.handle(Event::TabGrab(id('1'), false));
}

/// R2.6: let go, the tab's drag has its window at the drag's size, though the window manager let
/// the last resize go.
#[test]
fn let_go_the_tab_leaves_the_drags_size() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.handle(Event::TabGrab(id('1'), true));
    m.handle(Event::TabDrag(id('1'), 50.0, 30.0));
    let asked = frame(&m, note);
    m.driver_mut().win_mut(note).w.frame = Rect::new(400.0, 25.0, 640.0, 410.0);
    m.handle(Event::TabGrab(id('1'), false));
    assert_eq!(frame(&m, note), asked);
    m.handle(Event::TabDrag(id('1'), 90.0, 90.0));
    assert_eq!(frame(&m, note), asked, "let go: no more");
}

/// R3.3, R4.7: HUD 2 brought in over HUD 1 takes the focus; HUD 1 goes as the focus left it, and
/// gives no focus back, so HUD 2 stays; told to go, HUD 2 gives the focus back past HUD 1, out of
/// sight, to the window that had it before HUD 1.
#[test]
fn a_second_hud_stays_as_the_first_goes() {
    const MAIL: i32 = 30;
    let (mut m, note, other) = setup();
    bind(&mut m);
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Down);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    // HUD 1 went as the focus left it for HUD 2's window; HUD 2, with the focus, goes by its id.
    wait(&mut m, 700);
    press(&mut m, Key::Char('2'));
    assert!(!hud(&m, '1').shown && !hud(&m, '2').shown);
    m.driver_mut().app(MAIL, "Mail");
    let mail = m
        .driver_mut()
        .add_window(MAIL, "inbox", Rect::new(50.0, 50.0, 500.0, 400.0));
    m.driver_mut().focus(MAIL, Some(mail));
    wait(&mut m, 700);
    press(&mut m, Key::Char('1'));
    assert_eq!(m.driver().frontmost, Some(TEXT));
    wait(&mut m, 700);
    press(&mut m, Key::Char('2'));
    assert_eq!(m.driver().frontmost, Some(OTHER));
    m.handle(Event::FocusMoved(TEXT));
    wait(&mut m, 1000);
    assert!(!hud(&m, '1').shown, "HUD 1 went as the focus left it");
    assert!(hud(&m, '2').shown, "HUD 2 stays");
    assert_eq!(m.driver().frontmost, Some(OTHER), "with the focus");
    press(&mut m, Key::Char('2'));
    assert!(!hud(&m, '2').shown);
    assert_eq!(m.driver().frontmost, Some(MAIL), "back past HUD 1 to Mail");
    let _ = note;
}

/// R3.3, R4.7: a HUD going as the focus left it for another app leaves the focus there, not on the
/// window that had it before the HUD came in.
#[test]
fn a_hud_going_as_the_focus_left_takes_none_back() {
    const MAIL: i32 = 30;
    let (mut m, note, other) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().app(MAIL, "Mail");
    let mail = m
        .driver_mut()
        .add_window(MAIL, "inbox", Rect::new(50.0, 50.0, 500.0, 400.0));
    m.driver_mut().focus(MAIL, Some(mail));
    wait(&mut m, 700);
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && m.driver().frontmost == Some(TEXT));
    wait(&mut m, 700);
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::FocusMoved(TEXT));
    wait(&mut m, 1000);
    assert!(!hud(&m, '1').shown);
    assert_eq!(
        m.driver().frontmost,
        Some(OTHER),
        "the focus stays where it went"
    );
    let _ = note;
}

/// R2.6: dragged away, it goes back to its edge once the mouse is up and it is still.
#[test]
fn a_dragged_window_goes_back_to_its_edge() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.driver_mut().set_position(note, 300.0, 300.0);
    m.driver_mut().mouse = true;
    m.handle(Event::Moved(note));
    m.handle(Event::Moved(note));
    wait(&mut m, 600);
    assert_eq!(frame(&m, note).y, 300.0, "the mouse still down");
    m.driver_mut().mouse = false;
    wait(&mut m, 600);
    assert_eq!(frame(&m, note), Rect::new(420.0, 25.0, 600.0, 400.0));
    // A resize by the system's own edge, still docked: kept.
    m.driver_mut().set_size(note, 600.0, 500.0);
    m.handle(Event::Resized(note));
    wait(&mut m, 600);
    assert_eq!(frame(&m, note).h, 500.0);
}

/// R2.6: a drag the system tiles goes back at the size from before.
#[test]
fn a_tiled_drag_keeps_its_size() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.handle(Event::Moved(note));
    m.driver_mut().win_mut(note).w.frame = Rect::new(0.0, 25.0, 720.0, 875.0);
    m.handle(Event::Resized(note));
    wait(&mut m, 600);
    assert_eq!(frame(&m, note), Rect::new(420.0, 25.0, 600.0, 400.0));
}

/// R2.3, R2.4: a closed window's HUD waits; its id binds the best match and slides it in, or says
/// it has gone.
#[test]
fn a_closed_window_is_found_again_or_noticed() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    assert!(hud(&m, '1').window.is_none());
    assert!(!m.driver().app_hidden(TEXT), "its app shown again");
    press(&mut m, Key::Char('1'));
    assert_eq!(
        m.driver().notices,
        vec!["HUD 1: its window has gone".to_string()]
    );
    // The same document opened again: found by its title, slid in from its edge.
    let again = m
        .driver_mut()
        .add_window(TEXT, "note", Rect::new(300.0, 300.0, 600.0, 400.0));
    press(&mut m, Key::Char('1'));
    let h = hud(&m, '1');
    assert_eq!(h.window, Some(again));
    assert!(h.shown);
    assert_eq!(frame(&m, again), Rect::new(420.0, 25.0, 600.0, 400.0));
    assert!(
        m.driver()
            .calls
            .iter()
            .filter(|c| c.starts_with("slide In"))
            .count()
            >= 1
    );
}

/// R2.3: an app quitting takes its windows' HUDs' windows with it.
#[test]
fn an_app_quitting_leaves_its_huds_waiting() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    m.handle(Event::AppQuit(TEXT));
    assert!(hud(&m, '1').window.is_none());
    let sectors = {
        prefix(&mut m);
        m.driver().mode.clone().unwrap()
    };
    assert_eq!(sectors[0].app, None, "its icon by its bundle");
}

/// R1.4, R2.8: kept across a restart: taken back and out of sight; pinned, shown.
#[test]
fn huds_are_taken_back_after_a_restart() {
    let (mut m, note, other) = setup();
    bind(&mut m);
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Up);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    m.handle(Event::Chose(Choice::Pin(id('2'))));
    m.handle(Event::Quit);
    assert!(m.driver().quit);
    let mut f = std::mem::take(m.driver_mut());
    f.quit = false;
    let mut m = Manager::new(f);
    m.start();
    let (h1, h2) = (hud(&m, '1'), hud(&m, '2'));
    assert_eq!((h1.window, h1.shown), (Some(note), false), "out of sight");
    assert_eq!(
        (h2.window, h2.shown, h2.pinned),
        (Some(other), true, true),
        "pinned: shown"
    );
    assert!(m.driver().out_of_sight(note));
    assert!(m.events.iter().any(|e| e.contains("the same window")));
}

/// R2.8: as HudKata starts, a process gone means a strong match only; a weaker one waits.
#[test]
fn after_a_restart_only_a_strong_match_is_taken() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.handle(Event::Quit);
    let mut f = std::mem::take(m.driver_mut());
    // TextEdit restarted: a new process, its window elsewhere with the same title.
    f.apps.get_mut(&TEXT).unwrap().started = 999.0;
    f.win_mut(note).w.frame = Rect::new(5.0, 5.0, 300.0, 300.0);
    let mut m = Manager::new(f);
    m.start();
    assert!(hud(&m, '1').window.is_none(), "by its title only: it waits");
    // Its frame matching is strong.
    let mut f = std::mem::take(m.driver_mut());
    f.win_mut(note).w.frame = Rect::new(420.0, 25.0, 600.0, 400.0);
    let mut m = Manager::new(f);
    m.start();
    assert_eq!(hud(&m, '1').window, Some(note));
    // Out of sight already (a crash left it so): taken as it is.
    let mut f = std::mem::take(m.driver_mut());
    f.apps.get_mut(&TEXT).unwrap().hidden = true;
    let mut m = Manager::new(f);
    m.start();
    assert_eq!(hud(&m, '1').away, Away::AppHidden);
    assert!(!hud(&m, '1').shown);
}

/// R2.8: a minimized window is left as it is.
#[test]
fn a_minimized_window_is_left_as_it_is_at_start() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.handle(Event::Quit);
    let mut f = std::mem::take(m.driver_mut());
    f.win_mut(note).w.minimized = true;
    let mut m = Manager::new(f);
    m.start();
    assert!(m.events.iter().any(|e| e.contains("minimized")));
}

/// R4.1: a HUD takes the display holding most of its window; its menu moves it to another; R6.5:
/// that display unplugged, it docks on the main one, and back when plugged in.
#[test]
fn each_hud_keeps_its_own_display() {
    let (mut m, note, _) = setup();
    let right = Display {
        key: "right".into(),
        name: "Studio".into(),
        frame: Rect::new(1440.0, 0.0, 1280.0, 800.0),
        usable: Rect::new(1440.0, 25.0, 1280.0, 775.0),
        scale: 2.0,
    };
    m.driver_mut().displays.push(right.clone());
    m.driver_mut().win_mut(note).w.frame = Rect::new(1500.0, 100.0, 600.0, 400.0);
    bind(&mut m);
    assert_eq!(hud(&m, '1').display, "right");
    assert_eq!(frame(&m, note), Rect::new(1780.0, 25.0, 600.0, 400.0));
    m.handle(Event::SectorMenu(id('1')));
    let menu = m.driver().menu.clone().unwrap();
    assert!(
        menu.iter().any(
            |e| matches!(e, MenuEntry::Item { title, checked: true, .. } if title == "Studio")
        )
    );
    m.handle(Event::Chose(Choice::Display(id('1'), "main".into())));
    assert_eq!(frame(&m, note), Rect::new(420.0, 25.0, 600.0, 400.0));
    m.handle(Event::Chose(Choice::Display(id('1'), "right".into())));
    m.driver_mut().displays.pop();
    m.handle(Event::DisplaysChanged);
    assert_eq!(
        frame(&m, note),
        Rect::new(420.0, 25.0, 600.0, 400.0),
        "on the main one"
    );
    assert_eq!(hud(&m, '1').display, "right", "still its own");
    m.driver_mut().displays.push(right);
    m.handle(Event::DisplaysChanged);
    assert_eq!(frame(&m, note).x, 1780.0, "back");
}

/// R6.1: a window too big for its display is made to fit as it slides in.
#[test]
fn a_window_too_big_is_fitted_as_it_slides_in() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().displays[0].usable = Rect::new(0.0, 25.0, 500.0, 300.0);
    press(&mut m, Key::Char('1'));
    assert_eq!(frame(&m, note), Rect::new(0.0, 25.0, 500.0, 300.0));
    assert!(hud(&m, '1').shown);
}

/// R6.3, R6.3.2: a HUD left in view on another Space is put away, parked; its id there goes to it.
#[test]
fn a_hud_left_on_another_space() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().win_mut(note).here = false;
    m.handle(Event::SpaceChanged);
    wait(&mut m, 300);
    let h = hud(&m, '1');
    assert!(!h.shown && h.away == Away::Parked);
    // Shown and on another Space: its id goes to it.
    m.driver_mut().win_mut(note).here = true;
    press(&mut m, Key::Char('1'));
    m.driver_mut().win_mut(note).here = false;
    press(&mut m, Key::Char('1'));
    assert!(m.events.iter().any(|e| e.contains("to its Space")));
}

/// R7.1: the menu bar item's menu makes the front window a HUD, and slides HUDs.
#[test]
fn the_menu_bar_items_menu() {
    let (mut m, note, _) = setup();
    m.handle(Event::Chose(Choice::MakeHud));
    assert_eq!(hud(&m, '1').window, Some(note));
    m.handle(Event::Chose(Choice::MakeHud));
    assert_eq!(m.huds().len(), 1, "already a HUD");
    let first = m.driver().status[0].clone();
    assert!(matches!(first, MenuEntry::Item { title, .. } if title == "1  TextEdit — note"));
    m.handle(Event::Chose(Choice::Toggle(id('1'))));
    m.handle(Event::Chose(Choice::Toggle(id('1'))));
    m.handle(Event::Chose(Choice::Remove(id('1'))));
    assert!(m.huds().is_empty());
}

/// R7.3: quitting brings every window back.
#[test]
fn quitting_brings_every_window_back() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert!(m.driver().out_of_sight(note));
    prefix(&mut m);
    m.handle(Event::ModeKey(KeyPress {
        key: Key::Char('q'),
        mods: Modifiers::CMD,
    }));
    assert!(!m.driver().out_of_sight(note) && m.driver().quit);
}

/// R4.9: a press on another window hides the frame at once; on the HUD's own, it stays.
#[test]
fn a_press_elsewhere_hides_the_frame() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    m.driver_mut().press = Some(PressTarget::Keeps);
    m.handle(Event::MouseDown(500.0, 200.0));
    assert!(m.driver().frames.contains_key(&id('1')));
    m.driver_mut().press = Some(PressTarget::Other);
    m.handle(Event::MouseDown(900.0, 600.0));
    assert!(!m.driver().frames.contains_key(&id('1')));
}

/// R10.3: sectors click and pop up their HUD's menu; Pin leaves HUD mode open.
#[test]
fn sectors_and_their_menu() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    prefix(&mut m);
    m.handle(Event::SectorClick(id('1')));
    assert!(!m.mode_open() && m.driver().out_of_sight(note));
    prefix(&mut m);
    m.handle(Event::SectorMenu(id('1')));
    m.handle(Event::Chose(Choice::Pin(id('1'))));
    assert!(m.mode_open() && hud(&m, '1').pinned);
    m.handle(Event::Chose(Choice::Pin(id('1'))));
    m.handle(Event::TabMenu(id('1')));
    let menu = m.driver().menu.clone().unwrap();
    assert_eq!(
        menu.len(),
        9,
        "four edges, Pin, Change id, Remove, and lines: {menu:?}"
    );
}

/// R10.1: the HUD window follows the Dock, every few seconds.
#[test]
fn the_hud_window_follows_the_dock() {
    let (mut m, _, _) = setup();
    m.driver_mut().dock = Some(Rect::new(100.0, 830.0, 1340.0, 70.0));
    wait(&mut m, 3100);
    assert_eq!(
        m.driver().hud_window,
        Some((Rect::new(1376.0, 722.0, 64.0, 108.0), false))
    );
}

/// R1.4: written only when something changed.
#[test]
fn the_huds_are_written_only_when_changed() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    let n = m.driver().saves;
    wait(&mut m, 7000);
    assert_eq!(m.driver().saves, n);
}

#[test]
fn keys_and_events_that_do_nothing() {
    let (mut m, note, _) = setup();
    key(&mut m, Key::Up);
    assert!(m.huds().is_empty(), "HUD mode closed: keys do nothing");
    m.handle(Event::KeyDown);
    m.handle(Event::TabClick(id('9')));
    m.handle(Event::Moved(WindowRef(9999)));
    m.handle(Event::Closed(WindowRef(9999)));
    m.handle(Event::Chose(Choice::Edge(id('9'), Edge::Left)));
    m.handle(Event::Timer(Timer::Redock(id('9'))));
    m.handle(Event::Timer(Timer::Repark(id('9'))));
    m.handle(Event::Timer(Timer::Settle(id('9'), 1)));
    m.handle(Event::Timer(Timer::CloseMode(99)));
    m.handle(Event::PickerClick(id('1')));
    m.handle(Event::SectorMenu(id('9')));
    // No window focused: an arrow binds nothing.
    m.driver_mut().keyboard = None;
    m.driver_mut().frontmost = Some(US);
    press(&mut m, Key::Up);
    m.handle(Event::Chose(Choice::MakeHud));
    assert!(m.huds().is_empty());
    let _ = note;
}

/// R2.2: 36 HUDs at most.
#[test]
fn thirty_six_huds_at_most() {
    let (mut m, _, _) = setup();
    for n in 0..37 {
        let w =
            m.driver_mut()
                .add_window(TEXT, &format!("w{n}"), Rect::new(10.0, 40.0, 300.0, 200.0));
        m.driver_mut().focus(TEXT, Some(w));
        bind(&mut m);
    }
    assert_eq!(m.huds().len(), 36);
    assert!(m.events.iter().any(|e| e.contains("36 HUDs already")));
}

#[test]
fn the_report_says_what_it_holds() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    let r: serde_json::Value = serde_json::from_str(&m.report()).unwrap();
    assert_eq!(r["huds"][0]["id"], "1");
    assert_eq!(r["huds"][0]["shown"], true);
    assert_eq!(r["modeOpen"], false);
    assert!(r["events"].as_array().unwrap().len() > 2);
}

/// R4.8, R5.3: the picture over the window without its shadow, then with it as the window goes; back
/// in, the window's own shadow back before the picture goes.
#[test]
fn the_picture_has_the_windows_shadow() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    let calls = m.driver().calls.clone();
    let over = calls
        .iter()
        .position(|c| c.starts_with("overlay") && c.ends_with("shadow false"))
        .unwrap();
    let shadow = calls.iter().position(|c| c == "shadow true").unwrap();
    let slide = calls
        .iter()
        .position(|c| c.starts_with("slide Out"))
        .unwrap();
    assert!(over < shadow && shadow < slide, "{calls:?}");
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('1'));
    let calls = m.driver().calls.clone();
    let slide = calls
        .iter()
        .position(|c| c.starts_with("slide In"))
        .unwrap();
    let back = calls.iter().position(|c| c == "shadow false").unwrap();
    assert!(slide < back, "{calls:?}");
}

/// R10.5: opened by the prefix, HUD mode closes after a pause; a key that doesn't act starts the
/// pause again.
#[test]
fn hud_mode_by_the_prefix_closes_after_a_pause() {
    let (mut m, _, _) = setup();
    prefix(&mut m);
    wait(&mut m, 4_000);
    key(&mut m, Key::Char('7'));
    wait(&mut m, 4_000);
    assert!(m.mode_open(), "the key started the pause again");
    wait(&mut m, 1_100);
    assert!(!m.mode_open());
}

/// R10.5: opened by a click on the HUD window, HUD mode waits, a key that doesn't act too.
#[test]
fn hud_mode_by_a_click_waits() {
    let (mut m, _, _) = setup();
    m.handle(Event::HudWindowClick);
    key(&mut m, Key::Char('7'));
    wait(&mut m, 12_000);
    assert!(m.mode_open());
    assert!(m.report().contains(r#""modeWaits":true"#));
    m.handle(Event::HudWindowClick);
    prefix(&mut m);
    wait(&mut m, 5_100);
    assert!(
        !m.mode_open(),
        "closed and opened again by the prefix, it doesn't wait"
    );
}

/// R10.3, R10.5: the mouse onto the rings, HUD mode waits; resting on a sector, its label is the
/// HUD's line in the menu bar item's menu; off HUD mode, the mouse does nothing.
#[test]
fn the_mouse_on_the_rings_holds_hud_mode_open() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    m.handle(Event::ModePointer(Some(id('1'))));
    assert!(
        m.report().contains(r#""hovered":null"#),
        "HUD mode closed: no hover"
    );
    prefix(&mut m);
    let hint = m.driver().mode.as_ref().unwrap()[0].hint.clone();
    assert_eq!(hint, "1  TextEdit — note");
    wait(&mut m, 3_000);
    m.handle(Event::ModePointer(None));
    m.handle(Event::ModePointer(Some(id('1'))));
    wait(&mut m, 10_000);
    assert!(m.mode_open());
    let r = m.report();
    assert!(r.contains(r#""hovered":"1""#), "{r}");
    assert!(r.contains(r#""hint":"1  TextEdit — note""#), "{r}");
    m.handle(Event::ModeKey(KeyPress::plain(Key::Escape)));
    assert!(!m.mode_open());
    assert!(m.report().contains(r#""hovered":null"#));
}

/// R5.2, A4.1: where the platform hides no apps (Linux), an only window is parked past every display,
/// out of the taskbar and the switcher while it's there, and listed again as it slides back in.
#[test]
fn where_apps_cant_be_hidden_an_only_window_is_parked_unlisted() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    let h = hud(&m, '1');
    assert!(!h.shown && h.away == Away::Parked, "{:?}", h.away);
    assert!(!m.driver().app_hidden(TEXT));
    assert_eq!(frame(&m, note).x, 1540.0, "past the display's right");
    assert!(m.driver().unlisted.contains(&note));
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown);
    assert!(frame(&m, note).x < 1440.0);
    assert!(!m.driver().unlisted.contains(&note));
}

/// R7.3, A4.1: quitting brings a parked window back, listed again.
#[test]
fn quitting_lists_a_parked_window_again() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert!(m.driver().unlisted.contains(&note));
    m.restore_all();
    assert!(!m.driver().unlisted.contains(&note));
    assert!(frame(&m, note).x < 1440.0);
}

/// R3.6: on Linux the prefix is Ctrl, Ctrl; Cmd, Cmd then does nothing.
#[test]
fn the_prefix_can_be_ctrl_ctrl() {
    let (mut m, _, _) = setup();
    m.set_prefix(crate::prefix::Modifier::Ctrl);
    prefix(&mut m);
    assert!(!m.mode_open(), "Cmd, Cmd isn't the prefix now");
    for _ in 0..2 {
        m.handle(Event::Flags(Modifiers::CTRL));
        m.driver_mut().now += ms(50);
        m.handle(Event::Flags(Modifiers::NONE));
        m.driver_mut().now += ms(100);
    }
    assert!(m.mode_open());
}

/// R7.2, R3.6: the settings set the prefix, or none; the changes asked for are made once each.
#[test]
fn settings_set_the_prefix_and_requests_move_a_hud() {
    use crate::settings::{Request, Settings};
    let (mut m, note, _) = setup();
    bind(&mut m);
    let none = Settings {
        prefix: Some("none".into()),
    };
    m.handle(Event::Configure(none, crate::prefix::Modifier::Cmd));
    prefix(&mut m);
    assert!(!m.mode_open(), "no prefix");
    m.handle(Event::Requested(vec![Request::Edge {
        id: "1".into(),
        edge: "left".into(),
    }]));
    assert_eq!(hud(&m, '1').edge, Edge::Left);
    assert_eq!(frame(&m, note).x, 0.0, "docked on the left");
    m.handle(Event::Configure(
        Settings::default(),
        crate::prefix::Modifier::Cmd,
    ));
    prefix(&mut m);
    assert!(m.mode_open(), "back to the default prefix");
}

/// R7.2, R4.9: a pin asked for is what the HUD is to be: asked twice, it stays pinned; a request for
/// a HUD that's gone does nothing.
#[test]
fn a_pin_request_sets_the_pin_once() {
    use crate::settings::Request;
    let (mut m, _, _) = setup();
    bind(&mut m);
    let pin = |on: bool| Request::Pin {
        id: "1".into(),
        pinned: on,
    };
    m.handle(Event::Requested(vec![pin(true), pin(true)]));
    assert!(hud(&m, '1').pinned);
    m.handle(Event::Requested(vec![pin(false)]));
    assert!(!hud(&m, '1').pinned);
    let before = m.driver().calls.len();
    m.handle(Event::Requested(vec![Request::Edge {
        id: "7".into(),
        edge: "left".into(),
    }]));
    assert_eq!(m.driver().calls.len(), before, "no HUD 7: nothing done");
}

/// R3.6: Scroll Lock, or Pause, chosen as the prefix, is taken from the apps, and one tap of it opens
/// and closes HUD mode; the modifiers' taps then don't; back to a modifier, the key is given back.
#[test]
fn a_single_tap_key_can_be_the_prefix() {
    use crate::prefix::Solo;
    use crate::settings::Settings;
    let (mut m, _, _) = setup();
    assert_eq!(m.driver().solo, None);
    let set = |m: &mut Manager<Fake>, p: &str| {
        m.handle(Event::Configure(
            Settings {
                prefix: Some(p.into()),
            },
            crate::prefix::Modifier::Cmd,
        ))
    };
    set(&mut m, "scrolllock");
    assert_eq!(m.driver().solo, Some(Solo::ScrollLock));
    prefix(&mut m);
    assert!(!m.mode_open(), "Cmd, Cmd isn't the prefix now");
    let tap = |m: &mut Manager<Fake>, k: Solo| {
        m.handle(Event::Solo(k, true));
        m.driver_mut().now += ms(60);
        m.handle(Event::Solo(k, false));
        m.driver_mut().now += ms(100);
    };
    tap(&mut m, Solo::Pause);
    assert!(!m.mode_open(), "Pause isn't the prefix");
    tap(&mut m, Solo::ScrollLock);
    assert!(m.mode_open());
    tap(&mut m, Solo::ScrollLock);
    assert!(!m.mode_open());
    set(&mut m, "pause");
    assert_eq!(m.driver().solo, Some(Solo::Pause));
    tap(&mut m, Solo::Pause);
    assert!(m.mode_open());
    set(&mut m, "ctrl");
    assert_eq!(m.driver().solo, None, "given back");
    set(&mut m, "none");
    assert_eq!(m.driver().solo, None);
}

// MARK: The rolodex (R10.7)

const MAIL: i32 = 30;

/// Three HUDs: 1, KWrite's note, shown with the focus; 2, a second window, slid out; 3, a window that
/// has gone. The mouse on the main display.
fn three_huds() -> (Manager<Fake>, WindowRef, WindowRef) {
    let (mut m, note, _) = setup();
    bind(&mut m);
    let second = m
        .driver_mut()
        .add_window(TEXT, "second", Rect::new(50.0, 300.0, 400.0, 300.0));
    m.driver_mut().focus(TEXT, Some(second));
    press(&mut m, Key::Down);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    press(&mut m, Key::Char('2'));
    assert!(!hud(&m, '2').shown);
    m.driver_mut().app(MAIL, "Mail");
    let inbox = m
        .driver_mut()
        .add_window(MAIL, "Inbox", Rect::new(300.0, 200.0, 500.0, 400.0));
    m.driver_mut().focus(MAIL, Some(inbox));
    press(&mut m, Key::Left);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    m.driver_mut().win_mut(inbox).closed = true;
    m.handle(Event::Closed(inbox));
    assert!(hud(&m, '3').window.is_none());
    m.driver_mut().focus(TEXT, Some(note));
    m.driver_mut().pointer = (700.0, 400.0);
    (m, note, second)
}

fn rkey(m: &mut Manager<Fake>, k: Key) {
    m.handle(Event::RolodexKey(KeyPress::plain(k)));
}

fn selected(m: &Manager<Fake>) -> Option<HudId> {
    m.rolodex().map(|(_, s)| s)
}

/// R10.7: TAB in HUD mode closes it and opens the rolodex: every HUD a card in id order, the first
/// selected; a HUD in view its picture taken now, one out of sight the one it took as it slid out, one
/// whose window has gone its app's icon.
#[test]
fn tab_opens_the_rolodex_with_every_hud_a_card() {
    let (mut m, _, _) = three_huds();
    let held = m.driver().pictures.clone();
    press(&mut m, Key::Tab);
    assert!(!m.mode_open() && m.driver().mode.is_none());
    let (ids, sel) = m.rolodex().expect("open");
    assert_eq!((ids, sel), (&[id('1'), id('2'), id('3')][..], id('1')));
    let view = m.driver().rolodex.clone().expect("drawn");
    assert_eq!(view.selected, 0);
    assert_eq!(view.display.key, "main");
    let pics: Vec<_> = view.cards.iter().map(|c| c.picture.map(|p| p.0)).collect();
    let fresh = pics[0].expect("HUD 1, in view: a picture now");
    assert!(!held.contains(&fresh) && m.driver().pictures.contains(&fresh));
    assert!(held.contains(&pics[1].expect("HUD 2, out: its own")));
    assert_eq!(pics[2], None, "HUD 3: its window has gone");
    assert_eq!(view.cards[2].app, None);
    assert_eq!(view.cards[2].bundle.as_deref(), Some("com.example.Mail"));
    assert_eq!(view.cards[0].app, Some(TEXT));
    assert!(
        m.report()
            .contains("\"rolodex\":{\"cards\":[\"1\",\"2\",\"3\"]")
    );
    // It has the keyboard: a shown HUD's focus isn't judged gone meanwhile (R4.7).
    m.handle(Event::FocusMoved(TEXT));
    wait(&mut m, 1000);
    assert!(hud(&m, '1').shown);
}

/// R10.7: ↓, TAB and the wheel roll forward, ↑ and Shift+TAB back, round the deck, each animated.
#[test]
fn the_keys_and_the_wheel_roll_the_rolodex_round() {
    let (mut m, _, _) = three_huds();
    press(&mut m, Key::Tab);
    rkey(&mut m, Key::Down);
    assert_eq!(selected(&m), Some(id('2')));
    rkey(&mut m, Key::Tab);
    assert_eq!(selected(&m), Some(id('3')));
    rkey(&mut m, Key::Tab);
    assert_eq!(selected(&m), Some(id('1')), "round to the first");
    rkey(&mut m, Key::Up);
    assert_eq!(selected(&m), Some(id('3')), "round to the last");
    m.handle(Event::RolodexKey(KeyPress {
        key: Key::Tab,
        mods: Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
    }));
    assert_eq!(selected(&m), Some(id('2')));
    m.handle(Event::RolodexScroll(-1));
    assert_eq!(selected(&m), Some(id('1')));
    m.handle(Event::RolodexScroll(2));
    assert_eq!(selected(&m), Some(id('3')));
    assert_eq!(m.driver().rolls, vec![1, 1, 1, -1, -1, -1, 2]);
    rkey(&mut m, Key::Char('x'));
    rkey(&mut m, Key::Left);
    assert_eq!(selected(&m), Some(id('3')), "other keys do nothing");
    assert!(m.rolodex().is_some());
}

/// R10.7, R3.2, R8.4: Enter slides in the card in front, as its id would; the rolodex closes, the
/// picture taken for it dropped.
#[test]
fn enter_slides_in_the_selected_hud() {
    let (mut m, _, second) = three_huds();
    press(&mut m, Key::Tab);
    let fresh = m.driver().rolodex.as_ref().unwrap().cards[0]
        .picture
        .unwrap()
        .0;
    rkey(&mut m, Key::Down);
    rkey(&mut m, Key::Return);
    assert!(m.rolodex().is_none() && m.driver().rolodex.is_none());
    assert!(hud(&m, '2').shown && !m.driver().out_of_sight(second));
    assert!(!m.driver().pictures.contains(&fresh), "dropped");
    // Closed, its events do nothing.
    rkey(&mut m, Key::Return);
    m.handle(Event::RolodexScroll(1));
    m.handle(Event::RolodexClick(Some(id('1'))));
    assert!(hud(&m, '1').shown && hud(&m, '2').shown);
}

/// R10.7: a click on a card chooses it, as Enter; a HUD whose window has gone is bound again, as its
/// id would.
#[test]
fn a_click_on_a_card_chooses_it() {
    let (mut m, _, second) = three_huds();
    press(&mut m, Key::Tab);
    m.handle(Event::RolodexClick(Some(id('2'))));
    assert!(m.rolodex().is_none());
    assert!(hud(&m, '2').shown && !m.driver().out_of_sight(second));
    press(&mut m, Key::Tab);
    m.handle(Event::RolodexClick(Some(id('3'))));
    assert!(m.rolodex().is_none());
    assert!(hud(&m, '3').window.is_none(), "still gone: nothing to bind");
    assert_eq!(
        m.driver().notices,
        vec!["HUD 3: its window has gone".to_string()]
    );
    // Its window opened again: a click on its card binds it again and slides it in, as its id would.
    let again = m
        .driver_mut()
        .add_window(MAIL, "Inbox", Rect::new(300.0, 200.0, 500.0, 400.0));
    press(&mut m, Key::Tab);
    m.handle(Event::RolodexClick(Some(id('3'))));
    assert!(m.rolodex().is_none());
    let h = hud(&m, '3');
    assert_eq!(h.window, Some(again), "bound again");
    assert!(h.shown && !m.driver().out_of_sight(again));
}

/// R10.7, R10.5: Esc, or a click outside the cards, closes it, the focus back to the window HUD mode
/// had it from; another window taking the keyboard closes it, leaving the focus there.
#[test]
fn esc_or_a_click_outside_closes_the_rolodex() {
    let (mut m, note, other) = three_huds();
    press(&mut m, Key::Tab);
    m.driver_mut().calls.clear();
    rkey(&mut m, Key::Escape);
    assert!(m.rolodex().is_none() && m.driver().rolodex.is_none());
    assert!(m.driver().calls.contains(&format!("raise {}", note.0)));
    assert!(hud(&m, '1').shown && !hud(&m, '2').shown, "nothing slid");
    press(&mut m, Key::Tab);
    m.handle(Event::RolodexClick(None));
    assert!(m.rolodex().is_none());
    press(&mut m, Key::Tab);
    m.driver_mut().calls.clear();
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::RolodexResigned);
    assert!(m.rolodex().is_none());
    assert!(!m.driver().calls.iter().any(|c| c.starts_with("raise")));
    // HUD mode's own resigning doesn't close it.
    press(&mut m, Key::Tab);
    m.handle(Event::HudWindowResigned);
    assert!(m.rolodex().is_some());
}

/// R10.7: the prefix, or a click on the HUD window, closes it, as Esc; so does quitting.
#[test]
fn the_prefix_closes_the_rolodex() {
    let (mut m, _, _) = three_huds();
    press(&mut m, Key::Tab);
    prefix(&mut m);
    assert!(
        m.rolodex().is_none() && !m.mode_open(),
        "closed, HUD mode not opened"
    );
    press(&mut m, Key::Tab);
    m.handle(Event::HudWindowClick);
    assert!(m.rolodex().is_none() && !m.mode_open());
    press(&mut m, Key::Tab);
    m.handle(Event::Quit);
    assert!(m.driver().rolodex.is_none() && m.driver().quit);
}

/// R10.7: Shift+TAB opens it on the last card; with no HUDs, TAB leaves HUD mode open.
#[test]
fn shift_tab_opens_on_the_last_and_no_huds_none() {
    let (mut m, _, _) = setup();
    press(&mut m, Key::Tab);
    assert!(m.rolodex().is_none() && m.mode_open(), "no HUDs");
    key(&mut m, Key::Escape);
    let (mut m, _, _) = three_huds();
    prefix(&mut m);
    m.handle(Event::ModeKey(KeyPress {
        key: Key::Tab,
        mods: Modifiers {
            shift: true,
            ..Modifiers::NONE
        },
    }));
    assert_eq!(selected(&m), Some(id('3')));
    assert_eq!(m.driver().rolodex.as_ref().unwrap().selected, 2);
}

/// R10.7: one card doesn't roll.
#[test]
fn one_card_does_not_roll() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Tab);
    rkey(&mut m, Key::Down);
    m.handle(Event::RolodexScroll(1));
    assert_eq!(selected(&m), Some(id('1')));
    assert!(m.driver().rolls.is_empty());
}

/// R10.7: it opens on the display under the mouse.
#[test]
fn the_rolodex_opens_on_the_display_under_the_mouse() {
    let (mut m, _, _) = three_huds();
    m.driver_mut().displays.push(Display {
        key: "right".into(),
        name: "Studio".into(),
        frame: Rect::new(1440.0, 0.0, 1280.0, 800.0),
        usable: Rect::new(1440.0, 25.0, 1280.0, 775.0),
        scale: 2.0,
    });
    m.driver_mut().pointer = (2000.0, 300.0);
    press(&mut m, Key::Tab);
    assert_eq!(m.driver().rolodex.as_ref().unwrap().display.key, "right");
    rkey(&mut m, Key::Escape);
    m.driver_mut().displays.clear();
    press(&mut m, Key::Tab);
    assert!(m.rolodex().is_none(), "no display: none");
    assert!(
        m.mode_open() && m.driver().mode.is_some(),
        "HUD mode stays open"
    );
    assert_eq!(m.driver().grab, Some(Holder::Mode), "with the keyboard");
}

/// R10.7: anything else of HudKata's taking the keyboard or the mouse (a HUD's menu, from its tab or
/// its sector; a click on its tab; the id picker; a menu's choice) closes the rolodex, so it never
/// stays open without the keyboard; the focus is left where that goes.
#[test]
fn anything_else_taking_input_closes_the_rolodex() {
    let (mut m, _, _) = three_huds();
    let closed = |m: &Manager<Fake>| m.rolodex().is_none() && m.driver().rolodex.is_none();
    for e in [
        Event::TabMenu(id('1')),
        Event::SectorMenu(id('2')),
        Event::HudWindowMenu,
    ] {
        press(&mut m, Key::Tab);
        assert_eq!(m.driver().grab, Some(Holder::Rolodex));
        m.driver_mut().calls.clear();
        m.handle(e.clone());
        assert!(closed(&m), "{e:?}");
        assert_eq!(m.driver().grab, Some(Holder::Menu), "{e:?}");
        assert!(!m.driver().calls.iter().any(|c| c.starts_with("raise")));
        m.driver_mut().menu_closed();
        assert_eq!(
            m.driver().grab,
            None,
            "{e:?}: the keyboard back to the apps"
        );
    }
    for e in [Event::TabGrab(id('1'), true), Event::TabClick(id('1'))] {
        press(&mut m, Key::Tab);
        m.handle(e.clone());
        assert!(closed(&m), "{e:?}");
        assert_eq!(m.driver().grab, None, "{e:?}");
    }
    press(&mut m, Key::Tab);
    m.handle(Event::Chose(Choice::ChangeId(id('2'))));
    assert!(closed(&m) && m.picking() == Some(id('2')));
    assert_eq!(m.driver().grab, Some(Holder::Picker));
}

/// R10.7: every way the rolodex closes gives the keyboard back.
#[test]
fn every_way_the_rolodex_closes_lets_the_keyboard_go() {
    let (mut m, _, _) = three_huds();
    type Close = Box<dyn Fn(&mut Manager<Fake>)>;
    let ways: Vec<(&str, Close)> = vec![
        ("Esc", Box::new(|m| rkey(m, Key::Escape))),
        ("Enter", Box::new(|m| rkey(m, Key::Return))),
        (
            "a click on a card",
            Box::new(|m| m.handle(Event::RolodexClick(Some(id('2'))))),
        ),
        (
            "a click outside",
            Box::new(|m| m.handle(Event::RolodexClick(None))),
        ),
        ("resigned", Box::new(|m| m.handle(Event::RolodexResigned))),
        ("the prefix", Box::new(prefix)),
        (
            "the HUD window",
            Box::new(|m| m.handle(Event::HudWindowClick)),
        ),
    ];
    for (name, close) in ways {
        press(&mut m, Key::Tab);
        assert_eq!(m.driver().grab, Some(Holder::Rolodex), "{name}");
        close(&mut m);
        assert!(m.rolodex().is_none(), "{name}");
        assert_eq!(m.driver().grab, None, "{name}");
    }
    press(&mut m, Key::Tab);
    m.handle(Event::Quit);
    assert_eq!(m.driver().grab, None, "quitting");
}

/// The fake's grab model gives the keyboard back as the Linux driver does: a menu keeps it while it's
/// open; then the rolodex, the id picker, HUD mode; else the apps.
#[test]
fn the_fake_gives_the_keyboard_back_as_linux_does() {
    let mut f = Fake::new();
    let picker = || crate::driver::PickerView {
        center: (100.0, 100.0),
        current: id('1'),
        used: vec![],
    };
    f.open_mode(vec![]);
    f.open_picker(picker());
    f.menu(vec![]);
    f.close_picker();
    assert_eq!(f.grab, Some(Holder::Menu), "the menu keeps it");
    f.menu_closed();
    assert_eq!(f.grab, Some(Holder::Mode));
    f.open_picker(picker());
    f.close_mode();
    assert_eq!(f.grab, Some(Holder::Picker));
    f.close_picker();
    assert_eq!(f.grab, None);
    f.open_rolodex(crate::driver::RolodexView {
        display: f.displays[0].clone(),
        cards: vec![],
        selected: 0,
    });
    f.menu(vec![]);
    f.menu_closed();
    assert_eq!(f.grab, Some(Holder::Rolodex));
}
