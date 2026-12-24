//! Who is served next, so that no user can keep the daemon from the others.

use std::{
    collections::HashMap,
    sync::{Condvar, Mutex},
    time::{Duration, Instant},
};

/// Requests of one user that may wait at the same time.
const MAX_WAITING: usize = 4;

/// Lets one request through at a time. Of the users who wait, the one whose
/// last turn is longest ago goes first, however many requests others have.
#[derive(Default)]
pub(crate) struct Turns {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    busy: bool,
    counter: u64,
    waiting: Vec<(u32, u64)>,
    last_turn: HashMap<u32, u64>,
}

impl State {
    fn count(&mut self) -> u64 {
        self.counter += 1;
        self.counter
    }

    fn next(&self) -> Option<(u32, u64)> {
        let last_turn = |uid| self.last_turn.get(uid).copied().unwrap_or(0);
        self.waiting.iter().min_by_key(|(uid, ticket)| (last_turn(uid), *ticket)).copied()
    }
}

/// Lets the next request through when dropped.
pub(crate) struct Turn<'a>(&'a Turns);

impl Turns {
    /// `None` if it takes too long or the user has too many requests already.
    pub fn wait(&self, uid: u32, timeout: Duration) -> Option<Turn<'_>> {
        let deadline = Instant::now() + timeout;
        let mut state = self.state.lock().unwrap();
        if state.waiting.iter().filter(|(u, _)| *u == uid).count() >= MAX_WAITING {
            return None;
        }
        let me = (uid, state.count());
        state.waiting.push(me);
        loop {
            let my_turn = !state.busy && state.next() == Some(me);
            let left = deadline.saturating_duration_since(Instant::now());
            if my_turn || left.is_zero() {
                state.waiting.retain(|w| *w != me);
                if my_turn {
                    state.busy = true;
                    let now = state.count();
                    state.last_turn.insert(uid, now);
                    return Some(Turn(self));
                }
                // It may have been about to be ours.
                self.changed.notify_all();
                return None;
            }
            state = self.changed.wait_timeout(state, left).unwrap().0;
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.state.lock().unwrap().busy = false;
        self.0.changed.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::thread::{scope, sleep};

    const LONG: Duration = Duration::from_secs(10);

    fn until_waiting(turns: &Turns, n: usize) {
        while turns.state.lock().unwrap().waiting.len() < n {
            sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_user_with_many_requests_does_not_delay_the_others() {
        let turns = Turns::default();
        let order = Mutex::new(Vec::new());
        let first = turns.wait(1, LONG).unwrap();
        scope(|s| {
            for (n, uid) in [1, 1, 1, 2, 3, 2].into_iter().enumerate() {
                let (turns, order) = (&turns, &order);
                s.spawn(move || {
                    let _turn = turns.wait(uid, LONG).unwrap();
                    order.lock().unwrap().push(uid);
                });
                until_waiting(turns, n + 1);
            }
            drop(first);
        });
        assert_eq!(*order.lock().unwrap(), [2, 3, 1, 2, 1, 1]);
    }

    #[test]
    fn too_many_requests_of_one_user_are_refused() {
        let turns = Turns::default();
        let first = turns.wait(1, LONG).unwrap();
        scope(|s| {
            for _ in 0..MAX_WAITING {
                s.spawn(|| assert!(turns.wait(1, LONG).is_some()));
            }
            until_waiting(&turns, MAX_WAITING);
            assert!(turns.wait(1, LONG).is_none());
            s.spawn(|| assert!(turns.wait(2, LONG).is_some()));
            until_waiting(&turns, MAX_WAITING + 1);
            drop(first);
        });
    }

    #[test]
    fn waiting_ends_and_leaves_nothing_behind() {
        let turns = Turns::default();
        let first = turns.wait(1, LONG).unwrap();
        assert!(turns.wait(2, Duration::from_millis(20)).is_none());
        drop(first);
        assert!(turns.wait(3, Duration::ZERO).is_some());
        assert!(turns.state.lock().unwrap().waiting.is_empty());
    }
}
