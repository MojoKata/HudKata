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
use crate::slide::{Direction, Edge, FADE};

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

/// The modifiers held changed to `held`, now.
fn flags(m: &mut Manager<Fake>, held: Modifiers) {
    let now = m.driver().now;
    m.handle(Event::Flags(held, now));
}

fn prefix(m: &mut Manager<Fake>) {
    for _ in 0..2 {
        flags(m, Modifiers::CMD);
        m.driver_mut().now += ms(50);
        flags(m, Modifiers::NONE);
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
        vec!["Make the front window a HUD", "Settings…", "Quit HudKata"]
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

/// R2.3, R2.4: a closed window's HUD waits; its id binds the best match and slides it in, or, its
/// app running with no window, asks it for one, and says it has gone if none comes in 10 s.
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
    assert!(
        m.driver()
            .calls
            .contains(&"reopen 10 com.example.TextEdit".to_string()),
        "its app asked for a window"
    );
    assert!(hud(&m, '1').launching());
    wait(&mut m, 9_800);
    assert!(m.driver().notices.is_empty(), "waited for");
    wait(&mut m, 400);
    assert!(!hud(&m, '1').launching());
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
        flags(&mut m, Modifiers::CTRL);
        m.driver_mut().now += ms(50);
        flags(&mut m, Modifiers::NONE);
        m.driver_mut().now += ms(100);
    }
    assert!(m.mode_open());
}

/// R3.6: the taps are timed by when the keys moved, not by when the core gets to them. A quick
/// Ctrl, Ctrl (each tap 40 ms, 120 ms apart) whose every change is handled 400 ms after the one
/// before it, the driver busy drawing between (a sector's label showing), still closes HUD mode
/// opened by a click; a tap the keys held 300 ms, handled at once, still isn't one.
#[test]
fn a_quick_prefix_handled_late_is_still_the_prefix() {
    let (mut m, _, _) = setup();
    m.set_prefix(crate::prefix::Modifier::Ctrl);
    m.handle(Event::HudWindowClick);
    assert!(m.mode_open());
    let base = m.driver().now;
    for (held, at) in [
        (Modifiers::CTRL, 0),
        (Modifiers::NONE, 40),
        (Modifiers::CTRL, 160),
        (Modifiers::NONE, 200),
    ] {
        m.handle(Event::Flags(held, base + ms(at)));
        m.driver_mut().now += ms(400);
    }
    assert!(!m.mode_open(), "the prefix closed HUD mode");
    let base = m.driver().now;
    for (held, at) in [
        (Modifiers::CTRL, 0),
        (Modifiers::NONE, 300),
        (Modifiers::CTRL, 400),
        (Modifiers::NONE, 440),
    ] {
        m.handle(Event::Flags(held, base + ms(at)));
    }
    assert!(!m.mode_open(), "a held tap isn't one, handled at once");
    // The single-tap key the same: a quick tap handled late is the prefix.
    use crate::prefix::Solo;
    m.handle(Event::Configure(
        crate::settings::Settings {
            prefix: Some("pause".into()),
            ..Default::default()
        },
        crate::prefix::Modifier::Ctrl,
    ));
    let base = m.driver().now;
    m.handle(Event::Solo(Solo::Pause, true, base));
    m.driver_mut().now += ms(400);
    m.handle(Event::Solo(Solo::Pause, false, base + ms(60)));
    assert!(m.mode_open(), "Pause, tapped, opened HUD mode");
}

