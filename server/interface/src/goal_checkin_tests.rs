//! Handler tests for measured goals and goal check-ins (roadmap 3.18, D24),
//! against a real Postgres: goals are created with a required measure (start
//! today and cadence `none` by default), the ordinary update never touches
//! the measure settings but rejects a target before the stored start,
//! `PUT /api/goals/{id}/measure` rewrites the three settings (refusing the
//! numeric-to-yes/no switch once check-ins exist), and the dated check-ins
//! read, page (newest first) and edit through `/api/goals/{id}/checkins`.
//! Every goal response — on all nine surfaces — carries `measure`,
//! `start_date`, `checkin_cadence`, `latest_checkin` and `measured_percent`,
//! with exactly one latest-check-in lookup per response or page.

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
use application::pagination::{Page, PageRequest};
use application::ports::{
    GoalCheckinRepository, GoalMilestoneRepository, GoalRepository, MilestoneRepository,
    NoopStatusSnapshotTrigger, RepositoryError, SessionRepository, SystemClock, TaskRepository,
    UserRepository,
};
use application::status_computation::{StatusComputationService, StatusRecomputation};
use application::status_override::StatusOverrideService;
use chrono::{Duration, NaiveDate, Utc};
use diesel::prelude::*;
use domain::{
    CheckinCadence, Goal, GoalCheckin, GoalCheckinId, GoalId, GoalMeasure, GoalMilestone,
    Milestone, MilestoneId, Role, Status, User, UserId,
};
use infrastructure::Sha256SessionTokens;
use infrastructure::db::PgPool;
use infrastructure::repositories::PostgresGoalClosureRepository;
use infrastructure::repositories::{
    PostgresGoalCheckinRepository, PostgresGoalMilestoneRepository, PostgresGoalRepository,
    PostgresMilestoneRepository, PostgresSessionRepository, PostgresTaskRepository,
    PostgresUserRepository,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use uuid::Uuid;

use crate::auth::{COOKIE_NAME, CookieSettings};
use crate::error::{
    FUTURE_MEASURED_ON_MESSAGE, MEASURE_HAS_CHECKINS_MESSAGE, MEASURE_NOT_NUMERIC_MESSAGE,
    START_AFTER_TARGET_MESSAGE,
};
use crate::routes;

/// The `DATABASE_URL` the tests run against, or `None` to skip.
fn database_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL")
        .ok()
        .filter(|url| !url.is_empty());
    // In CI these tests must run: a green build that skipped them proves nothing.
    if url.is_none() && std::env::var_os("CI").is_some() {
        panic!("DATABASE_URL is not set; refusing to skip goal-check-in tests in CI");
    }
    url
}

/// A one-connection pool (mirrors the other handler test modules: the default
/// pool size times the parallel test pools would exceed local Postgres's
/// `max_connections`). Pending migrations are applied once per process first.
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

