//! Handler tests for goal close-out (roadmap 3.19 step 3, D24) against a
//! real Postgres: `POST /api/goals/{id}/close` freezes the close-out record
//! and answers the goal carrying it, every goal write on a closed goal is a
//! 409 `goal_closed`, only an Admin (`Permission::ReopenGoal`) reopens and
//! the lock lifts behind it, `GET /api/goals/{id}/closures` is the
//! newest-first history, every goal response reads the current closure with
//! exactly ONE batched call, and `GET /api/goals?outcome=` filters by it.

use actix_web::App;
use actix_web::dev::{Service, ServiceResponse};
use actix_web::http::{Method, StatusCode, header};
use actix_web::test::{TestRequest, init_service, read_body};
use actix_web::web;
use application::assignment::AssignmentService;
use application::auth::SessionService;
use application::goal_checkins::GoalCheckinService;
use application::goal_closure::GoalClosureService;
use application::goal_list::GoalListService;
use application::goal_lock::GoalLock;
use application::goal_measure::GoalMeasureService;
use application::goal_milestone_links::GoalMilestoneLinkService;
use application::goal_service::GoalService;
use application::milestone_service::MilestoneService;
use application::ports::{
    GoalClosureRepository, GoalMilestoneRepository, GoalRepository, MilestoneRepository,
    NoopStatusSnapshotTrigger, RepositoryError, SessionRepository, SystemClock, TaskRepository,
    UserRepository,
};
use application::status_computation::{StatusComputationService, StatusRecomputation};
use application::status_override::StatusOverrideService;
use application::task_service::TaskService;
use chrono::Utc;
use diesel::prelude::*;
use domain::{GoalId, Role, User, UserId};
use infrastructure::Sha256SessionTokens;
use infrastructure::db::PgPool;
use infrastructure::repositories::{
    PostgresGoalCheckinRepository, PostgresGoalClosureRepository, PostgresGoalMilestoneRepository,
    PostgresGoalRepository, PostgresMilestoneRepository, PostgresSessionRepository,
    PostgresTaskRepository, PostgresUserRepository,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use uuid::Uuid;

use crate::auth::{COOKIE_NAME, CookieSettings};
use crate::error::{
    CLOSURE_NOTE_MESSAGE, GOAL_ALREADY_CLOSED_MESSAGE, GOAL_CLOSED_MESSAGE,
    GOAL_NOT_CLOSED_MESSAGE, REOPEN_REASON_MESSAGE,
};
use crate::routes;
use crate::task_assignee_tests::CountingUserRepository;

/// The `DATABASE_URL` the tests run against, or `None` to skip.
fn database_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL")
        .ok()
        .filter(|url| !url.is_empty());
    // In CI these tests must run: a green build that skipped them proves nothing.
    if url.is_none() && std::env::var_os("CI").is_some() {
        panic!("DATABASE_URL is not set; refusing to skip goal-closure tests in CI");
    }
    url
}

/// A one-connection pool (like the other handler test modules). Pending
/// migrations are applied once per process first.
fn test_pool(url: &str) -> PgPool {
    let pool = diesel::r2d2::Pool::builder()
        .max_size(1)
        .build(diesel::r2d2::ConnectionManager::<diesel::PgConnection>::new(url))
        .expect("could not create test pool");
    static MIGRATIONS_APPLIED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    MIGRATIONS_APPLIED.get_or_init(|| {
        infrastructure::migrations::run_migrations(&pool)
            .expect("could not apply migrations in tests");
    });
    pool
}

