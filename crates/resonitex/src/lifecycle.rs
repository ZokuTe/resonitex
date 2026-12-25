//! Pure window lifecycle state machine.
//!
//! The UI process stays alive in the tray while hidden, minimized, occluded or
//! merely unfocused. Only notification services may keep working once the app
//! is backgrounded; this module decides *when* that happens without touching
//! any platform or UI state, so every transition is unit-testable with synthetic
//! clocks.

use std::time::{Duration, Instant};

/// How long an unfocused, still-visible window stays active before its caches
/// are suspended. Giving the user time to switch back keeps alt-tab cheap and
/// avoids dropping a chat draft mid-copy, while still releasing memory shortly
/// after switching away. Configurable at build time via this constant.
pub(crate) const FOCUS_GRACE: Duration = Duration::from_secs(20);

/// Delay between entering the background and asking the allocator to return
/// free pages to the OS. Letting suspend-time frees settle first makes the
/// single `malloc_trim` call more effective and avoids trimming in the middle
/// of the transition.
pub(crate) const ALLOC_TRIM_DELAY: Duration = Duration::from_millis(1500);

/// Why the app is in the background. The reason is kept for diagnostics and
/// tests and controls which input signals can bring the window back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BackgroundReason {
    /// Focus was lost and the 20 second grace period elapsed while the window
    /// stayed visible (or was unfocused at the first presented frame).
    FocusGrace,
    /// The window was minimized, by the system or by Resonitex's own button.
    Minimized,
    /// The window was occluded by another window.
    Occluded,
    /// The window was hidden (not just unfocused).
    Hidden,
    /// The window was closed while the tray keeps the app alive.
    CloseToTray,
    /// Start-up never resolved to an active window (e.g. closed or hidden
    /// before the first active frame).
    StartupIdle,
}

/// Window lifecycle. `Grace` carries the sequence of the pending grace timer;
/// a timer carrying any other sequence is stale and ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Lifecycle {
    /// Before the first presented frame. Startup opens the window and must
    /// never background or suspend before that frame has been drawn.
    #[default]
    Starting,
    /// Fully active: ensure work, rendering, audio and uploads are allowed.
    Active,
    /// Focus was lost, but the app is not suspended yet. `seq` identifies the
    /// one-shot timer that will background the app if focus does not return.
    Grace { seq: u64 },
    /// Backgrounded and suspended; only notifications keep running.
    Background(BackgroundReason),
}

/// Inputs sampled once per update/frame. `showing` is the effective visibility
/// (the window is open and not hidden/minimized); `focused` is keyboard focus;
/// `dialog_open` covers modal file/app dialogs; `pointer_down` is a held
/// pointer button (e.g. dragging a window or selecting text).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LifecycleInput {
    pub(crate) has_window: bool,
    pub(crate) showing: bool,
    pub(crate) focused: bool,
    pub(crate) minimized: bool,
    pub(crate) occluded: bool,
    pub(crate) dialog_open: bool,
    pub(crate) pointer_down: bool,
}

impl LifecycleInput {
    /// An ordinary active, focused, visible desktop window.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn active() -> Self {
        Self {
            has_window: true,
            showing: true,
            focused: true,
            ..Self::default()
        }
    }
}

/// Effects requested by one step. Multiple fields are never needed for
/// contradictory transitions, but the struct keeps the caller simple.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct LifecycleAction {
    /// Just entered the background for this reason: flush/save/suspend now.
    pub(crate) enter: Option<BackgroundReason>,
    /// Just returned from the background to `Active`: restore drafts and
    /// reload the current page.
    pub(crate) leave: bool,
    /// Schedule a one-shot grace wake for `(seq, deadline)`. Every new arm has
    /// a fresh sequence, so an older timer is stale and can be ignored.
    pub(crate) arm_grace: Option<(u64, Instant)>,
}

