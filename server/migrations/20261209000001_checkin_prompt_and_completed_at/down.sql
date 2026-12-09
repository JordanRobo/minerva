ALTER TABLE milestones
    DROP COLUMN completed_at;

ALTER TABLE goal_milestones
    DROP COLUMN prompts_checkin;
