use std::time::Instant;

use gpui::{SpringConfig, SpringState};

const OPEN: SpringConfig = SpringConfig::new(4900.0, 140.0, 1.0);
const CLOSE: SpringConfig = SpringConfig::new(6400.0, 160.0, 1.0);
const FADE_SECONDS: f32 = 0.12;

#[derive(Default)]
pub(super) struct Reveal {
    state: SpringState,
    last_frame: Option<Instant>,
    open: bool,
}

impl Reveal {
    /// Retarget from the current opacity and velocity on reversal.
    pub(super) fn tick(&mut self, open: bool, reduced: bool, now: Instant) -> (f32, bool) {
        let target = if open { 1.0 } else { 0.0 };
        if self.open != open {
            self.last_frame = Some(now);
            self.open = open;
        }
        let Some(last) = self.last_frame else {
            return (target, false);
        };
        let dt = (now - last).as_secs_f32();
        let spring = if open { OPEN } else { CLOSE };
        if reduced {
            let step = dt / FADE_SECONDS;
            self.state.position += (target - self.state.position).clamp(-step, step);
            self.state.velocity = 0.0;
        } else {
            self.state = spring.step(self.state, target, dt);
        }
        let moving = !spring.is_settled(self.state, target, 0.008);
        self.last_frame = moving.then_some(now);
        if !moving {
            self.state = SpringState {
                position: target,
                velocity: 0.0,
            };
        }
        (self.state.position.clamp(0.0, 1.0), moving)
    }
}
