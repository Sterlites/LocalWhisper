#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    TakeOverStopOther,
    KeepOtherExitSelf,
    RunStandbyPaused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictAction {
    None,
    ShowStartupDialog,
    AutoPauseAndNotify,
    TakeOverImmediately,
    StartInStandby,
    ExitImmediately,
    OfferResume,
}

#[derive(Debug, Clone)]
pub struct ConflictEvaluationInput {
    pub other_daemon_running: bool,
    pub was_other_daemon_running: bool,
    pub is_startup: bool,
    pub self_paused: bool,
    pub detect_enabled: bool,
    pub auto_pause_on_conflict: bool,
    pub auto_resume_when_other_exits: bool,
    pub on_startup_conflict_policy: String,
}

pub struct ConflictStateMachine;

impl ConflictStateMachine {
    pub fn evaluate(input: &ConflictEvaluationInput) -> ConflictAction {
        if !input.detect_enabled {
            return ConflictAction::None;
        }

        if input.is_startup {
            if !input.other_daemon_running {
                return ConflictAction::None;
            }
            return match input.on_startup_conflict_policy.trim().to_ascii_lowercase().as_str() {
                "take_over" => ConflictAction::TakeOverImmediately,
                "standby" => ConflictAction::StartInStandby,
                "exit" => ConflictAction::ExitImmediately,
                _ => ConflictAction::ShowStartupDialog,
            };
        }

        if input.other_daemon_running && !input.was_other_daemon_running {
            return if input.auto_pause_on_conflict {
                ConflictAction::AutoPauseAndNotify
            } else {
                ConflictAction::None
            };
        }

        if !input.other_daemon_running && input.was_other_daemon_running && input.self_paused {
            return if input.auto_resume_when_other_exits {
                ConflictAction::OfferResume
            } else {
                ConflictAction::None
            };
        }

        ConflictAction::None
    }

    pub fn is_groq_whisper_command_line(command_line: &str) -> bool {
        command_line.to_ascii_lowercase().contains("groqwhisper.ps1")
    }
}
