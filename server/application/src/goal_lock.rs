//! The closed-goal lock (roadmap 3.19 step 2, D24): one shared check every
//! goal-writing service runs right after the goal exists, so a closed goal is
//! writable by no one until an Admin reopens it. Reads are never locked.
//!
//! The check is a read of the current closure, deliberately not a row lock:
//! a goal closed a moment after the check lets one write through, which is
//! the same accepted race as every other check-then-write here (closing
//! itself is race-safe via the partial unique index).

use std::sync::Arc;

use domain::GoalId;

use crate::ports::{GoalClosureRepository, RepositoryError};

/// Why a goal write was refused by the [`GoalLock`]. Each writing service
/// maps [`GoalLockError::Closed`] to its own `GoalClosed` variant.
#[derive(Debug)]
pub enum GoalLockError {
    /// The goal has a current closure (D24): no write until an Admin reopens.
    Closed,
    /// Any other storage failure.
    Repository(RepositoryError),
}

impl std::fmt::Display for GoalLockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalLockError::Closed => write!(f, "the goal is closed"),
            GoalLockError::Repository(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for GoalLockError {}

/// Small helper over the closure store answering one question: may this goal
/// still be written?
pub struct GoalLock {
    closures: Arc<dyn GoalClosureRepository>,
}

impl GoalLock {
    pub fn new(closures: Arc<dyn GoalClosureRepository>) -> Self {
        Self { closures }
    }

    /// `Closed` while the goal has a current closure, `Ok` otherwise.
    pub async fn ensure_open(&self, goal_id: GoalId) -> Result<(), GoalLockError> {
        if self
            .closures
            .is_closed(goal_id)
            .await
            .map_err(GoalLockError::Repository)?
        {
            return Err(GoalLockError::Closed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use domain::{DeliverySnapshot, GoalClosure, GoalClosureId, GoalMeasure, GoalOutcome};
    use uuid::Uuid;

    use super::*;
    use crate::ports::goal_closure_repository::fakes::InMemoryGoalClosureRepository;

    fn closure(goal_id: GoalId) -> GoalClosure {
        GoalClosure {
            id: GoalClosureId(Uuid::new_v4()),
            goal_id,
            outcome: GoalOutcome::Achieved,
            note: None,
            closed_by: None,
            closed_at: chrono::Utc::now(),
            final_value: None,
            measure: GoalMeasure::YesNo,
            start_date: chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            target_date: None,
            delivery: DeliverySnapshot::new(0, 0, 0, 0).unwrap(),
            reopen: None,
        }
    }

    #[tokio::test]
    async fn an_open_goal_passes_and_a_closed_one_does_not() {
        let store = Arc::new(InMemoryGoalClosureRepository::new());
        let lock = GoalLock::new(store.clone());
        let goal = GoalId::new();
        assert!(lock.ensure_open(goal).await.is_ok());
        store.create(closure(goal)).await.unwrap();
        assert!(matches!(
            lock.ensure_open(goal).await,
            Err(GoalLockError::Closed)
        ));
    }
}