/// Stateful wrapper around [`Lifecycle`] that owns the monotonic grace
/// sequence, first-frame presentation flag and pending explicit show request.
#[derive(Debug, Clone)]
pub(crate) struct LifecycleMachine {
    state: Lifecycle,
    seq: u64,
    deadline: Option<Instant>,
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
            seq: 0,
            deadline: None,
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

    pub(crate) fn is_grace(&self) -> bool {
        matches!(self.state, Lifecycle::Grace { .. })
    }

    pub(crate) fn is_active(&self) -> bool {
        self.state == Lifecycle::Active
    }

    /// Marks the first frame as presented. Called from `ui()` right before the
    /// lifecycle step so start-up cannot background before that frame draws.
    pub(crate) fn mark_presented(&mut self) {
        self.presented = true;
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn presented(&self) -> bool {
        self.presented
    }

    /// Explicit show/focus request: tray "Show", notification click, reopen or
    /// single-instance activation. Consumed by the next step and capable of
    /// leaving any background state even when the compositor has not granted
    /// focus yet (Wayland), or of cancelling a pending grace timer.
    pub(crate) fn request_show(&mut self) {
        self.show_pending = true;
    }

    /// Unconditionally returns to `Active` (notification click restore / show
    /// while already in grace). Returns true when the machine was in grace or
    /// background, so callers know to restore spilled drafts.
    pub(crate) fn force_active(&mut self) -> bool {
        let was_suspended = matches!(self.state, Lifecycle::Background(_));
        let was_inactive = was_suspended || matches!(self.state, Lifecycle::Grace { .. });
        self.seq = self.seq.wrapping_add(1);
        self.deadline = None;
        self.show_pending = false;
        self.state = Lifecycle::Active;
        was_inactive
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
        self.seq = self.seq.wrapping_add(1);
        self.deadline = None;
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

    /// Invalidates any pending grace timer and show request on quit/logout.
    pub(crate) fn shutdown(&mut self) {
        self.seq = self.seq.wrapping_add(1);
        self.deadline = None;
        self.show_pending = false;
        if matches!(self.state, Lifecycle::Grace { .. }) {
            self.state = Lifecycle::Active;
        }
    }

    /// Advances the state machine. Idempotent for repeated identical inputs:
    /// once active or backgrounded, repeated steps return no extra effects.
    pub(crate) fn step(&mut self, input: LifecycleInput, now: Instant) -> LifecycleAction {
        if !self.presented {
            return LifecycleAction::default();
        }
        let show_pending = std::mem::take(&mut self.show_pending);
        match self.state {
            Lifecycle::Starting => self.step_starting(input, now, show_pending),
            Lifecycle::Active => {
                if show_pending {
                    // An explicit show while already active should not arm the
                    // focus grace in the same update.
                    return LifecycleAction::default();
                }
                if let Some(reason) = immediate_reason(&input) {
                    return self.enter(reason);
                }
                if input.focused || input.dialog_open || input.pointer_down {
                    return LifecycleAction::default();
                }
                self.start_grace(now)
            }
            Lifecycle::Grace { seq } => {
                if show_pending {
                    return self.cancel_grace();
                }
                if let Some(reason) = immediate_reason(&input) {
                    return self.enter(reason);
                }
                if input.focused {
                    return self.cancel_grace();
                }
                let deadline = self.deadline.unwrap_or(now);
                if now >= deadline {
                    if input.dialog_open || input.pointer_down {
                        // A modal dialog or held pointer at the deadline defers
                        // suspension: start a fresh grace with a new sequence.
                        return self.start_grace(now);
                    }
                    return self.enter(BackgroundReason::FocusGrace);
                }
                let _ = seq;
                LifecycleAction::default()
            }
            Lifecycle::Background(reason) => self.step_background(input, reason, show_pending),
        }
    }

    /// Handles a grace timer. Only the sequence of the current grace is valid;
    /// stale wakes (focus returned, re-armed, left background, quit) are
    /// ignored. A valid wake evaluates the grace at (at least) its deadline.
    pub(crate) fn on_grace_timer(
        &mut self,
        seq: u64,
        input: LifecycleInput,
        now: Instant,
    ) -> LifecycleAction {
        let Lifecycle::Grace { seq: current } = self.state else {
            return LifecycleAction::default();
        };
        if current != seq {
            return LifecycleAction::default();
        }
        let deadline = self.deadline.unwrap_or(now);
        self.step(input, now.max(deadline))
    }

    fn step_starting(
        &mut self,
        input: LifecycleInput,
        now: Instant,
        show_pending: bool,
    ) -> LifecycleAction {
        if show_pending {
            self.state = Lifecycle::Active;
            self.seq = self.seq.wrapping_add(1);
            self.deadline = None;
            return LifecycleAction::default();
        }
        if input.has_window && input.showing && input.focused && !input.minimized && !input.occluded
        {
            self.state = Lifecycle::Active;
            self.seq = self.seq.wrapping_add(1);
            self.deadline = None;
            return LifecycleAction::default();
        }
        if input.dialog_open || input.pointer_down {
            // Wait for the modal interaction to finish rather than starting a
            // grace timer while the user is clearly still interacting.
            return LifecycleAction::default();
        }
        if !input.has_window {
            return self.enter(BackgroundReason::StartupIdle);
        }
        if let Some(reason) = immediate_reason(&input) {
            return self.enter(reason);
        }
        self.start_grace(now)
    }

    fn step_background(
        &mut self,
        input: LifecycleInput,
        reason: BackgroundReason,
        show_pending: bool,
    ) -> LifecycleAction {
        // Explicit show/notification/reopen wins even if the OS still reports
        // the old minimized/hidden state for this update.
        if show_pending {
            return self.leave();
        }
        if input.has_window && input.showing && input.focused && !input.minimized && !input.occluded
        {
            return self.leave();
        }
        let auto_show = match reason {
            // A merely unfocused window is still visible; FocusGrace must wait
            // for real focus/show/reopen instead of immediately leaving.
            BackgroundReason::FocusGrace | BackgroundReason::StartupIdle => false,
            BackgroundReason::Minimized => {
                input.has_window && input.showing && !input.minimized && !input.occluded
            }
            BackgroundReason::Occluded => {
                input.has_window && input.showing && !input.occluded && !input.minimized
            }
            BackgroundReason::Hidden | BackgroundReason::CloseToTray => {
                input.has_window && input.showing && !input.minimized && !input.occluded
            }
        };
        if auto_show {
            return self.leave();
        }
        // Keep the reason accurate while backgrounded without re-running the
        // suspend effects. For example a FocusGrace background that is then
        // minimized becomes Background(Minimized).
        if let Some(new_reason) = immediate_reason(&input)
            && new_reason != reason
        {
            self.state = Lifecycle::Background(new_reason);
        }
        LifecycleAction::default()
    }

    fn start_grace(&mut self, now: Instant) -> LifecycleAction {
        self.seq = self.seq.wrapping_add(1);
        let seq = self.seq;
        let deadline = now + FOCUS_GRACE;
        self.state = Lifecycle::Grace { seq };
        self.deadline = Some(deadline);
        self.show_pending = false;
        LifecycleAction {
            arm_grace: Some((seq, deadline)),
            ..LifecycleAction::default()
        }
    }

    fn cancel_grace(&mut self) -> LifecycleAction {
        self.seq = self.seq.wrapping_add(1);
        self.deadline = None;
        self.state = Lifecycle::Active;
        LifecycleAction::default()
    }

    fn enter(&mut self, reason: BackgroundReason) -> LifecycleAction {
        let was_background = matches!(self.state, Lifecycle::Background(_));
        self.seq = self.seq.wrapping_add(1);
        self.deadline = None;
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

    fn leave(&mut self) -> LifecycleAction {
        self.seq = self.seq.wrapping_add(1);
        self.deadline = None;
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
    if input.occluded {
        return Some(BackgroundReason::Occluded);
    }
    if !input.showing {
        return Some(BackgroundReason::Hidden);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(focused: bool) -> LifecycleInput {
        LifecycleInput {
            has_window: true,
            showing: true,
            focused,
            ..LifecycleInput::default()
        }
    }

    fn presented_machine() -> LifecycleMachine {
        let mut machine = LifecycleMachine::new();
        machine.mark_presented();
        machine
    }

    fn active_machine(now: Instant) -> LifecycleMachine {
        let mut machine = presented_machine();
        let action = machine.step(input(true), now);
        assert_eq!(action, LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Active);
        machine
    }

    #[test]
    fn startup_never_backgrounds_before_first_presented_frame() {
        let now = Instant::now();
        let mut machine = LifecycleMachine::new();
        for input in [
            LifecycleInput {
                has_window: false,
                ..LifecycleInput::default()
            },
            LifecycleInput {
                has_window: true,
                showing: false,
                minimized: true,
                occluded: true,
                ..LifecycleInput::default()
            },
            LifecycleInput {
                has_window: true,
                showing: true,
                minimized: true,
                ..LifecycleInput::default()
            },
            LifecycleInput {
                has_window: true,
                showing: true,
                focused: false,
                ..LifecycleInput::default()
            },
        ] {
            assert_eq!(machine.step(input, now), LifecycleAction::default());
            assert_eq!(machine.state(), Lifecycle::Starting);
        }
        assert!(!machine.presented());
    }

    #[test]
    fn first_presented_frame_active_when_focused_or_grace_when_unfocused() {
        let now = Instant::now();
        let mut focused = presented_machine();
        assert_eq!(focused.step(input(true), now), LifecycleAction::default());
        assert_eq!(focused.state(), Lifecycle::Active);

        let mut unfocused = presented_machine();
        let action = unfocused.step(input(false), now);
        assert!(matches!(unfocused.state(), Lifecycle::Grace { .. }));
        assert!(action.enter.is_none());
        assert!(!action.leave);
        let (seq, deadline) = action.arm_grace.expect("grace armed");
        assert_eq!(deadline, now + FOCUS_GRACE);
        assert_eq!(unfocused.state(), Lifecycle::Grace { seq });
    }

    #[test]
    fn first_frame_dialog_or_pointer_defers_transition() {
        let now = Instant::now();
        let mut machine = presented_machine();
        let mut blocked = input(false);
        blocked.dialog_open = true;
        assert_eq!(machine.step(blocked, now), LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Starting);
        blocked.dialog_open = false;
        blocked.pointer_down = true;
        assert_eq!(machine.step(blocked, now), LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Starting);

        let action = machine.step(input(false), now);
        assert!(matches!(machine.state(), Lifecycle::Grace { .. }));
        assert!(action.arm_grace.is_some());
    }

    #[test]
    fn active_losing_focus_arms_grace_and_focus_gain_cancels_it() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let lost = start + Duration::from_secs(3);
        let action = machine.step(input(false), lost);
        let (seq, deadline) = action.arm_grace.expect("grace armed");
        assert_eq!(deadline, lost + FOCUS_GRACE);
        assert_eq!(machine.state(), Lifecycle::Grace { seq });
        assert!(action.enter.is_none());

        let back = lost + Duration::from_secs(5);
        let action = machine.step(input(true), back);
        assert_eq!(action, LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Active);

        // The old timer carries the pre-cancel sequence and must be ignored.
        let stale = machine.on_grace_timer(seq, input(false), deadline + Duration::from_secs(1));
        assert_eq!(stale, LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Active);
    }

    #[test]
    fn grace_deadline_expiry_backgrounds_and_is_idempotent() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let action = machine.step(input(false), start);
        let (seq, deadline) = action.arm_grace.expect("grace armed");

        // Before the deadline nothing happens.
        assert_eq!(
            machine.step(input(false), deadline - Duration::from_millis(1)),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Grace { seq });

        let action = machine.step(input(false), deadline);
        assert_eq!(
            action,
            LifecycleAction {
                enter: Some(BackgroundReason::FocusGrace),
                ..LifecycleAction::default()
            }
        );
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::FocusGrace)
        );

        // Repeating the same input stays backgrounded without another enter.
        assert_eq!(
            machine.step(input(false), deadline + Duration::from_secs(1)),
            LifecycleAction::default()
        );
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::FocusGrace)
        );

