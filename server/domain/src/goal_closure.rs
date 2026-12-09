//! Goal close-out: the stored record of a goal ending (roadmap 3.19, D24).
//!
//! Closing is its own record, never fields on the goal: it freezes the final
//! measured value, the measure and dates, and the delivery counts at that
//! moment, so later reporting can compare delivery with outcome. A reopen
//! does not erase the closure — it stamps the record with who, when and why
//! (the narrow D9 exception), and only then may the goal be closed again.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::goal::GoalId;
use crate::goal_measure::GoalMeasure;
use crate::user::UserId;

/// Identifier for a [`GoalClosure`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct GoalClosureId(pub Uuid);

impl GoalClosureId {
    /// Create a fresh identifier for a closure that does not exist yet.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for GoalClosureId {
    fn default() -> Self {
        Self::new()
    }
}

/// How a goal ended (D24). JSON and the `goal_closures.outcome` column use
/// the same snake_case strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalOutcome {
    Achieved,
    NotAchieved,
}

/// The longest closing note, counted in Unicode characters.
pub const MAX_CLOSURE_NOTE_CHARS: usize = 2000;

/// An error from normalising a closing note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosureNoteError {
    /// The trimmed note was longer than [`MAX_CLOSURE_NOTE_CHARS`] characters.
    TooLong(usize),
}

impl std::fmt::Display for ClosureNoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClosureNoteError::TooLong(len) => write!(
                f,
                "the closing note must be at most {MAX_CLOSURE_NOTE_CHARS} characters, got {len}"
            ),
        }
    }
}

impl std::error::Error for ClosureNoteError {}

/// Trim a closing note: whitespace including newlines is stripped, a blank
/// note becomes `None` (the note is optional), and the trimmed note must be
/// at most [`MAX_CLOSURE_NOTE_CHARS`] Unicode characters. Interior newlines
/// are kept — the check-in note rule at a roomier bound.
pub fn normalize_closure_note(note: &str) -> Result<Option<String>, ClosureNoteError> {
    let trimmed = note.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let len = trimmed.chars().count();
    if len > MAX_CLOSURE_NOTE_CHARS {
        return Err(ClosureNoteError::TooLong(len));
    }
    Ok(Some(trimmed.to_owned()))
}

/// The longest reopen reason, counted in Unicode characters.
pub const MAX_REOPEN_REASON_CHARS: usize = 1000;

/// An error from normalising a reopen reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReopenReasonError {
    /// The reason is required: reopening a protected record must say why
    /// (D24).
    Blank,
    /// The trimmed reason was longer than [`MAX_REOPEN_REASON_CHARS`]
    /// characters.
    TooLong(usize),
}

impl std::fmt::Display for ReopenReasonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReopenReasonError::Blank => write!(f, "the reopen reason must not be blank"),
            ReopenReasonError::TooLong(len) => write!(
                f,
                "the reopen reason must be at most {MAX_REOPEN_REASON_CHARS} characters, got {len}"
            ),
        }
    }
}

impl std::error::Error for ReopenReasonError {}

/// Trim a reopen reason. Unlike the closing note it is REQUIRED non-blank
/// (D24: reopening a closed goal demands a reason) and at most
/// [`MAX_REOPEN_REASON_CHARS`] Unicode characters.
pub fn normalize_reopen_reason(reason: &str) -> Result<String, ReopenReasonError> {
    let trimmed = reason.trim();
    if trimmed.is_empty() {
        return Err(ReopenReasonError::Blank);
    }
    let len = trimmed.chars().count();
    if len > MAX_REOPEN_REASON_CHARS {
        return Err(ReopenReasonError::TooLong(len));
    }
    Ok(trimmed.to_owned())
}

/// An error from building a [`DeliverySnapshot`] or a [`GoalClosure`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalClosureError {
    /// Done counts can never exceed their totals.
    MilestonesDoneExceedsTotal {
        done: u32,
        total: u32,
    },
    TasksDoneExceedsTotal {
        done: u32,
        total: u32,
    },
    /// The frozen final measured value was NaN or infinite.
    NonFiniteFinalValue,
}

impl std::fmt::Display for GoalClosureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalClosureError::MilestonesDoneExceedsTotal { done, total } => write!(
                f,
                "milestones done ({done}) cannot exceed milestones total ({total})"
            ),
            GoalClosureError::TasksDoneExceedsTotal { done, total } => {
                write!(f, "tasks done ({done}) cannot exceed tasks total ({total})")
            }
            GoalClosureError::NonFiniteFinalValue => {
                write!(f, "the frozen final value must be a finite number")
            }
        }
    }
}

impl std::error::Error for GoalClosureError {}

/// The delivery counts frozen at closing (D24): what the milestone and task
/// boards looked like at that moment, so reporting can compare delivery with
/// outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DeliverySnapshot {
    pub milestones_total: u32,
    pub milestones_done: u32,
    pub tasks_total: u32,
    pub tasks_done: u32,
}

