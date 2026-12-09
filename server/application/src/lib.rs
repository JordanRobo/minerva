//! Minerva application layer.
//!
//! Use cases and orchestration over the domain. Depends on `domain` plus
//! `sha2`, used for one-way subject hashing in [`rate_limit`] (the same
//! hashing the session tokens use) — no other non-domain dependency.

pub mod account_links;
pub mod assignment;
pub mod auth;
pub mod authz;
pub mod bootstrap;
pub mod dashboard;
pub mod goal_checkins;
pub mod goal_closure;
pub mod goal_list;
pub mod goal_lock;
pub mod goal_measure;
pub mod goal_milestone_links;
pub mod goal_service;
#[cfg(test)]
mod goal_write_lock_tests;
pub mod milestone_list;
pub mod milestone_service;
pub mod oidc_login;
pub mod pagination;
pub mod ports;
pub mod progress_snapshots;
pub mod rate_limit;
pub mod sso_roles;
pub mod sso_rules;
pub mod status_computation;
pub mod status_override;
pub mod task_comments;
pub mod task_list;
pub mod task_relations;
pub mod task_service;
pub mod task_status;
pub mod user_admin;
