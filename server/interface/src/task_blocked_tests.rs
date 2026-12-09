//! Handler tests for the blocked flag on task responses (roadmap 4.1),
//! against a real Postgres: a task with no relations is not blocked; a
//! canonical `blocks` row blocks while the blocker sits in any non-Done
//! column, unblocks once it moves to Done and re-blocks when it leaves;
//! `relates_to` never blocks; a legacy stored `blocked_by` row blocks its
//! source like a canonical one does; and every task response — create, list
//! item, get, update, status move, assignee set and clear — carries the flag.

use actix_web::App;
use actix_web::dev::{Service, ServiceResponse};
use actix_web::http::{Method, StatusCode, header};
use actix_web::test::{TestRequest, init_service, read_body};
use actix_web::web;
use application::assignment::AssignmentService;
use application::auth::SessionService;
use application::goal_lock::GoalLock;
use application::ports::{
    SessionRepository, SystemClock, TaskRelationRepository, TaskRepository, UserRepository,
};
use application::status_computation::{StatusComputationService, StatusRecomputation};
use application::task_list::TaskListService;
use application::task_service::TaskService;
use application::task_status::TaskStatusService;
use chrono::Utc;
use diesel::prelude::*;
use domain::{Role, Task, TaskId, TaskRelation, TaskRelationType, TaskStatus, User, UserId};
use infrastructure::Sha256SessionTokens;
use infrastructure::db::PgPool;
use infrastructure::repositories::PostgresGoalClosureRepository;
use infrastructure::repositories::{
    PostgresGoalMilestoneRepository, PostgresGoalRepository, PostgresMilestoneRepository,
    PostgresSessionRepository, PostgresTaskRelationRepository, PostgresTaskRepository,
    PostgresUserRepository,
};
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
        panic!("DATABASE_URL is not set; refusing to skip blocked-flag tests in CI");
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