/// Wraps the Postgres closure repository to count `current_for_goals` calls,
/// so a test can pin exactly one per response or page and none for an empty
/// one (D24). Every other method delegates untouched.
struct CountingClosures {
    inner: PostgresGoalClosureRepository,
    current_calls: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl GoalClosureRepository for CountingClosures {
    async fn create(
        &self,
        closure: domain::GoalClosure,
    ) -> Result<domain::GoalClosure, application::ports::GoalClosureCreateError> {
        self.inner.create(closure).await
    }

    async fn mark_reopened(
        &self,
        goal_id: GoalId,
        reopened_at: chrono::DateTime<Utc>,
        reopened_by: Option<UserId>,
        reason: String,
    ) -> Result<domain::GoalClosure, application::ports::GoalReopenError> {
        self.inner
            .mark_reopened(goal_id, reopened_at, reopened_by, reason)
            .await
    }

    async fn current_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<std::collections::HashMap<GoalId, domain::GoalClosure>, RepositoryError> {
        self.current_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.current_for_goals(goal_ids).await
    }

    async fn closed_goal_ids(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<std::collections::HashSet<GoalId>, RepositoryError> {
        self.inner.closed_goal_ids(goal_ids).await
    }

    async fn list_for_goal(
        &self,
        goal_id: GoalId,
    ) -> Result<Vec<domain::GoalClosure>, RepositoryError> {
        self.inner.list_for_goal(goal_id).await
    }
}

/// Build the app with the real route table and every `web::Data` the goal
/// handlers can need, mirroring `main.rs` (a missing one is a 500 that would
/// mask a 401/403). The closure repository counts `current_for_goals` calls
/// and the user repository counts `summaries_by_ids` calls; the plain form
/// takes throwaway counters. A macro because `init_service`'s service type is
/// opaque.
macro_rules! test_app {
    ($url:expr) => {{
        test_app!(
            $url,
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0))
        )
    }};
    ($url:expr, $closure_calls:expr, $users_calls:expr) => {{
        let pool = test_pool($url);
        let sessions: Arc<dyn SessionRepository> =
            Arc::new(PostgresSessionRepository::new(pool.clone()));
        let users: Arc<dyn UserRepository> = Arc::new(PostgresUserRepository::new(pool.clone()));
        let counting_users: Arc<dyn UserRepository> = Arc::new(CountingUserRepository {
            inner: Arc::new(PostgresUserRepository::new(pool.clone())),
            summary_lookups: $users_calls,
        });
        let users_data: web::Data<dyn UserRepository> = web::Data::from(counting_users);
        let session_service = SessionService::new(
            sessions,
            Arc::new(Sha256SessionTokens),
            SessionService::DEFAULT_SESSION_TTL,
        );
        let computation: Arc<dyn StatusRecomputation> = Arc::new(StatusComputationService::new(
            Arc::new(PostgresGoalRepository::new(pool.clone())),
            Arc::new(PostgresMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresTaskRepository::new(pool.clone())),
            Arc::new(PostgresGoalClosureRepository::new(pool.clone())),
            Arc::new(SystemClock),
        ));
        let task_counts: Arc<dyn TaskRepository> =
            Arc::new(PostgresTaskRepository::new(pool.clone()));
        let goal_links: Arc<dyn GoalMilestoneRepository> =
            Arc::new(PostgresGoalMilestoneRepository::new(pool.clone()));
        let closure_repo: Arc<dyn GoalClosureRepository> = Arc::new(CountingClosures {
            inner: PostgresGoalClosureRepository::new(pool.clone()),
            current_calls: $closure_calls,
        });
        init_service(
            App::new()
                .app_data(web::Data::new(PostgresGoalRepository::new(pool.clone())))
                .app_data(web::Data::from(task_counts))
                .app_data(web::Data::from(goal_links))
                .app_data(users_data)
                .app_data(web::Data::new(session_service))
                .app_data(web::Data::new(GoalListService::new(Arc::new(
                    PostgresGoalRepository::new(pool.clone()),
                ))))
                // Milestone and task writes the fixtures use; neither is
                // locked by a closed goal (D24).
                .app_data(web::Data::new(MilestoneService::new(
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
                    computation.clone(),
                )))
                .app_data(web::Data::new(TaskService::new(
                    Arc::new(PostgresTaskRepository::new(pool.clone())),
                    computation.clone(),
                )))
                .app_data(web::Data::new(GoalMeasureService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresGoalCheckinRepository::new(pool.clone())),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                )))
                .app_data(web::Data::new(GoalCheckinService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresGoalCheckinRepository::new(pool.clone())),
                    Arc::new(SystemClock),
                    Arc::new(NoopStatusSnapshotTrigger),
                    computation.clone(),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                )))
                // Close-out (roadmap 3.19, D24), wired like `main.rs`.
                .app_data(web::Data::new(GoalClosureService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    closure_repo,
                    Arc::new(PostgresGoalCheckinRepository::new(pool.clone())),
                    Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
                    Arc::new(PostgresTaskRepository::new(pool.clone())),
                    computation.clone(),
                    Arc::new(SystemClock),
                )))
                .app_data(web::Data::new(GoalService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    computation.clone(),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                    Arc::new(SystemClock),
                )))
                .app_data(web::Data::new(AssignmentService::new(
                    Arc::new(PostgresTaskRepository::new(pool.clone())),
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    users.clone(),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                )))
                .app_data(web::Data::new(StatusOverrideService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    Arc::new(NoopStatusSnapshotTrigger),
                    computation.clone(),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                )))
                .app_data(web::Data::new(GoalMilestoneLinkService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
                    computation,
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                )))
                .app_data(web::Data::new(CookieSettings { secure: false }))
                .configure(routes::configure),
        )
        .await
    }};
}