/// Wraps the Postgres check-in repository to count `latest_for_goals` calls,
/// so a test can pin exactly one per response or page and none for an empty
/// one (D24). Every other method delegates untouched.
struct CountingGoalCheckinRepository {
    inner: PostgresGoalCheckinRepository,
    latest_calls: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl GoalCheckinRepository for CountingGoalCheckinRepository {
    async fn create(&self, checkin: GoalCheckin) -> Result<GoalCheckin, RepositoryError> {
        self.inner.create(checkin).await
    }

    async fn find_by_id(&self, id: GoalCheckinId) -> Result<Option<GoalCheckin>, RepositoryError> {
        self.inner.find_by_id(id).await
    }

    async fn list_page_for_goal(
        &self,
        goal_id: GoalId,
        page: &PageRequest,
    ) -> Result<Page<GoalCheckin>, RepositoryError> {
        self.inner.list_page_for_goal(goal_id, page).await
    }

    async fn latest_for_goals(
        &self,
        goal_ids: &[GoalId],
    ) -> Result<HashMap<GoalId, GoalCheckin>, RepositoryError> {
        self.latest_calls.fetch_add(1, Ordering::SeqCst);
        self.inner.latest_for_goals(goal_ids).await
    }

    async fn update(
        &self,
        id: GoalCheckinId,
        value: f64,
        measured_on: NaiveDate,
        note: Option<String>,
    ) -> Result<GoalCheckin, RepositoryError> {
        self.inner.update(id, value, measured_on, note).await
    }

    async fn delete(&self, id: GoalCheckinId) -> Result<(), RepositoryError> {
        self.inner.delete(id).await
    }
}

/// Build the app with the real route table and every `web::Data` the goal,
/// measure and check-in handlers can need, mirroring `main.rs` (a missing one
/// is a 500 that would mask a 401/403). The check-in repository counts its
/// `latest_for_goals` calls; the plain form takes a throwaway counter. A
/// macro because `init_service`'s service type is opaque.
macro_rules! test_app {
    ($url:expr) => {{ test_app!($url, Arc::new(AtomicUsize::new(0))) }};
    ($url:expr, $latest_calls:expr) => {{
        let pool = test_pool($url);
        let sessions: Arc<dyn SessionRepository> =
            Arc::new(PostgresSessionRepository::new(pool.clone()));
        let users: Arc<dyn UserRepository> = Arc::new(PostgresUserRepository::new(pool.clone()));
        let users_data: web::Data<dyn UserRepository> = users.clone().into();
        let session_service = SessionService::new(
            sessions,
            Arc::new(Sha256SessionTokens),
            SessionService::DEFAULT_SESSION_TTL,
        );
        // The mutation services recompute statuses best-effort after each
        // write, so they share the real computation service over the shared
        // pool (mirrors `main.rs`).
        let computation: Arc<dyn StatusRecomputation> = Arc::new(StatusComputationService::new(
            Arc::new(PostgresGoalRepository::new(pool.clone())),
            Arc::new(PostgresMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresTaskRepository::new(pool.clone())),
            Arc::new(PostgresGoalClosureRepository::new(pool.clone())),
            Arc::new(SystemClock),
        ));
        // The goal responses read task counts and goal links through the
        // ports, so trait-object registrations sit beside the concrete ones.
        let task_counts: Arc<dyn TaskRepository> =
            Arc::new(PostgresTaskRepository::new(pool.clone()));
        let goal_links: Arc<dyn GoalMilestoneRepository> =
            Arc::new(PostgresGoalMilestoneRepository::new(pool.clone()));
        let checkins: Arc<dyn GoalCheckinRepository> = Arc::new(CountingGoalCheckinRepository {
            inner: PostgresGoalCheckinRepository::new(pool.clone()),
            latest_calls: $latest_calls,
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
                // Measured goals (roadmap 3.18, D24), wired like `main.rs`:
                // the measure writer and the check-in service (which takes
                // the noop trigger and the recompute but never calls them).
                .app_data(web::Data::new(GoalMeasureService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresGoalCheckinRepository::new(pool.clone())),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                )))
                .app_data(web::Data::new(GoalCheckinService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    checkins,
                    Arc::new(SystemClock),
                    Arc::new(NoopStatusSnapshotTrigger),
                    computation.clone(),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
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
                    computation.clone(),
                    Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                        pool.clone(),
                    )))),
                )))
                // Goal close-out (roadmap 3.19, D24): every goal response
                // reads the current closure through this service.
                .app_data(web::Data::new(GoalClosureService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresGoalClosureRepository::new(pool.clone())),
                    Arc::new(PostgresGoalCheckinRepository::new(pool.clone())),
                    Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
                    Arc::new(PostgresTaskRepository::new(pool.clone())),
                    computation.clone(),
                    Arc::new(SystemClock),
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
        display_name: "Check-in test user".into(),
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
    let user = create_user(pool, unique_email("checkin-staff"), Role::Staff).await;
    let token = issue_token(pool, user.id).await;
    (user, token)
}

fn delete_user(pool: &PgPool, user_id: UserId) {
    let mut conn = pool.get().expect("pool connection");
    diesel::delete(infrastructure::schema::users::table.find(user_id.0))
        .execute(&mut conn)
        .expect("delete user");
}

fn deactivate_user(pool: &PgPool, user_id: UserId) {
    let mut conn = pool.get().expect("pool connection");
    diesel::update(infrastructure::schema::users::table.find(user_id.0))
        .set(infrastructure::schema::users::deactivated_at.eq(Some(Utc::now())))
        .execute(&mut conn)
        .expect("deactivate user");
}

fn day(day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 1, day).expect("valid date")
}

/// A stored goal with the given measure and no check-ins yet.
async fn store_goal(pool: &PgPool, measure: GoalMeasure) -> Goal {
    let now = Utc::now();
    PostgresGoalRepository::new(pool.clone())
        .create(Goal {
            id: GoalId::new(),
            title: "Measured goal".into(),
            description: None,
            status: Status::OnTrack,
            status_override: None,
            target_date: None,
            owner_id: None,
            measure,
            start_date: day(1),
            checkin_cadence: CheckinCadence::None,
            created_at: now,
            updated_at: now,
        })
        .await
        .expect("create goal")
}

fn numeric(unit: &str, start_value: f64, target_value: f64) -> GoalMeasure {
    GoalMeasure::numeric(unit, start_value, target_value).expect("valid measure")
}

