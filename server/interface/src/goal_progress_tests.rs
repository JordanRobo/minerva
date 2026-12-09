//! Read-time goal progress aggregates (roadmap 3.17, D23), against a real
//! Postgres: a goal's `milestone_count`, summed `task_counts {total, done}`
//! and `percent_complete` are reported identically on every goal endpoint —
//! GET, the list, create, update, the status-override set/clear and the owner
//! set/clear, and a milestone's linked-goals list. A milestone shared by two
//! goals counts in full under each; linking/unlinking a milestone and moving a
//! task to Done move the numbers on the next read. Also a direct repository
//! test of [`GoalMilestoneRepository::milestone_ids_for_goals`].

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
use application::goal_milestone_links::GoalMilestoneLinkService;
use application::goal_service::GoalService;
use application::milestone_list::MilestoneListService;
use application::milestone_service::MilestoneService;
use application::ports::{
    GoalMilestoneRepository, GoalRepository, MilestoneRepository, NoopStatusSnapshotTrigger,
    SessionRepository, SystemClock, TaskRepository, UserRepository,
};
use application::status_computation::{StatusComputationService, StatusRecomputation};
use application::status_override::StatusOverrideService;
use chrono::Utc;
use diesel::prelude::*;
use domain::{
    CheckinCadence, Goal, GoalId, GoalMeasure, GoalMilestone, Milestone, MilestoneId, Role, Status,
    Task, TaskId, TaskStatus, User, UserId,
};
use infrastructure::Sha256SessionTokens;
use infrastructure::db::PgPool;
use infrastructure::repositories::PostgresGoalClosureRepository;
use infrastructure::repositories::{
    PostgresGoalCheckinRepository, PostgresGoalMilestoneRepository, PostgresGoalRepository,
    PostgresMilestoneRepository, PostgresSessionRepository, PostgresTaskRepository,
    PostgresUserRepository,
};
use std::collections::HashSet;
use std::sync::Arc;
use uuid::Uuid;

use crate::auth::{COOKIE_NAME, CookieSettings};
use crate::routes;

/// The `DATABASE_URL` the tests run against, or `None` to skip.
fn database_url() -> Option<String> {
    let url = std::env::var("DATABASE_URL")
        .ok()
        .filter(|url| !url.is_empty());
    // In CI these tests must run: a green build that skipped them proves nothing.
    if url.is_none() && std::env::var_os("CI").is_some() {
        panic!("DATABASE_URL is not set; refusing to skip goal-progress tests in CI");
    }
    url
}

/// A one-connection pool (mirrors the other handler test modules). Pending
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

