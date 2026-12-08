-- Roadmap 3.18 (D24): measured goals — every goal carries a measure (what is
-- being measured, where it started and the absolute target, or a yes/no
-- outcome) plus dated check-ins staff record from an outside measurement.
-- Direction (up/down) is derived from target vs start, never stored; neither
-- is any UI entry mode.
ALTER TABLE goals ADD COLUMN measure_kind TEXT NOT NULL CHECK (measure_kind IN ('numeric', 'yes_no'));
ALTER TABLE goals ADD COLUMN measure_unit TEXT NULL;
ALTER TABLE goals ADD COLUMN measure_start_value DOUBLE PRECISION NULL;
ALTER TABLE goals ADD COLUMN measure_target_value DOUBLE PRECISION NULL;

-- The shape of a measure mirrors the domain (GoalMeasure): a yes/no measure
-- carries no unit or values; a numeric measure carries all three, with the
-- unit non-blank after trimming and 1..40 characters, and start and target
-- differing (a goal that needs no change is not a goal).
ALTER TABLE goals ADD CONSTRAINT goals_measure_shape CHECK (
    (
        measure_kind = 'yes_no'
        AND measure_unit IS NULL
        AND measure_start_value IS NULL
        AND measure_target_value IS NULL
    )
    OR (
        measure_kind = 'numeric'
        AND measure_unit IS NOT NULL
        AND char_length(btrim(measure_unit)) BETWEEN 1 AND 40
        AND measure_start_value IS NOT NULL
        AND measure_target_value IS NOT NULL
        AND measure_start_value <> measure_target_value
    )
);

-- When measuring starts (D24): stated at goal creation, without a default so
-- every insert must say it.
ALTER TABLE goals ADD COLUMN start_date DATE NOT NULL;

-- The expected check-in rhythm (D24); 'none' means no overdue flag.
ALTER TABLE goals ADD COLUMN checkin_cadence TEXT NOT NULL DEFAULT 'none'
    CHECK (checkin_cadence IN ('none', 'weekly', 'fortnightly', 'monthly', 'termly'));

-- Check-ins: dated measurements of a goal (D24). They cascade with the goal
-- (the goal's history is its check-ins); the person who entered one is a
-- nullable user reference so deleting a user leaves the measurement in place
-- as unattributed (ON DELETE SET NULL, like D17).
CREATE TABLE goal_checkins (
    id UUID PRIMARY KEY,
    goal_id UUID NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
    value DOUBLE PRECISION NOT NULL,
    measured_on DATE NOT NULL,
    -- Mirrors normalize_checkin_note: NULL or non-blank after trimming
    -- (whitespace including newlines), at most 1000 characters. The 'g' flag
    -- is required: without it only the first match would be trimmed and
    -- trailing whitespace would count toward the length.
    note TEXT NULL CHECK (
        note IS NULL
        OR char_length(regexp_replace(note, '^\s+|\s+$', '', 'g')) BETWEEN 1 AND 1000
    ),
    entered_by UUID REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL
);

-- A goal's check-ins read newest first: measured_on, then created_at, then id
-- — the exact tie-break order of the list and of "latest per goal".
CREATE INDEX idx_goal_checkins_goal_id
    ON goal_checkins (goal_id, measured_on DESC, created_at DESC, id DESC);