/// Create a goal over HTTP, assert the 201, and answer its JSON. A macro
/// because `init_service`'s service type is opaque (same reason as
/// `test_app!`); await the expansion.
macro_rules! create_goal {
    ($app:expr, $token:expr, $body:expr $(,)?) => {
        async {
            let res = request!($app, Method::POST, "/api/goals", Some($token), Some($body));
            assert_eq!(res.status(), StatusCode::CREATED, "body: {}", $body);
            json_of(res).await
        }
    };
}

/// Read one goal over HTTP, asserting the 200. Await the expansion.
macro_rules! get_goal {
    ($app:expr, $token:expr, $id:expr $(,)?) => {
        async {
            let res = request!(
                $app,
                Method::GET,
                format!("/api/goals/{}", $id),
                Some($token),
                None::<&serde_json::Value>
            );
            assert_eq!(res.status(), StatusCode::OK);
            json_of(res).await
        }
    };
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

/// POST a check-in to a goal and answer its status and JSON. Await the
/// expansion.
macro_rules! create_checkin {
    ($app:expr, $token:expr, $goal:expr, $body:expr $(,)?) => {
        async {
            let res = request!(
                $app,
                Method::POST,
                format!("/api/goals/{}/checkins", $goal),
                Some($token),
                Some($body)
            );
            let status = res.status();
            (status, json_of(res).await)
        }
    };
}

#[actix_web::test]
async fn creating_a_goal_reports_its_measure_and_the_default_start_and_cadence() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (_user, token) = staff(&pool).await;

    let json = create_goal!(
        &app,
        &token,
        &serde_json::json!({
            "title": "Read more",
            "target_date": "2026-12-31",
            "measure": { "kind": "numeric", "unit": "books", "start_value": 0, "target_value": 100 }
        }),
    )
    .await;
    assert_eq!(json["measure"]["kind"], "numeric");
    assert_eq!(json["measure"]["unit"], "books");
    assert_eq!(json["measure"]["start_value"], 0.0);
    assert_eq!(json["measure"]["target_value"], 100.0);
    assert_eq!(json["measure"]["direction"], "up");
    // The measuring defaults (D24): no start date means today, no cadence
    // means none, and with no check-ins the measured figures are null.
    assert_eq!(
        json["start_date"].as_str().unwrap(),
        Utc::now().date_naive().to_string()
    );
    assert_eq!(json["checkin_cadence"], "none");
    assert!(json["latest_checkin"].is_null());
    assert!(json["measured_percent"].is_null());
    delete_goal(&pool, goal_id_of(&json)).await;

    // A target below the start reads as a downward measure.
    let json = create_goal!(
        &app,
        &token,
        &serde_json::json!({
            "title": "Waste less",
            "measure": { "kind": "numeric", "unit": "kg", "start_value": 100, "target_value": 10 }
        }),
    )
    .await;
    assert_eq!(json["measure"]["direction"], "down");
    delete_goal(&pool, goal_id_of(&json)).await;

    delete_user(&pool, _user.id);
}

