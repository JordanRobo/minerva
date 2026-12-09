//! Persistence port for [`GoalCheckin`]s (roadmap 3.18, D24).

use std::collections::HashMap;

use domain::{GoalCheckin, GoalCheckinId, GoalId};

use crate::pagination::{Page, PageRequest};
use crate::ports::RepositoryError;

#[async_trait::async_trait]
pub trait GoalCheckinRepository: Send + Sync {
    /// Store a check-in, returning it. The note must already be normalised
    /// (see [`domain::normalize_checkin_note`]); the storage-level CHECK
    /// constraint is the backstop. The domain does not check that the goal
    /// exists — a dangling goal reference is an `InvalidReference` from
    /// Postgres; `entered_by` may be `None`.
    async fn create(&self, checkin: GoalCheckin) -> Result<GoalCheckin, RepositoryError>;

    /// Returns `None` if no check-in has this id.
    async fn find_by_id(&self, id: GoalCheckinId) -> Result<Option<GoalCheckin>, RepositoryError>;

    /// One page of the check-ins on one goal, newest first — measured_on,
    /// then created_at, then id. [`Page::total`] counts only this goal's
    /// check-ins, ignoring `page` (D16). A goal with no check-ins — or no
    /// such goal — is an empty page, never an error.
    async fn list_page_for_goal(
        &self,
        goal_id: GoalId,
        page: &PageRequest,
    ) -> Result<Page<GoalCheckin>, RepositoryError>;

    /// The latest check-in of each requested goal in one lookup (the pages'
    /// "last measured" column). Latest is the highest measured_on, then
    /// created_at, then id; goals without check-ins are absent from the map.
    /// An empty input performs no query.
    async fn latest_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, GoalCheckin>, RepositoryError>;

    /// Replace a check-in's value, date and note in one conditional write:
    /// all three identical to the stored row writes nothing and leaves
    /// `updated_at` alone, returning the stored check-in. An unknown id is a
    /// `NotFound`.
    async fn update(
        &self,
        id: GoalCheckinId,
        value: f64,
        measured_on: chrono::NaiveDate,
        note: Option<String>,
    ) -> Result<GoalCheckin, RepositoryError>;

    /// Hard delete — a mistaken entry is corrected, not kept. An unknown id
    /// is a `NotFound`.
    async fn delete(&self, id: GoalCheckinId) -> Result<(), RepositoryError>;
}

#[cfg(test)]
pub mod fakes {
    use std::collections::HashMap;
    use std::sync::Mutex;

    use chrono::Utc;
    use domain::{GoalCheckin, GoalCheckinId, GoalId};

    use super::GoalCheckinRepository;
    use crate::pagination::{Page, PageRequest};
    use crate::ports::RepositoryError;

    /// In-memory [`GoalCheckinRepository`] mirroring the Postgres
    /// implementation, for tests that need a check-in store without a database.
    #[derive(Default)]
    pub struct InMemoryGoalCheckinRepository {
        checkins: Mutex<Vec<GoalCheckin>>,
    }

    impl InMemoryGoalCheckinRepository {
        pub fn new() -> Self {
            Self::default()
        }
    }

    /// The newest-first ordering shared by the list and `latest_for_goals`.
    fn newest_first(a: &GoalCheckin, b: &GoalCheckin) -> std::cmp::Ordering {
        b.measured_on
            .cmp(&a.measured_on)
            .then_with(|| b.created_at.cmp(&a.created_at))
            .then_with(|| b.id.0.cmp(&a.id.0))
    }

    #[async_trait::async_trait]
    impl GoalCheckinRepository for InMemoryGoalCheckinRepository {
        async fn create(&self, checkin: GoalCheckin) -> Result<GoalCheckin, RepositoryError> {
            self.checkins.lock().unwrap().push(checkin.clone());
            Ok(checkin)
        }

        async fn find_by_id(
            &self,
            id: GoalCheckinId,
        ) -> Result<Option<GoalCheckin>, RepositoryError> {
            Ok(self
                .checkins
                .lock()
                .unwrap()
                .iter()
                .find(|checkin| checkin.id == id)
                .cloned())
        }

