//! The measure a goal is tracked against (roadmap 3.18, D24).
//!
//! A goal's progress is a quantity staff measure outside the app and record
//! as check-ins; the measure says what is being measured and what counts as
//! the target. Direction (up/down) is derived from target vs start and never
//! stored; neither is any UI entry mode — every entry mode resolves to these
//! canonical numbers before the domain ever sees them.

use serde::{Deserialize, Serialize};

/// The longest measure unit label, counted in Unicode characters.
pub const MAX_MEASURE_UNIT_CHARS: usize = 40;

/// An error from building a [`GoalMeasure`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoalMeasureError {
    /// The unit label was blank after trimming.
    BlankUnit,
    /// The trimmed unit label was longer than [`MAX_MEASURE_UNIT_CHARS`]
    /// characters.
    UnitTooLong(usize),
    /// A value was NaN or infinite.
    NonFiniteValue,
    /// The start and target values are equal: a goal that needs no change is
    /// not a goal.
    StartEqualsTarget,
}

impl std::fmt::Display for GoalMeasureError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalMeasureError::BlankUnit => write!(f, "the measure unit must not be blank"),
            GoalMeasureError::UnitTooLong(len) => write!(
                f,
                "the measure unit must be at most {MAX_MEASURE_UNIT_CHARS} characters, got {len}"
            ),
            GoalMeasureError::NonFiniteValue => {
                write!(f, "measure values must be finite numbers")
            }
            GoalMeasureError::StartEqualsTarget => {
                write!(f, "the start and target values must differ")
            }
        }
    }
}

impl std::error::Error for GoalMeasureError {}

/// Which way the measured value moves toward its target. Derived from target
/// vs start (D24), never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// The target is above the start: count up.
    Up,
    /// The target is below the start: reduce.
    Down,
}

impl Direction {
    /// The direction implied by a start and a target value. The values must
    /// differ — that is a [`GoalMeasureError::StartEqualsTarget`] at
    /// [`GoalMeasure`] construction, long before this is asked.
    pub fn from_values(start_value: f64, target_value: f64) -> Self {
        if target_value > start_value {
            Direction::Up
        } else {
            Direction::Down
        }
    }
}

/// What a goal measures: a number with a unit, a start value and an absolute
/// target value (D24), or a yes/no outcome for goals with no quantity.
///
/// JSON uses `kind` as the discriminator with the same snake_case strings as
/// the `goals.measure_kind` column.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GoalMeasure {
    Numeric {
        /// The unit label, already trimmed and within
        /// [`MAX_MEASURE_UNIT_CHARS`] characters (see [`GoalMeasure::numeric`]).
        unit: String,
        start_value: f64,
        /// Always an absolute number, never a delta or percentage: entry
        /// modes resolve to it before saving (D24).
        target_value: f64,
    },
    /// A yes/no outcome for non-numeric goals (D24).
    YesNo,
}

impl GoalMeasure {
    /// Build a numeric measure: the unit is trimmed and must be 1 to 40
    /// Unicode characters, both values must be finite, and they must differ.
    pub fn numeric(
        unit: &str,
        start_value: f64,
        target_value: f64,
    ) -> Result<Self, GoalMeasureError> {
        let unit = unit.trim();
        if unit.is_empty() {
            return Err(GoalMeasureError::BlankUnit);
        }
        let len = unit.chars().count();
        if len > MAX_MEASURE_UNIT_CHARS {
            return Err(GoalMeasureError::UnitTooLong(len));
        }
        if !start_value.is_finite() || !target_value.is_finite() {
            return Err(GoalMeasureError::NonFiniteValue);
        }
        if start_value == target_value {
            return Err(GoalMeasureError::StartEqualsTarget);
        }
        Ok(GoalMeasure::Numeric {
            unit: unit.to_owned(),
            start_value,
            target_value,
        })
    }

    /// Which way the value moves toward the target; `None` for a yes/no
    /// measure, which has no numbers to compare.
    pub fn direction(&self) -> Option<Direction> {
        match self {
            GoalMeasure::Numeric {
                start_value,
                target_value,
                ..
            } => Some(Direction::from_values(*start_value, *target_value)),
            GoalMeasure::YesNo => None,
        }
    }