/// One request against the test app: `token` is the session cookie value (or
/// none), `body` a JSON body for POST/PUT.
macro_rules! request {
    ($app:expr, $method:expr, $uri:expr, $token:expr, $body:expr) => {{
        let mut req = TestRequest::with_uri(&$uri).method($method.clone());
        if let Some(body) = $body {
            req = req.set_json(body);
        }
        let token: Option<&str> = $token;
        if let Some(t) = token {
            req = req.insert_header((header::COOKIE, format!("{COOKIE_NAME}={t}")));
        }
        $app.call(req.to_request()).await.unwrap()
    }};
}

async fn json_of(res: ServiceResponse) -> serde_json::Value {
    serde_json::from_slice(&read_body(res).await).unwrap()
}

fn unique_email(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", Uuid::new_v4())
}

/// A user created directly in the database, with a session token issued the
/// way any sign-in would issue one.
async fn create_user(pool: &PgPool, email: String, role: Role) -> User {
    let users = PostgresUserRepository::new(pool.clone());
    let now = Utc::now();
    let user = User {
        id: UserId::new(),
        email,
        password_hash: None,
        display_name: "Closure test user".into(),
        role,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user).await.expect("create user")
}

async fn issue_token(pool: &PgPool, user_id: UserId) -> String {
    let sessions: Arc<dyn SessionRepository> =
        Arc::new(PostgresSessionRepository::new(pool.clone()));
    let service = SessionService::new(
        sessions,
        Arc::new(Sha256SessionTokens),
        SessionService::DEFAULT_SESSION_TTL,
    );
    service.issue(user_id).await.expect("issue session").token
}

/// A Staff user with a live token: the writer these tests act through.
async fn staff(pool: &PgPool) -> (User, String) {
    let user = create_user(pool, unique_email("closure-staff"), Role::Staff).await;
    let token = issue_token(pool, user.id).await;
    (user, token)
}

/// An Admin user with a live token: the only role that may reopen.
async fn admin(pool: &PgPool) -> (User, String) {
    let user = create_user(pool, unique_email("closure-admin"), Role::Admin).await;
    let token = issue_token(pool, user.id).await;
    (user, token)
}

fn delete_user(pool: &PgPool, user_id: UserId) {
    let mut conn = pool.get().expect("pool connection");
    diesel::delete(infrastructure::schema::users::table.find(user_id.0))
        .execute(&mut conn)
        .expect("delete user");
}

