//! Postgres implementation of [`GoalCheckinRepository`].

use std::collections::HashMap;

use application::pagination::{Page, PageRequest};
use application::ports::{GoalCheckinRepository, RepositoryError};
use chrono::Utc;
use diesel::prelude::*;
use domain::{GoalCheckin, GoalCheckinId, GoalId};
use uuid::Uuid;

use crate::db::{PgPool, run_on_postgres};
use crate::error::map_diesel_error;
use crate::repositories::mapping::{GoalCheckinRow, goal_checkin_from_row};
use crate::schema::goal_checkins;

/// [`GoalCheckinRepository`] backed by Postgres through Diesel.
pub struct PostgresGoalCheckinRepository {
    pool: PgPool,
}

impl PostgresGoalCheckinRepository {
    /// Wrap a connection pool in a check-in repository.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl GoalCheckinRepository for PostgresGoalCheckinRepository {
    async fn create(&self, checkin: GoalCheckin) -> Result<GoalCheckin, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            diesel::insert_into(goal_checkins::table)
                .values((
                    goal_checkins::id.eq(checkin.id.0),
                    goal_checkins::goal_id.eq(checkin.goal_id.0),
                    goal_checkins::value.eq(checkin.value),
                    goal_checkins::measured_on.eq(checkin.measured_on),
                    goal_checkins::note.eq(checkin.note.as_deref()),
                    goal_checkins::entered_by.eq(checkin.entered_by.map(|u| u.0)),
                    goal_checkins::created_at.eq(&checkin.created_at),
                    goal_checkins::updated_at.eq(&checkin.updated_at),
                ))
                .execute(conn)
                .map_err(map_diesel_error)?;
            Ok(checkin)
        })
        .await
    }

    async fn find_by_id(&self, id: GoalCheckinId) -> Result<Option<GoalCheckin>, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let row: Option<GoalCheckinRow> = goal_checkins::table
                .find(id.0)
                .first(conn)
                .optional()
                .map_err(map_diesel_error)?;
            row.map(goal_checkin_from_row).transpose()
        })
        .await
    }

    async fn list_page_for_goal(
        &self,
        goal_id: GoalId,
        page: &PageRequest,
    ) -> Result<Page<GoalCheckin>, RepositoryError> {
        let pool = self.pool.clone();
        let goal_id = goal_id.0;
        let page = *page;
        let limit = page.limit as i64;
        let offset = page.offset as i64;
        run_on_postgres(pool, move |conn| {
            // The count and the page share one filtered base query (D16):
            // total counts only this goal's check-ins, ignoring paging. A goal
            // that does not exist simply matches no row, so it reads as an
            // empty page rather than an error.
            let build_query = || {
                goal_checkins::table
                    .filter(goal_checkins::goal_id.eq(goal_id))
                    .into_boxed()
            };
            let total: i64 = build_query()
                .count()
                .first(conn)
                .map_err(map_diesel_error)?;
            // Newest first (D24): measured_on, then created_at, then id — the
            // order of idx_goal_checkins_goal_id.
            let rows: Vec<GoalCheckinRow> = build_query()
                .order((
                    goal_checkins::measured_on.desc(),
                    goal_checkins::created_at.desc(),
                    goal_checkins::id.desc(),
                ))
                .limit(limit)
                .offset(offset)
                .load(conn)
                .map_err(map_diesel_error)?;
            Ok(Page {
                items: rows
                    .into_iter()
                    .map(goal_checkin_from_row)
                    .collect::<Result<Vec<_>, _>>()?,
                total: total as u64,
                limit: page.limit,
                offset: page.offset,
            })
        })
        .await
    }

    async fn latest_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, GoalCheckin>, RepositoryError> {
        if goal_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let pool = self.pool.clone();
        let id_values: Vec<Uuid> = goal_ids.iter().map(|id| id.0).collect();
        run_on_postgres(pool, move |conn| {
            // One DISTINCT ON query: the newest row per goal under the same
            // ordering the list uses, so "latest" means one thing everywhere.
            let rows: Vec<GoalCheckinRow> = goal_checkins::table
                .distinct_on(goal_checkins::goal_id)
                .filter(goal_checkins::goal_id.eq_any(id_values))
                .order((
                    goal_checkins::goal_id.asc(),
                    goal_checkins::measured_on.desc(),
                    goal_checkins::created_at.desc(),
                    goal_checkins::id.desc(),
                ))
                .load(conn)
                .map_err(map_diesel_error)?;
            rows.into_iter()
                .map(goal_checkin_from_row)
                .map(|checkin| checkin.map(|checkin| (checkin.goal_id, checkin)))
                .collect()
        })
        .await
    }

    async fn update(
        &self,
        id: GoalCheckinId,
        value: f64,
        measured_on: chrono::NaiveDate,
        note: Option<String>,
    ) -> Result<GoalCheckin, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            // One conditional UPDATE ... RETURNING (the set_body pattern): the
            // DISTINCT FROM filters make a fully repeated entry write nothing;
            // zero matched rows then means either an unknown id or an
            // unchanged check-in, and a read tells which.
            let written: Option<GoalCheckinRow> = diesel::update(goal_checkins::table.find(id.0))
                .filter(
                    goal_checkins::value
                        .is_distinct_from(value)
                        .or(goal_checkins::measured_on.is_distinct_from(measured_on))
                        .or(goal_checkins::note.is_distinct_from(note.as_deref())),
                )
                .set((
                    goal_checkins::value.eq(value),
                    goal_checkins::measured_on.eq(measured_on),
                    goal_checkins::note.eq(note.as_deref()),
                    goal_checkins::updated_at.eq(Utc::now()),
                ))
                .returning(goal_checkins::all_columns)
                .get_result(conn)
                .optional()
                .map_err(map_diesel_error)?;
            if let Some(row) = written {
                return goal_checkin_from_row(row);
            }
            match goal_checkins::table
                .find(id.0)
                .first::<GoalCheckinRow>(conn)
                .optional()
                .map_err(map_diesel_error)?
            {
                // The stored check-in already said this: returned untouched.
                Some(row) => goal_checkin_from_row(row),
                None => Err(RepositoryError::NotFound),
            }
        })
        .await
    }

    async fn delete(&self, id: GoalCheckinId) -> Result<(), RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let removed = diesel::delete(goal_checkins::table.find(id.0))
                .execute(conn)
                .map_err(map_diesel_error)?;
            if removed == 0 {
                return Err(RepositoryError::NotFound);
            }
            Ok(())
        })
        .await
    }
}