        async fn list_page_for_goal(
            &self,
            goal_id: GoalId,
            page: &PageRequest,
        ) -> Result<Page<GoalCheckin>, RepositoryError> {
            let checkins = self.checkins.lock().unwrap();
            let mut matched: Vec<GoalCheckin> = checkins
                .iter()
                .filter(|checkin| checkin.goal_id == goal_id)
                .cloned()
                .collect();
            matched.sort_by(newest_first);
            let total = matched.len() as u64;
            let items = matched
                .into_iter()
                .skip(page.offset as usize)
                .take(page.limit as usize)
                .collect();
            Ok(Page {
                items,
                total,
                limit: page.limit,
                offset: page.offset,
            })
        }

        async fn latest_for_goals(
            &self,
            goal_ids: &[GoalId],
        ) -> Result<HashMap<GoalId, GoalCheckin>, RepositoryError> {
            let checkins = self.checkins.lock().unwrap();
            let mut latest: HashMap<GoalId, GoalCheckin> = HashMap::new();
            for checkin in checkins.iter() {
                if !goal_ids.contains(&checkin.goal_id) {
                    continue;
                }
                match latest.get(&checkin.goal_id) {
                    Some(current) if newest_first(current, checkin).is_le() => {}
                    _ => {
                        latest.insert(checkin.goal_id, checkin.clone());
                    }
                }
            }
            Ok(latest)
        }

        async fn update(
            &self,
            id: GoalCheckinId,
            value: f64,
            measured_on: chrono::NaiveDate,
            note: Option<String>,
        ) -> Result<GoalCheckin, RepositoryError> {
            let mut checkins = self.checkins.lock().unwrap();
            let Some(checkin) = checkins.iter_mut().find(|existing| existing.id == id) else {
                return Err(RepositoryError::NotFound);
            };
            // Mirror Postgres: all three unchanged writes nothing and leaves
            // updated_at alone.
            if checkin.value == value && checkin.measured_on == measured_on && checkin.note == note
            {
                return Ok(checkin.clone());
            }
            checkin.value = value;
            checkin.measured_on = measured_on;
            checkin.note = note;
            checkin.updated_at = Utc::now();
            Ok(checkin.clone())
        }

        async fn delete(&self, id: GoalCheckinId) -> Result<(), RepositoryError> {
            let mut checkins = self.checkins.lock().unwrap();
            let before = checkins.len();
            checkins.retain(|checkin| checkin.id != id);
            if checkins.len() == before {
                return Err(RepositoryError::NotFound);
            }
            Ok(())
        }
    }

    #[cfg(test)]
    mod tests {
        use chrono::{DateTime, NaiveDate, Utc};
        use uuid::Uuid;

        use super::*;

        fn day(day: u32) -> NaiveDate {
            NaiveDate::from_ymd_opt(2026, 1, day).expect("valid date")
        }

        fn at(day: u32) -> DateTime<Utc> {
            NaiveDate::from_ymd_opt(2026, 1, day)
                .expect("valid date")
                .and_hms_opt(9, 0, 0)
                .expect("valid time")
                .and_utc()
        }

        /// A check-in with a deterministic id on the given goal.
        fn checkin(
            id: u128,
            goal_id: GoalId,
            value: f64,
            measured_on: NaiveDate,
            created_at: DateTime<Utc>,
        ) -> GoalCheckin {
            GoalCheckin {
                id: GoalCheckinId(Uuid::from_u128(id)),
                goal_id,
                value,
                measured_on,
                note: None,
                entered_by: None,
                created_at,
                updated_at: created_at,
            }
        }

        fn ids(page: &Page<GoalCheckin>) -> Vec<u128> {
            page.items
                .iter()
                .map(|checkin| checkin.id.0.as_u128())
                .collect()
        }