        // Valid grace timer drives the transition too.
        let mut timed = active_machine(start);
        let action = timed.step(input(false), start);
        let (seq, deadline) = action.arm_grace.unwrap();
        assert_eq!(
            timed.on_grace_timer(seq, input(false), deadline + Duration::from_millis(5)),
            LifecycleAction {
                enter: Some(BackgroundReason::FocusGrace),
                ..LifecycleAction::default()
            }
        );
        assert_eq!(
            timed.state(),
            Lifecycle::Background(BackgroundReason::FocusGrace)
        );
    }

    #[test]
    fn stale_grace_timers_are_ignored() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let action = machine.step(input(false), start);
        let (seq, deadline) = action.arm_grace.unwrap();
        let stale = machine.on_grace_timer(seq.wrapping_add(1), input(false), deadline);
        assert_eq!(stale, LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Grace { seq });

        // Leaving background (or any new state) makes old wakes stale.
        let mut machine = active_machine(start);
        let action = machine.step(input(false), start);
        let (seq, deadline) = action.arm_grace.unwrap();
        machine.request_show();
        assert_eq!(
            machine.step(input(false), start),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Active);
        assert_eq!(
            machine.on_grace_timer(seq, input(false), deadline + FOCUS_GRACE),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Active);
    }

    #[test]
    fn dialog_or_pointer_at_deadline_resets_grace_with_new_sequence() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let action = machine.step(input(false), start);
        let (old_seq, _deadline) = action.arm_grace.unwrap();

        let mut modal = input(false);
        modal.dialog_open = true;
        let wake = start + FOCUS_GRACE + Duration::from_secs(2);
        let action = machine.on_grace_timer(old_seq, modal, wake);
        let (new_seq, new_deadline) = action.arm_grace.expect("grace retried");
        assert_ne!(new_seq, old_seq);
        assert_eq!(new_deadline, wake + FOCUS_GRACE);
        assert_eq!(machine.state(), Lifecycle::Grace { seq: new_seq });
        assert!(action.enter.is_none());

        // Old timer is now stale.
        assert_eq!(
            machine.on_grace_timer(old_seq, input(false), wake),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Grace { seq: new_seq });

        // Held pointer defers again.
        let mut held = input(false);
        held.pointer_down = true;
        let action = machine.on_grace_timer(new_seq, held, new_deadline);
        let (third_seq, _) = action.arm_grace.expect("grace retried for pointer");
        assert_ne!(third_seq, new_seq);

        // Once released, expiry backgrounds.
        let action = machine.on_grace_timer(third_seq, input(false), new_deadline + FOCUS_GRACE);
        assert_eq!(action.enter, Some(BackgroundReason::FocusGrace));
    }

    #[test]
    fn active_loss_of_focus_with_dialog_or_pointer_does_not_arm_grace() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let mut modal = input(false);
        modal.dialog_open = true;
        assert_eq!(machine.step(modal, start), LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Active);

        modal.dialog_open = false;
        modal.pointer_down = true;
        assert_eq!(machine.step(modal, start), LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Active);

        let action = machine.step(input(false), start);
        assert!(action.arm_grace.is_some());
    }

    #[test]
    fn immediate_minimize_occlude_hide_close_to_tray_background() {
        let now = Instant::now();
        for (input, reason) in [
            (
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: true,
                    minimized: true,
                    ..LifecycleInput::default()
                },
                BackgroundReason::Minimized,
            ),
            (
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: true,
                    occluded: true,
                    ..LifecycleInput::default()
                },
                BackgroundReason::Occluded,
            ),
            (
                LifecycleInput {
                    has_window: true,
                    showing: false,
                    focused: false,
                    ..LifecycleInput::default()
                },
                BackgroundReason::Hidden,
            ),
            (
                LifecycleInput {
                    has_window: false,
                    showing: false,
                    focused: false,
                    ..LifecycleInput::default()
                },
                BackgroundReason::CloseToTray,
            ),
        ] {
            let mut machine = active_machine(now);
            let action = machine.step(input, now);
            assert_eq!(action.enter, Some(reason));
            assert!(!action.leave);
            assert_eq!(machine.state(), Lifecycle::Background(reason));
            // Idempotent.
            assert_eq!(machine.step(input, now), LifecycleAction::default());
            assert_eq!(machine.state(), Lifecycle::Background(reason));
        }
    }

    #[test]
    fn grace_immediate_reasons_win_and_are_idempotent() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let action = machine.step(input(false), start);
        let (seq, _) = action.arm_grace.unwrap();

        let mut minimized = input(false);
        minimized.minimized = true;
        let action = machine.step(minimized, start + Duration::from_secs(1));
        assert_eq!(action.enter, Some(BackgroundReason::Minimized));
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::Minimized)
        );
        // Old grace wake is irrelevant once backgrounded.
        assert_eq!(
            machine.on_grace_timer(seq, minimized, start + FOCUS_GRACE * 2),
            LifecycleAction::default()
        );
    }

    #[test]
    fn background_returns_active_on_restore_and_focus_gain() {
        let now = Instant::now();
        let cases = [
            (
                LifecycleInput {
                    has_window: true,
                    showing: false,
                    focused: false,
                    ..LifecycleInput::default()
                },
                BackgroundReason::Hidden,
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: false,
                    ..LifecycleInput::default()
                },
            ),
            (
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: true,
                    minimized: true,
                    ..LifecycleInput::default()
                },
                BackgroundReason::Minimized,
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: false,
                    ..LifecycleInput::default()
                },
            ),
            (
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: true,
                    occluded: true,
                    ..LifecycleInput::default()
                },
                BackgroundReason::Occluded,
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: false,
                    ..LifecycleInput::default()
                },
            ),
            (
                LifecycleInput {
                    has_window: false,
                    ..LifecycleInput::default()
                },
                BackgroundReason::CloseToTray,
                LifecycleInput {
                    has_window: true,
                    showing: true,
                    focused: false,
                    ..LifecycleInput::default()
                },
            ),
        ];
        for (to_background, reason, restore) in cases {
            let mut machine = active_machine(now);
            assert_eq!(machine.step(to_background, now).enter, Some(reason));
            let action = machine.step(restore, now);
            assert!(action.leave, "expected leave for {reason:?}");
            assert_eq!(machine.state(), Lifecycle::Active);
            // If the window is still unfocused after showing, the normal
            // active-loses-focus rule arms grace once; repeated steps are
            // idempotent within that grace.
            let action = machine.step(restore, now);
            assert!(!action.leave);
            assert!(action.enter.is_none());
            if !restore.focused {
                assert!(action.arm_grace.is_some());
                assert!(matches!(machine.state(), Lifecycle::Grace { .. }));
                assert_eq!(machine.step(restore, now), LifecycleAction::default());
            } else {
                assert_eq!(action, LifecycleAction::default());
                assert_eq!(machine.state(), Lifecycle::Active);
            }
        }
    }

    #[test]
    fn focus_grace_background_stays_until_focus_or_show_request() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let action = machine.step(input(false), start);
        let (_, deadline) = action.arm_grace.unwrap();
        assert_eq!(
            machine.step(input(false), deadline).enter,
            Some(BackgroundReason::FocusGrace)
        );
        // Window is still visible but unfocused: stepping must not flip back.
        assert_eq!(
            machine.step(input(false), deadline),
            LifecycleAction::default()
        );
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::FocusGrace)
        );

        // Focus gain leaves.
        let action = machine.step(input(true), deadline);
        assert!(action.leave);
        assert_eq!(machine.state(), Lifecycle::Active);

        // Explicit show request (notification click/tray show) leaves even if
        // the compositor has not granted focus yet.
        let mut machine = active_machine(start);
        let (_, deadline) = machine.step(input(false), start).arm_grace.unwrap();
        assert_eq!(
            machine.step(input(false), deadline).enter,
            Some(BackgroundReason::FocusGrace)
        );
        machine.request_show();
        let action = machine.step(input(false), deadline);
        assert!(action.leave);
        assert_eq!(machine.state(), Lifecycle::Active);
    }

    #[test]
    fn startup_idle_after_presented_without_window() {
        let now = Instant::now();
        let mut machine = presented_machine();
        let action = machine.step(
            LifecycleInput {
                has_window: false,
                ..LifecycleInput::default()
            },
            now,
        );
        assert_eq!(action.enter, Some(BackgroundReason::StartupIdle));
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::StartupIdle)
        );
    }

    #[test]
    fn show_request_cancels_grace_and_keeps_active() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let (seq, deadline) = machine.step(input(false), start).arm_grace.unwrap();
        machine.request_show();
        let action = machine.step(input(false), start + Duration::from_secs(1));
        assert_eq!(action, LifecycleAction::default());
        assert_eq!(machine.state(), Lifecycle::Active);
        assert_eq!(
            machine.on_grace_timer(seq, input(false), deadline + FOCUS_GRACE),
            LifecycleAction::default()
        );

        // While active, an explicit show does not arm focus grace.
        machine.request_show();
        assert_eq!(
            machine.step(input(false), start + Duration::from_secs(2)),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Active);
    }

    #[test]
    fn force_background_is_idempotent_and_blocked_before_presentation() {
        let mut machine = LifecycleMachine::new();
        assert_eq!(
            machine.force_background(BackgroundReason::Minimized).enter,
            None
        );
        assert_eq!(machine.state(), Lifecycle::Starting);

        machine.mark_presented();
        assert_eq!(
            machine.step(input(true), Instant::now()),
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
        // Changing reason while backgrounded updates state without resuspending.
        assert_eq!(
            machine.force_background(BackgroundReason::Occluded).enter,
            None
        );
        assert_eq!(
            machine.state(),
            Lifecycle::Background(BackgroundReason::Occluded)
        );
    }

    #[test]
    fn notification_click_force_active_leaves_background_and_grace() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let (_, deadline) = machine.step(input(false), start).arm_grace.unwrap();
        assert!(machine.force_active());
        assert_eq!(machine.state(), Lifecycle::Active);
        assert_eq!(
            machine.on_grace_timer(1, input(false), deadline + FOCUS_GRACE),
            LifecycleAction::default()
        );

        let mut machine = active_machine(start);
        machine.step(input(false), start);
        machine.step(input(false), deadline);
        assert!(machine.is_background());
        assert!(machine.force_active());
        assert_eq!(machine.state(), Lifecycle::Active);
        // Idempotent when already active.
        assert!(!machine.force_active());
    }

    #[test]
    fn shutdown_invalidates_pending_grace() {
        let start = Instant::now();
        let mut machine = active_machine(start);
        let (seq, deadline) = machine.step(input(false), start).arm_grace.unwrap();
        machine.shutdown();
        assert_eq!(
            machine.on_grace_timer(seq, input(false), deadline + FOCUS_GRACE),
            LifecycleAction::default()
        );
        assert_eq!(machine.state(), Lifecycle::Active);
    }
}