/// R7.2, R3.6: the settings set the prefix, or none; the changes asked for are made once each.
#[test]
fn settings_set_the_prefix_and_requests_move_a_hud() {
    use crate::settings::{Request, Settings};
    let (mut m, note, _) = setup();
    bind(&mut m);
    let none = Settings {
        prefix: Some("none".into()),
        ..Default::default()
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
                ..Default::default()
            },
            crate::prefix::Modifier::Cmd,
        ))
    };
    set(&mut m, "scrolllock");
    assert_eq!(m.driver().solo, Some(Solo::ScrollLock));
    prefix(&mut m);
    assert!(!m.mode_open(), "Cmd, Cmd isn't the prefix now");
    let tap = |m: &mut Manager<Fake>, k: Solo| {
        let now = m.driver().now;
        m.handle(Event::Solo(k, true, now));
        m.driver_mut().now += ms(60);
        let now = m.driver().now;
        m.handle(Event::Solo(k, false, now));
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

/// R10.7: TAB in HUD mode closes it and opens the rolodex: every HUD a card in id order, HUD 1's,
/// whose window has the focus, selected; a HUD in view its picture taken now, one out of sight the one it took as it slid out, one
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

/// R10.7, R2.4: a click on a card chooses it, as Enter; a HUD whose window has gone is bound again, as
/// its id would: its app, still running, asked for a window, and waited for.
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
    assert!(hud(&m, '3').launching(), "its app asked for a window");
    assert!(
        m.driver()
            .calls
            .contains(&format!("reopen {MAIL} com.example.Mail"))
    );
    wait(&mut m, 10_500);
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

/// R10.7, R2.4, R4.3, R2.7: a launcher's card, its app not running, has no picture and its app as
/// kept, for its icon; chosen, it starts its app and slides the window in, as its id would, for the
/// HUD's own duration; chosen again with the focus, the window is written down before it goes.
#[test]
fn a_launchers_card_starts_its_app_for_its_huds_duration() {
    use crate::settings::Request;
    let (mut m, _, _) = setup();
    bind(&mut m);
    installed(&mut m, Some("Untitled — KWrite"), None);
    launcher(
        &mut m,
        '2',
        vec![Request::Duration {
            id: "2".into(),
            ms: 500,
        }],
    );
    press(&mut m, Key::Tab);
    let view = m.driver().rolodex.clone().expect("drawn");
    let card = &view.cards[1];
    assert_eq!(card.id, id('2'));
    assert_eq!((card.picture, card.app), (None, None));
    assert_eq!(card.bundle.as_deref(), Some(KWRITE_APP), "its app's icon");
    rkey(&mut m, Key::Down);
    rkey(&mut m, Key::Return);
    assert!(m.rolodex().is_none());
    assert!(m.driver().calls.contains(&format!("start {KWRITE_APP}")));
    assert!(hud(&m, '2').launching());
    wait(&mut m, 250);
    let w = the_window_titled(&m, "Untitled — KWrite");
    let h = hud(&m, '2');
    assert!(h.window == Some(w) && h.shown);
    assert_eq!(
        m.driver().durations.last(),
        Some(&ms(500)),
        "its own duration"
    );
    m.driver_mut().focus(KWRITE, Some(w));
    press(&mut m, Key::Tab);
    m.handle(Event::RolodexClick(Some(id('2'))));
    assert!(!hud(&m, '2').shown);
    assert_eq!(m.driver().durations.last(), Some(&ms(500)));
    let before = written_before(&m, &format!("hide {KWRITE}")).expect("written before it goes");
    assert!(
        before
            .iter()
            .any(|e| e.pid == KWRITE && e.title == "Untitled — KWrite")
    );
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

/// The prefix, then TAB, or, `shift`, Shift+TAB: the card the rolodex opened on, and its place.
fn opened_on(m: &mut Manager<Fake>, shift: bool) -> (Option<HudId>, Option<usize>) {
    prefix(m);
    m.handle(Event::ModeKey(KeyPress {
        key: Key::Tab,
        mods: Modifiers {
            shift,
            ..Modifiers::NONE
        },
    }));
    let at = (selected(m), m.driver().rolodex.as_ref().map(|v| v.selected));
    rkey(m, Key::Escape);
    at
}

/// R10.7: TAB and Shift+TAB both open it on the card of the shown HUD whose window has the focus, in
/// front; with no HUD's window focused, or only one out of sight, whose window parked may still hold
/// it, TAB opens it on the first card and Shift+TAB on the last.
#[test]
fn tab_and_shift_tab_open_on_the_focused_huds_card() {
    let (mut m, note, second) = three_huds();
    assert_eq!(opened_on(&mut m, false), (Some(id('1')), Some(0)));
    assert_eq!(
        opened_on(&mut m, true),
        (Some(id('1')), Some(0)),
        "HUD 1's, not the last"
    );
    // HUD 2 out of sight, its window still holding the focus.
    m.driver_mut().focus(TEXT, Some(second));
    assert_eq!(opened_on(&mut m, false), (Some(id('1')), Some(0)));
    assert_eq!(opened_on(&mut m, true), (Some(id('3')), Some(2)));
    m.driver_mut().focus(TEXT, Some(note));
    // HUD 2 slid in, with the focus: its card, the middle one, either way.
    press(&mut m, Key::Char('2'));
    wait(&mut m, 1000);
    assert!(hud(&m, '2').shown);
    assert_eq!(m.driver().apps[&TEXT].focused, Some(second));
    assert_eq!(opened_on(&mut m, false), (Some(id('2')), Some(1)));
    assert_eq!(opened_on(&mut m, true), (Some(id('2')), Some(1)));
    // The focus on a window that is no HUD's.
    let finder = m
        .driver_mut()
        .add_window(OTHER, "Finder", Rect::new(900.0, 300.0, 400.0, 300.0));
    m.driver_mut().focus(OTHER, Some(finder));
    assert_eq!(opened_on(&mut m, false), (Some(id('1')), Some(0)));
    assert_eq!(opened_on(&mut m, true), (Some(id('3')), Some(2)));
}

/// R10.7: with no HUDs, TAB leaves HUD mode open.
#[test]
fn with_no_huds_tab_leaves_hud_mode_open() {
    let (mut m, _, _) = setup();
    press(&mut m, Key::Tab);
    assert!(m.rolodex().is_none() && m.mode_open(), "no HUDs");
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

/// R4.3: a slide takes 200 ms until set; set to 500 ms, it takes that; set to 0, the HUD shows and
/// hides at once, with no picture slid; kept across a restart.
#[test]
fn each_hud_slides_for_its_own_duration() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(m.driver().durations, vec![ms(200), ms(200)]);
    let set = |m: &mut Manager<Fake>, n: u32| {
        m.handle(Event::Requested(vec![Request::Duration {
            id: "1".into(),
            ms: n,
        }]))
    };
    set(&mut m, 500);
    press(&mut m, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(&m.driver().durations[2..], &[ms(500), ms(500)]);
    set(&mut m, 0);
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert_eq!(m.driver().durations.len(), 4, "no slide at 0 ms");
    assert!(m.events.iter().any(|e| e.contains("at once: 0 ms")));
    assert!(
        m.events
            .iter()
            .any(|e| e.contains("in from") && e.ends_with(", at once: 0 ms)"))
    );
    // More than 1000 ms asked for: 1000.
    set(&mut m, 5000);
    assert_eq!(hud(&m, '1').duration.get(), ms(1000));
    set(&mut m, 0);
    m.handle(Event::Quit);
    let mut f = std::mem::take(m.driver_mut());
    assert!(f.saved.as_deref().unwrap().contains(r#""durationMs": 0"#));
    f.quit = false;
    let mut m = Manager::new(f);
    m.start();
    assert_eq!(hud(&m, '1').duration.get(), Duration::ZERO);
}

/// R4.7: with Slide out when the focus leaves turned off, a HUD stays as the focus leaves it; turned
/// on again, the focus is judged at once, and it slides out.
#[test]
fn a_hud_can_stay_when_the_focus_leaves() {
    use crate::settings::Request;
    let (mut m, _, other) = setup();
    bind(&mut m);
    assert!(hud(&m, '1').slide_out, "on by default");
    let set = |m: &mut Manager<Fake>, on: bool| {
        m.handle(Event::Requested(vec![Request::SlideOut {
            id: "1".into(),
            on,
        }]))
    };
    set(&mut m, false);
    wait(&mut m, 700);
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::FocusMoved(TEXT));
    wait(&mut m, 1000);
    assert!(hud(&m, '1').shown, "it stays");
    assert_eq!(
        hud(&m, '1').frame_shown(),
        None,
        "its frame goes with the focus"
    );
    assert!(m.events.iter().any(|e| e.contains("it stays, as set")));
    assert!(
        m.driver()
            .saved
            .as_deref()
            .unwrap()
            .contains(r#""slideOutWhenFocusLeaves": false"#)
    );
    set(&mut m, true);
    wait(&mut m, 1000);
    assert!(!hud(&m, '1').shown, "judged again: out");
}

/// R2.3: the title pattern is learned from the titles the window shows, what changes a `*`; the
/// window gone, one matching the pattern is found by its title.
#[test]
fn the_title_pattern_is_learned_and_finds_the_window() {
    let (mut m, note, _) = setup();
    m.driver_mut().win_mut(note).w.title = "Inbox (3) — Mail".into();
    bind(&mut m);
    assert_eq!(
        hud(&m, '1').pattern.as_deref(),
        Some("Inbox (3) — Mail"),
        "a title seen once teaches nothing"
    );
    m.driver_mut().win_mut(note).w.title = "Inbox (7) — Mail".into();
    wait(&mut m, 3100);
    assert_eq!(hud(&m, '1').pattern.as_deref(), Some("Inbox (*) — Mail"));
    assert!(
        m.driver()
            .saved
            .as_deref()
            .unwrap()
            .contains(r#""pattern": "Inbox (*) — Mail""#)
    );
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    let elsewhere = Rect::new(300.0, 300.0, 500.0, 300.0);
    let _drafts = m.driver_mut().add_window(TEXT, "Drafts — Mail", elsewhere);
    let inbox = m
        .driver_mut()
        .add_window(TEXT, "Inbox (12) — Mail", elsewhere);
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').window, Some(inbox));
    assert!(m.events.iter().any(|e| e.contains("by its title")));
}

/// R2.3, R7.2: a pattern set by hand wins and isn't learned over; set to none, it is learned again,
/// from the title the window shows.
#[test]
fn a_pattern_set_by_hand_isnt_learned_over() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    bind(&mut m);
    let set = |m: &mut Manager<Fake>, p: Option<&str>| {
        m.handle(Event::Requested(vec![Request::Pattern {
            id: "1".into(),
            pattern: p.map(Into::into),
        }]))
    };
    set(&mut m, Some("note*"));
    assert_eq!(
        (hud(&m, '1').pattern.as_deref(), hud(&m, '1').pattern_set),
        (Some("note*"), true)
    );
    m.driver_mut().win_mut(note).w.title = "draft".into();
    wait(&mut m, 3100);
    assert_eq!(
        hud(&m, '1').pattern.as_deref(),
        Some("note*"),
        "not learned over"
    );
    assert!(
        m.driver()
            .saved
            .as_deref()
            .unwrap()
            .contains(r#""patternSet": true"#)
    );
    set(&mut m, Some(""));
    assert_eq!(
        (hud(&m, '1').pattern.as_deref(), hud(&m, '1').pattern_set),
        (Some("draft"), false),
        "learned again, from its title now"
    );
    set(&mut m, Some("x"));
    set(&mut m, None);
    assert!(!hud(&m, '1').pattern_set);
    // Its window gone: learned again from the title it last had.
    set(&mut m, Some("x"));
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    set(&mut m, None);
    assert_eq!(hud(&m, '1').pattern.as_deref(), Some("draft"));
    // A request for a HUD there isn't: nothing.
    m.handle(Event::Requested(vec![Request::Duration {
        id: "9".into(),
        ms: 0,
    }]));
    assert!(m.hud(id('9')).is_none());
}

/// R2.3: a window bound by its app or frame alone, its title not one the pattern stands for, starts
/// the pattern again from its own title rather than widening it; one set by hand stays; the window
/// its title matched widens it as ever.
#[test]
fn a_window_bound_without_its_title_learns_the_pattern_again() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    m.driver_mut().win_mut(note).w.title = "Inbox (3) — Mail".into();
    bind(&mut m);
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    let elsewhere = Rect::new(300.0, 300.0, 500.0, 300.0);
    let other = m.driver_mut().add_window(TEXT, "Untitled", elsewhere);
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').window, Some(other));
    assert!(m.events.iter().any(|e| e.contains("by its app alone")));
    assert_eq!(
        hud(&m, '1').pattern.as_deref(),
        Some("Untitled"),
        "learned again, not widened"
    );
    assert!(m.events.iter().any(|e| e.contains("learned again")));
    // Set by hand, it stays as set.
    m.handle(Event::Requested(vec![Request::Pattern {
        id: "1".into(),
        pattern: Some("Inbox*".into()),
    }]));
    m.driver_mut().win_mut(other).closed = true;
    m.handle(Event::Closed(other));
    let third = m.driver_mut().add_window(TEXT, "Notes", elsewhere);
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').window, Some(third));
    assert_eq!(hud(&m, '1').pattern.as_deref(), Some("Inbox*"));
    // After a restart, a new process: its frame alone matched, so learned again from its title.
    m.handle(Event::Requested(vec![Request::Pattern {
        id: "1".into(),
        pattern: None,
    }]));
    assert_eq!(hud(&m, '1').pattern.as_deref(), Some("Notes"));
    m.handle(Event::Quit);
    let mut f = std::mem::take(m.driver_mut());
    f.quit = false;
    f.apps.get_mut(&TEXT).unwrap().started = 999.0;
    f.win_mut(third).w.title = "Drafts".into();
    let mut m = Manager::new(f);
    m.start();
    assert_eq!(hud(&m, '1').window, Some(third));
    assert_eq!(hud(&m, '1').pattern.as_deref(), Some("Drafts"));
}

/// R2.3: a `?` or `*` in a title is the title's own in its pattern, not a wildcard: `What?` doesn't
/// stand for `Whats`.
#[test]
fn a_titles_own_wildcards_are_escaped() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    m.driver_mut().win_mut(note).w.title = "What? *".into();
    bind(&mut m);
    assert_eq!(hud(&m, '1').pattern.as_deref(), Some(r"What\? \*"));
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    let elsewhere = Rect::new(300.0, 300.0, 500.0, 300.0);
    let whats = m.driver_mut().add_window(TEXT, "Whats up", elsewhere);
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').window, Some(whats));
    assert!(
        m.events.iter().any(|e| e.contains("by its app alone")),
        "not by its title"
    );
    // Set by hand, then emptied: learned again from its title now, escaped too.
    m.driver_mut().win_mut(whats).w.title = "Why?".into();
    m.handle(Event::Requested(vec![Request::Pattern {
        id: "1".into(),
        pattern: Some("x".into()),
    }]));
    m.handle(Event::Requested(vec![Request::Pattern {
        id: "1".into(),
        pattern: None,
    }]));
    assert_eq!(hud(&m, '1').pattern.as_deref(), Some(r"Why\?"));
}

/// R7.2: Settings opens on the HUD whose window has the focus; with none, on no HUD in particular.
#[test]
fn settings_open_on_the_focused_hud() {
    let (mut m, _, other) = setup();
    bind(&mut m);
    m.handle(Event::Chose(Choice::Settings));
    assert_eq!(
        m.driver().calls.last().map(String::as_str),
        Some("settings on HUD 1")
    );
    m.driver_mut().focus(OTHER, Some(other));
    m.handle(Event::Chose(Choice::Settings));
    assert_eq!(
        m.driver().calls.last().map(String::as_str),
        Some("settings")
    );
}

// MARK: Launchers (R2.4)

const KWRITE: i32 = 30;
const KWRITE_APP: &str = "org.kde.kwrite.desktop";

/// KWrite, not running, as it can be started: showing `window` as it starts, and `reopen` when asked
/// for one.
fn installed(m: &mut Manager<Fake>, window: Option<&str>, reopen: Option<&str>) {
    let at = Rect::new(250.0, 200.0, 500.0, 300.0);
    m.driver_mut().installed.insert(
        KWRITE_APP.into(),
        crate::fake::Installed {
            pid: KWRITE,
            name: "KWrite".into(),
            window: window.map(|t| (t.into(), at)),
            reopen: reopen.map(|t| (t.into(), at)),
        },
    );
}

/// A launcher for KWrite at `c`, as the Settings window asks for one, with the requests after it.
fn launcher(m: &mut Manager<Fake>, c: char, after: Vec<crate::settings::Request>) {
    let mut asked = vec![crate::settings::Request::Launcher {
        id: c.to_string(),
        app: KWRITE_APP.into(),
        name: Some("KWrite".into()),
    }];
    asked.extend(after);
    m.handle(Event::Requested(asked));
}

fn the_window_titled(m: &Manager<Fake>, title: &str) -> WindowRef {
    m.driver()
        .windows
        .iter()
        .find(|(_, w)| w.w.title == title && !w.closed)
        .map(|(r, _)| *r)
        .expect("the window")
}

/// R2.4, R7.2: a launcher, set up by a request, is a HUD with no window, its app known and started
/// when it isn't running; its id starts the app and slides its first window in, docked on its edge.
#[test]
fn a_launchers_id_starts_its_app_and_slides_its_window_in() {
    let (mut m, _, _) = setup();
    installed(&mut m, Some("Untitled — KWrite"), None);
    launcher(&mut m, '2', vec![]);
    let h = hud(&m, '2');
    assert!(h.window.is_none() && h.start_app);
    assert_eq!((h.edge, h.display.as_str()), (Edge::Top, "main"));
    assert_eq!(h.bundle(), Some(KWRITE_APP));
    let saved = m.driver().saved.clone().unwrap();
    assert!(saved.contains(r#""startApp": true"#), "{saved}");
    assert!(saved.contains(r#""appName": "KWrite""#));
    let line = |m: &Manager<Fake>| match &m.driver().status[0] {
        MenuEntry::Item { title, .. } => title.clone(),
        MenuEntry::Separator => String::new(),
    };
    assert_eq!(
        line(&m),
        "2  KWrite",
        "its app, in the menu bar item's menu"
    );
    press(&mut m, Key::Char('2'));
    assert!(m.driver().calls.contains(&format!("start {KWRITE_APP}")));
    assert!(hud(&m, '2').launching());
    assert!(m.report().contains(r#""launching":true"#));
    wait(&mut m, 250);
    let w = the_window_titled(&m, "Untitled — KWrite");
    let h = hud(&m, '2');
    assert_eq!(h.window, Some(w));
    assert!(h.shown && !h.launching());
    assert_eq!(h.app, KWRITE);
    assert_eq!(frame(&m, w), Rect::new(470.0, 25.0, 500.0, 300.0), "docked");
    assert_eq!(h.original, Some(Rect::new(250.0, 200.0, 500.0, 300.0)));
    assert!(m.driver().calls.iter().any(|c| c.starts_with("slide In")));
    assert!(m.driver().notices.is_empty());
    // Bound, it keeps the app as chosen, and its name.
    let saved = m.driver().saved.clone().unwrap();
    assert!(
        saved.contains(&format!(r#""bundleID": "{KWRITE_APP}""#)),
        "{saved}"
    );
    assert!(line(&m).starts_with("2  KWrite"));
    // Its id now slides it out and in as any HUD's.
    m.driver_mut().focus(KWRITE, Some(w));
    press(&mut m, Key::Char('2'));
    assert!(!hud(&m, '2').shown);
}

/// R2.4: the app running, a launcher binds its front-most window that matches its title pattern,
/// else its front-most window; a minimized one isn't a candidate.
#[test]
fn a_launcher_binds_the_front_most_window_matching_its_pattern() {
    use crate::settings::Request;
    let (mut m, _, _) = setup();
    m.driver_mut().app(KWRITE, "KWrite");
    m.driver_mut().apps.get_mut(&KWRITE).unwrap().bundle = KWRITE_APP.into();
    let at = Rect::new(300.0, 300.0, 400.0, 300.0);
    let old = m.driver_mut().add_window(KWRITE, "old.txt — KWrite", at);
    let inbox = m.driver_mut().add_window(KWRITE, "inbox.txt — KWrite", at);
    let hidden = m.driver_mut().add_window(KWRITE, "todo.txt — KWrite", at);
    m.driver_mut().win_mut(hidden).w.minimized = true;
    let front = m.driver_mut().add_window(KWRITE, "Untitled — KWrite", at);
    let pattern = |p: &str| Request::Pattern {
        id: "2".into(),
        pattern: Some(p.into()),
    };
    launcher(&mut m, '2', vec![pattern("*.txt — KWrite")]);
    press(&mut m, Key::Char('2'));
    assert_eq!(
        hud(&m, '2').window,
        Some(inbox),
        "the front-most that matches"
    );
    launcher(&mut m, '3', vec![]);
    press(&mut m, Key::Char('3'));
    assert_eq!(hud(&m, '3').window, Some(front), "the front-most");
    launcher(&mut m, '4', vec![pattern("todo*")]);
    m.handle(Event::Requested(vec![Request::Pattern {
        id: "4".into(),
        pattern: Some("todo*".into()),
    }]));
    press(&mut m, Key::Char('4'));
    assert_eq!(
        hud(&m, '4').window,
        Some(old),
        "a minimized match isn't one: the front-most left"
    );
    assert!(!m.driver().calls.iter().any(|c| c.starts_with("start ")));
}

/// R2.4: an app HudKata started that shows no window is asked for one, once it has run a while.
#[test]
fn an_app_started_showing_no_window_is_asked_for_one() {
    let (mut m, _, _) = setup();
    installed(&mut m, None, Some("Untitled — KWrite"));
    launcher(&mut m, '2', vec![]);
    press(&mut m, Key::Char('2'));
    let asked = |m: &Manager<Fake>| {
        m.driver()
            .calls
            .contains(&format!("reopen {KWRITE} {KWRITE_APP}"))
    };
    wait(&mut m, 2_900);
    assert!(!asked(&m), "not yet");
    assert!(hud(&m, '2').launching());
    wait(&mut m, 500);
    assert!(asked(&m));
    let w = the_window_titled(&m, "Untitled — KWrite");
    wait(&mut m, 250);
    assert_eq!(hud(&m, '2').window, Some(w));
    assert!(hud(&m, '2').shown);
    assert!(m.driver().notices.is_empty());
}

/// R10.7, R2.4: the rolodex open as a launcher's window comes, the window slides in and the rolodex
/// closes, as another window taking the keyboard closes it, the keyboard let go.
#[test]
fn a_launchers_window_coming_closes_the_rolodex() {
    let (mut m, _, _) = setup();
    installed(&mut m, None, Some("Untitled — KWrite"));
    launcher(&mut m, '2', vec![]);
    press(&mut m, Key::Char('2'));
    wait(&mut m, 1_000);
    press(&mut m, Key::Tab);
    assert!(m.rolodex().is_some());
    wait(&mut m, 2_700);
    let w = the_window_titled(&m, "Untitled — KWrite");
    assert_eq!(hud(&m, '2').window, Some(w));
    assert!(hud(&m, '2').shown);
    assert!(m.rolodex().is_none() && m.driver().rolodex.is_none());
    assert_eq!(m.driver().grab, None);
    assert!(
        m.events
            .iter()
            .any(|e| e == "rolodex closed: HUD 2's window came")
    );
}

/// R2.4: no window 10 s after the app was asked for one, the short notice; pressed meanwhile, it is
/// still waited for, and the app isn't started twice: not by its id pressed again, nor by its being
/// asked for a window, which on Linux runs its entry again, but not for a copy HudKata started that
/// shows no window yet.
#[test]
fn no_window_in_ten_seconds_is_the_notice() {
    for linux in [false, true] {
        let (mut m, _, _) = setup();
        m.driver_mut().plays_linux = linux;
        installed(&mut m, None, None);
        launcher(&mut m, '2', vec![]);
        press(&mut m, Key::Char('2'));
        wait(&mut m, 1_000);
        press(&mut m, Key::Char('2'));
        let starts = |m: &Manager<Fake>| {
            m.driver()
                .calls
                .iter()
                .filter(|c| c.starts_with("start "))
                .count()
        };
        let asks = |m: &Manager<Fake>| {
            m.driver()
                .calls
                .iter()
                .filter(|c| c.starts_with("reopen "))
                .count()
        };
        assert_eq!(starts(&m), 1, "waited for, not started again");
        assert!(
            m.events
                .iter()
                .any(|e| e == "HUD 2: its window is waited for")
        );
        // Asked at 3 s, then waited for 10 s more.
        wait(&mut m, 11_500);
        assert_eq!(asks(&m), 1, "asked for a window");
        assert_eq!(starts(&m), 1, "asked, not started twice (Linux: {linux})");
        assert!(m.driver().notices.is_empty());
        assert!(hud(&m, '2').launching());
        wait(&mut m, 1_000);
        assert_eq!(
            m.driver().notices,
            vec!["HUD 2: its window has gone".to_string()]
        );
        assert!(!hud(&m, '2').launching());
        assert!(
            m.events
                .iter()
                .any(|e| e == "HUD 2: no window came in 10 s")
        );
        // Pressed after the notice, the copy that runs is asked again, and still not started twice.
        press(&mut m, Key::Char('2'));
        assert_eq!(asks(&m), 2);
        assert_eq!(
            starts(&m),
            1,
            "pressed again, not started twice (Linux: {linux})"
        );
        wait(&mut m, 10_200);
        assert_eq!(m.driver().notices.len(), 2);
        // A window shown later waits for the id: it isn't bound by itself.
        m.driver_mut()
            .add_window(KWRITE, "late", Rect::new(0.0, 100.0, 300.0, 200.0));
        wait(&mut m, 1_000);
        assert!(hud(&m, '2').window.is_none());
    }
}

/// R2.4: on Linux, an app that runs is asked for a window by its minimized window shown, which is
/// then bound; with none, by its entry run again.
#[test]
fn on_linux_asking_shows_its_minimized_window_else_runs_its_entry() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    let min = m
        .driver_mut()
        .add_window(TEXT, "note", Rect::new(0.0, 100.0, 300.0, 200.0));
    m.driver_mut().win_mut(min).w.minimized = true;
    press(&mut m, Key::Char('1'));
    assert!(
        !m.driver().win(min).w.minimized,
        "its minimized window shown"
    );
    wait(&mut m, 250);
    assert_eq!(hud(&m, '1').window, Some(min));
    assert!(!m.driver().calls.iter().any(|c| c.starts_with("start ")));
    m.driver_mut().win_mut(min).closed = true;
    m.handle(Event::Closed(min));
    press(&mut m, Key::Char('1'));
    assert!(
        m.driver()
            .calls
            .contains(&"start com.example.TextEdit".to_string()),
        "its entry run again"
    );
}

/// R2.4: a launcher binds its app's main window, never a splash screen or a dialog it shows first.
#[test]
fn a_launcher_waits_past_a_splash_or_a_dialog() {
    let (mut m, _, _) = setup();
    installed(&mut m, None, None);
    launcher(&mut m, '2', vec![]);
    press(&mut m, Key::Char('2'));
    let at = Rect::new(250.0, 200.0, 500.0, 300.0);
    let splash = m.driver_mut().add_window(KWRITE, "KWrite", at);
    m.driver_mut().win_mut(splash).w.secondary = true;
    wait(&mut m, 250);
    assert!(hud(&m, '2').window.is_none() && hud(&m, '2').launching());
    let main = m.driver_mut().add_window(KWRITE, "Untitled — KWrite", at);
    let dialog = m.driver_mut().add_window(KWRITE, "Tip of the day", at);
    m.driver_mut().win_mut(dialog).w.secondary = true;
    wait(&mut m, 250);
    assert_eq!(
        hud(&m, '2').window,
        Some(main),
        "not the dialog in front of it"
    );
}

/// R2.3, R2.4: of a process's windows, a launcher binds only its app's: a browser's process shows
/// its web apps' windows too, each its own app.
#[test]
fn a_launcher_binds_only_its_apps_windows() {
    let (mut m, _, _) = setup();
    installed(&mut m, Some("Untitled — KWrite"), None);
    launcher(&mut m, '2', vec![]);
    press(&mut m, Key::Char('2'));
    let other =
        m.driver_mut()
            .add_window(KWRITE, "Another app", Rect::new(0.0, 100.0, 300.0, 200.0));
    m.driver_mut()
        .window_apps
        .insert(other, "crx_other.desktop".into());
    wait(&mut m, 250);
    let w = the_window_titled(&m, "Untitled — KWrite");
    assert_eq!(
        hud(&m, '2').window,
        Some(w),
        "not the front-most, another app's"
    );
}

/// R2.4, R5.2: an app asked for a window for one HUD never shows another HUD's: on macOS, a HUD
/// whose app hid its window is parked first, so the app shown, as the reopen event shows it, leaves
/// that window out of sight; and it slides in from there as any parked HUD.
#[test]
fn asking_for_a_window_leaves_another_huds_hidden_window_out_of_sight() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').away, Away::AppHidden);
    m.handle(Event::Requested(vec![crate::settings::Request::Launcher {
        id: "2".into(),
        app: "com.example.TextEdit".into(),
        name: None,
    }]));
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('2'));
    let calls = m.driver().calls.clone();
    let reopen = calls
        .iter()
        .position(|c| c == &format!("reopen {TEXT} com.example.TextEdit"))
        .expect("asked for a window");
    let shown = calls
        .iter()
        .position(|c| c == &format!("show {TEXT}"))
        .expect("its app shown");
    assert!(shown < reopen, "{calls:?}");
    let h = hud(&m, '1');
    assert!(!h.shown && h.away == Away::Parked);
    assert!(!m.driver().app_hidden(TEXT));
    assert!(
        m.driver().out_of_sight(note),
        "its window still out of sight"
    );
    assert!(m.driver().unlisted.contains(&note));
    assert!(
        m.events
            .iter()
            .any(|e| e == "HUD 1: parked, its app shown for another HUD")
    );
    // R2.7: written down before it moves, parked with its app hidden, so that a crash at any step
    // brings it back; then, its app shown, parked only.
    let before = written_before(&m, &format!("move {} to", note.0)).expect("written before");
    assert!(before.len() == 1 && before[0].parked && before[0].app_hidden);
    assert!(away(&m)[0].parked && !away(&m)[0].app_hidden);
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown);
    assert_eq!(
        frame(&m, note),
        Rect::new(420.0, 25.0, 600.0, 400.0),
        "docked"
    );
}

/// R2.4, R2.7: the list not written as another HUD's hidden window would be parked, that window
/// isn't moved out of sight unwritten: it is brought back into view, as its app shown shows it.
#[test]
fn asking_for_a_window_with_the_list_not_written_brings_another_huds_window_back() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').away, Away::AppHidden);
    m.handle(Event::Requested(vec![crate::settings::Request::Launcher {
        id: "2".into(),
        app: "com.example.TextEdit".into(),
        name: None,
    }]));
    m.driver_mut().away_fails = Some("the disk is full".into());
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('2'));
    let calls = m.driver().calls.clone();
    assert!(
        !m.driver().unlisted.contains(&note),
        "not parked: {calls:?}"
    );
    assert!(
        calls
            .iter()
            .any(|c| c == &format!("reopen {TEXT} com.example.TextEdit"))
    );
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert!(!m.driver().app_hidden(TEXT));
    assert!(m.events.iter().any(
        |e| e == "HUD 1: not written down, so brought back as its app is shown for another HUD"
    ));
    assert!(
        m.driver()
            .notices
            .iter()
            .any(|n| n.starts_with("HUD 1: can't remember it out of sight"))
    );
}

/// R2.4: on Linux, an app asked for a window never shows a HUD's minimized window: its entry runs
/// again.
#[test]
fn asking_for_a_window_never_shows_a_huds_minimized_one() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    m.driver_mut().win_mut(note).w.minimized = true;
    m.handle(Event::Requested(vec![crate::settings::Request::Launcher {
        id: "2".into(),
        app: "com.example.TextEdit".into(),
        name: None,
    }]));
    press(&mut m, Key::Char('2'));
    assert!(m.driver().win(note).w.minimized, "HUD 1's left as it is");
    assert!(
        m.driver()
            .calls
            .contains(&"start com.example.TextEdit".to_string())
    );
}

/// R2.4: with Start the app off, or an app that can't be started, the notice at once.
#[test]
fn not_started_its_the_notice_at_once() {
    use crate::settings::Request;
    let (mut m, _, _) = setup();
    launcher(&mut m, '2', vec![]);
    press(&mut m, Key::Char('2'));
    assert!(
        m.events
            .iter()
            .any(|e| e == &format!("HUD 2: its app, {KWRITE_APP}, couldn't be started"))
    );
    assert_eq!(m.driver().notices.len(), 1, "not installed: the notice");
    installed(&mut m, Some("Untitled — KWrite"), None);
    m.handle(Event::Requested(vec![Request::StartApp {
        id: "2".into(),
        on: false,
    }]));
    assert!(!hud(&m, '2').start_app);
    assert!(
        !m.driver().saved.clone().unwrap().contains(r#""startApp""#),
        "off, as it is by default"
    );
    press(&mut m, Key::Char('2'));
    assert_eq!(m.driver().notices.len(), 2, "off: the notice");
    assert_eq!(
        m.driver()
            .calls
            .iter()
            .filter(|c| c.starts_with("start "))
            .count(),
        1,
        "not started"
    );
}

/// R2.4: any HUD can start its app: one whose app quit, set to, starts it again and binds the window
/// that matches.
#[test]
fn a_hud_whose_app_quit_starts_it_when_set_to() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    bind(&mut m);
    assert!(!hud(&m, '1').start_app, "off by default");
    m.handle(Event::Requested(vec![Request::StartApp {
        id: "1".into(),
        on: true,
    }]));
    assert!(hud(&m, '1').start_app);
    m.driver_mut().win_mut(note).closed = true;
    m.driver_mut().apps.remove(&TEXT);
    m.handle(Event::AppQuit(TEXT));
    // TextEdit, started again, restores its window, and opens another in front of it.
    let at = Rect::new(500.0, 400.0, 600.0, 400.0);
    m.driver_mut().installed.insert(
        "com.example.TextEdit".into(),
        crate::fake::Installed {
            pid: 40,
            name: "TextEdit".into(),
            window: Some(("note".into(), at)),
            reopen: None,
        },
    );
    press(&mut m, Key::Char('1'));
    assert!(
        m.driver()
            .calls
            .contains(&"start com.example.TextEdit".to_string())
    );
    m.driver_mut().add_window(40, "Untitled", at);
    wait(&mut m, 250);
    let w = the_window_titled(&m, "note");
    assert_eq!(hud(&m, '1').window, Some(w), "by its title");
    assert_eq!(hud(&m, '1').app, 40);
    assert!(hud(&m, '1').shown);
    // Given back, it goes back to where the window was before it was bound the first time.
    assert_eq!(hud(&m, '1').original, Some(AT));
}

/// R2.4, R7.2: made twice, a launcher is made once; a HUD with no window is given the app asked
/// for, forgetting the last app's window; one with a window stays as it is.
#[test]
fn a_launcher_request_says_what_the_hud_is_to_be() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    bind(&mut m);
    launcher(&mut m, '2', vec![]);
    launcher(&mut m, '2', vec![]);
    assert_eq!(m.huds().len(), 2);
    launcher(&mut m, '1', vec![]);
    assert_eq!(
        hud(&m, '1').window,
        Some(note),
        "a HUD with its window stays"
    );
    assert_eq!(hud(&m, '1').bundle(), Some("com.example.TextEdit"));
    // HUD 1's window closed: given another app, it is a launcher for that app.
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    m.handle(Event::Requested(vec![Request::Launcher {
        id: "1".into(),
        app: "com.example.Mail".into(),
        name: None,
    }]));
    assert_eq!(hud(&m, '1').bundle(), Some("com.example.Mail"));
    assert_eq!(
        hud(&m, '1').pattern,
        None,
        "the last app's titles forgotten"
    );
    assert_eq!(hud(&m, '1').original, None);
    let saved = m.driver().saved.clone().unwrap();
    assert!(!saved.contains(r#""title": "note""#), "{saved}");
    // The same app with a name: named.
    m.handle(Event::Requested(vec![Request::Launcher {
        id: "1".into(),
        app: "com.example.Mail".into(),
        name: Some("Mail".into()),
    }]));
    assert!(
        m.driver()
            .saved
            .clone()
            .unwrap()
            .contains(r#""appName": "Mail""#)
    );
    // A request whose id isn't one: nothing.
    m.handle(Event::Requested(vec![Request::Launcher {
        id: "".into(),
        app: "x".into(),
        name: None,
    }]));
    assert_eq!(m.huds().len(), 2);
}

/// R2.4, R7.2: a launcher refused, as a HUD with its window has its id, the settings asked for with
/// it are the launcher's, not that HUD's: left out; the next id's are made.
#[test]
fn a_refused_launchers_settings_are_left_out() {
    use crate::settings::Request;
    let (mut m, _, _) = setup();
    bind(&mut m);
    let edge = |c: &str| Request::Edge {
        id: c.into(),
        edge: "left".into(),
    };
    launcher(
        &mut m,
        '1',
        vec![
            edge("1"),
            Request::Duration {
                id: "1".into(),
                ms: 0,
            },
            Request::Launcher {
                id: "2".into(),
                app: KWRITE_APP.into(),
                name: None,
            },
            edge("2"),
        ],
    );
    let h = hud(&m, '1');
    assert_eq!(h.edge, Edge::Top, "HUD 1's own edge");
    assert_ne!(h.duration.get(), Duration::ZERO);
    assert_eq!(hud(&m, '2').edge, Edge::Left, "the launcher made after it");
}

/// R2.4, R4.1, R7.2: a HUD with no window takes its edge and display from Settings, and docks there
/// once its window comes.
#[test]
fn a_launchers_edge_and_display_are_kept_for_its_window() {
    use crate::settings::Request;
    let (mut m, _, _) = setup();
    installed(&mut m, Some("Untitled — KWrite"), None);
    launcher(
        &mut m,
        '2',
        vec![
            Request::Edge {
                id: "2".into(),
                edge: "left".into(),
            },
            Request::Display {
                id: "2".into(),
                display: "main".into(),
            },
            Request::Duration {
                id: "2".into(),
                ms: 0,
            },
        ],
    );
    assert_eq!(hud(&m, '2').edge, Edge::Left);
    assert!(
        m.events
            .iter()
            .any(|e| e == "HUD 2: left of main, for when it has its window")
    );
    press(&mut m, Key::Char('2'));
    wait(&mut m, 250);
    let w = the_window_titled(&m, "Untitled — KWrite");
    assert_eq!(frame(&m, w).x, 0.0, "docked on the left");
    assert!(m.events.iter().any(|e| e.contains("at once: 0 ms")));
}

/// R1.4, R2.4, R2.8: a launcher is kept across a restart, and waits for its id.
#[test]
fn a_launcher_is_kept_across_a_restart() {
    let (mut m, _, _) = setup();
    launcher(&mut m, '2', vec![]);
    let text = m.driver().saved.clone().unwrap();
    let mut f = Fake::new();
    f.saved = Some(text);
    let mut again = Manager::new(f);
    again.start();
    let h = again.hud(id('2')).expect("kept");
    assert!(h.window.is_none() && h.start_app);
    assert_eq!(h.bundle(), Some(KWRITE_APP));
    assert!(
        again
            .events
            .iter()
            .any(|e| e == "HUD 2 as HudKata starts: its window isn't found; it waits")
    );
}

/// R2.4, R10.6: a launcher's id changed while its window is waited for: the wait goes with it.
#[test]
fn a_launchers_wait_follows_its_id() {
    let (mut m, _, _) = setup();
    installed(&mut m, None, Some("Untitled — KWrite"));
    launcher(&mut m, '2', vec![]);
    press(&mut m, Key::Char('2'));
    m.handle(Event::Chose(Choice::ChangeId(id('2'))));
    m.handle(Event::PickerKey(KeyPress::plain(Key::Char('5'))));
    assert!(m.hud(id('2')).is_none());
    assert!(hud(&m, '5').launching());
    wait(&mut m, 3_500);
    assert!(
        hud(&m, '5').window.is_some(),
        "its window, asked for, bound"
    );
    // A wait whose HUD has gone does nothing.
    m.handle(Event::Timer(Timer::Launch(999)));
}
/// The windows out of sight, as last written down (R2.7).
fn away(m: &Manager<Fake>) -> Vec<crate::store::OutOfSight> {
    crate::store::read_out_of_sight(m.driver().away_file.as_deref().unwrap_or("[]"))
}

/// What the list said as last written before the first call that starts with `call`; none, it wasn't
/// written before it, or there was no such call.
fn written_before(m: &Manager<Fake>, call: &str) -> Option<Vec<crate::store::OutOfSight>> {
    let calls = &m.driver().calls;
    let at = calls.iter().position(|c| c.starts_with(call))?;
    let n: usize = calls[..at]
        .iter()
        .rev()
        .find_map(|c| c.strip_prefix("out of sight written "))?
        .parse()
        .ok()?;
    Some(crate::store::read_out_of_sight(&m.driver().away_writes[n]))
}

/// HudKata crashes, its driver as it left it; another starts on it.
fn crash(m: &mut Manager<Fake>) -> Manager<Fake> {
    let mut f = std::mem::take(m.driver_mut());
    f.calls.clear();
    let mut m = Manager::new(f);
    m.start();
    m
}

/// R2.7: an only window is written down, its app to show again, before its app is hidden; crossed
/// off once it is back.
#[test]
fn a_window_is_written_down_before_it_goes_and_crossed_off_once_back() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    let docked = frame(&m, note);
    press(&mut m, Key::Char('1'));
    let before = written_before(&m, &format!("hide {TEXT}")).expect("written before");
    assert_eq!(before.len(), 1);
    let e = &before[0];
    assert_eq!((e.pid, e.started, e.title.as_str()), (TEXT, 110.0, "note"));
    assert_eq!(e.window_number, m.driver().win(note).number);
    assert!(e.app_hidden && !e.parked);
    assert_eq!(crate::store::frame_of(&e.frame), Some(docked));
    assert_eq!(away(&m).len(), 1);
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown);
    assert!(away(&m).is_empty(), "crossed off");
}

/// R2.7, A4.1: a parked window is written down, to move back and list again, before it moves.
#[test]
fn a_parked_window_is_written_down_before_it_moves() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    let docked = frame(&m, note);
    press(&mut m, Key::Char('1'));
    let parked = format!("move {} to 1540", note.0);
    let before = written_before(&m, &parked).expect("written before");
    assert!(before[0].parked && !before[0].app_hidden);
    assert_eq!(crate::store::frame_of(&before[0].frame), Some(docked));
    // Quitting brings it back: crossed off.
    m.handle(Event::Quit);
    assert!(away(&m).is_empty());
}

/// R2.7: parked while a panel held the keyboard, then its app hidden: both written down first.
#[test]
fn an_app_hidden_while_parked_is_written_down_first() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().keyboard = Some(OTHER);
    wait(&mut m, 600);
    assert!(away(&m)[0].parked && !away(&m)[0].app_hidden);
    m.driver_mut().keyboard = Some(TEXT + 100);
    wait(&mut m, 300);
    let before = written_before(&m, &format!("hide {TEXT}")).expect("written before");
    assert!(before[0].parked && before[0].app_hidden);
}

/// R2.7, R6.3.2: put away on another Space, parked: written down; a window that closes out of sight
/// is crossed off.
#[test]
fn put_away_is_written_down_and_a_closed_window_crossed_off() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().win_mut(note).here = false;
    m.driver_mut().calls.clear();
    m.handle(Event::SpaceChanged);
    wait(&mut m, 300);
    let before = written_before(&m, &format!("move {} to", note.0)).expect("written before");
    assert!(before.len() == 1 && before[0].parked && !before[0].app_hidden);
    assert!(away(&m)[0].parked);
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    assert!(away(&m).is_empty());
}

/// R2.7: HudKata crashed with HUD 1 out of sight; started again, its window is brought back into view
/// first, then HUD 1 takes it back (R2.8), out of sight again with no slide, written down again.
#[test]
fn a_crash_leaves_a_list_and_the_next_start_brings_the_windows_back_first() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert!(m.driver().out_of_sight(note) && away(&m).len() == 1);
    let m = crash(&mut m);
    let calls = &m.driver().calls;
    let shown = calls.iter().position(|c| *c == format!("show {TEXT}"));
    let hidden = calls.iter().position(|c| *c == format!("hide {TEXT}"));
    assert!(shown.is_some() && shown < hidden, "back first: {calls:?}");
    let back = m.events.iter().position(|e| e.contains("back into view"));
    let taken = m
        .events
        .iter()
        .position(|e| e.starts_with("HUD 1 as HudKata starts"));
    assert!(back.is_some() && back < taken, "{:?}", m.events);
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    assert_eq!(away(&m).len(), 1, "written down again");
}

/// R2.7, A4.1: HudKata crashed with a window parked; started again with no HUDs kept, the list alone
/// brings it back where it showed, listed again, and the list is empty.
#[test]
fn after_a_crash_the_list_alone_brings_a_parked_window_back() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    let docked = frame(&m, note);
    press(&mut m, Key::Char('1'));
    assert!(m.driver().unlisted.contains(&note));
    m.driver_mut().saved = None;
    let m = crash(&mut m);
    assert_eq!(frame(&m, note), docked);
    assert!(!m.driver().unlisted.contains(&note));
    assert!(m.huds().is_empty() && away(&m).is_empty());
}

