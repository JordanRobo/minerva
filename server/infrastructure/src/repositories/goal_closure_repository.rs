//! Postgres implementation of [`GoalClosureRepository`].

use std::collections::{HashMap, HashSet};

use application::ports::{
    GoalClosureCreateError, GoalClosureRepository, GoalReopenError, RepositoryError,
};
use diesel::prelude::*;
use diesel::result::{DatabaseErrorKind, Error as DieselError};
use domain::{GoalClosure, GoalId};
use uuid::Uuid;

use crate::db::{PgPool, run_on_postgres, run_on_postgres_with};
use crate::error::map_diesel_error;
use crate::repositories::mapping::{
    GoalClosureRow, goal_closure_from_row, measure_to_db, outcome_to_db,
};
use crate::schema::goal_closures;

/// [`GoalClosureRepository`] backed by Postgres through Diesel.
pub struct PostgresGoalClosureRepository {
    pool: PgPool,
}

impl PostgresGoalClosureRepository {
    /// Wrap a connection pool in a closure repository.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl GoalClosureRepository for PostgresGoalClosureRepository {
    async fn create(&self, closure: GoalClosure) -> Result<GoalClosure, GoalClosureCreateError> {
        let pool = self.pool.clone();
        run_on_postgres_with(pool, move |conn| {
            // A fresh closure never carries a reopen stamp; the reopen
            // fields keep their NULL defaults.
            let (kind, unit, start_value, target_value) = measure_to_db(&closure.measure);
            let inserted = diesel::insert_into(goal_closures::table)
                .values((
                    goal_closures::id.eq(closure.id.0),
                    goal_closures::goal_id.eq(closure.goal_id.0),
                    goal_closures::outcome.eq(outcome_to_db(closure.outcome)),
                    goal_closures::note.eq(closure.note.as_deref()),
                    goal_closures::closed_by.eq(closure.closed_by.map(|user| user.0)),
                    goal_closures::closed_at.eq(&closure.closed_at),
                    goal_closures::final_value.eq(closure.final_value),
                    goal_closures::measure_kind.eq(kind),
                    goal_closures::measure_unit.eq(unit),
                    goal_closures::measure_start_value.eq(start_value),
                    goal_closures::measure_target_value.eq(target_value),
                    goal_closures::start_date.eq(closure.start_date),
                    goal_closures::target_date.eq(closure.target_date),
                    goal_closures::milestones_total.eq(closure.delivery.milestones_total as i32),
                    goal_closures::milestones_done.eq(closure.delivery.milestones_done as i32),
                    goal_closures::tasks_total.eq(closure.delivery.tasks_total as i32),
                    goal_closures::tasks_done.eq(closure.delivery.tasks_done as i32),
                ))
                .execute(conn);
            match inserted {
                Ok(_) => Ok(closure),
                // The partial unique index on goal_id WHERE reopened_at IS
                // NULL is the arbiter of "already closed" (D24).
                Err(DieselError::DatabaseError(DatabaseErrorKind::UniqueViolation, _)) => {
                    Err(GoalClosureCreateError::AlreadyClosed)
                }
                Err(other) => Err(map_diesel_error(other).into()),
            }
        })
        .await
    }

    async fn mark_reopened(
        &self,
        goal_id: GoalId,
        reopened_at: chrono::DateTime<chrono::Utc>,
        reopened_by: Option<domain::UserId>,
        reason: String,
    ) -> Result<GoalClosure, GoalReopenError> {
        let pool = self.pool.clone();
        let goal_id = goal_id.0;
        run_on_postgres_with(pool, move |conn| {
            // ONE conditional UPDATE ... RETURNING: only the reopen fields
            // move, and only on the CURRENT closure — a goal that is not
            // closed, or whose closure was already reopened, matches no row
            // (D24). The racing second reopen loses the WHERE.
            let written: Option<GoalClosureRow> = diesel::update(goal_closures::table)
                .filter(goal_closures::goal_id.eq(goal_id))
                .filter(goal_closures::reopened_at.is_null())
                .set((
                    goal_closures::reopened_at.eq(&reopened_at),
                    goal_closures::reopened_by.eq(reopened_by.map(|user| user.0)),
                    goal_closures::reopen_reason.eq(&reason),
                ))
                .returning(goal_closures::all_columns)
                .get_result(conn)
                .optional()
                .map_err(map_diesel_error)?;
            written
                .map(goal_closure_from_row)
                .transpose()?
                .ok_or(GoalReopenError::NotClosed)
        })
        .await
    }

    async fn current_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, GoalClosure>, RepositoryError> {
        if goal_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let pool = self.pool.clone();
        let id_values: Vec<Uuid> = goal_ids.iter().map(|id| id.0).collect();
        run_on_postgres(pool, move |conn| {
            // One query; the partial unique index guarantees at most one
            // current row per goal, goals without one are simply absent.
            let rows: Vec<GoalClosureRow> = goal_closures::table
                .filter(goal_closures::goal_id.eq_any(id_values))
                .filter(goal_closures::reopened_at.is_null())
                .load(conn)
                .map_err(map_diesel_error)?;
            rows.into_iter()
                .map(goal_closure_from_row)
                .map(|closure| closure.map(|closure| (closure.goal_id, closure)))
                .collect()
        })
        .await
    }

    async fn closed_goal_ids(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashSet<GoalId>, RepositoryError> {
        if goal_ids.is_empty() {
            return Ok(HashSet::new());
        }
        let pool = self.pool.clone();
        let id_values: Vec<Uuid> = goal_ids.iter().map(|id| id.0).collect();
        run_on_postgres(pool, move |conn| {
            let ids: Vec<Uuid> = goal_closures::table
                .filter(goal_closures::goal_id.eq_any(id_values))
                .filter(goal_closures::reopened_at.is_null())
                .select(goal_closures::goal_id)
                .load(conn)
                .map_err(map_diesel_error)?;
            Ok(ids.into_iter().map(GoalId).collect())
        })
        .await
    }

    async fn list_for_goal(&self, goal_id: GoalId) -> Result<Vec<GoalClosure>, RepositoryError> {
        let pool = self.pool.clone();
        let goal_id = goal_id.0;
        run_on_postgres(pool, move |conn| {
            // The order of idx_goal_closures_goal_id; an unknown goal simply
            // matches no row.
            let rows: Vec<GoalClosureRow> = goal_closures::table
                .filter(goal_closures::goal_id.eq(goal_id))
                .order((goal_closures::closed_at.desc(), goal_closures::id.desc()))
                .load(conn)
                .map_err(map_diesel_error)?;
            rows.into_iter().map(goal_closure_from_row).collect()
        })
        .await
    }
}
