-- Roadmap 3.18 step 4 (D24): the optional milestone check-in reminder.
-- The reminder is a property of the goal-milestone link, not of the
-- milestone, so it lives on the link row. `completed_at` records when a
-- milestone's automatic status last moved into Complete (cleared when it
-- moves out); it follows the automatic status only, never a manual override.
ALTER TABLE goal_milestones
    ADD COLUMN prompts_checkin BOOLEAN NOT NULL DEFAULT false;

ALTER TABLE milestones
    ADD COLUMN completed_at TIMESTAMPTZ NULL;