/// R2.7: of the windows left out of sight, one whose window has gone, or whose app has, is skipped; an
/// app hidden is shown again though its window has gone.
#[test]
fn after_a_crash_what_has_gone_is_skipped() {
    let (mut m, note, other) = setup();
    m.driver_mut()
        .add_window(TEXT, "second", Rect::new(50.0, 300.0, 400.0, 300.0));
    m.driver_mut().focus(TEXT, Some(note));
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().focus(OTHER, Some(other));
    bind(&mut m);
    press(&mut m, Key::Char('2'));
    assert_eq!(away(&m).len(), 2);
    m.driver_mut().saved = None;
    // TextEdit's parked window closed; Finder quit and started again, a new process, its window gone.
    m.driver_mut().win_mut(note).closed = true;
    m.driver_mut().apps.get_mut(&OTHER).unwrap().started = 999.0;
    m.driver_mut().win_mut(other).closed = true;
    let m = crash(&mut m);
    assert!(m.events.iter().any(|e| e.contains("its window has gone")));
    assert!(m.events.iter().any(|e| e.contains("its app has gone")));
    assert!(m.driver().app_hidden(OTHER), "not HudKata's to show");
    assert!(away(&m).is_empty());
    // An app hidden, its window gone: the app shown again.
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().saved = None;
    m.driver_mut().win_mut(note).closed = true;
    let m = crash(&mut m);
    assert!(!m.driver().app_hidden(TEXT));
    assert!(m.events.iter().any(|e| e.contains("back into view")));
}