fn goal_id_of(json: &serde_json::Value) -> Uuid {
    json["id"].as_str().unwrap().parse().unwrap()
}

async fn delete_goal(pool: &PgPool, id: Uuid) {
    PostgresGoalRepository::new(pool.clone())
        .delete(GoalId(id))
        .await
        .expect("cleanup goal");
}

/// A numeric measured goal created over HTTP (D24): the fixture every
/// close-out test freezes.
macro_rules! create_numeric_goal {
    ($app:expr, $token:expr, $title:expr $(,)?) => {{
        let body = serde_json::json!({
            "title": $title,
            "measure": { "kind": "numeric", "unit": "books", "start_value": 0.0, "target_value": 100.0 },
            "start_date": "2026-01-01",
            "target_date": "2026-06-30",
        });
        let res = request!($app, Method::POST, "/api/goals", Some($token), Some(&body));
        assert_eq!(res.status(), StatusCode::CREATED);
        json_of(res).await
    }};
}

/// Close a goal over HTTP, asserting the expected status and answering the
/// body's JSON.
macro_rules! close_goal {
    ($app:expr, $token:expr, $id:expr, $body:expr, $expected:expr $(,)?) => {{
        let res = request!(
            $app,
            Method::POST,
            format!("/api/goals/{}/close", $id),
            Some($token),
            Some($body)
        );
        assert_eq!(res.status(), $expected);
        json_of(res).await
    }};
}

/// Reopen a goal over HTTP, asserting the expected status and answering the
/// body's JSON.
macro_rules! reopen_goal {
    ($app:expr, $token:expr, $id:expr, $body:expr, $expected:expr $(,)?) => {{
        let res = request!(
            $app,
            Method::POST,
            format!("/api/goals/{}/reopen", $id),
            Some($token),
            Some($body)
        );
        assert_eq!(res.status(), $expected);
        json_of(res).await
    }};
}

#[actix_web::test]
async fn closing_freezes_the_record_and_the_answer_carries_it() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, token) = staff(&pool).await;

    let goal = create_numeric_goal!(&app, &token, "Close me");
    let id = goal_id_of(&goal);

    // A check-in: its value becomes the frozen final value.
    let res = request!(
        &app,
        Method::POST,
        format!("/api/goals/{id}/checkins"),
        Some(&token),
        Some(&serde_json::json!({ "value": 42.0, "measured_on": "2026-02-01" }))
    );
    assert_eq!(res.status(), StatusCode::CREATED);

    // One linked milestone with one Done task: the delivery snapshot.
    let res = request!(
        &app,
        Method::POST,
        "/api/milestones",
        Some(&token),
        Some(&serde_json::json!({ "title": "Closing delivery" }))
    );
    assert_eq!(res.status(), StatusCode::CREATED);
    let milestone_id = goal_id_of(&json_of(res).await);
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{id}/milestones/{milestone_id}"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = request!(
        &app,
        Method::POST,
        "/api/tasks",
        Some(&token),
        Some(&serde_json::json!({
            "title": "Closing task",
            "milestone_id": milestone_id.to_string(),
            "status": "done",
        }))
    );
    assert_eq!(res.status(), StatusCode::CREATED);

    // Close with a padded note: it is trimmed on the way in.
    let goal_json = close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "achieved", "note": "  Books read.  " }),
        StatusCode::OK
    );
    assert_eq!(goal_json["status"], "complete"); // recomputed through the link
    let closure = &goal_json["closure"];
    assert_eq!(closure["goal_id"], id.to_string());
    assert_eq!(closure["outcome"], "achieved");
    assert_eq!(closure["note"], "Books read.");
    assert_eq!(closure["final_value"], 42.0);
    assert_eq!(closure["measure"]["kind"], "numeric");
    assert_eq!(closure["measure"]["unit"], "books");
    assert_eq!(closure["start_date"], "2026-01-01");
    assert_eq!(closure["target_date"], "2026-06-30");
    assert_eq!(closure["closed_by"]["display_name"], "Closure test user");
    assert_eq!(closure["closed_by"]["active"], true);
    assert!(closure["closed_at"].is_string());
    assert_eq!(closure["reopen"], serde_json::Value::Null);
    assert_eq!(
        closure["delivery"],
        serde_json::json!({
            "milestones_total": 1, "milestones_done": 1, "tasks_total": 1, "tasks_done": 1,
        })
    );

    // The plain read carries the same closure.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{id}"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json_of(res).await["closure"]["outcome"], "achieved");

    delete_goal(&pool, id).await;
}

