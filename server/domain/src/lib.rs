//! Minerva domain layer.
//!
//! Core business concepts and invariants for the school project-management
//! platform: goals, milestones, tasks, how they relate, and progress over
//! time.
//! This crate is pure logic with no I/O. Per `docs/architecture.md` it keeps
//! no I/O or framework dependencies beyond three value-type exceptions —
//! `uuid`, `chrono`, and `serde` — which contribute data types but no
//! behavior that touches the outside world.

pub mod account_token;
pub mod goal;
pub mod goal_checkin;
pub mod goal_closure;
pub mod goal_measure;
pub mod goal_milestone;
pub mod milestone;
pub mod progress;
pub mod role;
pub mod session;
pub mod sso_group_rule;
pub mod status;
pub mod task;
pub mod task_comment;
pub mod task_relation;
pub mod user;
pub mod user_identity;

pub use account_token::{AccountToken, AccountTokenId, AccountTokenKind, AccountTokenStatus};
pub use goal::{Goal, GoalDatesError, GoalId, validate_goal_dates};
pub use goal_checkin::{
    CheckinCadence, CheckinNoteError, CheckinValueError, GoalCheckin, GoalCheckinId,
    MAX_CHECKIN_NOTE_CHARS, normalize_checkin_note,
};
pub use goal_closure::{
    ClosureNoteError, DeliverySnapshot, GoalClosure, GoalClosureError, GoalClosureId, GoalOutcome,
    GoalReopen, MAX_CLOSURE_NOTE_CHARS, MAX_REOPEN_REASON_CHARS, ReopenReasonError,
    normalize_closure_note, normalize_reopen_reason,
};
pub use goal_measure::{Direction, GoalMeasure, GoalMeasureError, MAX_MEASURE_UNIT_CHARS};
pub use goal_milestone::GoalMilestone;
pub use milestone::{Milestone, MilestoneId};
pub use progress::{
    MilestoneProgress, NewSnapshot, ProgressError, ProgressSnapshot, ProgressSnapshotId,
    ProgressTarget, SCHEDULE_GAP_AT_RISK, SCHEDULE_GAP_OFF_TRACK, SnapshotReason,
    compute_milestone_status, percent_complete,
};
pub use role::{DEFAULT_NEW_USER_ROLE, Permission, Role, SSO_FALLBACK_ROLE};
pub use session::{Session, SessionId};
pub use sso_group_rule::{SsoGroupRule, SsoGroupRuleId, resolve_role};
pub use status::{Status, StatusSource};
pub use task::{Task, TaskId, TaskStatus};
pub use task_comment::{
    CommentBodyError, MAX_COMMENT_BODY_CHARS, TaskComment, TaskCommentId, normalize_comment_body,
};
pub use task_relation::{TaskRelation, TaskRelationId, TaskRelationType};
pub use user::{User, UserId, UserSummary};
pub use user_identity::{UserIdentity, UserIdentityId};