/// R2.7, R2.8: a window found parked as HudKata starts, with nothing written down (a HudKata before
/// the list), is written down as HudKata takes it back out of sight.
#[test]
fn a_window_found_parked_at_start_is_written_down() {
    let (mut m, note, _) = setup();
    m.driver_mut()
        .add_window(TEXT, "second", Rect::new(50.0, 300.0, 400.0, 300.0));
    m.driver_mut().focus(TEXT, Some(note));
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().away_file = None;
    let m = crash(&mut m);
    assert_eq!(hud(&m, '1').away, Away::Parked);
    assert!(away(&m)[0].parked);
}

/// R2.7: an empty list, or none, brings nothing back and writes nothing as HudKata starts.
#[test]
fn an_empty_list_brings_nothing_back() {
    let (mut m, _, _) = setup();
    assert!(m.driver().away_writes.is_empty());
    m.driver_mut().away_file = Some("[]".into());
    let m = crash(&mut m);
    assert!(m.driver().away_writes.is_empty());
}

/// R2.7, R2.3: the clock stepped (NTP), so the start the driver gives no longer matches what was
/// written down; the process still owns the window by its number, with its title: it is brought back.
#[test]
fn after_a_crash_a_window_its_process_still_owns_is_brought_back_though_its_start_moved() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert!(m.driver().app_hidden(TEXT));
    m.driver_mut().saved = None;
    m.driver_mut().apps.get_mut(&TEXT).unwrap().started += 3600.0;
    let m = crash(&mut m);
    assert!(!m.driver().app_hidden(TEXT), "{:?}", m.events);
    assert!(m.events.iter().any(|e| e.contains("back into view")));
    assert!(!m.driver().out_of_sight(note) && away(&m).is_empty());
}