#[actix_web::test]
async fn closing_without_a_note_stores_none() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, token) = staff(&pool).await;

    let goal = create_numeric_goal!(&app, &token, "No note");
    let id = goal_id_of(&goal);
    let closed = close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "not_achieved" }),
        StatusCode::OK
    );
    assert_eq!(closed["closure"]["outcome"], "not_achieved");
    assert!(closed["closure"]["note"].is_null());
    // No check-ins: there is no measured value to freeze.
    assert!(closed["closure"]["final_value"].is_null());

    delete_goal(&pool, id).await;
}

#[actix_web::test]
async fn closing_twice_is_a_conflict() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, token) = staff(&pool).await;

    let goal = create_numeric_goal!(&app, &token, "Double close");
    let id = goal_id_of(&goal);
    close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "achieved" }),
        StatusCode::OK
    );
    let second = close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "not_achieved" }),
        StatusCode::CONFLICT
    );
    assert_eq!(second["error"]["code"], "goal_already_closed");
    assert_eq!(second["error"]["message"], GOAL_ALREADY_CLOSED_MESSAGE);

    delete_goal(&pool, id).await;
}

#[actix_web::test]
async fn an_over_long_closing_note_is_a_bad_request() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, token) = staff(&pool).await;

    let goal = create_numeric_goal!(&app, &token, "Long note");
    let id = goal_id_of(&goal);
    let note = "n".repeat(2001);
    let res = close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "achieved", "note": note }),
        StatusCode::BAD_REQUEST
    );
    assert_eq!(res["error"]["message"], CLOSURE_NOTE_MESSAGE);
    // Still open afterwards.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{id}"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert!(json_of(res).await["closure"].is_null());

    delete_goal(&pool, id).await;
}

