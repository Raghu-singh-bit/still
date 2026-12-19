use crate::schema::PomodoroConfig;
use serde::{Deserialize, Serialize};

pub const HOLD_TO_END_MS: u64 = 3_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum TimerMode {
    Pomodoro,
    FocusCountdown,
    FocusStopwatch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum PomodoroPhase {
    Work,
    ShortBreak,
    LongBreak,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum FocusLabel {
    DeepWork,
    Study,
    Coding,
    Reading,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum TimerStatus {
    Idle,
    Running,
    Paused,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimerSnapshot {
    pub mode: TimerMode,
    pub status: TimerStatus,
    pub phase: PomodoroPhase,
    pub label: FocusLabel,
    /// 1-based cycle index within the 4-cycle Pomodoro loop.
    pub cycle: u8,
    pub cycles_total: u8,
    pub elapsed_secs: u32,
    pub target_secs: u32,
    pub strict_locked: bool,
}

#[derive(Debug, Clone)]
pub struct TimerEngine {
    mode: TimerMode,
    status: TimerStatus,
    phase: PomodoroPhase,
    label: FocusLabel,
    cycle: u8,
    elapsed_secs: u32,
    target_secs: u32,
    config: PomodoroConfig,
}

impl TimerEngine {
    pub fn new(config: PomodoroConfig) -> Self {
        let target_secs = (config.work_minutes as u32) * 60;
        Self {
            mode: TimerMode::Pomodoro,
            status: TimerStatus::Idle,
            phase: PomodoroPhase::Work,
            label: FocusLabel::Study,
            cycle: 1,
            elapsed_secs: 0,
            target_secs,
            config,
        }
    }

    pub fn update_pomodoro_config(&mut self, config: PomodoroConfig) {
        self.config = config;
        if self.status == TimerStatus::Idle && self.mode == TimerMode::Pomodoro {
            self.target_secs = self.phase_duration_secs(self.phase);
        }
    }

    pub fn start_pomodoro(&mut self, label: FocusLabel) {
        self.mode = TimerMode::Pomodoro;
        self.phase = PomodoroPhase::Work;
        self.label = label;
        self.cycle = 1;
        self.elapsed_secs = 0;
        self.target_secs = self.phase_duration_secs(PomodoroPhase::Work);
        self.status = TimerStatus::Running;
    }

    pub fn start_focus_countdown(&mut self, minutes: u16, label: FocusLabel) {
        self.mode = TimerMode::FocusCountdown;
        self.phase = PomodoroPhase::Work;
        self.label = label;
        self.elapsed_secs = 0;
        self.target_secs = (minutes.max(1) as u32) * 60;
        self.status = TimerStatus::Running;
    }

    pub fn start_focus_stopwatch(&mut self, label: FocusLabel) {
        self.mode = TimerMode::FocusStopwatch;
        self.phase = PomodoroPhase::Work;
        self.label = label;
        self.elapsed_secs = 0;
        self.target_secs = 0;
        self.status = TimerStatus::Running;
    }

    pub fn pause(&mut self) {
        if self.status == TimerStatus::Running {
            self.status = TimerStatus::Paused;
        }
    }

    pub fn resume(&mut self) {
        if self.status == TimerStatus::Paused {
            self.status = TimerStatus::Running;
        }
    }

    /// Advances the timer by `delta_secs`. Returns `true` if a phase or session completed.
    pub fn tick(&mut self, delta_secs: u32) -> bool {
        if self.status != TimerStatus::Running {
            return false;
        }

        self.elapsed_secs = self.elapsed_secs.saturating_add(delta_secs);

        match self.mode {
            TimerMode::FocusStopwatch => false,
            TimerMode::FocusCountdown => {
                if self.elapsed_secs >= self.target_secs {
                    self.elapsed_secs = self.target_secs;
                    self.status = TimerStatus::Idle;
                    true
                } else {
                    false
                }
            }
            TimerMode::Pomodoro => {
                if self.elapsed_secs >= self.target_secs {
                    self.advance_pomodoro_phase();
                    true
                } else {
                    false
                }
            }
        }
    }

    /// Skips to the next Pomodoro phase (Work -> Short/Long Break -> Work).
    pub fn skip_phase(&mut self) {
        if self.mode == TimerMode::Pomodoro && self.status != TimerStatus::Idle {
            self.advance_pomodoro_phase();
        }
    }

    /// Attempts to end an active session. Enforces:
    /// 1. `timer_strict_lock`: blocks early termination while a focus session is active.
    /// 2. `held_ms >= 3000`: requires the 3-second hold-to-end safety bar.
    pub fn try_end_session(&mut self, strict_lock_enabled: bool, held_ms: u64) -> Result<(), &'static str> {
        if self.status == TimerStatus::Idle {
            return Ok(());
        }
        if strict_lock_enabled {
            return Err("Timer Strict Lock is enabled; active focus session cannot be ended early.");
        }
        if held_ms < HOLD_TO_END_MS {
            return Err("Hold for 3 seconds to end active session.");
        }
        self.status = TimerStatus::Idle;
        self.elapsed_secs = 0;
        Ok(())
    }

    pub fn is_focus_session_active(&self) -> bool {
        self.status == TimerStatus::Running && self.phase == PomodoroPhase::Work
    }

    pub fn snapshot(&self, strict_lock_enabled: bool) -> TimerSnapshot {
        TimerSnapshot {
            mode: self.mode,
            status: self.status,
            phase: self.phase,
            label: self.label,
            cycle: self.cycle,
            cycles_total: self.config.cycles_before_long_break.max(1),
            elapsed_secs: self.elapsed_secs,
            target_secs: self.target_secs,
            strict_locked: strict_lock_enabled && self.status != TimerStatus::Idle,
        }
    }

    fn advance_pomodoro_phase(&mut self) {
        let total_cycles = self.config.cycles_before_long_break.max(1);
        match self.phase {
            PomodoroPhase::Work => {
                if self.cycle >= total_cycles {
                    self.phase = PomodoroPhase::LongBreak;
                } else {
                    self.phase = PomodoroPhase::ShortBreak;
                }
            }
            PomodoroPhase::ShortBreak => {
                self.cycle = (self.cycle + 1).min(total_cycles);
                self.phase = PomodoroPhase::Work;
            }
            PomodoroPhase::LongBreak => {
                self.cycle = 1;
                self.phase = PomodoroPhase::Work;
            }
        }
        self.elapsed_secs = 0;
        self.target_secs = self.phase_duration_secs(self.phase);
    }

    fn phase_duration_secs(&self, phase: PomodoroPhase) -> u32 {
        let mins = match phase {
            PomodoroPhase::Work => self.config.work_minutes,
            PomodoroPhase::ShortBreak => self.config.short_break_minutes,
            PomodoroPhase::LongBreak => self.config.long_break_minutes,
        };
        (mins.max(1) as u32) * 60
    }
}