/// R2.7, R2.3: a start of another boot is another process's, though the pid and the start match.
#[test]
fn after_a_crash_a_process_of_another_boot_is_another() {
    let (mut m, note, _) = setup();
    m.driver_mut().boot = "first".into();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert_eq!(away(&m)[0].boot, "first");
    m.driver_mut().saved = None;
    m.driver_mut().win_mut(note).closed = true;
    m.driver_mut().boot = "second".into();
    let m = crash(&mut m);
    assert!(m.driver().app_hidden(TEXT), "not HudKata's to show");
    assert!(m.events.iter().any(|e| e.contains("its app has gone")));
}

/// R2.7: the list can't be written: the window isn't put out of sight (it isn't written down), and
/// HudKata says why, in its short notice and its log; once it can be, the window goes.
#[test]
fn a_window_that_cant_be_written_down_stays_in_view() {
    let why = "No space left on device";
    let say = format!("HUD 1: can't remember it out of sight: {why}");
    for linux in [false, true] {
        let (mut m, note, _) = setup();
        m.driver_mut().plays_linux = linux;
        bind(&mut m);
        let docked = frame(&m, note);
        m.driver_mut().away_fails = Some(why.into());
        m.driver_mut().calls.clear();
        press(&mut m, Key::Char('1'));
        assert!(hud(&m, '1').shown, "linux {linux}: {:?}", m.events);
        assert!(!m.driver().out_of_sight(note) && !m.driver().app_hidden(TEXT));
        assert_eq!(frame(&m, note), docked);
        let calls = &m.driver().calls;
        assert!(
            !calls.iter().any(|c| c.starts_with("overlay")),
            "no slide: {calls:?}"
        );
        assert_eq!(m.driver().notices, vec![say.clone()]);
        assert!(m.events.contains(&say));
        assert!(away(&m).is_empty() && m.driver().away_writes.is_empty());
        m.driver_mut().away_fails = None;
        press(&mut m, Key::Char('1'));
        assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
        assert_eq!(away(&m).len(), 1);
    }
}

/// R2.7: as HudKata starts, a HUD's window that can't be written down isn't put out of sight (R2.8):
/// it is shown, docked; nor is one found parked kept out of sight; nor, the list not written, is an
/// app hidden once a panel lets the keyboard go.
#[test]
fn a_window_not_written_down_isnt_put_out_of_sight_as_hudkata_starts_or_by_a_panel() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.handle(Event::Quit);
    m.driver_mut().quit = false;
    m.driver_mut().away_fails = Some("Read-only file system".into());
    let m = crash(&mut m);
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert_eq!(m.driver().notices.len(), 1, "{:?}", m.events);
    // Found parked (a HudKata before the list left it so).
    let (mut m, note, _) = setup();
    m.driver_mut()
        .add_window(TEXT, "second", Rect::new(50.0, 300.0, 400.0, 300.0));
    m.driver_mut().focus(TEXT, Some(note));
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().away_file = None;
    m.driver_mut().away_fails = Some("Read-only file system".into());
    let m = crash(&mut m);
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    // Parked while a panel held the keyboard; the panel lets it go, the list not written.
    let (mut m, _, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().keyboard = Some(OTHER);
    wait(&mut m, 600);
    assert!(away(&m)[0].parked && !away(&m)[0].app_hidden);
    m.driver_mut().away_fails = Some("Read-only file system".into());
    m.driver_mut().keyboard = Some(TEXT + 100);
    wait(&mut m, 300);
    assert!(!m.driver().app_hidden(TEXT));
    assert!(away(&m)[0].parked && !away(&m)[0].app_hidden);
}

/// R2.7, R2.8: an app shown again as HudKata starts is waited for, its window on the screen, before
/// the HUD that takes it back has its picture taken and the app hidden again.
#[test]
fn after_a_crash_a_window_shown_again_is_waited_for_on_the_screen() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    let m = crash(&mut m);
    let calls = &m.driver().calls;
    let at = |c: &str| calls.iter().position(|x| x == c);
    let shown = at(&format!("show {TEXT}"));
    let on = at(&format!("wait {} on screen true", note.0));
    let hidden = at(&format!("hide {TEXT}"));
    assert!(shown.is_some() && shown < on && on < hidden, "{calls:?}");
}

/// R2.7, R5.2: a window parked, then its app hidden once a panel let the keyboard go, closes: the app
/// is shown again as the window is crossed off.
#[test]
fn closing_a_window_parked_with_its_app_hidden_shows_the_app() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().keyboard = Some(OTHER);
    wait(&mut m, 600);
    m.driver_mut().keyboard = Some(TEXT + 100);
    wait(&mut m, 300);
    assert!(m.driver().app_hidden(TEXT) && away(&m)[0].parked && away(&m)[0].app_hidden);
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    assert!(hud(&m, '1').window.is_none());
    assert!(!m.driver().app_hidden(TEXT), "shown again");
    assert!(away(&m).is_empty());
}

/// R2.7, R2.8: a window found parked as HudKata starts, its app hidden, with nothing written down, is
/// written down to move back only: the app hidden may be the user's doing, not HudKata's to show.
#[test]
fn a_window_found_parked_with_its_app_hidden_is_written_down_parked_only() {
    let (mut m, _, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().keyboard = Some(OTHER);
    wait(&mut m, 600);
    m.driver_mut().keyboard = Some(TEXT + 100);
    wait(&mut m, 300);
    assert!(m.driver().app_hidden(TEXT));
    m.driver_mut().away_file = None;
    let m = crash(&mut m);
    assert_eq!(hud(&m, '1').away, Away::AppHidden);
    let e = &away(&m)[0];
    assert!(e.parked && !e.app_hidden, "{e:?}");
}

/// R2.7, A4.1: where the platform doesn't hide apps, an only window parked while a panel held the
/// keyboard has nothing done once the panel lets it go: nothing hidden, the list not written again.
#[test]
fn where_apps_arent_hidden_a_panel_letting_go_writes_nothing() {
    let (mut m, _, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    wait(&mut m, 700);
    m.driver_mut().keyboard = Some(OTHER);
    wait(&mut m, 600);
    assert!(!hud(&m, '1').shown && away(&m)[0].parked);
    let writes = m.driver().away_writes.len();
    m.driver_mut().calls.clear();
    m.driver_mut().keyboard = Some(TEXT + 100);
    wait(&mut m, 300);
    assert_eq!(m.driver().away_writes.len(), writes);
    let calls = &m.driver().calls;
    assert!(!calls.iter().any(|c| c.starts_with("hide")), "{calls:?}");
    assert!(!away(&m)[0].app_hidden);
}

/// R2.7, R6.3.2: the list can't be written as a HUD left on another Space would be put away: it isn't
/// parked; a window back in view with the list not written is in view all the same, and noted.
#[test]
fn not_written_down_a_window_isnt_put_away_and_one_back_is_noted() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    wait(&mut m, 700);
    let docked = frame(&m, note);
    m.driver_mut().away_fails = Some("Input/output error".into());
    m.driver_mut().win_mut(note).here = false;
    m.handle(Event::SpaceChanged);
    wait(&mut m, 300);
    assert!(hud(&m, '1').shown && frame(&m, note) == docked);
    assert_eq!(
        m.driver().notices,
        vec!["HUD 1: can't remember it out of sight: Input/output error".to_string()]
    );
    // Back on its Space: out, then, the list not written, in again.
    m.driver_mut().win_mut(note).here = true;
    m.driver_mut().away_fails = None;
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown && away(&m).len() == 1);
    m.driver_mut().away_fails = Some("Input/output error".into());
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert!(
        m.events
            .iter()
            .any(|e| e == "the windows out of sight couldn't be written: Input/output error")
    );
}

/// HudKata's own Reduce motion, set as the Settings window saves it (R7.2).
fn own_reduce_motion(m: &mut Manager<Fake>, on: bool) {
    m.handle(Event::Configure(
        crate::settings::Settings {
            reduce_motion: on,
            ..Default::default()
        },
        crate::prefix::Modifier::Cmd,
    ));
}

/// R9.1: with HudKata's own Reduce motion on, a HUD fades out where its window was and in where it
/// comes, in 100 ms whatever its slide's duration, the picture never past the edge; off again, it
/// slides.
#[test]
fn reduced_motion_fades_a_hud_where_it_is_instead_of_sliding() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    bind(&mut m);
    let shown = frame(&m, note);
    m.handle(Event::Requested(vec![Request::Duration {
        id: "1".into(),
        ms: 500,
    }]));
    own_reduce_motion(&mut m, true);
    assert!(m.motion_reduced());
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    let calls = m.driver().calls.clone();
    let over = calls
        .iter()
        .position(|c| c == &format!("overlay 1 at {shown:?} Over shadow false"))
        .unwrap_or_else(|| panic!("the picture over the window: {calls:?}"));
    let fade = calls.iter().position(|c| c == "fade Out").unwrap();
    assert!(over < fade, "{calls:?}");
    assert!(!calls.iter().any(|c| c.starts_with("slide")), "{calls:?}");
    assert!(m.driver().overlay.is_none(), "the overlay hidden after");
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && frame(&m, note) == shown);
    let calls = m.driver().calls.clone();
    let clear = calls
        .iter()
        .position(|c| c == &format!("overlay 1 at {shown:?} Clear shadow true"))
        .unwrap_or_else(|| panic!("the picture clear where the window comes: {calls:?}"));
    let fade = calls.iter().position(|c| c == "fade In").unwrap();
    let back = calls.iter().position(|c| c == "shadow false").unwrap();
    assert!(clear < fade && fade < back, "{calls:?}");
    assert!(!calls.iter().any(|c| c.starts_with("slide")), "{calls:?}");
    assert_eq!(
        m.driver().fades,
        vec![(Direction::Out, ms(100)), (Direction::In, ms(100))]
    );
    assert!(m.driver().durations.is_empty(), "no slide");
    let faded = m
        .events
        .iter()
        .filter(|e| e.contains("faded where it is: reduced motion)"))
        .count();
    assert_eq!(faded, 2, "{:?}", m.events);
    // Off again: it slides, for its own duration.
    own_reduce_motion(&mut m, false);
    press(&mut m, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(m.driver().durations, vec![ms(500), ms(500)]);
    assert_eq!(m.driver().fades.len(), 2);
}

