// @generated automatically by Diesel CLI.

diesel::table! {
    account_tokens (id) {
        id -> Uuid,
        purpose -> Text,
        token_hash -> Text,
        email -> Nullable<Text>,
        role -> Nullable<Text>,
        user_id -> Nullable<Uuid>,
        created_by -> Nullable<Uuid>,
        created_at -> Timestamptz,
        expires_at -> Timestamptz,
        consumed_at -> Nullable<Timestamptz>,
        revoked_at -> Nullable<Timestamptz>,
    }
}

diesel::table! {
    goal_checkins (id) {
        id -> Uuid,
        goal_id -> Uuid,
        value -> Float8,
        measured_on -> Date,
        note -> Nullable<Text>,
        entered_by -> Nullable<Uuid>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    goal_closures (id) {
        id -> Uuid,
        goal_id -> Uuid,
        outcome -> Text,
        note -> Nullable<Text>,
        closed_by -> Nullable<Uuid>,
        closed_at -> Timestamptz,
        final_value -> Nullable<Float8>,
        measure_kind -> Text,
        measure_unit -> Nullable<Text>,
        measure_start_value -> Nullable<Float8>,
        measure_target_value -> Nullable<Float8>,
        start_date -> Date,
        target_date -> Nullable<Date>,
        milestones_total -> Int4,
        milestones_done -> Int4,
        tasks_total -> Int4,
        tasks_done -> Int4,
        reopened_at -> Nullable<Timestamptz>,
        reopened_by -> Nullable<Uuid>,
        reopen_reason -> Nullable<Text>,
    }
}

diesel::table! {
    goal_milestones (goal_id, milestone_id) {
        goal_id -> Uuid,
        milestone_id -> Uuid,
        prompts_checkin -> Bool,
    }
}

diesel::table! {
    goals (id) {
        id -> Uuid,
        title -> Text,
        description -> Nullable<Text>,
        status -> Text,
        status_source -> Text,
        target_date -> Nullable<Date>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        status_override -> Nullable<Text>,
        owner_id -> Nullable<Uuid>,
        measure_kind -> Text,
        measure_unit -> Nullable<Text>,
        measure_start_value -> Nullable<Float8>,
        measure_target_value -> Nullable<Float8>,
        start_date -> Date,
        checkin_cadence -> Text,
    }
}

diesel::table! {
    milestones (id) {
        id -> Uuid,
        title -> Text,
        description -> Nullable<Text>,
        status -> Text,
        status_source -> Text,
        target_date -> Nullable<Date>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        status_override -> Nullable<Text>,
        owner_id -> Nullable<Uuid>,
        completed_at -> Nullable<Timestamptz>,
    }
}

diesel::table! {
    progress_snapshots (id) {
        id -> Uuid,
        goal_id -> Nullable<Uuid>,
        milestone_id -> Nullable<Uuid>,
        taken_at -> Timestamptz,
        status -> Text,
        percent_complete -> Nullable<Int2>,
        status_source -> Text,
        reason -> Text,
        snapshot_date -> Date,
    }
}

diesel::table! {
    rate_limit_counters (key, window_start) {
        key -> Text,
        window_start -> Timestamptz,
        count -> Int4,
    }
}

diesel::table! {
    sessions (id) {
        id -> Uuid,
        user_id -> Uuid,
        token_hash -> Text,
        created_at -> Timestamptz,
        expires_at -> Timestamptz,
        last_seen_at -> Timestamptz,
    }
}

diesel::table! {
    sso_group_role_rules (id) {
        id -> Uuid,
        group_name -> Text,
        role -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    task_comments (id) {
        id -> Uuid,
        task_id -> Uuid,
        author_id -> Nullable<Uuid>,
        body -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
    }
}

diesel::table! {
    task_relations (id) {
        id -> Uuid,
        source_task_id -> Uuid,
        target_task_id -> Uuid,
        relation_type -> Text,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    tasks (id) {
        id -> Uuid,
        milestone_id -> Nullable<Uuid>,
        title -> Text,
        description -> Nullable<Text>,
        status -> Text,
        target_date -> Nullable<Date>,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        assignee_id -> Nullable<Uuid>,
    }
}

diesel::table! {
    user_identities (id) {
        id -> Uuid,
        user_id -> Uuid,
        issuer -> Text,
        subject -> Text,
        email -> Nullable<Text>,
        created_at -> Timestamptz,
    }
}

diesel::table! {
    users (id) {
        id -> Uuid,
        email -> Text,
        password_hash -> Nullable<Text>,
        display_name -> Text,
        created_at -> Timestamptz,
        updated_at -> Timestamptz,
        role -> Text,
        deactivated_at -> Nullable<Timestamptz>,
        role_managed_by_sso -> Bool,
        sso_role_exempt -> Bool,
    }
}

diesel::joinable!(goal_checkins -> goals (goal_id));
diesel::joinable!(goal_checkins -> users (entered_by));
diesel::joinable!(goal_closures -> goals (goal_id));
diesel::joinable!(goal_milestones -> goals (goal_id));
diesel::joinable!(goal_milestones -> milestones (milestone_id));
diesel::joinable!(goals -> users (owner_id));
diesel::joinable!(milestones -> users (owner_id));
diesel::joinable!(progress_snapshots -> goals (goal_id));
diesel::joinable!(progress_snapshots -> milestones (milestone_id));
diesel::joinable!(sessions -> users (user_id));
diesel::joinable!(task_comments -> tasks (task_id));
diesel::joinable!(task_comments -> users (author_id));
diesel::joinable!(tasks -> milestones (milestone_id));
diesel::joinable!(tasks -> users (assignee_id));
diesel::joinable!(user_identities -> users (user_id));

diesel::allow_tables_to_appear_in_same_query!(
    account_tokens,
    goal_checkins,
    goal_closures,
    goal_milestones,
    goals,
    milestones,
    progress_snapshots,
    rate_limit_counters,
    sessions,
    sso_group_role_rules,
    task_comments,
    task_relations,
    tasks,
    user_identities,
    users,
);
