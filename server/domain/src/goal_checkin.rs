//! Check-ins: dated measurements of a goal (roadmap 3.18, D24).
//!
//! A check-in records the measured value at a point in time; the goal's
//! history is its check-ins, entered by staff from an outside measurement.
//! Values are aggregates only, never per-student data (the PRODUCT.md
//! guardrail).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::goal::GoalId;
use crate::user::UserId;

/// Identifier for a [`GoalCheckin`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct GoalCheckinId(pub Uuid);

impl GoalCheckinId {
    /// Create a fresh identifier for a check-in that does not exist yet.
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for GoalCheckinId {
    fn default() -> Self {
        Self::new()
    }
}

/// How often a goal expects a check-in (D24). `None` means the goal sets no
/// cadence, so nothing is ever overdue. JSON and the `goals.checkin_cadence`
/// column use the same snake_case strings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckinCadence {
    /// No expected rhythm; no overdue flag (D24).
    #[default]
    None,
    Weekly,
    Fortnightly,
    Monthly,
    Termly,
}

/// The longest check-in note, counted in Unicode characters.
pub const MAX_CHECKIN_NOTE_CHARS: usize = 1000;

/// An error from normalising a check-in note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckinNoteError {
    /// The trimmed note was longer than [`MAX_CHECKIN_NOTE_CHARS`] characters.
    TooLong(usize),
}

impl std::fmt::Display for CheckinNoteError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckinNoteError::TooLong(len) => write!(
                f,
                "the check-in note must be at most {MAX_CHECKIN_NOTE_CHARS} characters, got {len}"
            ),
        }
    }
}

impl std::error::Error for CheckinNoteError {}

/// Trim a check-in note: whitespace including newlines is stripped, a blank
/// note becomes `None` (a note is optional), and the trimmed note must be at
/// most [`MAX_CHECKIN_NOTE_CHARS`] Unicode characters (not bytes). Interior
/// newlines are kept, shown as line breaks by the UI — the D20 body rules at
/// a smaller bound.
pub fn normalize_checkin_note(note: &str) -> Result<Option<String>, CheckinNoteError> {
    let trimmed = note.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let len = trimmed.chars().count();
    if len > MAX_CHECKIN_NOTE_CHARS {
        return Err(CheckinNoteError::TooLong(len));
    }
    Ok(Some(trimmed.to_owned()))
}

/// An error from building a [`GoalCheckin`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckinValueError {
    /// The measured value was NaN or infinite.
    NonFiniteValue,
}

impl std::fmt::Display for CheckinValueError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CheckinValueError::NonFiniteValue => {
                write!(f, "the check-in value must be a finite number")
            }
        }
    }
}

impl std::error::Error for CheckinValueError {}

/// A dated measurement of a goal (D24). Both the "Add" and the "Set value"
/// entry styles store the resulting value — the entry mode is never kept.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GoalCheckin {
    pub id: GoalCheckinId,
    /// The goal this measurement belongs to; it is deleted with the goal.
    pub goal_id: GoalId,
    /// The measured value. Finite by construction; aggregates only, never
    /// per-student data (the UI copy states it).
    pub value: f64,
    /// When the measurement was taken, as told by the person recording it —
    /// not necessarily when it was entered.
    pub measured_on: NaiveDate,
    /// An optional note, already trimmed and within
    /// [`MAX_CHECKIN_NOTE_CHARS`] characters (see [`normalize_checkin_note`]).
    pub note: Option<String>,
    /// Who recorded it, if that can still be told — a user deleted after
    /// entering leaves `None` (ON DELETE SET NULL, like D17).
    pub entered_by: Option<UserId>,
    pub created_at: DateTime<Utc>,
    /// Equal to `created_at` until the check-in is edited.
    pub updated_at: DateTime<Utc>,
}

impl GoalCheckin {
    /// Build a check-in with a fresh id, enforcing that the value is finite.
    /// The note must already be normalised (see [`normalize_checkin_note`]);
    /// the domain does not check that the goal or user exists — that is an
    /// application concern.
    pub fn new(
        goal_id: GoalId,
        value: f64,
        measured_on: NaiveDate,
        note: Option<String>,
        entered_by: Option<UserId>,
        created_at: DateTime<Utc>,
        updated_at: DateTime<Utc>,
    ) -> Result<Self, CheckinValueError> {
        if !value.is_finite() {
            return Err(CheckinValueError::NonFiniteValue);
        }
        Ok(GoalCheckin {
            id: GoalCheckinId::new(),
            goal_id,
            value,
            measured_on,
            note,
            entered_by,
            created_at,
            updated_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note_len(len: usize) -> String {
        "a".repeat(len)
    }

    #[test]
    fn trimming_strips_surrounding_whitespace_including_newlines() {
        assert_eq!(
            normalize_checkin_note("  week 3 \n").unwrap().as_deref(),
            Some("week 3")
        );
    }

    #[test]
    fn interior_newlines_are_preserved() {
        assert_eq!(
            normalize_checkin_note("a\nb\nc").unwrap().as_deref(),
            Some("a\nb\nc")
        );
    }

    #[test]
    fn blank_notes_become_none() {
        for note in ["", "   ", "\n\t \n\r"] {
            assert_eq!(
                normalize_checkin_note(note).unwrap(),
                None,
                "{note:?} must normalise to None"
            );
        }
    }

    #[test]
    fn the_length_bound_counts_chars_and_is_exactly_max_checkin_note_chars() {
        let at_limit = note_len(MAX_CHECKIN_NOTE_CHARS);
        assert_eq!(
            normalize_checkin_note(&at_limit).unwrap().as_deref(),
            Some(at_limit.as_str())
        );

        let over = note_len(MAX_CHECKIN_NOTE_CHARS + 1);
        assert_eq!(
            normalize_checkin_note(&over),
            Err(CheckinNoteError::TooLong(MAX_CHECKIN_NOTE_CHARS + 1))
        );

        // Trimming happens before the length check: padding does not count.
        let padded = format!(" {}\n", note_len(MAX_CHECKIN_NOTE_CHARS));
        assert_eq!(
            normalize_checkin_note(&padded).unwrap().as_deref(),
            Some(at_limit.as_str())
        );

        // é is two bytes; the bound is in characters, not bytes.
        let multibyte = "é".repeat(MAX_CHECKIN_NOTE_CHARS);
        assert_eq!(multibyte.len(), MAX_CHECKIN_NOTE_CHARS * 2);
        assert!(normalize_checkin_note(&multibyte).unwrap().is_some());
    }

    #[test]
    fn non_finite_checkin_values_are_rejected() {
        let goal_id = GoalId::new();
        let now = Utc::now();
        let date = NaiveDate::from_ymd_opt(2026, 12, 8).expect("valid date");
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(
                matches!(
                    GoalCheckin::new(goal_id, value, date, None, None, now, now),
                    Err(CheckinValueError::NonFiniteValue)
                ),
                "{value} must be rejected"
            );
        }
        assert!(GoalCheckin::new(goal_id, 42.5, date, None, None, now, now).is_ok());
    }
}