/// R9.1: the system's reduce-motion setting fades a HUD as HudKata's own does; HudKata's own on
/// reduces motion whatever the system says, and off follows it; the report says each.
#[test]
fn the_systems_reduce_motion_or_hudkatas_own_reduces_it() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    let reduced = |m: &Manager<Fake>| {
        let r: serde_json::Value = serde_json::from_str(&m.report()).unwrap();
        (
            r["reduceMotion"]["system"] == true,
            r["reduceMotion"]["own"] == true,
            r["reduceMotion"]["reduced"] == true,
        )
    };
    assert_eq!(reduced(&m), (false, false, false));
    m.handle(Event::ReduceMotion(true));
    assert_eq!(reduced(&m), (true, false, true));
    assert!(
        m.events
            .iter()
            .any(|e| e == "the system's reduce motion: on")
    );
    press(&mut m, Key::Char('1'));
    assert!(m.driver().out_of_sight(note));
    assert_eq!(m.driver().fades, vec![(Direction::Out, ms(100))]);
    own_reduce_motion(&mut m, true);
    m.handle(Event::ReduceMotion(false));
    assert_eq!(
        reduced(&m),
        (false, true, true),
        "HudKata's own, whatever the system says"
    );
    press(&mut m, Key::Char('1'));
    assert_eq!(m.driver().fades.len(), 2);
    own_reduce_motion(&mut m, false);
    assert_eq!(reduced(&m), (false, false, false));
    assert!(
        m.events
            .iter()
            .any(|e| e == "HudKata's own reduce motion: off")
    );
    press(&mut m, Key::Char('1'));
    assert_eq!(
        m.driver().fades.len(),
        2,
        "off, following the system: a slide"
    );
    assert_eq!(m.driver().durations, vec![ms(200)]);
    // Told again as it is, nothing changes.
    let told = m.events.len();
    m.handle(Event::ReduceMotion(false));
    assert_eq!(m.events.len(), told);
}

/// R9.1, R4.3: a slide set to take no time still shows and hides a HUD at once under reduced motion,
/// with no picture to fade.
#[test]
fn reduced_motion_leaves_a_slide_of_no_time_at_once() {
    use crate::settings::Request;
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.handle(Event::Requested(vec![Request::Duration {
        id: "1".into(),
        ms: 0,
    }]));
    m.handle(Event::ReduceMotion(true));
    press(&mut m, Key::Char('1'));
    assert!(m.driver().out_of_sight(note));
    press(&mut m, Key::Char('1'));
    assert!(!m.driver().out_of_sight(note));
    assert!(m.driver().fades.is_empty() && m.driver().durations.is_empty());
    assert!(
        m.events
            .iter()
            .any(|e| e.contains("in from") && e.ends_with(", at once: 0 ms)"))
    );
}

/// R9.1, R10.7: under reduced motion the rolodex doesn't turn: each roll puts the cards in their
/// new places at once.
#[test]
fn under_reduced_motion_the_rolodex_rolls_at_once() {
    let (mut m, _, _) = three_huds();
    m.handle(Event::ReduceMotion(true));
    press(&mut m, Key::Tab);
    rkey(&mut m, Key::Down);
    m.handle(Event::RolodexScroll(-1));
    assert_eq!(selected(&m), Some(id('1')));
    assert_eq!(m.driver().jumps, vec![1, -1]);
    assert!(m.driver().rolls.is_empty(), "nothing turned");
}

// MARK: Reversing a slide (R4.6)

/// HUD 1's slide set to take `n` ms (R4.3).
fn slide_for(m: &mut Manager<Fake>, n: u32) {
    m.handle(Event::Requested(vec![crate::settings::Request::Duration {
        id: "1".into(),
        ms: n,
    }]));
}

/// `e`, posted `n` ms into the next slide to start, as the platform posts what comes while it runs.
fn into_slide(m: &mut Manager<Fake>, n: u64, e: Event) {
    m.driver_mut().into_slide.push((ms(n), e));
}

/// The prefix's taps from `n` ms into the next slide, then `k` in HUD mode 300 ms in.
fn press_into_slide(m: &mut Manager<Fake>, n: u64, k: Key) {
    let mut t = n;
    for _ in 0..2 {
        into_slide(m, t, Event::Flags(Modifiers::CMD, ms(t)));
        t += 50;
        into_slide(m, t, Event::Flags(Modifiers::NONE, ms(t)));
        t += 100;
    }
    into_slide(m, n + 300, Event::ModeKey(KeyPress::plain(k)));
}

/// The events a slide put back, handled in their turn, as the platform hands them on.
fn handle_queued(m: &mut Manager<Fake>) {
    while let Some(e) = m.driver_mut().next_queued() {
        m.handle(e);
    }
}

fn reversals(m: &Manager<Fake>) -> usize {
    m.events
        .iter()
        .filter(|e| e.contains(": reversed "))
        .count()
}

/// HUD 1 bound, its slide 1000 ms, shown with the focus, in from Finder's window, which had the
/// focus before; past the 600 ms in which the focus moving doesn't count.
fn shown_slowly() -> (Manager<Fake>, WindowRef, WindowRef) {
    let (mut m, note, other) = setup();
    bind(&mut m);
    slide_for(&mut m, 1000);
    press(&mut m, Key::Char('1'));
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && m.driver().frontmost == Some(TEXT));
    wait(&mut m, 700);
    m.driver_mut().durations.clear();
    m.driver_mut().calls.clear();
    (m, note, other)
}

/// R4.6, R3.2: the id pressed while its HUD slides out reverses it from where the picture is: back
/// in, in view, its app shown again, crossed off the list (R2.7), its frame (R4.9), the focus its,
/// HUD mode closed.
#[test]
fn the_id_during_a_slide_out_brings_it_back_in() {
    let (mut m, note, _) = shown_slowly();
    press_into_slide(&mut m, 100, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    let h = hud(&m, '1');
    assert!(h.shown && !m.driver().out_of_sight(note));
    assert!(!m.driver().app_hidden(TEXT));
    assert!(away(&m).is_empty(), "crossed off the list");
    assert!(m.driver().frames.contains_key(&id('1')), "its frame");
    assert_eq!(m.driver().frontmost, Some(TEXT));
    assert!(!m.mode_open() && m.driver().overlay.is_none());
    assert_eq!(m.driver().durations.len(), 2, "out, then back in");
    assert!(m.driver().queued.is_empty());
    assert!(
        m.events
            .iter()
            .any(|e| e.starts_with("HUD 1: out of the top, reversed: in again (AppHidden)"))
    );
}

/// R4.6, R3.3: the id pressed while its HUD slides in reverses it back out, the window never brought
/// back: still out of sight, its app still hidden, still written down (R2.7); the focus back to the
/// window that had it, as a slide out gives it; no frame.
#[test]
fn the_id_during_a_slide_in_sends_it_back_out() {
    let (mut m, note, other) = shown_slowly();
    press(&mut m, Key::Char('1'));
    let listed = away(&m);
    assert_eq!(listed.len(), 1);
    m.driver_mut().calls.clear();
    let writes = m.driver().away_writes.len();
    press_into_slide(&mut m, 100, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    assert!(m.driver().app_hidden(TEXT));
    assert_eq!(away(&m), listed, "still written down");
    assert_eq!(m.driver().away_writes.len(), writes, "never crossed off");
    assert!(!m.driver().calls.contains(&format!("show {TEXT}")));
    assert!(!m.driver().calls.contains(&format!("activate {TEXT}")));
    assert_eq!(m.driver().frontmost, Some(OTHER));
    assert!(m.driver().calls.contains(&format!("raise {}", other.0)));
    assert!(!m.driver().frames.contains_key(&id('1')));
    assert!(m.driver().overlay.is_none() && !m.mode_open());
    assert!(
        m.events
            .iter()
            .any(|e| e == "HUD 1: in from the top, reversed: out again (AppHidden)")
    );
    // Its id again: in, as from out of sight.
    wait(&mut m, 100);
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
}

/// R4.6, R5.2, A4.1: a parked window whose slide out is reversed is moved back to its frame and
/// listed again, and crossed off.
#[test]
fn a_parked_slide_out_reversed_is_moved_back_and_listed() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    slide_for(&mut m, 1000);
    let docked = frame(&m, note);
    press_into_slide(&mut m, 100, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert!(
        m.driver()
            .calls
            .iter()
            .any(|c| c.starts_with(&format!("move {} to 1540", note.0))),
        "parked under the picture"
    );
    assert_eq!(reversals(&m), 1);
    assert_eq!(frame(&m, note), docked);
    assert!(!m.driver().unlisted.contains(&note), "listed again");
    assert!(away(&m).is_empty());
    assert!(hud(&m, '1').shown);
}

/// R4.6: reversed twice, a slide goes the first way again, and ends as that slide ends: out of
/// sight, the focus given back.
#[test]
fn reversing_twice_goes_the_first_way_again() {
    let (mut m, note, other) = shown_slowly();
    press_into_slide(&mut m, 400, Key::Char('1'));
    press_into_slide(&mut m, 750, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 2, "{:?}", m.events);
    assert_eq!(m.driver().durations.len(), 3);
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    assert_eq!(away(&m).len(), 1);
    assert_eq!(m.driver().frontmost, Some(OTHER));
    assert!(m.driver().calls.contains(&format!("raise {}", other.0)));
    // In again, reversed twice: in.
    wait(&mut m, 100);
    press_into_slide(&mut m, 100, Key::Char('1'));
    press_into_slide(&mut m, 450, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 4, "{:?}", m.events);
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert!(away(&m).is_empty());
    assert_eq!(m.driver().frontmost, Some(TEXT));
}

/// R4.6: a reversal takes the HUD's duration in proportion to the distance back, not to the time
/// gone: 300 ms into a slide out, which eases in, less than 30% of the way, so less than 300 ms;
/// into a slide in, which eases out, more.
#[test]
fn a_reversal_takes_the_time_in_proportion_to_the_distance() {
    use crate::slide::Direction;
    let (mut m, _, _) = shown_slowly();
    into_slide(&mut m, 300, Event::HudWindowClick);
    into_slide(&mut m, 300, Event::ModeKey(KeyPress::plain(Key::Char('1'))));
    let before = m.driver().now;
    press(&mut m, Key::Char('1'));
    let full = ms(1000);
    let back = m.driver().durations[1];
    let want = full.mul_f64(Direction::Out.ease(0.3));
    assert!(
        back.abs_diff(want) <= Duration::from_micros(1),
        "{back:?} {want:?}"
    );
    assert!(back < ms(300));
    // The time gone: the prefix and the picture shown, the 300 ms, the reversal, the handover.
    let gone = m.driver().now - before;
    assert!(
        gone >= ms(300) + back && gone < ms(300) + back + ms(500),
        "{gone:?}"
    );
    let n = format!(
        "HUD 1: reversed {:.0}% in: in again over {} ms",
        (1.0 - Direction::Out.ease(0.3)) * 100.0,
        back.as_millis()
    );
    assert!(m.events.contains(&n), "{n} in {:?}", m.events);

    wait(&mut m, 700);
    press(&mut m, Key::Char('1'));
    m.driver_mut().durations.clear();
    into_slide(&mut m, 300, Event::HudWindowClick);
    into_slide(&mut m, 300, Event::ModeKey(KeyPress::plain(Key::Char('1'))));
    press(&mut m, Key::Char('1'));
    let back = m.driver().durations[1];
    let want = full.mul_f64(Direction::In.ease(0.3));
    assert!(
        back.abs_diff(want) <= Duration::from_micros(1),
        "{back:?} {want:?}"
    );
    assert!(back > ms(300));
}

/// R4.6, R10.3, R10.7, R7.1: its sector clicked, its card chosen in the rolodex, or its line in the
/// menu bar item's menu, while it slides: each reverses it, as its id does.
#[test]
fn its_sector_its_card_and_its_menu_line_reverse_it_too() {
    let (mut m, note, _) = shown_slowly();
    // Its sector, HUD mode opened by a click on the HUD window.
    into_slide(&mut m, 100, Event::HudWindowClick);
    into_slide(&mut m, 200, Event::SectorClick(id('1')));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    assert!(hud(&m, '1').shown && !m.mode_open());
    // Its card: TAB opens the rolodex, Enter chooses the card in front, HUD 1's.
    wait(&mut m, 700);
    into_slide(&mut m, 100, Event::HudWindowClick);
    into_slide(&mut m, 150, Event::ModeKey(KeyPress::plain(Key::Tab)));
    into_slide(&mut m, 250, Event::RolodexKey(KeyPress::plain(Key::Return)));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 2, "{:?}", m.events);
    assert!(hud(&m, '1').shown && m.rolodex().is_none());
    // A click on its card.
    wait(&mut m, 700);
    into_slide(&mut m, 100, Event::HudWindowClick);
    into_slide(&mut m, 150, Event::ModeKey(KeyPress::plain(Key::Tab)));
    into_slide(&mut m, 250, Event::RolodexClick(Some(id('1'))));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 3, "{:?}", m.events);
    assert!(hud(&m, '1').shown);
    // Its line in the menu bar item's menu.
    wait(&mut m, 700);
    into_slide(&mut m, 200, Event::Chose(Choice::Toggle(id('1'))));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 4, "{:?}", m.events);
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert!(m.driver().queued.is_empty());
}

