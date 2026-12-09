//! Postgres implementation of [`GoalRepository`].

use application::pagination::{Page, PageRequest};
use application::ports::{
    GoalListFilter, GoalListOutcome, GoalRepository, MeasureSettings, RepositoryError,
};
use chrono::Utc;
use diesel::dsl::exists;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text};
use domain::{Goal, GoalId, GoalOutcome, Status, StatusSource, UserId};
use uuid::Uuid;

use crate::db::{PgPool, run_on_postgres};
use crate::error::map_diesel_error;
use crate::repositories::mapping::{
    GoalRow, checkin_cadence_to_db, goal_from_row, measure_to_db, outcome_to_db,
    status_source_to_db, status_to_db,
};
use crate::schema::{goal_closures, goals};

// Diesel has no built-in `COALESCE`, so declare it: the effective-status
// filter compares `COALESCE(status_override, status)` against the requested
// statuses (roadmap 3.10).
diesel::define_sql_function! {
    fn coalesce(a: Nullable<Text>, b: Nullable<Text>) -> Nullable<Text>;
}

/// [`GoalRepository`] backed by Postgres through Diesel.
pub struct PostgresGoalRepository {
    pool: PgPool,
}

impl PostgresGoalRepository {
    /// Wrap a connection pool in a goal repository.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl GoalRepository for PostgresGoalRepository {
    async fn create(&self, goal: Goal) -> Result<Goal, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let (measure_kind, measure_unit, measure_start, measure_target) =
                measure_to_db(&goal.measure);
            diesel::insert_into(goals::table)
                .values((
                    goals::id.eq(goal.id.0),
                    goals::title.eq(&goal.title),
                    goals::description.eq(goal.description.as_deref()),
                    goals::status.eq(status_to_db(goal.status)),
                    goals::status_source.eq(status_source_to_db(goal.status_source())),
                    goals::target_date.eq(goal.target_date),
                    goals::owner_id.eq(goal.owner_id.map(|u| u.0)),
                    goals::created_at.eq(&goal.created_at),
                    goals::updated_at.eq(&goal.updated_at),
                    goals::status_override.eq(goal.status_override.map(status_to_db)),
                    // The measure columns (D24) travel with the goal itself.
                    goals::measure_kind.eq(measure_kind),
                    goals::measure_unit.eq(measure_unit),
                    goals::measure_start_value.eq(measure_start),
                    goals::measure_target_value.eq(measure_target),
                    goals::start_date.eq(goal.start_date),
                    goals::checkin_cadence.eq(checkin_cadence_to_db(goal.checkin_cadence)),
                ))
                .execute(conn)
                .map_err(map_diesel_error)?;
            Ok(goal)
        })
        .await
    }

    async fn find_by_id(&self, id: GoalId) -> Result<Option<Goal>, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let row: Option<GoalRow> = goals::table
                .find(id.0)
                .first(conn)
                .optional()
                .map_err(map_diesel_error)?;
            row.map(goal_from_row).transpose()
        })
        .await
    }

    async fn find_by_ids(&self, ids: &[GoalId]) -> Result<Vec<Goal>, RepositoryError> {
        let pool = self.pool.clone();
        let id_values: Vec<Uuid> = ids.iter().map(|id| id.0).collect();
        run_on_postgres(pool, move |conn| {
            let rows: Vec<GoalRow> = goals::table
                .filter(goals::id.eq_any(id_values))
                .order_by(goals::id.asc())
                .load(conn)
                .map_err(map_diesel_error)?;
            rows.into_iter().map(goal_from_row).collect()
        })
        .await
    }

    async fn list(&self) -> Result<Vec<Goal>, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, |conn| {
            let rows: Vec<GoalRow> = goals::table.load(conn).map_err(map_diesel_error)?;
            rows.into_iter().map(goal_from_row).collect()
        })
        .await
    }

    async fn list_all_ids(&self) -> Result<Vec<GoalId>, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, |conn| {
            let ids: Vec<Uuid> = goals::table
                .select(goals::id)
                .order_by(goals::id.asc())
                .load(conn)
                .map_err(map_diesel_error)?;
            Ok(ids.into_iter().map(GoalId).collect())
        })
        .await
    }

    async fn update(&self, goal: Goal) -> Result<Goal, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let updated = diesel::update(goals::table.find(goal.id.0))
                .set((
                    goals::title.eq(&goal.title),
                    goals::description.eq(goal.description.as_deref()),
                    goals::status.eq(status_to_db(goal.status)),
                    goals::status_source.eq(status_source_to_db(goal.status_source())),
                    goals::target_date.eq(goal.target_date),
                    goals::updated_at.eq(&goal.updated_at),
                ))
                .execute(conn)
                .map_err(map_diesel_error)?;
            // A goal that vanished between read and write is a conflict the
            // caller needs to see, not a silent no-op. The override, owner and
            // measure columns are deliberately absent: an ordinary update must
            // never clear or change them (roadmap 3.2, D17, D24).
            if updated == 0 {
                return Err(RepositoryError::NotFound);
            }
            Ok(goal)
        })
        .await
    }

    async fn set_status_override(
        &self,
        id: GoalId,
        status_override: Option<Status>,
    ) -> Result<(), RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            // The legacy `status_source` column mirrors the override so
            // direct database readers see the same source the domain derives.
            let source = match status_override {
                Some(_) => StatusSource::ManualOverride,
                None => StatusSource::Computed,
            };
            let updated = diesel::update(goals::table.find(id.0))
                .set((
                    goals::status_override.eq(status_override.map(status_to_db)),
                    goals::status_source.eq(status_source_to_db(source)),
                ))
                .execute(conn)
                .map_err(map_diesel_error)?;
            if updated == 0 {
                return Err(RepositoryError::NotFound);
            }
            Ok(())
        })
        .await
    }

    async fn set_automatic_status(
        &self,
        id: GoalId,
        status: Status,
    ) -> Result<bool, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            // One single-column write of the automatic status (roadmap 3.13):
            // it cannot clobber a concurrent edit of any other field, and it
            // leaves updated_at and the manual override untouched. The legacy
            // `status_source` column mirrors the override, as every other
            // write does — so read the override first; that also resolves an
            // unknown id to NotFound before the conditional write.
            let override_status: Option<String> = goals::table
                .find(id.0)
                .select(goals::status_override)
                .first(conn)
                .optional()
                .map_err(map_diesel_error)?
                .ok_or(RepositoryError::NotFound)?;
            let source = match override_status {
                Some(_) => StatusSource::ManualOverride,
                None => StatusSource::Computed,
            };
            // An unchanged value is a no-op: the filter matches no row.
            let changed = diesel::update(goals::table.find(id.0))
                .filter(goals::status.is_distinct_from(status_to_db(status)))
                .set((
                    goals::status.eq(status_to_db(status)),
                    goals::status_source.eq(status_source_to_db(source)),
                ))
                .execute(conn)
                .map_err(map_diesel_error)?;
            Ok(changed > 0)
        })
        .await
    }

    async fn set_owner(
        &self,
        id: GoalId,
        owner_id: Option<UserId>,
    ) -> Result<Goal, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            // One UPDATE ... RETURNING that writes only the owner column and
            // updated_at, so a concurrent edit of any other field survives it
            // (D17). A goal that does not exist matches no row.
            let row: GoalRow = diesel::update(goals::table.find(id.0))
                .set((
                    goals::owner_id.eq(owner_id.map(|u| u.0)),
                    goals::updated_at.eq(Utc::now()),
                ))
                .returning(goals::all_columns)
                .get_result(conn)
                .map_err(map_diesel_error)?;
            goal_from_row(row)
        })
        .await
    }

    async fn set_measure_settings(
        &self,
        id: GoalId,
        settings: MeasureSettings,
    ) -> Result<Goal, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            // One UPDATE ... RETURNING writing only the measure columns and
            // updated_at, mirroring set_owner (D17): nothing else can be
            // clobbered (D24).
            let (kind, unit, start, target) = measure_to_db(&settings.measure);
            let row: GoalRow = diesel::update(goals::table.find(id.0))
                .set((
                    goals::measure_kind.eq(kind),
                    goals::measure_unit.eq(unit),
                    goals::measure_start_value.eq(start),
                    goals::measure_target_value.eq(target),
                    goals::start_date.eq(settings.start_date),
                    goals::checkin_cadence.eq(checkin_cadence_to_db(settings.checkin_cadence)),
                    goals::updated_at.eq(Utc::now()),
                ))
                .returning(goals::all_columns)
                .get_result(conn)
                .map_err(map_diesel_error)?;
            goal_from_row(row)
        })
        .await
    }

    async fn delete(&self, id: GoalId) -> Result<(), RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let removed = diesel::delete(goals::table.find(id.0))
                .execute(conn)
                .map_err(map_diesel_error)?;
            if removed == 0 {
                return Err(RepositoryError::NotFound);
            }
            Ok(())
        })
        .await
    }

    async fn list_page(
        &self,
        filter: &GoalListFilter,
        page: &PageRequest,
    ) -> Result<Page<Goal>, RepositoryError> {
        let pool = self.pool.clone();
        let filter = filter.clone();
        let page = *page;
        let limit = page.limit as i64;
        let offset = page.offset as i64;
        run_on_postgres(pool, move |conn| {
            // The count and the page share one filtered base query (roadmap
            // 3.10): total honours every filter but ignores limit/offset. A
            // boxed query is consumed by both `count` and `load`, so the
            // builder runs twice.
            let build_query = || {
                let mut query = goals::table.into_boxed();
                if !filter.statuses.is_empty() {
                    // The status filter matches the effective status (roadmap
                    // 3.2): the manual override when set, else the automatic
                    // value — hence the COALESCE over both columns.
                    let statuses: Vec<&'static str> =
                        filter.statuses.iter().copied().map(status_to_db).collect();
                    query = query.filter(
                        coalesce(goals::status_override, goals::status.nullable()).eq_any(statuses),
                    );
                }
                if !filter.outcomes.is_empty() {
                    // The outcome filter (roadmap 3.19, D24): `open` matches
                    // goals with no current closure, a closed outcome matches
                    // goals whose current closure carries it — the partial
                    // unique index `(goal_id) WHERE reopened_at IS NULL` is
                    // what makes "current" unique. Selections OR together.
                    let current_closure = || {
                        goal_closures::table
                            .filter(goal_closures::goal_id.eq(goals::id))
                            .filter(goal_closures::reopened_at.is_null())
                    };
                    let closed: Vec<&'static str> = filter
                        .outcomes
                        .iter()
                        .filter_map(|outcome| match outcome {
                            GoalListOutcome::Open => None,
                            GoalListOutcome::Achieved => Some(outcome_to_db(GoalOutcome::Achieved)),
                            GoalListOutcome::NotAchieved => {
                                Some(outcome_to_db(GoalOutcome::NotAchieved))
                            }
                        })
                        .collect();
                    if filter.outcomes.contains(&GoalListOutcome::Open) {
                        // `.eq(false)`: Diesel's `Exists` implements no `Not`.
                        let open = exists(current_closure()).eq(false);
                        query = if closed.is_empty() {
                            query.filter(open)
                        } else {
                            query.filter(open.or(exists(
                                current_closure().filter(goal_closures::outcome.eq_any(closed)),
                            )))
                        };
                    } else {
                        query = query.filter(exists(
                            current_closure().filter(goal_closures::outcome.eq_any(closed)),
                        ));
                    }
                }
                if let Some(needle) = &filter.q {
                    query = query.filter(goals::title.ilike(escape_like_pattern(needle)));
                }
                if let Some(after) = filter.target_after {
                    query = query.filter(goals::target_date.ge(after));
                }
                if let Some(before) = filter.target_before {
                    query = query.filter(goals::target_date.le(before));
                }
                query
            };
            let total: i64 = build_query()
                .count()
                .first(conn)
                .map_err(map_diesel_error)?;
            // The default order (roadmap 3.16): target date ascending with
            // nulls last, then created_at, then id.
            let rows: Vec<GoalRow> = build_query()
                .order((
                    goals::target_date.asc().nulls_last(),
                    goals::created_at.asc(),
                    goals::id.asc(),
                ))
                .limit(limit)
                .offset(offset)
                .load(conn)
                .map_err(map_diesel_error)?;
            Ok(Page {
                items: rows
                    .into_iter()
                    .map(goal_from_row)
                    .collect::<Result<Vec<_>, _>>()?,
                total: total as u64,
                limit: page.limit,
                offset: page.offset,
            })
        })
        .await
    }
}

/// A `LIKE`/`ILIKE` pattern matching `needle` literally as a substring: the
/// wildcard characters are escaped, so a search for `100%` finds only titles
/// containing that exact text.
fn escape_like_pattern(needle: &str) -> String {
    let mut escaped = String::with_capacity(needle.len() + 2);
    for ch in needle.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    format!("%{escaped}%")
}