impl DeliverySnapshot {
    /// Build a frozen delivery snapshot; done never exceeds total.
    pub fn new(
        milestones_total: u32,
        milestones_done: u32,
        tasks_total: u32,
        tasks_done: u32,
    ) -> Result<Self, GoalClosureError> {
        if milestones_done > milestones_total {
            return Err(GoalClosureError::MilestonesDoneExceedsTotal {
                done: milestones_done,
                total: milestones_total,
            });
        }
        if tasks_done > tasks_total {
            return Err(GoalClosureError::TasksDoneExceedsTotal {
                done: tasks_done,
                total: tasks_total,
            });
        }
        Ok(DeliverySnapshot {
            milestones_total,
            milestones_done,
            tasks_total,
            tasks_done,
        })
    }
}

/// The stamp a reopen leaves on a [`GoalClosure`] (D24): who, when and why.
/// The closure itself is never erased.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GoalReopen {
    pub reopened_at: DateTime<Utc>,
    /// Who reopened it, if that can still be told — a deleted user leaves
    /// `None` (ON DELETE SET NULL, like D17).
    pub reopened_by: Option<UserId>,
    /// Already normalised (see [`normalize_reopen_reason`]): required,
    /// trimmed, within [`MAX_REOPEN_REASON_CHARS`] characters.
    pub reason: String,
}

/// The record of one closing of a goal (D24). A closure is *current* — the
/// goal is closed — exactly while [`GoalClosure::reopen`] is `None`; a
/// reopened closure is history.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GoalClosure {
    pub id: GoalClosureId,
    pub goal_id: GoalId,
    pub outcome: GoalOutcome,
    /// Optional closing note, already normalised (see
    /// [`normalize_closure_note`]).
    pub note: Option<String>,
    /// Who closed it, if that can still be told (ON DELETE SET NULL, D17).
    pub closed_by: Option<UserId>,
    pub closed_at: DateTime<Utc>,
    /// The last measured value frozen at closing; `None` when the goal had
    /// never been measured (and always `None` for a yes/no measure).
    pub final_value: Option<f64>,
    /// The goal's measure as it stood at closing — the frozen ruler the
    /// final value was measured against.
    pub measure: GoalMeasure,
    /// The goal's start and target dates as they stood at closing.
    pub start_date: NaiveDate,
    pub target_date: Option<NaiveDate>,
    pub delivery: DeliverySnapshot,
    /// `None` while this closure is current; the stamp once reopened.
    pub reopen: Option<GoalReopen>,
}