/// R4.6, R10.4: Esc on a HUD sliding out leaves it going; on one sliding in, it sends it back out, as
/// Esc slides out a shown one. (HUD mode stays open through a slide only when its line in the menu
/// bar item's menu slid it.)
#[test]
fn esc_on_a_sliding_hud_sends_it_out() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    slide_for(&mut m, 1000);
    wait(&mut m, 700);
    prefix(&mut m);
    into_slide(&mut m, 200, Event::ModeKey(KeyPress::plain(Key::Escape)));
    m.handle(Event::Chose(Choice::Toggle(id('1'))));
    assert!(
        m.events
            .iter()
            .any(|e| e == "Esc: HUD 1 out: going already")
    );
    assert_eq!(reversals(&m), 0, "{:?}", m.events);
    assert!(!hud(&m, '1').shown && !m.mode_open());
    // Parked, its window still has the focus here, for HUD mode to remember.
    m.driver_mut().focus(TEXT, Some(note));
    wait(&mut m, 100);
    prefix(&mut m);
    into_slide(&mut m, 200, Event::ModeKey(KeyPress::plain(Key::Escape)));
    m.handle(Event::Chose(Choice::Toggle(id('1'))));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    assert!(
        m.events
            .iter()
            .any(|e| e.starts_with("Esc: HUD 1 out: reversed "))
    );
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
}

/// R4.6: what the user does for another HUD while one slides waits for the slide's end, and so does
/// everything of the user's after it, in order, even the sliding HUD's id: HUDs move in the order
/// asked. The prefix before it is handled at once: HUD mode opens.
#[test]
fn another_huds_id_waits_for_the_slide_and_holds_what_follows() {
    let (mut m, _, other) = shown_slowly();
    // HUD 2 is Finder's window: HUD 1 goes as the focus leaves it, HUD 2 by its id, and HUD 1
    // comes back in.
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Down);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    wait(&mut m, 1400);
    press(&mut m, Key::Char('2'));
    assert!(!hud(&m, '1').shown && !hud(&m, '2').shown, "{:?}", m.events);
    press(&mut m, Key::Char('1'));
    wait(&mut m, 700);
    assert!(hud(&m, '1').shown && m.driver().frontmost == Some(TEXT));
    press_into_slide(&mut m, 100, Key::Char('2'));
    press_into_slide(&mut m, 500, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 0, "{:?}", m.events);
    assert!(!hud(&m, '1').shown, "its slide ran to its end");
    assert!(m.mode_open(), "the prefix opened HUD mode at once");
    let queued: Vec<Event> = m.driver().queued.iter().cloned().collect();
    let keys: Vec<&Event> = queued
        .iter()
        .filter(|e| matches!(e, Event::ModeKey(_)))
        .collect();
    assert_eq!(
        keys,
        vec![
            &Event::ModeKey(KeyPress::plain(Key::Char('2'))),
            &Event::ModeKey(KeyPress::plain(Key::Char('1')))
        ]
    );
    assert_eq!(
        queued.len(),
        6,
        "the second prefix's taps wait too: {queued:?}"
    );
    handle_queued(&mut m);
    assert!(hud(&m, '2').shown, "then HUD 2's id, in");
}

/// R4.6, R4.7: what isn't the user's (the focus moving, a window moving, a timer) waits for the
/// slide's end, in order, and doesn't reverse it.
#[test]
fn the_focus_and_the_windows_wait_for_the_slide() {
    let (mut m, note, _) = shown_slowly();
    press(&mut m, Key::Char('1'));
    wait(&mut m, 100);
    into_slide(&mut m, 100, Event::FocusMoved(TEXT));
    into_slide(&mut m, 200, Event::Moved(note));
    into_slide(&mut m, 300, Event::Timer(Timer::Settle(id('1'), 0)));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 0);
    assert!(hud(&m, '1').shown, "{:?}", m.events);
    let queued: Vec<Event> = m.driver().queued.iter().cloned().collect();
    assert_eq!(
        queued,
        vec![
            Event::FocusMoved(TEXT),
            Event::Moved(note),
            Event::Timer(Timer::Settle(id('1'), 0))
        ]
    );
    handle_queued(&mut m);
    assert!(
        hud(&m, '1').shown,
        "the focus moving just after it slid in doesn't count"
    );
}

/// R4.6, R3.3, R4.7: a HUD whose slide out, as the focus left it, is reversed notes the window the
/// focus went to: slid out by its id later, the focus goes back there.
#[test]
fn reversed_back_in_after_the_focus_left_it_gives_the_focus_back_there() {
    const MAIL: i32 = 30;
    let (mut m, _, _) = shown_slowly();
    m.driver_mut().app(MAIL, "Mail");
    let mail = m
        .driver_mut()
        .add_window(MAIL, "inbox", Rect::new(50.0, 50.0, 500.0, 400.0));
    m.driver_mut().focus(MAIL, Some(mail));
    m.handle(Event::FocusMoved(TEXT));
    press_into_slide(&mut m, 100, Key::Char('1'));
    wait(&mut m, 600);
    assert!(
        m.events
            .iter()
            .any(|e| e == "HUD 1: the focus left it; sliding out")
    );
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    assert!(hud(&m, '1').shown && m.driver().frontmost == Some(TEXT));
    wait(&mut m, 700);
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown);
    assert_eq!(
        m.driver().frontmost,
        Some(MAIL),
        "the focus back where it had gone"
    );
}

/// R4.6, R3.3: a HUD slid out by its id with the focus, reversed back in, keeps the window that had
/// the focus before it came in: slid out later, the focus goes back there.
#[test]
fn reversed_back_in_it_still_gives_the_focus_back_to_the_window_before() {
    let (mut m, _, other) = shown_slowly();
    press_into_slide(&mut m, 100, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1);
    m.driver_mut().calls.clear();
    wait(&mut m, 700);
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown);
    assert_eq!(m.driver().frontmost, Some(OTHER));
    assert!(m.driver().calls.contains(&format!("raise {}", other.0)));
}

/// R4.6, R4.7: HUD 2 brought in over HUD 1, which has the focus, and reversed: HUD 1 keeps the
/// focus, given back to it, and stays.
#[test]
fn another_hud_reversed_on_its_way_in_leaves_the_first_with_the_focus() {
    let (mut m, note, other) = shown_slowly();
    // HUD 2 is Finder's window, out of sight; HUD 1 shown, with the focus.
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Down);
    m.handle(Event::PickerKey(KeyPress::plain(Key::Return)));
    wait(&mut m, 700);
    press(&mut m, Key::Char('2'));
    wait(&mut m, 700);
    press(&mut m, Key::Char('1'));
    m.handle(Event::Requested(vec![crate::settings::Request::Duration {
        id: "2".into(),
        ms: 1000,
    }]));
    wait(&mut m, 700);
    assert!(hud(&m, '1').shown && !hud(&m, '2').shown);
    assert_eq!(m.driver().frontmost, Some(TEXT));
    press_into_slide(&mut m, 100, Key::Char('2'));
    press(&mut m, Key::Char('2'));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    assert!(!hud(&m, '2').shown && m.driver().out_of_sight(other));
    assert_eq!(m.driver().frontmost, Some(TEXT));
    assert_eq!(m.driver().apps[&TEXT].focused, Some(note));
    m.handle(Event::FocusMoved(TEXT));
    wait(&mut m, 1000);
    assert!(hud(&m, '1').shown, "HUD 1 stays: the focus never left it");
}

/// R4.6, R4.9: a pinned HUD reversed back in stays pinned, its frame back, flipped.
#[test]
fn a_pinned_hud_reversed_back_in_stays_pinned() {
    let (mut m, _, _) = shown_slowly();
    m.handle(Event::TabClick(id('1')));
    assert!(hud(&m, '1').pinned);
    press_into_slide(&mut m, 100, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1);
    assert!(hud(&m, '1').pinned && hud(&m, '1').shown);
    assert!(m.driver().frames.get(&id('1')).is_some_and(|f| f.pinned));
}

/// R4.6: what a slide handles at once (HUD mode and the rolodex worked, keys that do nothing) and
/// what waits: a window's moves, not holding the user's; the arrows, and everything of the user's
/// after them, the sliding HUD's id too.
#[test]
fn what_a_slide_handles_at_once_and_what_waits() {
    let (mut m, note, _) = shown_slowly();
    let k = |key| Event::ModeKey(KeyPress::plain(key));
    let cmd = |c| {
        Event::ModeKey(KeyPress {
            key: Key::Char(c),
            mods: Modifiers::CMD,
        })
    };
    let r = |key| Event::RolodexKey(KeyPress::plain(key));
    let posted = [
        Event::HudWindowClick,
        Event::ModePointer(None),
        Event::KeyDown,
        k(Key::Char('!')),
        k(Key::Char('z')),
        cmd('x'),
        k(Key::Return),
        k(Key::Tab),
        r(Key::Down),
        r(Key::Other),
        Event::RolodexScroll(1),
        Event::RolodexClick(None),
        Event::Moved(note),
        Event::HudWindowClick,
        k(Key::Escape),
        Event::HudWindowClick,
        k(Key::Up),
        k(Key::Char('1')),
        Event::TabClick(id('1')),
        cmd('q'),
    ];
    for (n, e) in posted.into_iter().enumerate() {
        into_slide(&mut m, 100 + 10 * n as u64, e);
    }
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 0, "{:?}", m.events);
    assert!(!hud(&m, '1').shown);
    for said in [
        "key ! does nothing",
        "no HUD Z",
        "a key with a modifier does nothing",
        "a key that does nothing yet",
        "rolodex (1 cards; HUD 1 selected)",
        "a key that does nothing in the rolodex",
        "rolodex closed: a click outside",
    ] {
        assert!(m.events.iter().any(|e| e == said), "{said}: {:?}", m.events);
    }
    assert!(m.mode_open(), "the last click opened HUD mode");
    let queued: Vec<Event> = m.driver().queued.iter().cloned().collect();
    assert_eq!(
        queued,
        vec![
            Event::Moved(note),
            k(Key::Up),
            k(Key::Char('1')),
            Event::TabClick(id('1')),
            cmd('q'),
        ]
    );
    assert!(!m.driver().quit);
}

/// A picture that never says it has arrived isn't waited for long past its slide's end.
#[test]
fn a_picture_that_never_arrives_isnt_waited_for_long() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    m.driver_mut().stuck = true;
    let before = m.driver().now;
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    let gone = m.driver().now - before;
    assert!(gone >= ms(1200) && gone < ms(1700), "{gone:?}");
}

// MARK: Reversing a fade (R9.1, R4.6)

/// HUD 1 bound, its slide 500 ms, HudKata's own Reduce motion on, shown with the focus, in from
/// Finder's window; past the 600 ms in which the focus moving doesn't count.
fn shown_faded() -> (Manager<Fake>, WindowRef, WindowRef) {
    let (mut m, note, other) = setup();
    bind(&mut m);
    slide_for(&mut m, 500);
    own_reduce_motion(&mut m, true);
    press(&mut m, Key::Char('1'));
    m.driver_mut().focus(OTHER, Some(other));
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && m.driver().frontmost == Some(TEXT));
    wait(&mut m, 700);
    m.driver_mut().fades.clear();
    m.driver_mut().calls.clear();
    (m, note, other)
}

/// R9.1, R4.6: the id pressed while its HUD fades out reverses the fade from the alpha it has, back
/// in where it is, in the share of 100 ms the alpha back is of the whole: 40 ms into a fade out,
/// which eases in, less than 40% of the way, so less than 40 ms. It ends as a slide out reversed
/// does: in view, its app shown again, crossed off the list (R2.7), its frame, the focus its. No
/// slide at all.
#[test]
fn the_id_during_a_fade_out_brings_it_back_in_where_it_is() {
    let (mut m, note, _) = shown_faded();
    into_slide(&mut m, 40, Event::HudWindowClick);
    into_slide(&mut m, 40, Event::ModeKey(KeyPress::plain(Key::Char('1'))));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    let back = FADE.mul_f64(Direction::Out.ease(0.4));
    let fades = m.driver().fades.clone();
    assert_eq!(fades.len(), 2, "{fades:?}");
    assert_eq!(fades[0], (Direction::Out, FADE));
    assert_eq!(fades[1].0, Direction::In);
    assert!(
        fades[1].1.abs_diff(back) <= Duration::from_micros(1),
        "{:?} {back:?}",
        fades[1].1
    );
    assert!(back < ms(40));
    let n = format!(
        "HUD 1: reversed {:.0}% in: in again over {} ms, fading",
        (1.0 - Direction::Out.ease(0.4)) * 100.0,
        back.as_millis()
    );
    assert!(m.events.contains(&n), "{n} in {:?}", m.events);
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert!(!m.driver().app_hidden(TEXT));
    assert!(away(&m).is_empty(), "crossed off the list");
    assert!(m.driver().frames.contains_key(&id('1')), "its frame");
    assert_eq!(m.driver().frontmost, Some(TEXT));
    assert!(!m.mode_open() && m.driver().overlay.is_none());
    assert!(m.driver().durations.is_empty(), "no slide");
    assert!(!m.driver().calls.iter().any(|c| c.starts_with("slide")));
    assert!(
        m.events
            .iter()
            .any(|e| e.starts_with("HUD 1: out of the top, reversed: in again (AppHidden)"))
    );
}

