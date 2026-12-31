//! Pure window lifecycle state machine.
//!
//! The app is backgrounded only when the window is minimized or hidden/closed
//! to the tray. A merely unfocused or covered visible window stays active so
//! its content and caches remain in place. Only notification services keep
//! working while backgrounded; this module decides *when* that happens without
//! touching any platform or UI state so every transition is unit-testable.

use std::time::{Duration, Instant};

/// Delay between entering the background and asking the allocator to return
/// free pages to the OS. Letting suspend-time frees settle first makes the
/// single `malloc_trim` call more effective and avoids trimming in the middle
/// of the transition.
pub(crate) const ALLOC_TRIM_DELAY: Duration = Duration::from_millis(1500);

/// Why the app is in the background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BackgroundReason {
    /// The window was minimized, by the system or by Resonitex's own button.
    Minimized,
    /// The window was hidden while still alive.
    Hidden,
    /// The window was closed/removed while the tray keeps the app alive.
    CloseToTray,
}

/// Window lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Lifecycle {
    /// Before the first presented frame. Startup opens the window and must
    /// never background or suspend before that frame has been drawn.
    #[default]
    Starting,
    /// Fully active: rendering, caches, audio and uploads are allowed.
    Active,
    /// Backgrounded and suspended; only notifications keep running.
    Background(BackgroundReason),
}

/// Inputs sampled once per update/frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LifecycleInput {
    pub(crate) has_window: bool,
    pub(crate) showing: bool,
    pub(crate) minimized: bool,
}

impl LifecycleInput {
    /// An ordinary active, visible desktop window.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn active() -> Self {
        Self {
            has_window: true,
            showing: true,
            minimized: false,
        }
    }
}

/// Effects requested by one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LifecycleAction {
    /// Just entered the background for this reason: flush/save/suspend now.
    pub(crate) enter: Option<BackgroundReason>,
    /// Just returned from the background to `Active`: restore drafts and
    /// reload the current page.
    pub(crate) leave: bool,
}

/// Stateful wrapper around [`Lifecycle`] that owns the first-frame
/// presentation flag and pending explicit show request.
#[derive(Debug, Clone)]
pub(crate) struct LifecycleMachine {
    state: Lifecycle,
    presented: bool,
    show_pending: bool,
}

