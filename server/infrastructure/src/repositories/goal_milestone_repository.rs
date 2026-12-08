//! Postgres implementation of [`GoalMilestoneRepository`].

use application::pagination::{Page, PageRequest};
use application::ports::{GoalMilestoneRepository, LinkedGoal, LinkedMilestone, RepositoryError};
use diesel::prelude::*;
use domain::{Goal, GoalId, GoalMilestone, Milestone, MilestoneId};

use std::collections::HashMap;

use crate::db::{PgPool, run_on_postgres};
use crate::error::map_diesel_error;
use crate::repositories::mapping::{GoalRow, MilestoneRow, goal_from_row, milestone_from_row};
use crate::schema::{goal_milestones, goals, milestones};
use uuid::Uuid;

/// [`GoalMilestoneRepository`] backed by Postgres through Diesel.
pub struct PostgresGoalMilestoneRepository {
    pool: PgPool,
}

impl PostgresGoalMilestoneRepository {
    /// Wrap a connection pool in a goal–milestone repository.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl GoalMilestoneRepository for PostgresGoalMilestoneRepository {
    async fn link(&self, link: GoalMilestone) -> Result<bool, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            // The pair is the primary key, so a racing duplicate insert is
            // dropped instead of erroring; the row count says who won.
            let inserted = diesel::insert_into(goal_milestones::table)
                .values((
                    goal_milestones::goal_id.eq(link.goal_id.0),
                    goal_milestones::milestone_id.eq(link.milestone_id.0),
                ))
                .on_conflict_do_nothing()
                .execute(conn)
                .map_err(map_diesel_error)?;
            Ok(inserted > 0)
        })
        .await
    }

    async fn unlink(
        &self,
        goal_id: GoalId,
        milestone_id: MilestoneId,
    ) -> Result<bool, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let removed = diesel::delete(
                goal_milestones::table
                    .filter(goal_milestones::goal_id.eq(goal_id.0))
                    .filter(goal_milestones::milestone_id.eq(milestone_id.0)),
            )
            .execute(conn)
            .map_err(map_diesel_error)?;
            Ok(removed > 0)
        })
        .await
    }

    async fn milestones_for_goal(
        &self,
        goal_id: GoalId,
    ) -> Result<Vec<Milestone>, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let rows: Vec<MilestoneRow> = goal_milestones::table
                .inner_join(milestones::table.on(goal_milestones::milestone_id.eq(milestones::id)))
                .filter(goal_milestones::goal_id.eq(goal_id.0))
                .order((
                    milestones::target_date.asc().nulls_last(),
                    milestones::created_at.asc(),
                    milestones::id.asc(),
                ))
                .select((
                    milestones::id,
                    milestones::title,
                    milestones::description,
                    milestones::status,
                    milestones::status_source,
                    milestones::target_date,
                    milestones::created_at,
                    milestones::updated_at,
                    milestones::status_override,
                    milestones::owner_id,
                    milestones::completed_at,
                ))
                .load(conn)
                .map_err(map_diesel_error)?;
            rows.into_iter().map(milestone_from_row).collect()
        })
        .await
    }

    async fn goals_for_milestone(
        &self,
        milestone_id: MilestoneId,
    ) -> Result<Vec<Goal>, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let rows: Vec<GoalRow> = goal_milestones::table
                .inner_join(goals::table.on(goal_milestones::goal_id.eq(goals::id)))
                .filter(goal_milestones::milestone_id.eq(milestone_id.0))
                .order((
                    goals::target_date.asc().nulls_last(),
                    goals::created_at.asc(),
                    goals::id.asc(),
                ))
                .select(goals::all_columns)
                .load(conn)
                .map_err(map_diesel_error)?;
            rows.into_iter().map(goal_from_row).collect()
        })
        .await
    }

    async fn milestones_for_goal_page(
        &self,
        goal_id: GoalId,
        page: &PageRequest,
    ) -> Result<Page<LinkedMilestone>, RepositoryError> {
        let pool = self.pool.clone();
        let page = *page;
        let limit = page.limit as i64;
        let offset = page.offset as i64;
        run_on_postgres(pool, move |conn| {
            // The count and the page share one filtered base query (roadmap
            // 3.10): total honours the link filter but ignores limit/offset.
            // A boxed query is consumed by both `count` and `load`, so the
            // builder runs twice.
            let build_query = || {
                goal_milestones::table
                    .inner_join(
                        milestones::table.on(goal_milestones::milestone_id.eq(milestones::id)),
                    )
                    .filter(goal_milestones::goal_id.eq(goal_id.0))
                    .into_boxed()
            };
            let total: i64 = build_query()
                .count()
                .first(conn)
                .map_err(map_diesel_error)?;
            // The default order (roadmap 3.16): target date ascending with
            // nulls last, then created_at, then id.
            // Each row carries the reminder flag of its link beside the
            // milestone (roadmap 3.18, D24).
            let rows: Vec<(MilestoneRow, bool)> = build_query()
                .order((
                    milestones::target_date.asc().nulls_last(),
                    milestones::created_at.asc(),
                    milestones::id.asc(),
                ))
                .select((
                    (
                        milestones::id,
                        milestones::title,
                        milestones::description,
                        milestones::status,
                        milestones::status_source,
                        milestones::target_date,
                        milestones::created_at,
                        milestones::updated_at,
                        milestones::status_override,
                        milestones::owner_id,
                        milestones::completed_at,
                    ),
                    goal_milestones::prompts_checkin,
                ))
                .limit(limit)
                .offset(offset)
                .load(conn)
                .map_err(map_diesel_error)?;
            Ok(Page {
                items: rows
                    .into_iter()
                    .map(|(row, prompts_checkin)| {
                        milestone_from_row(row).map(|milestone| LinkedMilestone {
                            milestone,
                            prompts_checkin,
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                total: total as u64,
                limit: page.limit,
                offset: page.offset,
            })
        })
        .await
    }

    async fn goals_for_milestone_page(
        &self,
        milestone_id: MilestoneId,
        page: &PageRequest,
    ) -> Result<Page<LinkedGoal>, RepositoryError> {
        let pool = self.pool.clone();
        let page = *page;
        let limit = page.limit as i64;
        let offset = page.offset as i64;
        run_on_postgres(pool, move |conn| {
            // The count and the page share one filtered base query (roadmap
            // 3.10): total honours the link filter but ignores limit/offset.
            // A boxed query is consumed by both `count` and `load`, so the
            // builder runs twice.
            let build_query = || {
                goal_milestones::table
                    .inner_join(goals::table.on(goal_milestones::goal_id.eq(goals::id)))
                    .filter(goal_milestones::milestone_id.eq(milestone_id.0))
                    .into_boxed()
            };
            let total: i64 = build_query()
                .count()
                .first(conn)
                .map_err(map_diesel_error)?;
            // The default order (roadmap 3.16): target date ascending with
            // nulls last, then created_at, then id.
            // Each row carries the reminder flag of its link beside the goal
            // (roadmap 3.18, D24).
            let rows: Vec<(GoalRow, bool)> = build_query()
                .order((
                    goals::target_date.asc().nulls_last(),
                    goals::created_at.asc(),
                    goals::id.asc(),
                ))
                .select((goals::all_columns, goal_milestones::prompts_checkin))
                .limit(limit)
                .offset(offset)
                .load(conn)
                .map_err(map_diesel_error)?;
            Ok(Page {
                items: rows
                    .into_iter()
                    .map(|(row, prompts_checkin)| {
                        goal_from_row(row).map(|goal| LinkedGoal {
                            goal,
                            prompts_checkin,
                        })
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                total: total as u64,
                limit: page.limit,
                offset: page.offset,
            })
        })
        .await
    }

    async fn find_prompts_checkin(
        &self,
        goal_id: GoalId,
        milestone_id: MilestoneId,
    ) -> Result<Option<bool>, RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            let flag: Option<bool> = goal_milestones::table
                .filter(goal_milestones::goal_id.eq(goal_id.0))
                .filter(goal_milestones::milestone_id.eq(milestone_id.0))
                .select(goal_milestones::prompts_checkin)
                .first(conn)
                .optional()
                .map_err(map_diesel_error)?;
            Ok(flag)
        })
        .await
    }

    async fn set_prompts_checkin(
        &self,
        goal_id: GoalId,
        milestone_id: MilestoneId,
        enabled: bool,
    ) -> Result<(), RepositoryError> {
        let pool = self.pool.clone();
        run_on_postgres(pool, move |conn| {
            // One single-column write that cannot clobber anything else
            // (roadmap 3.18, D24); an unlinked pair matches no row.
            let updated = diesel::update(
                goal_milestones::table
                    .filter(goal_milestones::goal_id.eq(goal_id.0))
                    .filter(goal_milestones::milestone_id.eq(milestone_id.0)),
            )
            .set(goal_milestones::prompts_checkin.eq(enabled))
            .execute(conn)
            .map_err(map_diesel_error)?;
            if updated == 0 {
                return Err(RepositoryError::NotFound);
            }
            Ok(())
        })
        .await
    }

    async fn milestone_ids_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, Vec<MilestoneId>>, RepositoryError> {
        if goal_ids.is_empty() {
            return Ok(HashMap::new());
        }
        let pool = self.pool.clone();
        let seed: Vec<GoalId> = goal_ids.to_vec();
        let ids: Vec<Uuid> = seed.iter().map(|goal| goal.0).collect();
        run_on_postgres(pool, move |conn| {
            let rows: Vec<(Uuid, Uuid)> = goal_milestones::table
                .filter(goal_milestones::goal_id.eq_any(&ids))
                .select((goal_milestones::goal_id, goal_milestones::milestone_id))
                .load(conn)
                .map_err(map_diesel_error)?;
            // Seed every requested goal with an empty vec so a goal that links
            // nothing is still present (roadmap 3.17, D23).
            let mut grouped: HashMap<GoalId, Vec<MilestoneId>> =
                seed.into_iter().map(|goal| (goal, Vec::new())).collect();
            for (goal_id, milestone_id) in rows {
                grouped
                    .entry(GoalId(goal_id))
                    .or_default()
                    .push(MilestoneId(milestone_id));
            }
            Ok(grouped)
        })
        .await
    }
}
