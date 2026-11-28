use std::sync::{Condvar, Mutex};

use super::bounds::DragBounds;

#[derive(Default)]
struct State {
    pending: Option<DragBounds>,
    generation: u64,
    running: bool,
}

pub(super) struct DragCoalescer {
    state: Mutex<State>,
    updated: Condvar,
}

impl Default for DragCoalescer {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                running: true,
                ..State::default()
            }),
            updated: Condvar::new(),
        }
    }
}

impl DragCoalescer {
    pub(super) fn set_pending(&self, bounds: DragBounds) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Window drag update state is unavailable".to_string())?;
        if state.pending == Some(bounds) {
            return Ok(());
        }
        state.pending = Some(bounds);
        state.generation += 1;
        self.updated.notify_one();
        Ok(())
    }

    pub(super) fn stop(&self) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Window drag update state is unavailable".to_string())?;
        state.running = false;
        self.updated.notify_one();
        Ok(())
    }

    pub(super) fn wait_for_next(
        &self,
        applied_generation: u64,
    ) -> Result<Option<(u64, DragBounds)>, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| "Window drag update state is unavailable".to_string())?;
        while state.running && state.generation == applied_generation {
            state = self
                .updated
                .wait(state)
                .map_err(|_| "Window drag update state is unavailable".to_string())?;
        }
        if state.generation == applied_generation {
            return Ok(None);
        }
        Ok(state.pending.map(|bounds| (state.generation, bounds)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_updates_and_delivers_the_final_pending_bounds_after_stop() {
        let coalescer = DragCoalescer::default();
        let first = DragBounds {
            x: 0,
            y: 0,
            width: 100,
            height: 100,
        };
        let latest = DragBounds {
            x: 10,
            y: 20,
            width: 120,
            height: 130,
        };
        coalescer.set_pending(first).unwrap();
        coalescer.set_pending(first).unwrap();
        coalescer.set_pending(latest).unwrap();
        coalescer.stop().unwrap();

        assert_eq!(coalescer.wait_for_next(0).unwrap(), Some((2, latest)));
        assert_eq!(coalescer.wait_for_next(2).unwrap(), None);
    }
}