/// Build the app with the real route table and every `web::Data` the goal
/// handlers (plus the link routes that put the milestones in place) can need,
/// including the two read-time progress ports. A macro because `init_service`'s
/// service type is opaque.
macro_rules! test_app {
    ($url:expr) => {{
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
        let computation: Arc<dyn StatusRecomputation> = Arc::new(StatusComputationService::new(
            Arc::new(PostgresGoalRepository::new(pool.clone())),
            Arc::new(PostgresMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresTaskRepository::new(pool.clone())),
            Arc::new(PostgresGoalClosureRepository::new(pool.clone())),
            Arc::new(SystemClock),
        ));
        let overrides = StatusOverrideService::new(
            Arc::new(PostgresGoalRepository::new(pool.clone())),
            Arc::new(PostgresMilestoneRepository::new(pool.clone())),
            Arc::new(NoopStatusSnapshotTrigger),
            computation.clone(),
            Arc::new(GoalLock::new(Arc::new(PostgresGoalClosureRepository::new(
                pool.clone(),
            )))),
        );
        // The read-time progress rollups go through these two ports
        // (roadmap 3.17, D23), like in `main.rs`.
        let task_counts: Arc<dyn TaskRepository> =
            Arc::new(PostgresTaskRepository::new(pool.clone()));
        let goal_links: Arc<dyn GoalMilestoneRepository> =
            Arc::new(PostgresGoalMilestoneRepository::new(pool.clone()));
        init_service(
            App::new()
                .app_data(web::Data::new(PostgresGoalRepository::new(pool.clone())))
                .app_data(web::Data::new(PostgresMilestoneRepository::new(
                    pool.clone(),
                )))
                .app_data(web::Data::from(task_counts))
                .app_data(web::Data::from(goal_links))
                .app_data(users_data)
                .app_data(web::Data::new(session_service))
                .app_data(web::Data::new(overrides))
                .app_data(web::Data::new(GoalListService::new(Arc::new(
                    PostgresGoalRepository::new(pool.clone()),
                ))))
                .app_data(web::Data::new(MilestoneListService::new(Arc::new(
                    PostgresMilestoneRepository::new(pool.clone()),
                ))))
                .app_data(web::Data::new(GoalMilestoneLinkService::new(
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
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
                // Measured goals (roadmap 3.18, D24): goal responses carry
                // the latest check-in; the service's trigger and recompute
                // are never called by these handlers.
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
                .app_data(web::Data::new(MilestoneService::new(
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
                    computation.clone(),
                )))
                .app_data(web::Data::new(AssignmentService::new(
                    Arc::new(PostgresTaskRepository::new(pool.clone())),
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    users,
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
/// none), `body` a JSON body for POST/PUT/PATCH.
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

/// Link a goal to a milestone through the API (204 either way).
macro_rules! link {
    ($app:expr, $token:expr, $goal_id:expr, $milestone_id:expr) => {{
        let res = request!(
            $app,
            Method::PUT,
            format!("/api/goals/{}/milestones/{}", $goal_id.0, $milestone_id.0),
            Some($token),
            None::<&serde_json::Value>
        );
        assert_eq!(res.status(), StatusCode::NO_CONTENT);
    }};
}

/// Read a goal's progress aggregates through `GET /api/goals/{id}`.
macro_rules! read_progress {
    ($app:expr, $token:expr, $goal_id:expr) => {{
        let got = request!(
            $app,
            Method::GET,
            format!("/api/goals/{}", $goal_id.0),
            Some($token),
            None::<&serde_json::Value>
        );
        progress_of(&json_of(got).await)
    }};
}

/// The parsed JSON body of a response.
async fn json_of(res: ServiceResponse) -> serde_json::Value {
    serde_json::from_slice(&read_body(res).await).expect("a JSON body")
}

/// The progress aggregates of a goal JSON as a tuple:
/// `(milestone_count, task_counts.total, task_counts.done, percent_complete)`.
fn progress_of(json: &serde_json::Value) -> (u64, u64, u64, u64) {
    (
        json["milestone_count"].as_u64().expect("milestone_count"),
        json["task_counts"]["total"].as_u64().expect("task total"),
        json["task_counts"]["done"].as_u64().expect("task done"),
        json["percent_complete"].as_u64().expect("percent_complete"),
    )
}

fn unique_email(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", Uuid::new_v4())
}

/// A user created directly in the database.
async fn create_user(pool: &PgPool, email: String, role: Role) -> User {
    let users = PostgresUserRepository::new(pool.clone());
    let now = Utc::now();
    let user = User {
        id: UserId::new(),
        email,
        password_hash: None,
        display_name: "Progress test user".into(),
        role,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user).await.expect("create user")
}

/// Delete a user row directly; its sessions cascade-delete with it.
fn delete_user(pool: &PgPool, user_id: UserId) {
    let mut conn = pool.get().expect("pool connection");
    diesel::delete(infrastructure::schema::users::table.find(user_id.0))
        .execute(&mut conn)
        .expect("delete user");
}

/// A live session token for `user_id`, issued like any sign-in would be.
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

fn test_goal() -> Goal {
    let now = Utc::now();
    Goal {
        id: GoalId::new(),
        title: "Progress test goal".into(),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        measure: GoalMeasure::YesNo,
        start_date: now.date_naive(),
        checkin_cadence: CheckinCadence::None,
        created_at: now,
        updated_at: now,
    }
}

fn test_milestone() -> Milestone {
    let now = Utc::now();
    Milestone {
        id: MilestoneId::new(),
        title: "Progress test milestone".into(),
        description: None,
        status: Status::OnTrack,
        status_override: None,
        target_date: None,
        owner_id: None,
        completed_at: None,
        created_at: now,
        updated_at: now,
    }
}

fn test_task(milestone_id: MilestoneId, status: TaskStatus) -> Task {
    let now = Utc::now();
    Task {
        id: TaskId::new(),
        milestone_id: Some(milestone_id),
        title: "Progress task".into(),
        description: None,
        status,
        target_date: None,
        assignee_id: None,
        created_at: now,
        updated_at: now,
    }
}

async fn staff(pool: &PgPool) -> (User, String) {
    let user = create_user(pool, unique_email("progress"), Role::Staff).await;
    let token = issue_token(pool, user.id).await;
    (user, token)
}

#[actix_web::test]
async fn a_goal_with_no_links_reports_zeros() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;

    let created = request!(
        &app,
        Method::POST,
        "/api/goals",
        Some(&token),
        Some(&serde_json::json!({
            "title": "Unlinked goal",
            "measure": { "kind": "yes_no" }
        }))
    );
    assert_eq!(created.status(), StatusCode::CREATED);
    let created = json_of(created).await;
    assert_eq!(progress_of(&created), (0, 0, 0, 0));
    let goal_id = created["id"].as_str().expect("an id").to_string();

    // GET and the list agree with create on the zeros.
    let got = request!(
        &app,
        Method::GET,
        format!("/api/goals/{goal_id}"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(progress_of(&json_of(got).await), (0, 0, 0, 0));

    let list = request!(
        &app,
        Method::GET,
        format!("/api/goals?q={}", urlencode("Unlinked goal")),
        Some(&token),
        None::<&serde_json::Value>
    );
    let list = json_of(list).await;
    let row = find_goal(&list, &goal_id);
    assert_eq!(progress_of(row), (0, 0, 0, 0));

    delete_goal_row(&pool, &goal_id);
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn the_aggregates_sum_across_linked_milestones() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool.clone());

    let goal = goals.create(test_goal()).await.expect("create goal");
    // Milestone A: 3 tasks, 1 done. Milestone B: 2 tasks, 2 done.
    let a = milestones
        .create(test_milestone())
        .await
        .expect("milestone a");
    let b = milestones
        .create(test_milestone())
        .await
        .expect("milestone b");
    tasks
        .create(test_task(a.id, TaskStatus::Done))
        .await
        .expect("task");
    tasks
        .create(test_task(a.id, TaskStatus::InProgress))
        .await
        .expect("task");
    tasks
        .create(test_task(a.id, TaskStatus::Backlog))
        .await
        .expect("task");
    tasks
        .create(test_task(b.id, TaskStatus::Done))
        .await
        .expect("task");
    tasks
        .create(test_task(b.id, TaskStatus::Done))
        .await
        .expect("task");
    link!(&app, &token, goal.id, a.id);
    link!(&app, &token, goal.id, b.id);

    let got = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(got.status(), StatusCode::OK);
    // Two milestones, five tasks, three done → 60%.
    assert_eq!(progress_of(&json_of(got).await), (2, 5, 3, 60));

    for m in [a.id, b.id] {
        milestones.delete(m).await.expect("cleanup milestone");
    }
    goals.delete(goal.id).await.expect("cleanup goal");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn the_aggregates_are_identical_on_every_goal_endpoint() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool.clone());
    let other = create_user(&pool, unique_email("owner"), Role::Staff).await;

    let goal = goals.create(test_goal()).await.expect("create goal");
    let milestone = milestones
        .create(test_milestone())
        .await
        .expect("milestone");
    tasks
        .create(test_task(milestone.id, TaskStatus::Done))
        .await
        .expect("task");
    tasks
        .create(test_task(milestone.id, TaskStatus::Done))
        .await
        .expect("task");
    tasks
        .create(test_task(milestone.id, TaskStatus::Backlog))
        .await
        .expect("task");
    link!(&app, &token, goal.id, milestone.id);
    let expected = (1, 3, 2, 67); // one milestone, three tasks, two done.

    let mut seen: Vec<(u64, u64, u64, u64)> = Vec::new();

    let got = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    seen.push(progress_of(&json_of(got).await));

    let list = request!(
        &app,
        Method::GET,
        format!("/api/goals/{}", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    seen.push(progress_of(&json_of(list).await));

    let updated = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}", goal.id.0),
        Some(&token),
        Some(&serde_json::json!({ "title": "Renamed" }))
    );
    assert_eq!(updated.status(), StatusCode::OK);
    seen.push(progress_of(&json_of(updated).await));

    let override_set = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}/status-override", goal.id.0),
        Some(&token),
        Some(&serde_json::json!({ "status": "at_risk" }))
    );
    assert_eq!(override_set.status(), StatusCode::OK);
    seen.push(progress_of(&json_of(override_set).await));

    let override_clear = request!(
        &app,
        Method::DELETE,
        format!("/api/goals/{}/status-override", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(override_clear.status(), StatusCode::OK);
    seen.push(progress_of(&json_of(override_clear).await));

    let owner_set = request!(
        &app,
        Method::PUT,
        format!("/api/goals/{}/owner", goal.id.0),
        Some(&token),
        Some(&serde_json::json!({ "owner_id": other.id.0 }))
    );
    assert_eq!(owner_set.status(), StatusCode::OK);
    seen.push(progress_of(&json_of(owner_set).await));

    let owner_clear = request!(
        &app,
        Method::DELETE,
        format!("/api/goals/{}/owner", goal.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(owner_clear.status(), StatusCode::OK);
    seen.push(progress_of(&json_of(owner_clear).await));

    // The mirror side — the milestone's linked-goals list.
    let mirrored = request!(
        &app,
        Method::GET,
        format!("/api/milestones/{}/goals", milestone.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    let mirrored = json_of(mirrored).await;
    let row = find_goal(&mirrored, &goal.id.0.to_string());
    seen.push(progress_of(row));

    for entry in &seen {
        assert_eq!(
            *entry, expected,
            "every goal endpoint reports the same aggregates"
        );
    }

    milestones
        .delete(milestone.id)
        .await
        .expect("cleanup milestone");
    goals.delete(goal.id).await.expect("cleanup goal");
    delete_user(&pool, user.id);
    delete_user(&pool, other.id);
}

#[actix_web::test]
async fn a_shared_milestone_counts_in_full_under_both_goals() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool.clone());

    let goal_a = goals.create(test_goal()).await.expect("create goal a");
    let goal_b = goals.create(test_goal()).await.expect("create goal b");
    let shared = milestones
        .create(test_milestone())
        .await
        .expect("shared milestone");
    tasks
        .create(test_task(shared.id, TaskStatus::Done))
        .await
        .expect("task");
    tasks
        .create(test_task(shared.id, TaskStatus::Done))
        .await
        .expect("task");
    tasks
        .create(test_task(shared.id, TaskStatus::Backlog))
        .await
        .expect("task");
    tasks
        .create(test_task(shared.id, TaskStatus::Backlog))
        .await
        .expect("task");
    link!(&app, &token, goal_a.id, shared.id);
    link!(&app, &token, goal_b.id, shared.id);

    for goal in [&goal_a, &goal_b] {
        let got = request!(
            &app,
            Method::GET,
            format!("/api/goals/{}", goal.id.0),
            Some(&token),
            None::<&serde_json::Value>
        );
        // Each goal counts the shared milestone in full: 4 tasks, 2 done.
        assert_eq!(progress_of(&json_of(got).await), (1, 4, 2, 50));
    }

    milestones
        .delete(shared.id)
        .await
        .expect("cleanup milestone");
    goals.delete(goal_a.id).await.expect("cleanup goal a");
    goals.delete(goal_b.id).await.expect("cleanup goal b");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn linking_and_unlinking_change_the_numbers() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool.clone());

    let goal = goals.create(test_goal()).await.expect("create goal");
    let milestone = milestones
        .create(test_milestone())
        .await
        .expect("milestone");
    tasks
        .create(test_task(milestone.id, TaskStatus::Done))
        .await
        .expect("task");
    tasks
        .create(test_task(milestone.id, TaskStatus::Backlog))
        .await
        .expect("task");

    // Unlinked: zeros.
    assert_eq!(read_progress!(&app, &token, goal.id), (0, 0, 0, 0));

    // Linked: 1 milestone, 2 tasks, 1 done.
    link!(&app, &token, goal.id, milestone.id);
    assert_eq!(read_progress!(&app, &token, goal.id), (1, 2, 1, 50));

    // Unlinked again: back to zeros (no milestone, no tasks).
    let unlinked = request!(
        &app,
        Method::DELETE,
        format!("/api/goals/{}/milestones/{}", goal.id.0, milestone.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(unlinked.status(), StatusCode::NO_CONTENT);
    assert_eq!(read_progress!(&app, &token, goal.id), (0, 0, 0, 0));

    milestones
        .delete(milestone.id)
        .await
        .expect("cleanup milestone");
    goals.delete(goal.id).await.expect("cleanup goal");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn completing_a_task_moves_the_percent() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);
    let (user, token) = staff(&pool).await;
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    let tasks = PostgresTaskRepository::new(pool.clone());

    let goal = goals.create(test_goal()).await.expect("create goal");
    let milestone = milestones
        .create(test_milestone())
        .await
        .expect("milestone");
    let mut task_ids = Vec::new();
    for (index, status) in [
        TaskStatus::Done,
        TaskStatus::Backlog,
        TaskStatus::Backlog,
        TaskStatus::Backlog,
    ]
    .into_iter()
    .enumerate()
    {
        let task = tasks
            .create(test_task(milestone.id, status))
            .await
            .expect("task");
        if index > 0 {
            task_ids.push(task.id);
        }
    }
    link!(&app, &token, goal.id, milestone.id);

    assert_eq!(read_progress!(&app, &token, goal.id), (1, 4, 1, 25));

    for id in &task_ids {
        tasks
            .set_status(*id, TaskStatus::Done)
            .await
            .expect("complete task");
    }
    assert_eq!(read_progress!(&app, &token, goal.id), (1, 4, 4, 100));

    milestones
        .delete(milestone.id)
        .await
        .expect("cleanup milestone");
    goals.delete(goal.id).await.expect("cleanup goal");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn milestone_ids_for_goals_groups_links_and_keeps_empty_goals() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let goals = PostgresGoalRepository::new(pool.clone());
    let milestones = PostgresMilestoneRepository::new(pool.clone());
    let links = PostgresGoalMilestoneRepository::new(pool.clone());

    let linked = goals.create(test_goal()).await.expect("create goal");
    let empty = goals.create(test_goal()).await.expect("create goal");
    let first = milestones
        .create(test_milestone())
        .await
        .expect("milestone");
    let second = milestones
        .create(test_milestone())
        .await
        .expect("milestone");
    for milestone in [&first, &second] {
        links
            .link(GoalMilestone {
                goal_id: linked.id,
                milestone_id: milestone.id,
            })
            .await
            .expect("link");
    }

    let grouped = links
        .milestone_ids_for_goals(&[linked.id, empty.id])
        .await
        .expect("milestone ids for goals");

    // The linked goal maps to both milestones; the requested-but-empty goal is
    // present with an empty vec.
    assert_eq!(
        grouped.get(&linked.id).cloned().unwrap_or_default().len(),
        2
    );
    let mut got: HashSet<MilestoneId> = grouped[&linked.id].iter().copied().collect();
    assert_eq!(got.len(), 2);
    assert!(got.remove(&first.id));
    assert!(got.remove(&second.id));
    assert_eq!(grouped.get(&empty.id), Some(&Vec::new()));

    // Empty input answers an empty map.
    assert!(
        links
            .milestone_ids_for_goals(&[])
            .await
            .expect("empty input")
            .is_empty()
    );

    goals.delete(linked.id).await.expect("cleanup");
    goals.delete(empty.id).await.expect("cleanup");
    milestones.delete(first.id).await.expect("cleanup");
    milestones.delete(second.id).await.expect("cleanup");
}

/// Find a goal row in a page/list JSON by its id string.
fn find_goal<'a>(json: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    json["items"]
        .as_array()
        .expect("an items array")
        .iter()
        .find(|entry| entry["id"].as_str() == Some(id))
        .expect("the goal in the list")
}

/// Minimal percent-encoding for the `q` query value (spaces only need it here).
fn urlencode(value: &str) -> String {
    value.replace(' ', "%20")
}

/// Delete a goal by id string, used where a goal was created through the API.
fn delete_goal_row(pool: &PgPool, goal_id: &str) {
    let id = Uuid::parse_str(goal_id).expect("a goal id");
    let mut conn = pool.get().expect("pool connection");
    diesel::delete(infrastructure::schema::goals::table.find(id))
        .execute(&mut conn)
        .expect("delete goal");
}