/// R9.1, R4.6, R3.3: the id pressed while its HUD fades in reverses it back out from the alpha it
/// has, in the share of 100 ms: 40 ms into a fade in, which eases out, more than 40% of the way, so
/// more than 40 ms back. The window never came back: still out of sight, its app hidden, still
/// written down; the focus back to the window that had it.
#[test]
fn the_id_during_a_fade_in_sends_it_back_out() {
    let (mut m, note, _) = shown_faded();
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown);
    let listed = away(&m);
    wait(&mut m, 100);
    m.driver_mut().fades.clear();
    let writes = m.driver().away_writes.len();
    into_slide(&mut m, 40, Event::Chose(Choice::Toggle(id('1'))));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    let back = FADE.mul_f64(Direction::In.ease(0.4));
    let fades = m.driver().fades.clone();
    assert_eq!(fades.len(), 2, "{fades:?}");
    assert_eq!(fades[0], (Direction::In, FADE));
    assert_eq!(fades[1].0, Direction::Out);
    assert!(
        fades[1].1.abs_diff(back) <= Duration::from_micros(1),
        "{:?} {back:?}",
        fades[1].1
    );
    assert!(back > ms(40));
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    assert!(m.driver().app_hidden(TEXT));
    assert_eq!(away(&m), listed, "still written down");
    assert_eq!(m.driver().away_writes.len(), writes, "never crossed off");
    assert_eq!(m.driver().frontmost, Some(OTHER));
    assert!(!m.driver().frames.contains_key(&id('1')));
    assert!(m.driver().overlay.is_none());
    assert!(
        m.events
            .iter()
            .any(|e| e == "HUD 1: in from the top, reversed: out again (AppHidden)")
    );
    // Its id again: in, faded.
    wait(&mut m, 100);
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert_eq!(m.driver().fades.last(), Some(&(Direction::In, FADE)));
}

/// R9.1, R4.6: a fade reversed twice goes on from where it is each time, and what waits for a slide
/// waits for a fade: another HUD's id, put back for after it, in order.
#[test]
fn a_fade_reversed_twice_ends_where_it_began_and_others_wait() {
    let (mut m, note, _) = shown_faded();
    // Back in from 30 ms (12 ms back), out again 6 ms into that, then another HUD's id.
    into_slide(&mut m, 30, Event::Chose(Choice::Toggle(id('1'))));
    into_slide(&mut m, 36, Event::Chose(Choice::Toggle(id('1'))));
    into_slide(&mut m, 38, Event::Chose(Choice::Toggle(id('2'))));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 2, "{:?}", m.events);
    let directions: Vec<Direction> = m.driver().fades.iter().map(|(d, _)| *d).collect();
    assert_eq!(
        directions,
        vec![Direction::Out, Direction::In, Direction::Out]
    );
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    assert_eq!(
        m.driver().queued.iter().cloned().collect::<Vec<_>>(),
        vec![Event::Chose(Choice::Toggle(id('2')))],
        "another HUD's id waits"
    );
}

/// R9.1, R4.6, R10.4: Esc on a HUD fading in sends it back out, as on one sliding in.
#[test]
fn esc_on_a_hud_fading_in_sends_it_back_out() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    own_reduce_motion(&mut m, true);
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown);
    m.driver_mut().focus(TEXT, Some(note));
    wait(&mut m, 700);
    prefix(&mut m);
    into_slide(&mut m, 40, Event::ModeKey(KeyPress::plain(Key::Escape)));
    m.handle(Event::Chose(Choice::Toggle(id('1'))));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    assert!(
        m.events
            .iter()
            .any(|e| e.starts_with("Esc: HUD 1 out: reversed ") && e.ends_with(", fading"))
    );
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
}

const GAME: i32 = 30;

/// A game in full screen on the display at `frame`, in front, with the focus (R6.4).
fn full_screen_app(m: &mut Manager<Fake>, frame: Rect) -> WindowRef {
    m.driver_mut().app(GAME, "Game");
    let g = m.driver_mut().add_window(GAME, "game", frame);
    m.driver_mut().win_mut(g).full_screen = true;
    m.driver_mut().focus(GAME, Some(g));
    g
}

/// R6.4: where the platform allows (X11), a HUD slides in over an app in full screen on its display,
/// taking the focus, and says it is over it; sliding out gives the focus back to the app, still in
/// full screen and filling its display.
#[test]
fn a_hud_slides_in_over_an_app_in_full_screen_where_the_platform_allows() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    let main = m.driver().displays[0].frame;
    let game = full_screen_app(&mut m, main);
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('1'));
    let h = hud(&m, '1');
    assert!(h.shown && !m.driver().out_of_sight(note));
    assert_eq!(h.over_full_screen(), Some(GAME));
    assert!(m.driver().calls.iter().any(|c| c.starts_with("slide In")));
    assert_eq!(m.driver().frontmost, Some(TEXT), "the focus");
    assert!(m.driver().notices.is_empty());
    assert!(m.report().contains("\"overFullScreen\":true"));
    assert!(
        m.events
            .iter()
            .any(|e| e.starts_with("HUD 1: in from the top")
                && e.ends_with("over a full-screen app")),
        "{:?}",
        m.events
    );
    press(&mut m, Key::Char('1'));
    let h = hud(&m, '1');
    assert!(!h.shown && h.over_full_screen().is_none());
    assert_eq!(m.driver().frontmost, Some(GAME), "the focus back");
    assert!(m.driver().calls.contains(&format!("raise {}", game.0)));
    let g = m.driver().win(game);
    assert!(g.full_screen && g.w.frame == main, "as it was");
    assert!(m.report().contains("\"overFullScreen\":false"));
}

/// R6.4, R6.4.1: where the platform doesn't allow it (macOS, while A2.6 is open), a HUD's id with an
/// app in full screen on its display shows a short notice instead: no slide, the HUD out of sight,
/// the app keeping the focus. Out of full screen, the id slides it in.
#[test]
fn over_an_app_in_full_screen_a_huds_id_shows_a_notice_where_it_cant_slide() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    let main = m.driver().displays[0].frame;
    let game = full_screen_app(&mut m, main);
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('1'));
    assert!(!hud(&m, '1').shown && m.driver().out_of_sight(note));
    assert_eq!(
        m.driver().notices,
        vec!["HUD 1 can't slide in over a full-screen app".to_string()]
    );
    let calls = &m.driver().calls;
    assert!(
        !calls
            .iter()
            .any(|c| c.starts_with("slide") || *c == format!("activate {TEXT}")),
        "{calls:?}"
    );
    assert_eq!(m.driver().frontmost, Some(GAME));
    m.driver_mut().win_mut(game).full_screen = false;
    press(&mut m, Key::Char('1'));
    let h = hud(&m, '1');
    assert!(h.shown && h.over_full_screen().is_none());
    assert_eq!(m.driver().notices.len(), 1);
}

/// R6.4: an app in full screen on another display, or minimized, leaves a HUD's slide as it is.
#[test]
fn an_app_in_full_screen_elsewhere_leaves_the_slide_alone() {
    let (mut m, _, _) = setup();
    let right = Rect::new(1440.0, 0.0, 1280.0, 800.0);
    m.driver_mut().displays.push(Display {
        key: "right".into(),
        name: "Right".into(),
        frame: right,
        usable: Rect::new(1440.0, 25.0, 1280.0, 775.0),
        scale: 1.0,
    });
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    let game = full_screen_app(&mut m, right);
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown && hud(&m, '1').over_full_screen().is_none());
    press(&mut m, Key::Char('1'));
    m.driver_mut().win_mut(game).w.frame = m.driver().displays[0].frame;
    m.driver_mut().win_mut(game).w.minimized = true;
    press(&mut m, Key::Char('1'));
    assert!(hud(&m, '1').shown);
    assert!(m.driver().notices.is_empty());
}

/// R2.4, R6.4.1: a closed window's HUD, its window found again while an app in full screen fills its
/// display where no HUD can slide over one, is bound to it where it stands, with the notice, and
/// doesn't slide.
#[test]
fn a_window_found_again_over_an_app_in_full_screen_is_bound_where_it_stands() {
    let (mut m, note, _) = setup();
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    let at = Rect::new(300.0, 300.0, 600.0, 400.0);
    let again = m.driver_mut().add_window(TEXT, "note", at);
    let main = m.driver().displays[0].frame;
    full_screen_app(&mut m, main);
    m.driver_mut().calls.clear();
    press(&mut m, Key::Char('1'));
    assert_eq!(hud(&m, '1').window, Some(again));
    assert_eq!(frame(&m, again), at, "where it stands");
    assert!(!m.driver().out_of_sight(again));
    assert!(!m.driver().calls.iter().any(|c| c.starts_with("slide")));
    assert_eq!(
        m.driver().notices,
        vec!["HUD 1 can't slide in over a full-screen app".to_string()]
    );
}

/// R2.4, R6.4: where the platform allows (X11), the window found again slides in over it.
#[test]
fn a_window_found_again_slides_in_over_an_app_in_full_screen_where_allowed() {
    let (mut m, note, _) = setup();
    m.driver_mut().plays_linux = true;
    bind(&mut m);
    press(&mut m, Key::Char('1'));
    m.driver_mut().win_mut(note).closed = true;
    m.handle(Event::Closed(note));
    let again = m
        .driver_mut()
        .add_window(TEXT, "note", Rect::new(300.0, 300.0, 600.0, 400.0));
    let main = m.driver().displays[0].frame;
    full_screen_app(&mut m, main);
    press(&mut m, Key::Char('1'));
    let h = hud(&m, '1');
    assert_eq!(h.window, Some(again));
    assert!(h.shown && h.over_full_screen() == Some(GAME));
    assert!(m.driver().calls.iter().any(|c| c.starts_with("slide In")));
    assert!(m.driver().notices.is_empty());
}

/// R6.4, R6.4.1, R9.1: under reduced motion, a fade in over an app in full screen follows a slide
/// in's rule: where the platform allows (X11) the HUD fades in over it, with the focus; where it
/// doesn't (macOS, while A2.6 is open), its id shows the notice, with no fade.
#[test]
fn a_fade_in_over_an_app_in_full_screen_follows_a_slide_ins_rule() {
    for linux in [true, false] {
        let (mut m, note, _) = setup();
        m.driver_mut().plays_linux = linux;
        own_reduce_motion(&mut m, true);
        bind(&mut m);
        press(&mut m, Key::Char('1'));
        assert!(!hud(&m, '1').shown, "linux {linux}");
        let main = m.driver().displays[0].frame;
        full_screen_app(&mut m, main);
        m.driver_mut().calls.clear();
        press(&mut m, Key::Char('1'));
        let faded = m.driver().calls.iter().any(|c| c == "fade In");
        let h = hud(&m, '1');
        if linux {
            assert!(faded && h.shown && h.over_full_screen() == Some(GAME));
            assert_eq!(m.driver().frontmost, Some(TEXT));
            assert!(m.driver().notices.is_empty());
        } else {
            assert!(!faded && !h.shown && m.driver().out_of_sight(note));
            assert_eq!(
                m.driver().notices,
                vec!["HUD 1 can't slide in over a full-screen app".to_string()]
            );
            assert_eq!(m.driver().frontmost, Some(GAME));
        }
    }
}

/// R4.6, R6.4: a slide out reversed back in isn't a new slide in: an app in full screen come on its
/// display meanwhile doesn't stop it, even where no HUD slides over one (macOS), and no notice shows.
#[test]
fn a_slide_out_reversed_back_in_isnt_asked_about_full_screen_again() {
    let (mut m, note, _) = shown_slowly();
    let main = m.driver().displays[0].frame;
    m.driver_mut().app(GAME, "Game");
    let g = m.driver_mut().add_window(GAME, "game", main);
    m.driver_mut().win_mut(g).full_screen = true;
    press_into_slide(&mut m, 100, Key::Char('1'));
    press(&mut m, Key::Char('1'));
    assert_eq!(reversals(&m), 1, "{:?}", m.events);
    assert!(hud(&m, '1').shown && !m.driver().out_of_sight(note));
    assert!(m.driver().notices.is_empty());
}
