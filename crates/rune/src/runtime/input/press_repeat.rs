//! A repeat a component asks for with a delay, while the element it asked from stays where that
//! kind of repeat belongs: a held press's drag (`Tx::drag_repeat_after`, as AppKit repeats a held
//! scroll bar track or stepper) or the hovered element's `on_hover` (`Tx::hover_repeat_after`, as
//! AppKit scrolls a menu's overflow arrows while the pointer rests on one). A frame at or after
//! the delay sends the handler once more, marked as the repeat on its `Tx`.
use crate::machine::{Attempt, Effects, Seq};

use super::*;

/// One repeat: armed for an element at a clock time, as one attempt, so a wake an earlier arm
/// asked for changes nothing.
#[derive(Debug, Default)]
pub(in crate::runtime) struct Repeat {
    seq: Seq,
    state: State,
}

/// Where the repeat stands.
#[derive(Clone, Debug, Default, PartialEq)]
enum State {
    /// No repeat waits.
    #[default]
    Idle,
    /// `path` hears again at `due` (clock seconds), as attempt `attempt`.
    Armed { attempt: Attempt, path: String, due: f64 },
}

impl State {
    fn attempt(&self) -> Option<Attempt> {
        match self {
            State::Armed { attempt, .. } => Some(*attempt),
            State::Idle => None,
        }
    }
}

enum Event<'a> {
    /// `path`'s handler asked for a repeat due at this clock time.
    Arm { path: &'a str, due: f64 },
    /// The press's release or cancel, or a hover that moved on, ends the repeat.
    End,
    /// A frame at `now`, carrying the `attempt` its wake was asked for: the repeat fires only
    /// if that is still the armed one.
    Due { attempt: Attempt, now: f64 },
}

#[derive(Debug, PartialEq)]
enum Effect {
    /// `path`'s handler hears again.
    Fire(String),
    /// Wake at this clock time, when the repeat is due.
    WakeAt(f64),
}

fn step(seq: &mut Seq, state: &mut State, event: Event) -> Effects<Effect> {
    match event {
        Event::Arm { path, due } => {
            let attempt = seq.next();
            *state = State::Armed { attempt, path: path.to_owned(), due };
            Effects::one(Effect::WakeAt(due))
        }
        Event::End => {
            *state = State::Idle;
            Effects::none()
        }
        Event::Due { attempt, now } => match state {
            State::Armed { attempt: armed, path, due } if *armed == attempt && *due <= now + 1e-6 => {
                let path = std::mem::take(path);
                *state = State::Idle;
                Effects::one(Effect::Fire(path))
            }
            _ => Effects::none(),
        },
    }
}

impl Repeat {
    /// Arms a repeat for `path` due at `due`; returns the wake time to schedule.
    fn arm(&mut self, path: &str, due: f64) -> f64 {
        let mut wake = due;
        for effect in step(&mut self.seq, &mut self.state, Event::Arm { path, due }) {
            if let Effect::WakeAt(at) = effect {
                wake = at;
            }
        }
        wake
    }

    /// Ends any armed repeat.
    fn end(&mut self) {
        let _ = step(&mut self.seq, &mut self.state, Event::End);
    }

    /// A repeat waits past `now`.
    fn waiting(&self, now: f64) -> bool {
        matches!(self.state, State::Armed { due, .. } if now + 1e-6 < due)
    }

    /// Follows an element whose path shifted across a sibling change.
    pub(super) fn rebind(&mut self, old: &str, new: &str) {
        if let State::Armed { path, .. } = &mut self.state && path == old {
            *path = new.to_owned();
        }
    }

    /// Consumes and returns the path of any repeat due by `now`.
    fn take_due(&mut self, now: f64) -> Option<String> {
        let attempt = self.state.attempt()?;
        step(&mut self.seq, &mut self.state, Event::Due { attempt, now }).into_iter().find_map(
            |effect| match effect {
                Effect::Fire(path) => Some(path),
                Effect::WakeAt(_) => None,
            },
        )
    }
}

impl capture::PointerState {
    /// Arms a drag repeat for `path` at `due`, while `path` holds the press; returns the wake time.
    #[inline]
    pub(in crate::runtime) fn arm_press_repeat(&mut self, path: &str, due: f64) -> Option<f64> {
        if self.press.path() != Some(path) { return None; }
        Some(self.press_repeat.arm(path, due))
    }