impl Default for LifecycleMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl LifecycleMachine {
    pub(crate) fn new() -> Self {
        Self {
            state: Lifecycle::Starting,
            presented: false,
            show_pending: false,
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn state(&self) -> Lifecycle {
        self.state
    }

    pub(crate) fn is_background(&self) -> bool {
        matches!(self.state, Lifecycle::Background(_))
    }

    pub(crate) fn is_active(&self) -> bool {
        self.state == Lifecycle::Active
    }

    /// Marks the first frame as presented. Called from `ui()` right before the
    /// lifecycle step so start-up cannot background before that frame draws.
    pub(crate) fn mark_presented(&mut self) {
        self.presented = true;
    }

    // Read-only accessor for the presented flag; lifecycle tests inspect the state directly instead.
    #[allow(dead_code)]
    pub(crate) fn presented(&self) -> bool {
        self.presented
    }

    /// Explicit show/focus request: tray "Show", notification click, reopen or
    /// single-instance activation. Consumed by the next step and capable of
    /// leaving background even when the compositor has not granted focus yet.
    pub(crate) fn request_show(&mut self) {
        self.show_pending = true;
    }

    /// Unconditionally returns to `Active` (notification click restore / show).
    /// Returns true when the machine was in the background so callers know to
    /// restore spilled drafts.
    pub(crate) fn force_active(&mut self) -> bool {
        let was_suspended = matches!(self.state, Lifecycle::Background(_));
        self.show_pending = false;
        self.state = Lifecycle::Active;
        was_suspended
    }

    /// Forces the app into the background, used by the custom minimize button
    /// and close-to-tray handling. Idempotent: re-entering the same or another
    /// background reason does not emit a second `enter` effect. Returns an
    /// empty action before the first presented frame.
    pub(crate) fn force_background(&mut self, reason: BackgroundReason) -> LifecycleAction {
        if !self.presented {
            return LifecycleAction::default();
        }
        let was_background = matches!(self.state, Lifecycle::Background(_));
        let same_reason =
            matches!(self.state, Lifecycle::Background(existing) if existing == reason);
        if same_reason {
            return LifecycleAction::default();
        }
        self.show_pending = false;
        self.state = Lifecycle::Background(reason);
        if was_background {
            LifecycleAction::default()
        } else {
            LifecycleAction {
                enter: Some(reason),
                ..LifecycleAction::default()
            }
        }
    }

    /// Invalidates any pending show request on quit/logout.
    pub(crate) fn shutdown(&mut self) {
        self.show_pending = false;
    }

    /// Advances the state machine. Idempotent for repeated identical inputs.
    pub(crate) fn step(&mut self, input: LifecycleInput, _now: Instant) -> LifecycleAction {
        if !self.presented {
            return LifecycleAction::default();
        }
        let show_pending = std::mem::take(&mut self.show_pending);
        match self.state {
            Lifecycle::Starting => {
                if show_pending {
                    self.state = Lifecycle::Active;
                    return LifecycleAction::default();
                }
                if let Some(reason) = immediate_reason(&input) {
                    return self.enter(reason);
                }
                self.state = Lifecycle::Active;
                LifecycleAction::default()
            }
            Lifecycle::Active => {
                if show_pending {
                    return LifecycleAction::default();
                }
                if let Some(reason) = immediate_reason(&input) {
                    return self.enter(reason);
                }
                LifecycleAction::default()
            }
            Lifecycle::Background(reason) => {
                if show_pending {
                    return self.leave();
                }
                if input.has_window && input.showing && !input.minimized {
                    return self.leave();
                }
                if let Some(new_reason) = immediate_reason(&input)
                    && new_reason != reason
                {
                    self.state = Lifecycle::Background(new_reason);
                }
                LifecycleAction::default()
            }
        }
    }

    fn enter(&mut self, reason: BackgroundReason) -> LifecycleAction {
        self.state = Lifecycle::Background(reason);
        LifecycleAction {
            enter: Some(reason),
            ..LifecycleAction::default()
        }
    }

    fn leave(&mut self) -> LifecycleAction {
        self.show_pending = false;
        self.state = Lifecycle::Active;
        LifecycleAction {
            leave: true,
            ..LifecycleAction::default()
        }
    }
}

fn immediate_reason(input: &LifecycleInput) -> Option<BackgroundReason> {
    if !input.has_window {
        return Some(BackgroundReason::CloseToTray);
    }
    if input.minimized {
        return Some(BackgroundReason::Minimized);
    }
    if !input.showing {
        return Some(BackgroundReason::Hidden);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(has_window: bool, showing: bool, minimized: bool) -> LifecycleInput {
        LifecycleInput {
            has_window,
            showing,
            minimized,
        }
    }

    fn presented_machine() -> LifecycleMachine {
        let mut machine = LifecycleMachine::new();
        machine.mark_presented();
        machine
    }

    fn active_machine() -> LifecycleMachine {
        let mut machine = presented_machine();
        let action = machine.step(input(true, true, false), Instant::now());
        assert_eq!(action, LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Active);
        machine
    }

    #[test]
    fn startup_never_backgrounds_before_first_presented_frame() {
        let now = Instant::now();
        let mut machine = LifecycleMachine::new();
        for state in [
            input(false, false, false),
            input(true, false, true),
            input(true, true, true),
            input(true, true, false),
        ] {
            assert_eq!(machine.step(state, now), LifecycleAction::default());
            assert_eq!(machine.state(), Lifecycle::Starting);
        }
    }

    #[test]
    fn first_presented_visible_window_is_active_regardless_of_focus() {
        let mut machine = presented_machine();
        assert_eq!(
            machine.step(input(true, true, false), Instant::now()),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Active);
    }

    #[test]
    fn only_minimize_hide_or_close_to_tray_backgrounds() {
        let now = Instant::now();
        for (state, reason) in [
            (input(true, true, true), BackgroundReason::Minimized),
            (input(true, false, false), BackgroundReason::Hidden),
            (input(false, false, false), BackgroundReason::CloseToTray),
        ] {
            let mut machine = active_machine();
            let action = machine.step(state, now);
            assert_eq!(action.enter, Some(reason));
            assert_eq!(machine.state(), Lifecycle::Background(reason));
        }
    }

    #[test]
    fn unfocused_but_visible_window_stays_active() {
        let mut machine = active_machine();
        let start = Instant::now();
        let visible = input(true, true, false);
        for offset in [0, 10, 20, 30, 120] {
            let action = machine.step(visible, start + Duration::from_secs(offset));
            assert_eq!(action, LifecycleAction::default());
            assert_eq!(machine.state(), Lifecycle::Active);
        }
    }

    #[test]
    fn repeated_background_inputs_are_idempotent() {
        let now = Instant::now();
        let mut machine = active_machine();
        let minimized = input(true, true, true);
        assert_eq!(
            machine.step(minimized, now).enter,
            Some(BackgroundReason::Minimized)
        );
        assert_eq!(machine.step(minimized, now), LifecycleAction::default());
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::Minimized)
        );
        // Changing reason while backgrounded updates state without resuspending.
        assert_eq!(
            machine.step(input(false, false, false), now),
            LifecycleAction::default()
        );
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::CloseToTray)
        );
    }

    #[test]
    fn background_leaves_when_window_becomes_visible_or_show_requested() {
        let now = Instant::now();
        for reason in [
            BackgroundReason::Minimized,
            BackgroundReason::Hidden,
            BackgroundReason::CloseToTray,
        ] {
            let mut machine = active_machine();
            // Force into the reason directly, then un-minimizing/hiding restores.
            machine.force_background(reason);
            assert!(machine.is_background());
            let action = machine.step(input(true, true, false), now);
            assert!(action.leave);
            assert_eq!(machine.state(), Lifecycle::Active);
        }
        let mut machine = active_machine();
        machine.force_background(BackgroundReason::Minimized);
        machine.request_show();
        let action = machine.step(input(true, true, true), now);
        assert!(action.leave);
        assert_eq!(machine.state(), Lifecycle::Active);
        // Leave is emitted once; another step stays active.
        assert_eq!(
            machine.step(input(true, true, true), now).enter,
            Some(BackgroundReason::Minimized)
        );
    }

    #[test]
    fn transition_after_leave_works_again() {
        let now = Instant::now();
        let mut machine = active_machine();
        assert!(machine.step(input(true, true, true), now).enter.is_some());
        assert!(machine.step(input(true, true, false), now).leave);
        assert_eq!(machine.state(), Lifecycle::Active);
        assert_eq!(
            machine.step(input(true, false, false), now).enter,
            Some(BackgroundReason::Hidden)
        );
    }

    #[test]
    fn force_background_requires_presented_frame_and_is_idempotent() {
        let mut machine = LifecycleMachine::new();
        assert_eq!(
            machine.force_background(BackgroundReason::Minimized),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Starting);
        machine.mark_presented();
        assert_eq!(
            machine.step(input(true, true, false), Instant::now()),
            LifecycleAction::default()
        );
        assert_eq!(
            machine.force_background(BackgroundReason::Minimized).enter,
            Some(BackgroundReason::Minimized)
        );
        assert_eq!(
            machine.force_background(BackgroundReason::Minimized).enter,
            None
        );
        assert_eq!(
            machine.force_background(BackgroundReason::Hidden).enter,
            None
        );
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::Hidden)
        );
    }

    #[test]
    fn force_active_leaves_background() {
        let mut machine = active_machine();
        machine.force_background(BackgroundReason::Minimized);
        assert!(machine.force_active());
        assert_eq!(machine.state(), Lifecycle::Active);
        assert!(!machine.force_active());
    }
}
