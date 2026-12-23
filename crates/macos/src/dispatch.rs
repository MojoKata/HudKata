//! Events from the platform to the manager, one at a time (A1.2). Everything the system tells HudKata
//! (a key, a window moving, a timer) is posted here, on the main thread, and handed on in order. A
//! call the manager makes that waits (a slide) lets the system run meanwhile; what is posted then
//! waits its turn, but a window's moves and resizes, which are HudKata's own doing then, are dropped.
//! A slide takes what waits ([`take`]), handles what it can (R4.6), and puts the rest back
//! ([`put_back`]).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use hudkata_core::driver::Event;

type Handler = Box<dyn FnMut(Event)>;

thread_local! {
    static QUEUE: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// Sets what events are handed to: the app's manager.
pub fn set_handler(handler: impl FnMut(Event) + 'static) {
    HANDLER.with(|h| *h.borrow_mut() = Some(Box::new(handler)));
}

/// Whether an event is being handled now.
pub fn busy() -> bool {
    BUSY.with(Cell::get)
}

/// Runs `f` as if handling an event, then the events posted meanwhile: HudKata starting.
pub fn run(f: impl FnOnce()) {
    BUSY.with(|b| b.set(true));
    f();
    drain();
}

fn drain() {
    while let Some(e) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
        // A bug in handling one event mustn't end HudKata with windows out of sight: it is said, and
        // the next event handled.
        let handled = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            HANDLER.with(|h| {
                if let Some(handler) = h.borrow_mut().as_mut() {
                    handler(e);
                }
            })
        }));
        if handled.is_err() {
            eprintln!("HudKata: an event's handling panicked; going on");
        }
    }
    BUSY.with(|b| b.set(false));
}

/// Posts `event`: handled now, or, while another is, after it.
pub fn post(event: Event) {
    if busy() {
        if !matches!(event, Event::Moved(_) | Event::Resized(_)) {
            QUEUE.with(|q| q.borrow_mut().push_back(event));
        }
        return;
    }
    QUEUE.with(|q| q.borrow_mut().push_back(event));
    BUSY.with(|b| b.set(true));
    drain();
}

/// The events waiting their turn, taken, oldest first.
pub fn take() -> Vec<Event> {
    QUEUE.with(|q| q.borrow_mut().drain(..).collect())
}

/// Puts `events` back, in their order, before any posted since: handled once the event being handled
/// is.
pub fn put_back(events: Vec<Event>) {
    QUEUE.with(|q| {
        let mut q = q.borrow_mut();
        for e in events.into_iter().rev() {
            q.push_front(e);
        }
    });
}