/// Build the app with the real route table and only the `web::Data` the task
/// handlers can need; the other routes 500 if hit, but these tests never do.
/// A macro because `init_service`'s service type is opaque.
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
        // The services take ports, so they get their own repository
        // instances over the shared pool (mirrors `main.rs`). The mutation
        // services recompute statuses best-effort after each write (roadmap
        // 3.13, step 4), so they share the real computation service.
        let computation: Arc<dyn StatusRecomputation> = Arc::new(StatusComputationService::new(
            Arc::new(PostgresGoalRepository::new(pool.clone())),
            Arc::new(PostgresMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresGoalMilestoneRepository::new(pool.clone())),
            Arc::new(PostgresTaskRepository::new(pool.clone())),
            Arc::new(PostgresGoalClosureRepository::new(pool.clone())),
            Arc::new(SystemClock),
        ));
        let status = TaskStatusService::new(
            Arc::new(PostgresTaskRepository::new(pool.clone())),
            computation.clone(),
        );
        let task_service = TaskService::new(
            Arc::new(PostgresTaskRepository::new(pool.clone())),
            computation,
        );
        // The handlers read blocked flags through the port (roadmap 4.1), so
        // a trait-object registration sits beside the concrete one, like in
        // `main.rs`.
        let tasks_port: Arc<dyn TaskRepository> =
            Arc::new(PostgresTaskRepository::new(pool.clone()));
        init_service(
            App::new()
                .app_data(web::Data::new(PostgresTaskRepository::new(pool.clone())))
                .app_data(web::Data::from(tasks_port))
                .app_data(users_data)
                .app_data(web::Data::new(session_service))
                .app_data(web::Data::new(status))
                .app_data(web::Data::new(task_service))
                .app_data(web::Data::new(TaskListService::new(Arc::new(
                    PostgresTaskRepository::new(pool.clone()),
                ))))
                .app_data(web::Data::new(AssignmentService::new(
                    Arc::new(PostgresTaskRepository::new(pool.clone())),
                    Arc::new(PostgresGoalRepository::new(pool.clone())),
                    Arc::new(PostgresMilestoneRepository::new(pool.clone())),
                    users,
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
/// none), `body` a JSON body for POST/PUT/PATCH.
macro_rules! request {
    ($app:expr, $method:expr, $uri:expr, $token:expr, $body:expr) => {{
        // `Method` is not `Copy`; callers keep their value for the
        // assertions, so the macro clones it.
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

/// The parsed JSON body of a response.
async fn json_of(res: ServiceResponse) -> serde_json::Value {
    serde_json::from_slice(&read_body(res).await).expect("a JSON body")
}

fn unique_email(prefix: &str) -> String {
    format!("{prefix}-{}@example.com", Uuid::new_v4())
}

/// A user created directly in the database (no sign-in needed: sessions are
/// issued straight from the [`SessionService`]).
async fn create_user(pool: &PgPool, email: String, role: Role) -> User {
    let users = PostgresUserRepository::new(pool.clone());
    let now = Utc::now();
    let user = User {
        id: UserId::new(),
        email,
        password_hash: None,
        display_name: "Blocked flag test user".into(),
        role,
        deactivated_at: None,
        role_managed_by_sso: false,
        sso_role_exempt: false,
        created_at: now,
        updated_at: now,
    };
    users.create(user).await.expect("create user")
}

/// Delete a user row directly (the repository has no delete); its sessions
/// cascade-delete with it.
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

/// A Staff user with a session token, the way every test needs one.
async fn staff(pool: &PgPool) -> (User, String) {
    let user = create_user(pool, unique_email("task-blocked"), Role::Staff).await;
    let token = issue_token(pool, user.id).await;
    (user, token)
}

/// A task in the given column with a unique title and no milestone.
fn task_in(title: &str, status: TaskStatus) -> Task {
    let now = Utc::now();
    Task {
        id: TaskId::new(),
        milestone_id: None,
        title: title.to_owned(),
        description: None,
        status,
        target_date: None,
        assignee_id: None,
        created_at: now,
        updated_at: now,
    }
}

/// Store one relation row directly through the repository — bypassing the
/// API's canonicalisation, so a legacy `blocked_by` row can be seeded.
async fn store_relation(pool: &PgPool, source: TaskId, target: TaskId, kind: TaskRelationType) {
    let relations = PostgresTaskRelationRepository::new(pool.clone());
    relations
        .create(TaskRelation::new(source, target, kind, Utc::now()))
        .await
        .expect("store relation");
}

/// Read the blocked flag off a task response: it must be present and
/// boolean on every one of them (roadmap 4.1).
fn reports_blocked(json: &serde_json::Value) -> bool {
    json.get("is_blocked")
        .and_then(serde_json::Value::as_bool)
        .expect("an is_blocked boolean on the task response")
}

#[actix_web::test]
async fn a_task_with_no_relations_is_not_blocked() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);

    let (user, token) = staff(&pool).await;
    let tasks = PostgresTaskRepository::new(pool.clone());
    let task = tasks
        .create(task_in("Alone", TaskStatus::Backlog))
        .await
        .expect("create task");

    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", task.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));

    tasks.delete(task.id).await.expect("cleanup task");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_blocks_row_blocks_until_the_blocker_reaches_done_and_back() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);

    let (user, token) = staff(&pool).await;
    let tasks = PostgresTaskRepository::new(pool.clone());
    let target = tasks
        .create(task_in("Waiting", TaskStatus::Backlog))
        .await
        .expect("create task");
    let blocker = tasks
        .create(task_in("In the way", TaskStatus::ToDo))
        .await
        .expect("create task");
    // Canonical form: the blocker is the row's source, the blocked task its
    // target.
    store_relation(&pool, blocker.id, target.id, TaskRelationType::Blocks).await;

    // Blocked while the blocker is in To Do...
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", target.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(reports_blocked(&json_of(res).await));

    // ...and while it is In Progress.
    let moved = request!(
        &app,
        Method::PATCH,
        format!("/api/tasks/{}/status", blocker.id.0),
        Some(&token),
        Some(&serde_json::json!({ "status": "in_progress" }))
    );
    assert_eq!(moved.status(), StatusCode::OK);
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", target.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert!(reports_blocked(&json_of(res).await));

    // Unblocked once the blocker reaches Done...
    let moved = request!(
        &app,
        Method::PATCH,
        format!("/api/tasks/{}/status", blocker.id.0),
        Some(&token),
        Some(&serde_json::json!({ "status": "done" }))
    );
    assert_eq!(moved.status(), StatusCode::OK);
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", target.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert!(!reports_blocked(&json_of(res).await));

    // ...and blocked again when it leaves Done.
    let moved = request!(
        &app,
        Method::PATCH,
        format!("/api/tasks/{}/status", blocker.id.0),
        Some(&token),
        Some(&serde_json::json!({ "status": "to_do" }))
    );
    assert_eq!(moved.status(), StatusCode::OK);
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", target.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert!(reports_blocked(&json_of(res).await));

    tasks.delete(target.id).await.expect("cleanup task");
    tasks.delete(blocker.id).await.expect("cleanup task");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn relates_to_never_blocks() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);

    let (user, token) = staff(&pool).await;
    let tasks = PostgresTaskRepository::new(pool.clone());
    let task = tasks
        .create(task_in("Linked", TaskStatus::Backlog))
        .await
        .expect("create task");
    let other = tasks
        .create(task_in("Also linked", TaskStatus::ToDo))
        .await
        .expect("create task");
    store_relation(&pool, task.id, other.id, TaskRelationType::RelatesTo).await;

    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", task.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));

    tasks.delete(task.id).await.expect("cleanup task");
    tasks.delete(other.id).await.expect("cleanup task");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn a_legacy_blocked_by_row_blocks_its_source() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);

    let (user, token) = staff(&pool).await;
    let tasks = PostgresTaskRepository::new(pool.clone());
    // Legacy form: the row's source is the blocked task, its target the
    // blocker — the inverse of the canonical `blocks` row.
    let blocked = tasks
        .create(task_in("Held up", TaskStatus::Backlog))
        .await
        .expect("create task");
    let blocker = tasks
        .create(task_in("Holding up", TaskStatus::ToDo))
        .await
        .expect("create task");
    store_relation(&pool, blocked.id, blocker.id, TaskRelationType::BlockedBy).await;

    // The source of the legacy row is blocked...
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", blocked.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(reports_blocked(&json_of(res).await));

    // ...and its target is not.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", blocker.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));

    // Moving the blocker to Done unblocks the source, like the canonical form.
    let moved = request!(
        &app,
        Method::PATCH,
        format!("/api/tasks/{}/status", blocker.id.0),
        Some(&token),
        Some(&serde_json::json!({ "status": "done" }))
    );
    assert_eq!(moved.status(), StatusCode::OK);
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", blocked.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert!(!reports_blocked(&json_of(res).await));

    tasks.delete(blocked.id).await.expect("cleanup task");
    tasks.delete(blocker.id).await.expect("cleanup task");
    delete_user(&pool, user.id);
}

#[actix_web::test]
async fn every_task_response_carries_the_blocked_flag() {
    let Some(url) = database_url() else {
        eprintln!("skipping: DATABASE_URL not set");
        return;
    };
    let pool = test_pool(&url);
    let app = test_app!(&url);

    let (user, token) = staff(&pool).await;
    let tasks = PostgresTaskRepository::new(pool.clone());
    let title = format!("everywhere-{}", Uuid::new_v4());
    let task = tasks
        .create(task_in(&title, TaskStatus::Backlog))
        .await
        .expect("create task");

    // Create.
    let res = request!(
        &app,
        Method::POST,
        "/api/tasks",
        Some(&token),
        Some(
            &serde_json::json!({ "title": format!("created-{}", Uuid::new_v4()), "status": "backlog" })
        )
    );
    assert_eq!(res.status(), StatusCode::CREATED);
    let created = json_of(res).await;
    assert!(!reports_blocked(&created));

    // List item.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks?q={title}"),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    let page = json_of(res).await;
    assert_eq!(page["total"], 1);
    assert!(!reports_blocked(&page["items"][0]));

    // Get.
    let res = request!(
        &app,
        Method::GET,
        format!("/api/tasks/{}", task.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));

    // Update.
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/tasks/{}", task.id.0),
        Some(&token),
        Some(&serde_json::json!({ "title": &title, "status": "backlog" }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));

    // Status move.
    let res = request!(
        &app,
        Method::PATCH,
        format!("/api/tasks/{}/status", task.id.0),
        Some(&token),
        Some(&serde_json::json!({ "status": "to_do" }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));

    // Assignee set and clear (the acting user is a valid assignee).
    let res = request!(
        &app,
        Method::PUT,
        format!("/api/tasks/{}/assignee", task.id.0),
        Some(&token),
        Some(&serde_json::json!({ "assignee_id": user.id.0.to_string() }))
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));
    let res = request!(
        &app,
        Method::DELETE,
        format!("/api/tasks/{}/assignee", task.id.0),
        Some(&token),
        None::<&serde_json::Value>
    );
    assert_eq!(res.status(), StatusCode::OK);
    assert!(!reports_blocked(&json_of(res).await));

    let created_id = TaskId(
        created["id"]
            .as_str()
            .expect("a uuid")
            .parse()
            .expect("a valid uuid"),
    );
    tasks.delete(task.id).await.expect("cleanup task");
    tasks.delete(created_id).await.expect("cleanup task");
    delete_user(&pool, user.id);
}