#[actix_web::test]
async fn creating_a_goal_with_explicit_start_date_and_cadence() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;

    let json = create_goal!(
        &app,
        &token,
        &serde_json::json!({
            "title": "Yes no with settings",
            "measure": { "kind": "yes_no" },
            "start_date": "2026-01-01",
            "checkin_cadence": "weekly"
        }),
    )
    .await;
    assert_eq!(json["measure"]["kind"], "yes_no");
    assert_eq!(json["start_date"], "2026-01-01");
    assert_eq!(json["checkin_cadence"], "weekly");
    delete_goal(&pool, goal_id_of(&json)).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_missing_or_invalid_measure_is_a_bad_request() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;

    // The measure is required (D24): its absence fails JSON parsing with a
    // 400 naming the field.
    let res = request!(
        &app,
        Method::POST,
        "/api/goals",
        Some(&token),
        Some(&serde_json::json!({ "title": "No measure" }))
    );
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let json = json_of(res).await;
    assert!(
        json["error"]["message"]
            .as_str()
            .unwrap()
            .contains("measure"),
        "the message names the missing field: {json}"
    );

    // Invalid numeric measures pass through the domain constructor (400s):
    // a blank unit and a start equal to the target.
    for bad in [
        serde_json::json!({ "kind": "numeric", "unit": "  ", "start_value": 0, "target_value": 10 }),
        serde_json::json!({ "kind": "numeric", "unit": "books", "start_value": 10, "target_value": 10 }),
        serde_json::json!({ "kind": "maybe" }),
    ] {
        let res = request!(
            &app,
            Method::POST,
            "/api/goals",
            Some(&token),
            Some(&serde_json::json!({ "title": "Bad measure", "measure": bad }))
        );
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "measure: {bad}");
    }
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_start_after_the_target_is_a_bad_request_with_the_plain_message() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;

    // An explicit start after the target...
    let res = request!(
        &app,
        Method::POST,
        "/api/goals",
        Some(&token),
        Some(&serde_json::json!({
            "title": "Backwards dates",
            "target_date": "2026-01-01",
            "measure": { "kind": "yes_no" },
            "start_date": "2026-02-01"
        }))
    );
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_of(res).await["error"]["message"].as_str().unwrap(),
        START_AFTER_TARGET_MESSAGE
    );

    // ...and a target already past the default start (today) both answer the
    // same plain-language message.
    let yesterday = (Utc::now() - Duration::days(1)).date_naive().to_string();
    let res = request!(
        &app,
        Method::POST,
        "/api/goals",
        Some(&token),
        Some(&serde_json::json!({
            "title": "Past target",
            "target_date": yesterday,
            "measure": { "kind": "yes_no" }
        }))
    );
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_of(res).await["error"]["message"].as_str().unwrap(),
        START_AFTER_TARGET_MESSAGE
    );
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn an_ordinary_update_never_touches_the_measure_settings() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;

    let goal = create_goal!(
        &app,
        &token,
        &serde_json::json!({
            "title": "Settings holder",
            "target_date": "2026-12-31",
            "measure": { "kind": "numeric", "unit": "books", "start_value": 0, "target_value": 100 },
            "start_date": "2026-01-01",
            "checkin_cadence": "monthly"
        }),
    )
    .await;
    let id = goal_id_of(&goal);

    let renamed = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{id}"),
        Some(&token),
        Some(&serde_json::json!({ "title": "Renamed" }))
    );
    assert_eq!(renamed.status(), StatusCode::OK);
    let json = json_of(renamed).await;
    assert_eq!(json["title"], "Renamed");
    // The measure settings survive the ordinary update untouched (D24).
    assert_eq!(json["measure"], goal["measure"]);
    assert_eq!(json["start_date"], "2026-01-01");
    assert_eq!(json["checkin_cadence"], "monthly");

    // A target before the stored start is the same 400 and message as create.
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{id}"),
        Some(&token),
        Some(&serde_json::json!({ "title": "Renamed", "target_date": "2025-12-01" }))
    );
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_of(res).await["error"]["message"].as_str().unwrap(),
        START_AFTER_TARGET_MESSAGE
    );

    delete_goal(&pool, id).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn the_measure_endpoint_rewrites_the_settings_and_bumps_updated_at() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;

    // Created over HTTP with a stored target so the date rule has teeth here.
    let goal = create_goal!(
        &app,
        &token,
        &serde_json::json!({
            "title": "Measured goal",
            "target_date": "2026-12-31",
            "measure": { "kind": "numeric", "unit": "books", "start_value": 0, "target_value": 100 },
            "start_date": "2026-01-01"
        }),
    )
    .await;
    let id = goal_id_of(&goal);
    let before_updated_at = goal["updated_at"].as_str().unwrap().to_string();

    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{id}/measure"),
        Some(&token),
        Some(&serde_json::json!({
            "measure": { "kind": "numeric", "unit": "pages", "start_value": 5, "target_value": 50 },
            "start_date": "2026-02-01",
            "checkin_cadence": "fortnightly"
        }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    let json = json_of(res).await;
    assert_eq!(json["measure"]["kind"], "numeric");
    assert_eq!(json["measure"]["unit"], "pages");
    assert_eq!(json["measure"]["start_value"], 5.0);
    assert_eq!(json["measure"]["target_value"], 50.0);
    assert_eq!(json["start_date"], "2026-02-01");
    assert_eq!(json["checkin_cadence"], "fortnightly");
    assert!(
        json["updated_at"].as_str().unwrap() > before_updated_at.as_str(),
        "the write bumps updated_at"
    );

    // A start after the stored target is the same plain-language 400 as on
    // create (and the stored start is left alone).
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{id}/measure"),
        Some(&token),
        Some(&serde_json::json!({
            "measure": { "kind": "numeric", "unit": "kg", "start_value": 0, "target_value": 10 },
            "start_date": "2027-01-01",
            "checkin_cadence": "none"
        }))
    );
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        json_of(res).await["error"]["message"].as_str().unwrap(),
        START_AFTER_TARGET_MESSAGE
    );
    assert_eq!(
        get_goal!(&app, &token, id).await["start_date"],
        "2026-02-01"
    );

    // An unknown goal is a 404 naming what is missing.
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}/measure", Uuid::new_v4()),
        Some(&token),
        Some(&serde_json::json!({
            "measure": { "kind": "yes_no" },
            "start_date": "2026-01-01",
            "checkin_cadence": "none"
        }))
    );
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_of(res).await["error"]["code"], "goal_not_found");

    delete_goal(&pool, id).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_goal_with_check_ins_cannot_switch_to_yes_no_but_keeps_editing_its_numbers() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;

    let (status, checkin) = create_checkin!(
        &app,
        &token,
        goal.id.0,
        &serde_json::json!({ "value": 10, "measured_on": "2026-01-05" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // The switch is refused while any check-in exists (D24)...
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}/measure", goal.id.0),
        Some(&token),
        Some(&serde_json::json!({
            "measure": { "kind": "yes_no" },
            "start_date": "2026-01-01",
            "checkin_cadence": "none"
        }))
    );
    assert_eq!(res.status(), StatusCode::CONFLICT);
    let json = json_of(res).await;
    assert_eq!(json["error"]["code"], "measure_has_checkins");
    assert_eq!(
        json["error"]["message"].as_str().unwrap(),
        MEASURE_HAS_CHECKINS_MESSAGE
    );

    // ...but editing the numeric settings around the check-ins is allowed.
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}/measure", goal.id.0),
        Some(&token),
        Some(&serde_json::json!({
            "measure": { "kind": "numeric", "unit": "paper", "start_value": 0, "target_value": 200 },
            "start_date": "2026-01-01",
            "checkin_cadence": "termly"
        }))
    );
    assert_eq!(res.status(), StatusCode::OK);

    // With the check-in gone, the switch succeeds.
    let res = request!(
        &app,
        Method::DELETE,
        format!(
            "/api/goals/{}/checkins/{}",
            goal.id.0,
            checkin["id"].as_str().unwrap()
        ),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::NO_CONTENT);
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}/measure", goal.id.0),
        Some(&token),
        Some(&serde_json::json!({
            "measure": { "kind": "yes_no" },
            "start_date": "2026-01-01",
            "checkin_cadence": "none"
        }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json_of(res).await["measure"]["kind"], "yes_no");

    delete_goal(&pool, goal.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_check_in_records_the_enterer_and_appears_in_the_list() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;

    let (status, json) = create_checkin!(
        &app,
        &token,
        goal.id.0,
        &serde_json::json!({ "value": 40, "measured_on": "2026-01-02", "note": "first count" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(json["goal_id"], goal.id.0.to_string());
    assert_eq!(json["value"], 40.0);
    assert_eq!(json["measured_on"], "2026-01-02");
    assert_eq!(json["note"], "first count");
    // The enterer is a person summary (D17), never the email.
    assert_eq!(json["entered_by"]["id"], user.id.0.to_string());
    assert_eq!(json["entered_by"]["display_name"], "Check-in test user");
    assert_eq!(json["entered_by"]["active"], true);
    assert!(json["entered_by"].get("email").is_none());
    assert_eq!(json["created_at"], json["updated_at"]);
    let checkin_id = json["id"].as_str().unwrap().to_string();

    // It shows up newest first in the goal's list.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}/checkins", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    let json = json_of(res).await;
    assert_eq!(json["total"], 1);
    assert_eq!(json["items"][0]["id"], checkin_id);

    delete_goal(&pool, goal.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn the_list_is_newest_first_and_pages_walk_it_exactly_once() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;

    // Three entries: two share a measured-on date (broken by entry time),
    // one is the newest day.
    let mut ids = Vec::new();
    for (value, measured_on) in [
        (1.0, "2026-01-01"),
        (2.0, "2026-01-01"),
        (3.0, "2026-02-01"),
    ] {
        let (status, json) = create_checkin!(
            &app,
            &token,
            goal.id.0,
            &serde_json::json!({ "value": value, "measured_on": measured_on }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        ids.push(json["id"].as_str().unwrap().to_string());
    }
    // Newest first: the 2026-02-01 entry, then the two same-day entries by
    // entry time (2 before 1).
    let expected = vec![ids[2].clone(), ids[1].clone(), ids[0].clone()];

    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}/checkins", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    let json = json_of(res).await;
    let listed: Vec<String> = json["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["id"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(listed, expected);
    assert_eq!(json["total"], 3);

    // The same order one page at a time, with the total on every page.
    let mut walked = Vec::new();
    for offset in 0..3u32 {
        let res = request!(
            &app,
            Method::GET,
            format!("/api/goals/{}/checkins?limit=1&offset={offset}", goal.id.0),
            Some(&token),
            None::<&serde_json::Value>
        );
        let json = json_of(res).await;
        assert_eq!(json["total"], 3);
        assert_eq!(json["items"].as_array().unwrap().len(), 1);
        walked.push(json["items"][0]["id"].as_str().unwrap().to_string());
    }
    assert_eq!(walked, expected);

    delete_goal(&pool, goal.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn the_list_total_counts_only_that_goals_check_ins() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal_a = store_goal(&pool, numeric("books", 0.0, 100.0)).await;
    let goal_b = store_goal(&pool, numeric("pens", 0.0, 50.0)).await;

    for goal in [goal_a.id, goal_a.id, goal_b.id] {
        let (status, _) = create_checkin!(
            &app,
            &token,
            goal.0,
            &serde_json::json!({ "value": 1, "measured_on": "2026-01-01" }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}/checkins", goal_a.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(json_of(res).await["total"], 2);

    delete_goal(&pool, goal_a.id.0).await;
    delete_goal(&pool, goal_b.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn the_list_defaults_to_fifty_and_rejects_bad_paging_parameters() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal = store_goal(&pool, GoalMeasure::YesNo).await;

    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}/checkins", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    let json = json_of(res).await;
    assert_eq!(json["limit"], 50);
    assert_eq!(json["offset"], 0);

    // Every malformed paging value is a 400 naming the parameter.
    for (param, expect) in [
        ("limit=abc", "limit"),
        ("limit=0", "limit"),
        ("limit=201", "limit"),
        ("offset=-1", "offset"),
    ] {
        let res = request!(
            &app,
            Method::GET,
            format!("/api/goals/{}/checkins?{param}", goal.id.0),
            Some(&token),
            None::<&serde_json::Value>
        );
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "query: {param}");
        assert!(
            json_of(res).await["error"]["message"]
                .as_str()
                .unwrap()
                .contains(expect),
            "the message names {expect}"
        );
    }

    delete_goal(&pool, goal.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn an_update_bumps_updated_at_only_when_something_changes() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;

    let (_, created) = create_checkin!(
        &app,
        &token,
        goal.id.0,
        &serde_json::json!({ "value": 40, "measured_on": "2026-01-02", "note": "first" }),
    )
    .await;
    let checkin_id = created["id"].as_str().unwrap().to_string();
    let uri = format!("/api/goals/{}/checkins/{checkin_id}", goal.id.0);

    // Re-submitting the stored values writes nothing: read back from the
    // row, updated_at still equals created_at. (The create response echoes
    // the in-memory clock with finer precision than Postgres stores, so the
    // row read back is the honest reference.)
    let res = request!(
        &app,
        Method::PUT,
        &uri,
        Some(&token),
        Some(&serde_json::json!({ "value": 40, "measured_on": "2026-01-02", "note": "first" }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    let json = json_of(res).await;
    assert_eq!(json["updated_at"], json["created_at"]);

    // Any change replaces the entry and bumps updated_at.
    let res = request!(
        &app,
        Method::PUT,
        &uri,
        Some(&token),
        Some(&serde_json::json!({ "value": 41, "measured_on": "2026-01-02", "note": "first" }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    let json = json_of(res).await;
    assert_eq!(json["value"], 41.0);
    assert!(json["updated_at"].as_str().unwrap() > json["created_at"].as_str().unwrap());

    delete_goal(&pool, goal.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_check_in_reachable_only_through_the_wrong_goal_is_not_found() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal_a = store_goal(&pool, numeric("books", 0.0, 100.0)).await;
    let goal_b = store_goal(&pool, numeric("pens", 0.0, 50.0)).await;

    let (_, checkin) = create_checkin!(
        &app,
        &token,
        goal_a.id.0,
        &serde_json::json!({ "value": 5, "measured_on": "2026-01-01" }),
    )
    .await;
    let checkin_id = checkin["id"].as_str().unwrap().to_string();

    // Through goal B's path the entry does not exist (its existence on A is
    // not leaked): both update and delete answer 404.
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}/checkins/{checkin_id}", goal_b.id.0),
        Some(&token),
        Some(&serde_json::json!({ "value": 6, "measured_on": "2026-01-01" }))
    );
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_of(res).await["error"]["code"], "checkin_not_found");

    let res = request!(
        &app,
        Method::DELETE,
        format!("/api/goals/{}/checkins/{checkin_id}", goal_b.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_of(res).await["error"]["code"], "checkin_not_found");

    // Through its own goal it deletes cleanly.
    let res = request!(
        &app,
        Method::DELETE,
        format!("/api/goals/{}/checkins/{checkin_id}", goal_a.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    delete_goal(&pool, goal_a.id.0).await;
    delete_goal(&pool, goal_b.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn check_in_rules_at_the_boundaries() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let numeric_goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;
    let yes_no_goal = store_goal(&pool, GoalMeasure::YesNo).await;

    // A yes/no goal takes no check-ins (D24).
    let (status, json) = create_checkin!(
        &app,
        &token,
        yes_no_goal.id.0,
        &serde_json::json!({ "value": 1, "measured_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(json["error"]["code"], "measure_not_numeric");
    assert_eq!(
        json["error"]["message"].as_str().unwrap(),
        MEASURE_NOT_NUMERIC_MESSAGE
    );

    // A measured-on date in the future is refused with the plain message.
    let tomorrow = (Utc::now() + Duration::days(1)).date_naive().to_string();
    let (status, json) = create_checkin!(
        &app,
        &token,
        numeric_goal.id.0,
        &serde_json::json!({ "value": 1, "measured_on": tomorrow }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(
        json["error"]["message"].as_str().unwrap(),
        FUTURE_MEASURED_ON_MESSAGE
    );

    // A note over 1000 characters is refused; exactly 1000 is accepted.
    let (status, _) = create_checkin!(
        &app,
        &token,
        numeric_goal.id.0,
        &serde_json::json!({ "value": 1, "measured_on": "2026-01-01", "note": "n".repeat(1001) }),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = create_checkin!(
        &app,
        &token,
        numeric_goal.id.0,
        &serde_json::json!({ "value": 1, "measured_on": "2026-01-01", "note": "n".repeat(1000) }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // An unknown goal has no check-ins to take.
    let (status, json) = create_checkin!(
        &app,
        &token,
        Uuid::new_v4(),
        &serde_json::json!({ "value": 1, "measured_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json["error"]["code"], "goal_not_found");

    delete_goal(&pool, numeric_goal.id.0).await;
    delete_goal(&pool, yes_no_goal.id.0).await;
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_deactivated_enterer_still_shows_as_inactive() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (author, author_token) = staff(&pool).await;
    // A second reader: the author's own session stops working once they are
    // deactivated.
    let reader = create_user(&pool, unique_email("checkin-reader"), Role::ReadOnly).await;
    let reader_token = issue_token(&pool, reader.id).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;

    let (status, _) = create_checkin!(
        &app,
        &author_token,
        goal.id.0,
        &serde_json::json!({ "value": 7, "measured_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    deactivate_user(&pool, author.id);
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}/checkins", goal.id.0),
        Some(&reader_token),
        None::<&serde_json::Value>
    );
    let json = json_of(res).await;
    assert_eq!(
        json["items"][0]["entered_by"]["id"],
        author.id.0.to_string()
    );
    assert_eq!(json["items"][0]["entered_by"]["active"], false);

    delete_goal(&pool, goal.id.0).await;
    delete_user(&pool, author.id);
    delete_user(&pool, reader.id);
}

#[actix_web::test]
async fn deleting_the_goal_takes_its_check_ins_with_it() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;
    let (status, _) = create_checkin!(
        &app,
        &token,
        goal.id.0,
        &serde_json::json!({ "value": 1, "measured_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    let res = request!(
        &app,
        Method::DELETE,
        format!("/api/goals/{}", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::NO_CONTENT);

    // The cascade removed the rows, and the goal's absence is a 404.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}/checkins", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    assert_eq!(json_of(res).await["error"]["code"], "goal_not_found");

    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn latest_checkin_and_measured_percent_follow_the_measure() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;

    // An upward measure from 0 to 100: the fraction is the value, clamped.
    let up = store_goal(&pool, numeric("books", 0.0, 100.0)).await;
    let json = get_goal!(&app, &token, up.id.0).await;
    assert!(json["latest_checkin"].is_null());
    assert!(json["measured_percent"].is_null());
    // Each entry is a later day, so it is always the newest.
    for (i, (value, percent)) in [(40.0, 40), (150.0, 100), (-5.0, 0)]
        .into_iter()
        .enumerate()
    {
        let (status, _) = create_checkin!(
            &app,
            &token,
            up.id.0,
            &serde_json::json!({ "value": value, "measured_on": format!("2026-01-0{}", i + 1) }),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
        let json = get_goal!(&app, &token, up.id.0).await;
        assert_eq!(json["latest_checkin"]["value"], value);
        assert_eq!(json["measured_percent"], percent);
    }
    delete_goal(&pool, up.id.0).await;

    // A downward measure from 100 to 10: 55 is halfway.
    let down = store_goal(&pool, numeric("kg", 100.0, 10.0)).await;
    let (status, _) = create_checkin!(
        &app,
        &token,
        down.id.0,
        &serde_json::json!({ "value": 55, "measured_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let json = get_goal!(&app, &token, down.id.0).await;
    assert_eq!(json["measured_percent"], 50);
    delete_goal(&pool, down.id.0).await;

    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn the_measure_fields_appear_on_every_goal_response_surface() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let owner = create_user(&pool, unique_email("checkin-owner"), Role::Staff).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;
    let milestone = PostgresMilestoneRepository::new(pool.clone())
        .create(Milestone {
            id: MilestoneId::new(),
            title: "Check-in milestone".into(),
            description: None,
            status: Status::OnTrack,
            status_override: None,
            target_date: None,
            owner_id: None,
            completed_at: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        })
        .await
        .expect("create milestone");
    PostgresGoalMilestoneRepository::new(pool.clone())
        .link(GoalMilestone {
            goal_id: goal.id,
            milestone_id: milestone.id,
        })
        .await
        .expect("link milestone");
    let (status, checkin) = create_checkin!(
        &app,
        &token,
        goal.id.0,
        &serde_json::json!({ "value": 40, "measured_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let checkin_id = checkin["id"].as_str().unwrap().to_string();

    // All nine goal-response surfaces (plus the measure endpoint): every one
    // carries the same measured fields for the same goal.
    let surfaces: Vec<(Method, String, Option<serde_json::Value>)> = vec![
        (Method::GET, format!("/api/goals/{}", goal.id.0), None),
        (Method::GET, "/api/goals?q=Measured+goal".into(), None),
        (
            Method::PUT,
            format!("/api/goals/{}", goal.id.0),
            Some(serde_json::json!({ "title": "Measured goal" })),
        ),
        (
            Method::PUT,
            format!("/api/goals/{}/status-override", goal.id.0),
            Some(serde_json::json!({ "status": "on_track" })),
        ),
        (
            Method::DELETE,
            format!("/api/goals/{}/status-override", goal.id.0),
            None,
        ),
        (
            Method::PUT,
            format!("/api/goals/{}/owner", goal.id.0),
            Some(serde_json::json!({ "owner_id": owner.id.0.to_string() })),
        ),
        (
            Method::DELETE,
            format!("/api/goals/{}/owner", goal.id.0),
            None,
        ),
        (
            Method::PUT,
            format!("/api/goals/{}/measure", goal.id.0),
            Some(serde_json::json!({
                "measure": { "kind": "numeric", "unit": "books", "start_value": 0, "target_value": 100 },
                "start_date": "2026-01-01",
                "checkin_cadence": "none"
            })),
        ),
        (
            Method::GET,
            format!("/api/milestones/{}/goals", milestone.id.0),
            None,
        ),
    ];
    for (method, uri, body) in surfaces {
        let res = request!(&app, method, uri, Some(&token), body.as_ref());
        assert_eq!(res.status(), StatusCode::OK, "{method} {uri}");
        let json = json_of(res).await;
        // The list and the milestone-goals list wrap their item (parallel
        // tests may match the search too, so pick ours by id); the rest
        // answer the goal directly.
        let goal_json = match json.get("items") {
            Some(items) => items
                .as_array()
                .unwrap()
                .iter()
                .find(|item| item["id"] == goal.id.0.to_string())
                .unwrap_or_else(|| panic!("our goal missing from {method} {uri}: {json}")),
            None => &json,
        };
        assert_eq!(goal_json["id"], goal.id.0.to_string(), "{method} {uri}");
        assert_eq!(goal_json["measure"]["kind"], "numeric", "{method} {uri}");
        assert_eq!(goal_json["start_date"], "2026-01-01", "{method} {uri}");
        assert_eq!(goal_json["checkin_cadence"], "none", "{method} {uri}");
        assert_eq!(
            goal_json["latest_checkin"]["id"].as_str().unwrap(),
            checkin_id,
            "{method} {uri}"
        );
        assert_eq!(goal_json["measured_percent"], 40, "{method} {uri}");
    }

    delete_goal(&pool, goal.id.0).await;
    PostgresMilestoneRepository::new(pool.clone())
        .delete(milestone.id)
        .await
        .expect("cleanup milestone");
    delete_user(&pool, user.id);
    delete_user(&pool, owner.id);
}

#[actix_web::test]
async fn a_response_or_page_makes_exactly_one_latest_checkin_lookup() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let counter = Arc::new(AtomicUsize::new(0));
    let pool = test_pool(&url);
    let app = test_app!(&url, counter.clone());
    let (user, token) = staff(&pool).await;
    let goal = store_goal(&pool, numeric("books", 0.0, 100.0)).await;
    let (status, _) = create_checkin!(
        &app,
        &token,
        goal.id.0,
        &serde_json::json!({ "value": 1, "measured_on": "2026-01-01" }),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    counter.store(0, Ordering::SeqCst);

    // A non-empty list page resolves every latest check-in in one call.
    let res = request!(
        &app,
        Method::GET,
        "/api/goals?limit=200",
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!json_of(res).await["items"].as_array().unwrap().is_empty());
    assert_eq!(counter.load(Ordering::SeqCst), 1, "one lookup per page");

    // An empty page makes no lookup at all.
    let res = request!(
        &app,
        Method::GET,
        "/api/goals?q=zzz-no-goal-matches-this",
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(json_of(res).await["items"].as_array().unwrap().len(), 0);
    assert_eq!(
        counter.load(Ordering::SeqCst),
        1,
        "no lookup for an empty page"
    );

    // A single-goal response also resolves its latest in exactly one call.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(counter.load(Ordering::SeqCst), 2, "one lookup per response");

    delete_goal(&pool, goal.id.0).await;
    delete_user(&pool, user.id);
}