#[actix_web::test]
async fn a_closed_goal_refuses_every_write() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, token) = staff(&pool).await;

    let goal = create_numeric_goal!(&app, &token, "Locked");
    let id = goal_id_of(&goal);
    let res = request!(
        &app,
        Method::POST,
        "/api/milestones",
        Some(&token),
        Some(&serde_json::json!({ "title": "Locked milestone" }))
    );
    let milestone_id = goal_id_of(&json_of(res).await);
    close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "achieved" }),
        StatusCode::OK
    );

    let unknown = Uuid::new_v4();
    // Every locked operation (the same list as openapi.rs' LOCKED list):
    // each answers its own 409 goal_closed, whatever the body holds.
    let locked: Vec<(Method, String, Option<serde_json::Value>)> = vec![
        (
            Method::PUT,
            format!("/api/goals/{id}"),
            Some(serde_json::json!({ "title": "Renamed" })),
        ),
        (Method::DELETE, format!("/api/goals/{id}"), None),
        (
            Method::PUT,
            format!("/api/goals/{id}/owner"),
            Some(serde_json::json!({ "owner_id": unknown.to_string() })),
        ),
        (Method::DELETE, format!("/api/goals/{id}/owner"), None),
        (
            Method::PUT,
            format!("/api/goals/{id}/status-override"),
            Some(serde_json::json!({ "status": "at_risk" })),
        ),
        (
            Method::DELETE,
            format!("/api/goals/{id}/status-override"),
            None,
        ),
        (
            Method::PUT,
            format!("/api/goals/{id}/measure"),
            Some(serde_json::json!({
                "measure": { "kind": "yes_no" },
                "start_date": "2026-01-01",
                "checkin_cadence": "none",
            })),
        ),
        (
            Method::POST,
            format!("/api/goals/{id}/checkins"),
            Some(serde_json::json!({ "value": 1.0, "measured_on": "2026-02-02" })),
        ),
        (
            Method::PUT,
            format!("/api/goals/{id}/checkins/{unknown}"),
            Some(serde_json::json!({ "value": 1.0, "measured_on": "2026-02-02" })),
        ),
        (
            Method::DELETE,
            format!("/api/goals/{id}/checkins/{unknown}"),
            None,
        ),
        (
            Method::PUT,
            format!("/api/goals/{id}/milestones/{milestone_id}"),
            None,
        ),
        (
            Method::DELETE,
            format!("/api/goals/{id}/milestones/{milestone_id}"),
            None,
        ),
        (
            Method::PUT,
            format!("/api/goals/{id}/milestones/{milestone_id}/checkin-prompt"),
            Some(serde_json::json!({ "enabled": true })),
        ),
    ];
    assert_eq!(locked.len(), 13);
    for (method, uri, body) in &locked {
        let res = request!(
            &app,
            method.clone(),
            uri.clone(),
            Some(&token),
            body.as_ref()
        );
        let status = res.status();
        let json = json_of(res).await;
        assert_eq!(
            (status, &json["error"]["code"]),
            (StatusCode::CONFLICT, &serde_json::json!("goal_closed")),
            "{method} {uri}"
        );
        assert_eq!(
            json["error"]["message"], GOAL_CLOSED_MESSAGE,
            "{method} {uri}"
        );
    }

    delete_goal(&pool, id).await;
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    milestones
        .delete(domain::MilestoneId(milestone_id))
        .await
        .expect("cleanup milestone");
}

#[actix_web::test]
async fn only_an_admin_can_reopen_and_the_lock_lifts_behind_it() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, staff_token) = staff(&pool).await;
    let (_, admin_token) = admin(&pool).await;

    let goal = create_numeric_goal!(&app, &staff_token, "Reopenable");
    let id = goal_id_of(&goal);
    close_goal!(
        &app,
        &staff_token,
        id,
        &serde_json::json!({ "outcome": "achieved" }),
        StatusCode::OK
    );

    // Staff may close but never reopen.
    let res = request!(
        &app,
        Method::POST,
        format!("/api/goals/{id}/reopen"),
        Some(&staff_token),
        Some(&serde_json::json!({ "reason": "premature" }))
    );
    assert_eq!(res.status(), StatusCode::FORBIDDEN);

    let reopened = reopen_goal!(
        &app,
        &admin_token,
        id,
        &serde_json::json!({ "reason": "premature" }),
        StatusCode::OK
    );
    assert!(reopened["closure"].is_null());

    // The lock lifts: an ordinary write succeeds again.
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{id}"),
        Some(&staff_token),
        Some(&serde_json::json!({ "title": "Reopened and editable" }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json_of(res).await["title"], "Reopened and editable");

    delete_goal(&pool, id).await;
}

#[actix_web::test]
async fn reopening_needs_a_reason_and_a_closed_goal() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, admin_token) = admin(&pool).await;

    let goal = create_numeric_goal!(&app, &admin_token, "Never closed");
    let id = goal_id_of(&goal);

    let res = reopen_goal!(
        &app,
        &admin_token,
        id,
        &serde_json::json!({ "reason": "nothing to reopen" }),
        StatusCode::CONFLICT
    );
    assert_eq!(res["error"]["code"], "goal_not_closed");
    assert_eq!(res["error"]["message"], GOAL_NOT_CLOSED_MESSAGE);

    for reason in ["", "   ", &"r".repeat(1001)] {
        let res = reopen_goal!(
            &app,
            &admin_token,
            id,
            &serde_json::json!({ "reason": reason }),
            StatusCode::BAD_REQUEST
        );
        assert_eq!(res["error"]["message"], REOPEN_REASON_MESSAGE);
    }

    delete_goal(&pool, id).await;
}