    /// The release or a cancel ends the repeat.
    #[inline]
    pub(in crate::runtime) fn end_press_repeat(&mut self) {
        self.press_repeat.end();
    }

    #[inline]
    pub(in crate::runtime) fn press_repeat_waiting(&self, now: f64) -> bool {
        self.press_repeat.waiting(now)
    }

    /// Consumes and returns the path of any press repeat due by `now`.
    pub(super) fn take_due_press_repeat(&mut self, now: f64) -> Option<String> {
        self.press_repeat.take_due(now)
    }

    /// Arms a hover repeat for `path` at `due`, while the pointer rests on it; returns the wake
    /// time.
    #[inline]
    pub(in crate::runtime) fn arm_hover_repeat(&mut self, path: &str, due: f64) -> Option<f64> {
        if self.hovered.as_deref() != Some(path) { return None; }
        Some(self.hover_repeat.arm(path, due))
    }

    /// A hover that moved to another element ends the repeat: the pointer is no longer over the
    /// one that asked.
    #[inline]
    pub(in crate::runtime) fn end_hover_repeat(&mut self) {
        self.hover_repeat.end();
    }

    #[inline]
    pub(in crate::runtime) fn hover_repeat_waiting(&self, now: f64) -> bool {
        self.hover_repeat.waiting(now)
    }

    /// Consumes and returns the path of any hover repeat due by `now`.
    pub(super) fn take_due_hover_repeat(&mut self, now: f64) -> Option<String> {
        self.hover_repeat.take_due(now)
    }
}

impl RuntimeCore {
    /// After `path`'s drag handler asked for a repeat `after` from now: due then, while the
    /// press it heard is still held.
    pub(in crate::runtime) fn arm_press_repeat(&mut self, path: &str, after: std::time::Duration) {
        let due = self.clock + after.as_secs_f64();
        if let Some(due) = self.pointer.arm_press_repeat(path, due) {
            self.schedule_wakes_from(due, [std::time::Duration::ZERO]);
        }
    }

    #[inline]
    pub(in crate::runtime) fn press_repeat_waiting(&self) -> bool { self.pointer.press_repeat_waiting(self.clock) }

    /// Sends the repeat due by this frame to the drag still holding its press.
    pub(in crate::runtime) fn fire_press_repeat(&mut self) {
        if let Some(path) = self.pointer.take_due_press_repeat(self.clock) {
            self.send_press_repeat(&path);
        }
    }

    /// `path`'s drag, if it still holds the press, hears the pointer again.
    fn send_press_repeat(&mut self, path: &str) {
        let Some(held) = self.pointer.press.held().filter(|h| h.path == path) else { return };
        let (d, at, button) = (held.drag, held.at, held.button);
        let Some(i) = self.live_index(path) else { return };
        let (x, y) = self.pointer.pos.unwrap_or(at);
        let [lx, ly] = self.to_local(i, x, y);
        let (dx, dy) = (x - at.0, y - at.1);
        self.frame.queue.push(Action::DragRepeat(path.to_owned(), Drag { phase: Phase::Move, x: lx, y: ly, dx, dy, window: [x, y], screen: self.screen_at(x, y), ..d }, button));
    }

    /// After `path`'s hover handler asked for a repeat `after` from now: due then, while the
    /// pointer still rests on it.
    pub(in crate::runtime) fn arm_hover_repeat(&mut self, path: &str, after: std::time::Duration) {
        let due = self.clock + after.as_secs_f64();
        if let Some(due) = self.pointer.arm_hover_repeat(path, due) {
            self.schedule_wakes_from(due, [std::time::Duration::ZERO]);
        }
    }

    #[inline]
    pub(in crate::runtime) fn hover_repeat_waiting(&self) -> bool { self.pointer.hover_repeat_waiting(self.clock) }

    /// Sends the repeat due by this frame to the element the pointer still rests on.
    pub(in crate::runtime) fn fire_hover_repeat(&mut self) {
        let Some(path) = self.pointer.take_due_hover_repeat(self.clock) else { return };
        if self.pointer.hovered.as_deref() != Some(path.as_str()) { return; }
        if self.live_index(&path).is_none() { return; }
        self.frame.queue.push(Action::HoverRepeat(path));
    }
}

#[cfg(test)]
#[path = "press_repeat_tests.rs"]
mod tests;