        #[tokio::test]
        async fn the_list_is_newest_first_with_tie_breaks_and_counts_only_the_goal() {
            let repo = InMemoryGoalCheckinRepository::new();
            let goal_a = GoalId::new();
            let goal_b = GoalId::new();
            // Inserted out of order, with measured_on ties on goal A broken by
            // created_at, then id.
            for checkin in [
                checkin(3, goal_a, 3.0, day(2), at(1)),
                checkin(1, goal_a, 1.0, day(1), at(1)),
                checkin(9, goal_b, 9.0, day(3), at(1)),
                checkin(2, goal_a, 2.0, day(2), at(2)),
                checkin(4, goal_a, 4.0, day(2), at(1)),
            ] {
                repo.create(checkin).await.unwrap();
            }

            let page = repo
                .list_page_for_goal(goal_a, &PageRequest::new(None, None).unwrap())
                .await
                .unwrap();
            // day 2 first (created at(2) → id 4 → id 3), then day 1.
            assert_eq!(ids(&page), vec![2, 4, 3, 1]);
            assert_eq!(page.total, 4);
            // A deep page keeps the total.
            let page = repo
                .list_page_for_goal(goal_a, &PageRequest::new(Some(2), Some(2)).unwrap())
                .await
                .unwrap();
            assert_eq!(ids(&page), vec![3, 1]);
            assert_eq!(page.total, 4);

            // An unknown goal is an empty page, not an error (D16).
            let page = repo
                .list_page_for_goal(GoalId::new(), &PageRequest::new(None, None).unwrap())
                .await
                .unwrap();
            assert!(page.items.is_empty());
            assert_eq!(page.total, 0);
        }

        #[tokio::test]
        async fn latest_picks_the_newest_per_goal_and_omits_goalless_ids() {
            let repo = InMemoryGoalCheckinRepository::new();
            let goal_a = GoalId::new();
            let goal_b = GoalId::new();
            let goal_c = GoalId::new();
            for checkin in [
                checkin(1, goal_a, 1.0, day(1), at(1)),
                checkin(2, goal_a, 2.0, day(2), at(1)),
                checkin(3, goal_a, 3.0, day(2), at(1)),
                checkin(4, goal_b, 4.0, day(1), at(1)),
            ] {
                repo.create(checkin).await.unwrap();
            }

            let latest = repo
                .latest_for_goals(&[goal_a, goal_b, goal_c])
                .await
                .unwrap();
            // measured_on, then created_at, then id.
            assert_eq!(
                latest.get(&goal_a).map(|c| c.id),
                Some(GoalCheckinId(Uuid::from_u128(3)))
            );
            assert_eq!(
                latest.get(&goal_b).map(|c| c.id),
                Some(GoalCheckinId(Uuid::from_u128(4)))
            );
            // A goal without check-ins is absent, not an error.
            assert!(!latest.contains_key(&goal_c));
        }

        #[tokio::test]
        async fn update_writes_only_when_something_changes() {
            let repo = InMemoryGoalCheckinRepository::new();
            let stored = checkin(1, GoalId::new(), 10.0, day(1), at(1));
            repo.create(stored.clone()).await.unwrap();

            // Identical value, date and note write nothing (updated_at kept).
            let same = repo.update(stored.id, 10.0, day(1), None).await.unwrap();
            assert_eq!(same, stored);

            // Any of the three changing replaces them and bumps updated_at.
            let edited = repo
                .update(stored.id, 12.5, day(2), Some("recounted".to_owned()))
                .await
                .unwrap();
            assert_eq!(edited.value, 12.5);
            assert_eq!(edited.measured_on, day(2));
            assert_eq!(edited.note.as_deref(), Some("recounted"));
            assert_eq!(edited.created_at, at(1));
            assert!(edited.updated_at > at(1));

            assert!(matches!(
                repo.update(GoalCheckinId::new(), 1.0, day(1), None).await,
                Err(RepositoryError::NotFound)
            ));
            assert!(matches!(
                repo.delete(GoalCheckinId::new()).await,
                Err(RepositoryError::NotFound)
            ));

            repo.delete(stored.id).await.unwrap();
            assert_eq!(repo.find_by_id(stored.id).await.unwrap(), None);
        }
    }
}