impl GoalClosure {
    /// Build a fresh (current, not yet reopened) closure with a new id,
    /// checking that the frozen final value is finite. The note must already
    /// be normalised; the domain does not check that the goal or users exist
    /// — that is an application concern.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        goal_id: GoalId,
        outcome: GoalOutcome,
        note: Option<String>,
        closed_by: Option<UserId>,
        closed_at: DateTime<Utc>,
        final_value: Option<f64>,
        measure: GoalMeasure,
        start_date: NaiveDate,
        target_date: Option<NaiveDate>,
        delivery: DeliverySnapshot,
    ) -> Result<Self, GoalClosureError> {
        if let Some(value) = final_value
            && !value.is_finite()
        {
            return Err(GoalClosureError::NonFiniteFinalValue);
        }
        Ok(GoalClosure {
            id: GoalClosureId::new(),
            goal_id,
            outcome,
            note,
            closed_by,
            closed_at,
            final_value,
            measure,
            start_date,
            target_date,
            delivery,
            reopen: None,
        })
    }

    /// Whether this closure still stands — the goal is closed exactly while
    /// no reopen has been stamped (D24).
    pub fn is_current(&self) -> bool {
        self.reopen.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).expect("valid date")
    }

    fn measure() -> GoalMeasure {
        GoalMeasure::numeric("books", 0.0, 1000.0).unwrap()
    }

    fn delivery() -> DeliverySnapshot {
        DeliverySnapshot::new(3, 2, 10, 7).unwrap()
    }

    fn closure(final_value: Option<f64>) -> GoalClosure {
        GoalClosure::new(
            GoalId::new(),
            GoalOutcome::Achieved,
            None,
            None,
            Utc::now(),
            final_value,
            measure(),
            date(1),
            None,
            delivery(),
        )
        .unwrap()
    }

    #[test]
    fn trimming_strips_surrounding_whitespace_including_newlines() {
        assert_eq!(
            normalize_closure_note(" \n done for now \n ")
                .unwrap()
                .as_deref(),
            Some("done for now")
        );
    }

    #[test]
    fn interior_newlines_are_preserved() {
        assert_eq!(
            normalize_closure_note("a\nb\nc").unwrap().as_deref(),
            Some("a\nb\nc")
        );
    }

    #[test]
    fn blank_notes_become_none() {
        for note in ["", "   ", "\n\t \n\r"] {
            assert_eq!(
                normalize_closure_note(note).unwrap(),
                None,
                "{note:?} must normalise to None"
            );
        }
    }

    #[test]
    fn the_note_bound_counts_chars_and_is_exactly_2000() {
        let at_limit = "a".repeat(MAX_CLOSURE_NOTE_CHARS);
        assert_eq!(
            normalize_closure_note(&at_limit).unwrap().as_deref(),
            Some(at_limit.as_str())
        );
        let over = "a".repeat(MAX_CLOSURE_NOTE_CHARS + 1);
        assert_eq!(
            normalize_closure_note(&over),
            Err(ClosureNoteError::TooLong(MAX_CLOSURE_NOTE_CHARS + 1))
        );
        // Trimming happens before the length check: padding does not count.
        let padded = format!(" {}\n", at_limit);
        assert!(normalize_closure_note(&padded).unwrap().is_some());
        // é is two bytes; the bound is in characters, not bytes.
        let multibyte = "é".repeat(MAX_CLOSURE_NOTE_CHARS);
        assert_eq!(multibyte.len(), MAX_CLOSURE_NOTE_CHARS * 2);
        assert!(normalize_closure_note(&multibyte).unwrap().is_some());
    }

    #[test]
    fn the_reopen_reason_is_required_and_trimmed() {
        assert_eq!(
            normalize_reopen_reason("  data error  ").unwrap(),
            "data error"
        );
        for reason in ["", "   ", "\n\t \n\r"] {
            assert_eq!(
                normalize_reopen_reason(reason),
                Err(ReopenReasonError::Blank),
                "{reason:?} must be rejected"
            );
        }
    }

    #[test]
    fn the_reason_bound_counts_chars_and_is_exactly_1000() {
        let at_limit = "a".repeat(MAX_REOPEN_REASON_CHARS);
        assert_eq!(
            normalize_reopen_reason(&at_limit).unwrap(),
            at_limit.as_str()
        );
        let over = "a".repeat(MAX_REOPEN_REASON_CHARS + 1);
        assert_eq!(
            normalize_reopen_reason(&over),
            Err(ReopenReasonError::TooLong(MAX_REOPEN_REASON_CHARS + 1))
        );
        let multibyte = "é".repeat(MAX_REOPEN_REASON_CHARS);
        assert_eq!(multibyte.len(), MAX_REOPEN_REASON_CHARS * 2);
        assert!(normalize_reopen_reason(&multibyte).is_ok());
    }

    #[test]
    fn delivery_counts_never_exceed_their_totals() {
        assert!(DeliverySnapshot::new(0, 0, 0, 0).is_ok());
        assert!(DeliverySnapshot::new(3, 3, 10, 10).is_ok());
        assert_eq!(
            DeliverySnapshot::new(2, 3, 0, 0),
            Err(GoalClosureError::MilestonesDoneExceedsTotal { done: 3, total: 2 })
        );
        assert_eq!(
            DeliverySnapshot::new(0, 0, 4, 5),
            Err(GoalClosureError::TasksDoneExceedsTotal { done: 5, total: 4 })
        );
    }

    #[test]
    fn the_frozen_final_value_must_be_finite() {
        closure(None);
        closure(Some(812.5));
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                matches!(
                    GoalClosure::new(
                        GoalId::new(),
                        GoalOutcome::NotAchieved,
                        None,
                        None,
                        Utc::now(),
                        Some(value),
                        GoalMeasure::YesNo,
                        date(1),
                        None,
                        delivery(),
                    ),
                    Err(GoalClosureError::NonFiniteFinalValue)
                ),
                "{value} must be rejected"
            );
        }
    }

    #[test]
    fn a_closure_is_current_until_a_reopen_is_stamped() {
        let fresh = closure(Some(10.0));
        assert!(fresh.is_current());
        assert!(fresh.reopen.is_none());

        let reopened = GoalClosure {
            reopen: Some(GoalReopen {
                reopened_at: Utc::now(),
                reopened_by: None,
                reason: "data error".to_owned(),
            }),
            ..fresh.clone()
        };
        assert!(!reopened.is_current());
        assert_eq!(fresh.reopen, None);
    }

    #[test]
    fn the_outcome_serialises_to_the_database_strings() {
        assert_eq!(
            serde_json::to_string(&GoalOutcome::Achieved).unwrap(),
            "\"achieved\""
        );
        assert_eq!(
            serde_json::to_string(&GoalOutcome::NotAchieved).unwrap(),
            "\"not_achieved\""
        );
        assert_eq!(
            serde_json::from_str::<GoalOutcome>("\"not_achieved\"").unwrap(),
            GoalOutcome::NotAchieved
        );
    }
}