#[actix_web::test]
async fn history_lists_every_closure_newest_first_with_the_reopen_stamp() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, token) = staff(&pool).await;
    let (admin_user, admin_token) = admin(&pool).await;

    let goal = create_numeric_goal!(&app, &token, "Twice closed");
    let id = goal_id_of(&goal);
    close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "not_achieved", "note": "first" }),
        StatusCode::OK
    );
    reopen_goal!(
        &app,
        &admin_token,
        id,
        &serde_json::json!({ "reason": "one more try" }),
        StatusCode::OK
    );
    close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "achieved", "note": "second" }),
        StatusCode::OK
    );

    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{id}/closures"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    let history = json_of(res).await;
    let history = history.as_array().expect("a plain array");
    assert_eq!(history.len(), 2);
    // Newest first: the current closure carries no reopen stamp.
    assert_eq!(history[0]["note"], "second");
    assert_eq!(history[0]["outcome"], "achieved");
    assert!(history[0]["reopen"].is_null());
    assert_eq!(history[1]["note"], "first");
    assert_eq!(history[1]["outcome"], "not_achieved");
    assert_eq!(history[1]["reopen"]["reason"], "one more try");
    assert_eq!(
        history[1]["reopen"]["reopened_by"]["id"],
        admin_user.id.0.to_string()
    );

    // An unknown goal's history is a 404.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}/closures", Uuid::new_v4()),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // Re-closing after reopen is allowed and the new closure is current.
    delete_goal(&pool, id).await;
    delete_user(&pool, admin_user.id);
}

#[actix_web::test]
async fn deleting_the_closer_nulls_closed_by() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (closer, token) = staff(&pool).await;
    let (viewer, viewer_token) = staff(&pool).await;

    let goal = create_numeric_goal!(&app, &token, "Orphaned closure");
    let id = goal_id_of(&goal);
    close_goal!(
        &app,
        &token,
        id,
        &serde_json::json!({ "outcome": "achieved" }),
        StatusCode::OK
    );
    // The closer is deleted: closed_by falls to null (ON DELETE SET NULL).
    delete_user(&pool, closer.id);

    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{id}/closures"),
        Some(&viewer_token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    let history = json_of(res).await;
    assert!(history[0]["closed_by"].is_null());

    delete_goal(&pool, id).await;
    delete_user(&pool, viewer.id);
}

