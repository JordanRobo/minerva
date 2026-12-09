//! Postgres and Redis implementations of the application layer's repository
//! ports.
//!
//! Each repository wraps a [`crate::db::PgPool`] and runs its Diesel queries
//! on the blocking thread pool via `tokio::task::spawn_blocking`, so async
//! callers never block the runtime.
//!
//! Note for future work: `task_relations` has two foreign keys to `tasks`
//! (`source_task_id` and `target_task_id`). Diesel's `joinable!` cannot
//! declare a default join column for such a table — two declarations for the
//! same pair are conflicting implementations, and `print-schema` omits the
//! ambiguous pair — so joins between `task_relations` and `tasks` must
//! always spell out their `ON` clause explicitly. The same applies to
//! `account_tokens`, which has two foreign keys to `users` (`user_id` and
//! `created_by`): `schema.rs` declares the default join on `user_id` (added
//! by hand, since `print-schema` omits the pair), so any join on
//! `created_by` must spell out its `ON` clause.

pub mod account_token_repository;
pub mod dashboard_repository;
pub mod goal_checkin_repository;
pub mod goal_closure_repository;
pub mod goal_milestone_repository;
pub mod goal_repository;
pub mod mapping;
pub mod milestone_repository;
pub mod progress_snapshot_repository;
pub mod rate_limiter;
pub mod redis_rate_limiter;
pub mod redis_session_repository;
pub mod session_repository;
pub mod sso_group_rule_repository;
pub mod task_comment_repository;
pub mod task_relation_repository;
pub mod task_repository;
pub mod user_identity_repository;
pub mod user_repository;

pub use account_token_repository::PostgresAccountTokenRepository;
pub use dashboard_repository::PostgresDashboardRepository;
pub use goal_checkin_repository::PostgresGoalCheckinRepository;
pub use goal_closure_repository::PostgresGoalClosureRepository;
pub use goal_milestone_repository::PostgresGoalMilestoneRepository;
pub use goal_repository::PostgresGoalRepository;
pub use milestone_repository::PostgresMilestoneRepository;
pub use progress_snapshot_repository::PostgresProgressSnapshotRepository;
pub use rate_limiter::PostgresRateLimiter;
pub use redis_rate_limiter::RedisRateLimiter;
pub use redis_session_repository::RedisSessionRepository;
pub use session_repository::PostgresSessionRepository;
pub use sso_group_rule_repository::PostgresSsoGroupRuleRepository;
pub use task_comment_repository::PostgresTaskCommentRepository;
pub use task_relation_repository::PostgresTaskRelationRepository;
pub use task_repository::PostgresTaskRepository;
pub use user_identity_repository::PostgresUserIdentityRepository;
pub use user_repository::PostgresUserRepository;
