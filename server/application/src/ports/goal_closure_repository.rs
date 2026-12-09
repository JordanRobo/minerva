//! Persistence port for [`GoalClosure`]s (roadmap 3.19, D24).
//!
//! The store keeps the rule "at most one current closure per goal" (the
//! database's partial unique index on `goal_id WHERE reopened_at IS NULL`):
//! closing an already-closed goal is `AlreadyClosed`, and reopening is the
//! one conditional write that frees the slot.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use domain::{GoalClosure, GoalId};

use crate::ports::RepositoryError;

/// Why storing a closure failed.
#[derive(Debug)]
pub enum GoalClosureCreateError {
    /// The goal already has a current closure (D24): close it again only
    /// after reopening. The database's partial unique index is the arbiter.
    AlreadyClosed,
    /// Any other storage failure.
    Repository(RepositoryError),
}

impl From<RepositoryError> for GoalClosureCreateError {
    fn from(error: RepositoryError) -> Self {
        GoalClosureCreateError::Repository(error)
    }
}

impl std::fmt::Display for GoalClosureCreateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalClosureCreateError::AlreadyClosed => {
                write!(f, "the goal already has a current closure")
            }
            GoalClosureCreateError::Repository(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for GoalClosureCreateError {}

/// Why stamping a reopen failed.
#[derive(Debug)]
pub enum GoalReopenError {
    /// The goal has no current closure to reopen — it was never closed, or
    /// its closure was already reopened (D24).
    NotClosed,
    /// Any other storage failure.
    Repository(RepositoryError),
}

impl From<RepositoryError> for GoalReopenError {
    fn from(error: RepositoryError) -> Self {
        GoalReopenError::Repository(error)
    }
}

impl std::fmt::Display for GoalReopenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GoalReopenError::NotClosed => write!(f, "the goal has no current closure"),
            GoalReopenError::Repository(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for GoalReopenError {}

#[async_trait::async_trait]
pub trait GoalClosureRepository: Send + Sync {
    /// Store a closure, returning it. A second current closure for the same
    /// goal is `AlreadyClosed` — mapped from the partial unique index, never
    /// a raw driver error. The note and everything else must already be
    /// normalised; a dangling goal reference is an `InvalidReference`.
    async fn create(&self, closure: GoalClosure) -> Result<GoalClosure, GoalClosureCreateError>;

    /// Stamp the reopen (who, when and why) onto the goal's current closure
    /// in ONE conditional `UPDATE ... WHERE goal_id = $1 AND reopened_at IS
    /// NULL RETURNING`: it touches only the reopen fields, and no matching
    /// row — never closed, or already reopened — is `NotClosed`. The racing
    /// double reopen loses the WHERE and gets `NotClosed`, never a
    /// re-stamped record.
    async fn mark_reopened(
        &self,
        goal_id: GoalId,
        reopened_at: DateTime<Utc>,
        reopened_by: Option<domain::UserId>,
        reason: String,
    ) -> Result<GoalClosure, GoalReopenError>;

    /// The current (unreopened) closure of each requested goal in ONE query;
    /// goals without one are absent from the map. An empty input performs no
    /// query.
    async fn current_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, GoalClosure>, RepositoryError>;

    /// Which of the requested goals are closed (have a current closure), in
    /// ONE query. An empty input performs no query.
    async fn closed_goal_ids(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashSet<GoalId>, RepositoryError>;

    /// Whether one goal is closed — built on the batch query, so it stays
    /// consistent with it by construction.
    async fn is_closed(&self, goal_id: GoalId) -> Result<bool, RepositoryError> {
        Ok(self
            .closed_goal_ids(std::slice::from_ref(&goal_id))
            .await?
            .contains(&goal_id))
    }

    /// Every closure of the goal, current and reopened alike, newest
    /// `closed_at` first then id DESC. An unknown goal is an empty vec,
    /// never an error.
    async fn list_for_goal(&self, goal_id: GoalId) -> Result<Vec<GoalClosure>, RepositoryError>;
}

#[cfg(test)]
pub mod fakes {
    use std::collections::{HashMap, HashSet};
    use std::sync::Mutex;

    use chrono::{DateTime, Utc};
    use domain::{GoalClosure, GoalId, GoalReopen, UserId};

    use super::{GoalClosureCreateError, GoalClosureRepository, GoalReopenError};
    use crate::ports::RepositoryError;

    /// In-memory [`GoalClosureRepository`] mirroring the Postgres
    /// implementation — the one-current-closure rule and the conditional
    /// reopen — for tests without a database.
    #[derive(Default)]
    pub struct InMemoryGoalClosureRepository {
        closures: Mutex<Vec<GoalClosure>>,
    }

    impl InMemoryGoalClosureRepository {
        pub fn new() -> Self {
            Self::default()
        }
    }

    #[async_trait::async_trait]
    impl GoalClosureRepository for InMemoryGoalClosureRepository {
        async fn create(
            &self,
            closure: GoalClosure,
        ) -> Result<GoalClosure, GoalClosureCreateError> {
            let mut closures = self.closures.lock().unwrap();
            // The partial unique index mirrored: one current row per goal.
            if closure.is_current()
                && closures
                    .iter()
                    .any(|c| c.goal_id == closure.goal_id && c.is_current())
            {
                return Err(GoalClosureCreateError::AlreadyClosed);
            }
            closures.push(closure.clone());
            Ok(closure)
        }

        async fn mark_reopened(
            &self,
            goal_id: GoalId,
            reopened_at: DateTime<Utc>,
            reopened_by: Option<UserId>,
            reason: String,
        ) -> Result<GoalClosure, GoalReopenError> {
            let mut closures = self.closures.lock().unwrap();
            let Some(closure) = closures
                .iter_mut()
                .find(|c| c.goal_id == goal_id && c.is_current())
            else {
                return Err(GoalReopenError::NotClosed);
            };
            closure.reopen = Some(GoalReopen {
                reopened_at,
                reopened_by,
                reason,
            });
            Ok(closure.clone())
        }

        async fn current_for_goals(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashMap<GoalId, GoalClosure>, RepositoryError> {
            if goal_ids.is_empty() {
                return Ok(HashMap::new());
            }
            let closures = self.closures.lock().unwrap();
            Ok(closures
                .iter()
                .filter(|closure| closure.is_current() && goal_ids.contains(&closure.goal_id))
                .map(|closure| (closure.goal_id, closure.clone()))
                .collect())
        }

        async fn closed_goal_ids(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashSet<GoalId>, RepositoryError> {
            if goal_ids.is_empty() {
                return Ok(HashSet::new());
            }
            let closures = self.closures.lock().unwrap();
            Ok(closures
                .iter()
                .filter(|closure| closure.is_current() && goal_ids.contains(&closure.goal_id))
                .map(|closure| closure.goal_id)
                .collect())
        }

        async fn list_for_goal(
            &self,
            goal_id: GoalId,
        ) -> Result<Vec<GoalClosure>, RepositoryError> {
            let mut closures: Vec<GoalClosure> = self
                .closures
                .lock()
                .unwrap()
                .iter()
                .filter(|closure| closure.goal_id == goal_id)
                .cloned()
                .collect();
            // Newest closed_at first, then id DESC — the index order.
            closures.sort_by(|a, b| {
                b.closed_at
                    .cmp(&a.closed_at)
                    .then_with(|| b.id.0.cmp(&a.id.0))
            });
            Ok(closures)
        }
    }

    #[cfg(test)]
    mod tests {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        use chrono::{NaiveDate, TimeZone, Utc};
        use domain::{
            DeliverySnapshot, GoalClosureId, GoalMeasure, GoalOutcome, normalize_reopen_reason,
        };
        use uuid::Uuid;

        use super::*;

        fn at(day: u32) -> DateTime<Utc> {
            Utc.with_ymd_and_hms(2026, 12, day, 9, 0, 0).unwrap()
        }

        fn closure(id: u128, goal_id: GoalId, closed_at: DateTime<Utc>) -> GoalClosure {
            GoalClosure {
                id: GoalClosureId(Uuid::from_u128(id)),
                goal_id,
                outcome: GoalOutcome::Achieved,
                note: None,
                closed_by: None,
                closed_at,
                final_value: Some(10.0),
                measure: GoalMeasure::numeric("books", 0.0, 100.0).unwrap(),
                start_date: NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                target_date: None,
                delivery: DeliverySnapshot::new(1, 1, 2, 2).unwrap(),
                reopen: None,
            }
        }

        #[tokio::test]
        async fn one_current_closure_per_goal_until_reopened() {
            let repo = InMemoryGoalClosureRepository::new();
            let goal = GoalId::new();
            repo.create(closure(1, goal, at(1))).await.unwrap();
            assert!(matches!(
                repo.create(closure(2, goal, at(2))).await,
                Err(GoalClosureCreateError::AlreadyClosed)
            ));

            repo.mark_reopened(goal, at(3), None, "data error".to_owned())
                .await
                .unwrap();
            // Reopening frees the slot; history now holds both closures.
            repo.create(closure(2, goal, at(4))).await.unwrap();
            let history = repo.list_for_goal(goal).await.unwrap();
            assert_eq!(history.len(), 2);
            assert_eq!(history[0].closed_at, at(4));
            assert_eq!(history[1].closed_at, at(1));
        }

        #[tokio::test]
        async fn reopening_without_a_current_closure_is_not_closed() {
            let repo = InMemoryGoalClosureRepository::new();
            let goal = GoalId::new();
            // Never closed.
            assert!(matches!(
                repo.mark_reopened(goal, at(1), None, "why".to_owned())
                    .await,
                Err(GoalReopenError::NotClosed)
            ));
            // Closed, then reopened — no current closure remains.
            repo.create(closure(1, goal, at(1))).await.unwrap();
            let reopened = repo
                .mark_reopened(
                    goal,
                    at(2),
                    None,
                    normalize_reopen_reason("  why  ").unwrap(),
                )
                .await
                .unwrap();
            assert!(!reopened.is_current());
            assert!(matches!(
                repo.mark_reopened(goal, at(3), None, "why".to_owned())
                    .await,
                Err(GoalReopenError::NotClosed)
            ));
        }

        #[tokio::test]
        async fn the_batch_reads_pick_the_current_closure_per_goal() {
            let repo = InMemoryGoalClosureRepository::new();
            let closed = GoalId::new();
            let reopened = GoalId::new();
            let never = GoalId::new();
            repo.create(closure(1, closed, at(1))).await.unwrap();
            repo.create(closure(2, reopened, at(1))).await.unwrap();
            repo.mark_reopened(reopened, at(2), None, "why".to_owned())
                .await
                .unwrap();

            let current = repo
                .current_for_goals(&[closed, reopened, never])
                .await
                .unwrap();
            assert_eq!(
                current.keys().copied().collect::<HashSet<_>>(),
                HashSet::from([closed])
            );
            let closed_ids = repo
                .closed_goal_ids(&[closed, reopened, never])
                .await
                .unwrap();
            assert_eq!(closed_ids, HashSet::from([closed]));
            assert!(repo.is_closed(closed).await.unwrap());
            assert!(!repo.is_closed(reopened).await.unwrap());

            // Empty inputs answer empty.
            assert!(repo.current_for_goals(&[]).await.unwrap().is_empty());
            assert!(repo.closed_goal_ids(&[]).await.unwrap().is_empty());
            // An unknown goal's history is empty, not an error.
            assert!(repo.list_for_goal(GoalId::new()).await.unwrap().is_empty());
        }

        /// Counts delegations to the wrapped fake, pinning the batch shape:
        /// N goals are served by ONE call, never N.
        struct CountingClosures {
            inner: InMemoryGoalClosureRepository,
            current_calls: AtomicUsize,
            closed_calls: AtomicUsize,
        }

        #[async_trait::async_trait]
        impl GoalClosureRepository for CountingClosures {
            async fn create(
                &self,
                closure: GoalClosure,
            ) -> Result<GoalClosure, GoalClosureCreateError> {
                self.inner.create(closure).await
            }

            async fn mark_reopened(
                &self,
                goal_id: GoalId,
                reopened_at: DateTime<Utc>,
                reopened_by: Option<UserId>,
                reason: String,
            ) -> Result<GoalClosure, GoalReopenError> {
                self.inner
                    .mark_reopened(goal_id, reopened_at, reopened_by, reason)
                    .await
            }

            async fn current_for_goals(
                &self,
                goal_ids: &[GoalId],
            ) -> Result<HashMap<GoalId, GoalClosure>, RepositoryError> {
                self.current_calls.fetch_add(1, Ordering::SeqCst);
                self.inner.current_for_goals(goal_ids).await
            }

            async fn closed_goal_ids(
                &self,
                goal_ids: &[GoalId],
            ) -> Result<HashSet<GoalId>, RepositoryError> {
                self.closed_calls.fetch_add(1, Ordering::SeqCst);
                self.inner.closed_goal_ids(goal_ids).await
            }

            async fn list_for_goal(
                &self,
                goal_id: GoalId,
            ) -> Result<Vec<GoalClosure>, RepositoryError> {
                self.inner.list_for_goal(goal_id).await
            }
        }

        #[tokio::test]
        async fn the_batch_reads_are_one_call_for_the_whole_page() {
            let counting = Arc::new(CountingClosures {
                inner: InMemoryGoalClosureRepository::new(),
                current_calls: AtomicUsize::new(0),
                closed_calls: AtomicUsize::new(0),
            });
            let closed = GoalId::new();
            let open = GoalId::new();
            counting
                .inner
                .create(closure(1, closed, at(1)))
                .await
                .unwrap();

            let current = counting
                .current_for_goals(&[closed, open, GoalId::new()])
                .await
                .unwrap();
            let closed_ids = counting
                .closed_goal_ids(&[closed, open, GoalId::new()])
                .await
                .unwrap();
            assert_eq!(current.len(), 1);
            assert_eq!(closed_ids, HashSet::from([closed]));
            assert_eq!(counting.current_calls.load(Ordering::SeqCst), 1);
            assert_eq!(counting.closed_calls.load(Ordering::SeqCst), 1);

            // Empty input answers empty.
            assert!(counting.current_for_goals(&[]).await.unwrap().is_empty());
            assert!(counting.closed_goal_ids(&[]).await.unwrap().is_empty());
        }
    }
}