    /// How far `value` has come on the way from start to target, as a
    /// fraction clamped to 0.0..=1.0 (0 at or before the start, 1 at or
    /// beyond the target, whichever direction the measure moves). `None` for
    /// a yes/no measure and for a non-finite value.
    pub fn progress_fraction(&self, value: f64) -> Option<f64> {
        let GoalMeasure::Numeric {
            start_value,
            target_value,
            ..
        } = self
        else {
            return None;
        };
        if !value.is_finite() {
            return None;
        }
        let fraction = (value - start_value) / (target_value - start_value);
        Some(fraction.clamp(0.0, 1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numeric(start: f64, target: f64) -> GoalMeasure {
        GoalMeasure::numeric("books", start, target).expect("valid measure")
    }

    #[test]
    fn the_unit_is_trimmed_and_its_bounds_count_chars_not_bytes() {
        assert!(matches!(
            GoalMeasure::numeric("  ", 0.0, 1.0),
            Err(GoalMeasureError::BlankUnit)
        ));
        // The stored unit is the trimmed one.
        let measure = GoalMeasure::numeric("  books \n", 0.0, 1.0).unwrap();
        assert_eq!(measure, GoalMeasure::numeric("books", 0.0, 1.0).unwrap());

        // 40 characters is fine even at two bytes each; 41 is not.
        let at_limit = "é".repeat(MAX_MEASURE_UNIT_CHARS);
        assert!(GoalMeasure::numeric(&at_limit, 0.0, 1.0).is_ok());
        let over = "é".repeat(MAX_MEASURE_UNIT_CHARS + 1);
        assert_eq!(
            GoalMeasure::numeric(&over, 0.0, 1.0),
            Err(GoalMeasureError::UnitTooLong(MAX_MEASURE_UNIT_CHARS + 1))
        );
    }

    #[test]
    fn non_finite_values_are_rejected() {
        for (start, target) in [
            (f64::NAN, 1.0),
            (0.0, f64::NAN),
            (f64::INFINITY, 1.0),
            (0.0, f64::NEG_INFINITY),
        ] {
            assert!(
                matches!(
                    GoalMeasure::numeric("books", start, target),
                    Err(GoalMeasureError::NonFiniteValue)
                ),
                "({start}, {target}) must be rejected"
            );
        }
    }

    #[test]
    fn start_equal_to_target_is_rejected() {
        assert_eq!(
            GoalMeasure::numeric("books", 100.0, 100.0),
            Err(GoalMeasureError::StartEqualsTarget)
        );
    }

    #[test]
    fn direction_is_derived_from_target_versus_start() {
        assert_eq!(numeric(0.0, 1000.0).direction(), Some(Direction::Up));
        assert_eq!(numeric(1000.0, 0.0).direction(), Some(Direction::Down));
        assert_eq!(numeric(-5.0, 5.0).direction(), Some(Direction::Up));
        assert_eq!(GoalMeasure::YesNo.direction(), None);
    }

    #[test]
    fn progress_fraction_counts_up() {
        let measure = numeric(100.0, 1100.0);
        assert_eq!(measure.progress_fraction(100.0), Some(0.0));
        assert_eq!(measure.progress_fraction(600.0), Some(0.5));
        assert_eq!(measure.progress_fraction(1100.0), Some(1.0));
        // Beyond the target and before the start clamp instead of overshoot.
        assert_eq!(measure.progress_fraction(5000.0), Some(1.0));
        assert_eq!(measure.progress_fraction(0.0), Some(0.0));
    }

    #[test]
    fn progress_fraction_counts_down() {
        let measure = numeric(1100.0, 100.0);
        assert_eq!(measure.progress_fraction(1100.0), Some(0.0));
        assert_eq!(measure.progress_fraction(600.0), Some(0.5));
        assert_eq!(measure.progress_fraction(100.0), Some(1.0));
        assert_eq!(measure.progress_fraction(0.0), Some(1.0));
        assert_eq!(measure.progress_fraction(5000.0), Some(0.0));
    }

    #[test]
    fn progress_fraction_is_none_for_yes_no_and_non_finite_values() {
        assert_eq!(GoalMeasure::YesNo.progress_fraction(1.0), None);
        assert_eq!(numeric(0.0, 1.0).progress_fraction(f64::NAN), None);
        assert_eq!(numeric(0.0, 1.0).progress_fraction(f64::INFINITY), None);
    }
}