#[actix_web::test]
async fn the_outcome_filter_matches_the_current_closure() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_, token) = staff(&pool).await;
    let prefix = unique_email("outcome");

    let open = goal_id_of(&create_numeric_goal!(
        &app,
        &token,
        &format!("{prefix} open")
    ));
    let achieved = goal_id_of(&create_numeric_goal!(
        &app,
        &token,
        &format!("{prefix} achieved")
    ));
    let missed = goal_id_of(&create_numeric_goal!(
        &app,
        &token,
        &format!("{prefix} missed")
    ));
    close_goal!(
        &app,
        &token,
        achieved,
        &serde_json::json!({ "outcome": "achieved" }),
        StatusCode::OK
    );
    close_goal!(
        &app,
        &token,
        missed,
        &serde_json::json!({ "outcome": "not_achieved" }),
        StatusCode::OK
    );

    // List goals whose title contains `search`, narrowed by `params` (which
    // starts with `&`), and answer the row ids in server order.
    let listed = |search: &str, params: &str| {
        let app = &app;
        let token = &token;
        // Owned here so the returned future borrows nothing short-lived.
        let q = search.replace(' ', "%20");
        let params = params.to_string();
        async move {
            let res = request!(
                app,
                Method::GET,
                format!("/api/goals?q={q}{params}&limit=200"),
                Some(token),
                None::<&serde_json::Value>
            );
            assert_eq!(res.status(), StatusCode::OK, "params: {params}");
            let json = json_of(res).await;
            json["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|item| item["id"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        }
    };
    let open_id = open.to_string();
    let achieved_id = achieved.to_string();
    let missed_id = missed.to_string();

    // Each selection answers exactly its own goals (q narrows to this test).
    assert_eq!(
        listed(&prefix, "&outcome=open").await,
        std::slice::from_ref(&open_id)
    );
    assert_eq!(
        listed(&prefix, "&outcome=achieved").await,
        std::slice::from_ref(&achieved_id)
    );
    assert_eq!(
        listed(&prefix, "&outcome=not_achieved").await,
        std::slice::from_ref(&missed_id)
    );
    // Selections OR together, as repeats or comma-separated (compared as
    // sets: the server order is the list order, not this assertion's).
    let as_set =
        |ids: Vec<String>| -> std::collections::HashSet<String> { ids.into_iter().collect() };
    assert_eq!(
        as_set(listed(&prefix, "&outcome=achieved&outcome=not_achieved").await),
        as_set(vec![achieved_id.clone(), missed_id.clone()])
    );
    assert_eq!(
        as_set(listed(&prefix, "&outcome=achieved,not_achieved").await),
        as_set(vec![achieved_id.clone(), missed_id.clone()])
    );
    // All three selections return all three.
    assert_eq!(
        as_set(listed(&prefix, "&outcome=open,achieved,not_achieved").await),
        as_set(vec![
            open_id.clone(),
            achieved_id.clone(),
            missed_id.clone()
        ])
    );
    // Combined with the other filters it still narrows, not widens.
    assert_eq!(
        listed(
            &format!("{prefix} achieved"),
            "&outcome=achieved&status=on_track"
        )
        .await,
        [achieved_id]
    );

    // An unknown outcome is a 400 naming the parameter.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals?outcome=half_open"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let json = json_of(res).await;
    assert_eq!(json["error"]["code"], "invalid_query");
    assert!(
        json["error"]["message"]
            .as_str()
            .unwrap()
            .contains("outcome"),
        "the message names the parameter: {json}"
    );

    for id in [open, achieved, missed] {
        delete_goal(&pool, id).await;
    }
}

#[actix_web::test]
async fn a_page_reads_closures_and_people_with_one_call_each() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let closure_calls = Arc::new(AtomicUsize::new(0));
    let user_calls = Arc::new(AtomicUsize::new(0));
    let app = test_app!(&url, closure_calls.clone(), user_calls.clone());
    let (_, token) = staff(&pool).await;
    let prefix = unique_email("batching");

    let first = create_numeric_goal!(&app, &token, &format!("{prefix} one"));
    let second = goal_id_of(&create_numeric_goal!(
        &app,
        &token,
        &format!("{prefix} two")
    ));
    close_goal!(
        &app,
        &token,
        goal_id_of(&first),
        &serde_json::json!({ "outcome": "achieved" }),
        StatusCode::OK
    );
    closure_calls.store(0, Ordering::SeqCst);
    user_calls.store(0, Ordering::SeqCst);

    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals?q={prefix}&limit=200"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json_of(res).await["total"], 2);
    // One current_for_goals and one summaries_by_ids served the whole page.
    assert_eq!(closure_calls.load(Ordering::SeqCst), 1);
    assert_eq!(user_calls.load(Ordering::SeqCst), 1);

    // An empty page touches neither store.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals?q={prefix}-absent&limit=200"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json_of(res).await["total"], 0);
    // The service itself skips the empty batch — still one call each total.
    assert_eq!(closure_calls.load(Ordering::SeqCst), 1);
    assert_eq!(user_calls.load(Ordering::SeqCst), 1);

    for id in [goal_id_of(&first), second] {
        delete_goal(&pool, id).await;
    }
}
