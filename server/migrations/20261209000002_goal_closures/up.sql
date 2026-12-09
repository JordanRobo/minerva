-- Roadmap 3.19 (D24): goal close-out. Closing a goal is its own record,
-- never fields on the goal: it freezes the outcome, the final measured value
-- with the measure and dates it was measured against, and the delivery
-- counts of that moment. A reopen stamps the record with who, when and why
-- (the narrow D9 exception) instead of erasing it, so the history of every
-- close-and-reopen of a goal is kept.
CREATE TABLE goal_closures (
    id UUID PRIMARY KEY,
    -- The closure is the goal's history: it goes when the goal goes.
    goal_id UUID NOT NULL REFERENCES goals(id) ON DELETE CASCADE,
    outcome TEXT NOT NULL CHECK (outcome IN ('achieved', 'not_achieved')),
    -- Mirrors normalize_closure_note: NULL or non-blank after trimming
    -- (whitespace including newlines), at most 2000 characters. The 'g' flag
    -- is required: without it only the first match would be trimmed and
    -- trailing whitespace would count toward the length.
    note TEXT NULL CHECK (
        note IS NULL
        OR char_length(regexp_replace(note, '^\s+|\s+$', '', 'g')) BETWEEN 1 AND 2000
    ),
    -- Who closed and who reopened are nullable user references: deleting a
    -- user leaves the record in place as unattributed (ON DELETE SET NULL,
    -- like D17).
    closed_by UUID REFERENCES users(id) ON DELETE SET NULL,
    closed_at TIMESTAMPTZ NOT NULL,
    -- The measured value frozen at closing; NULL when nothing was ever
    -- measured (and always NULL for a yes/no measure).
    final_value DOUBLE PRECISION NULL,
    -- The goal's measure frozen at closing — the ruler the final value was
    -- measured against. Same shape CHECK as the goals table (D24).
    measure_kind TEXT NOT NULL CHECK (measure_kind IN ('numeric', 'yes_no')),
    measure_unit TEXT NULL,
    measure_start_value DOUBLE PRECISION NULL,
    measure_target_value DOUBLE PRECISION NULL,
    start_date DATE NOT NULL,
    target_date DATE NULL,
    -- The delivery board frozen at closing (D24): done never exceeds total.
    milestones_total INTEGER NOT NULL CHECK (milestones_total >= 0),
    milestones_done INTEGER NOT NULL CHECK (milestones_done >= 0),
    tasks_total INTEGER NOT NULL CHECK (tasks_total >= 0),
    tasks_done INTEGER NOT NULL CHECK (tasks_done >= 0),
    reopened_at TIMESTAMPTZ NULL,
    reopened_by UUID REFERENCES users(id) ON DELETE SET NULL,
    reopen_reason TEXT NULL,
    CONSTRAINT goal_closures_measure_shape CHECK (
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
    ),
    CHECK (milestones_done <= milestones_total),
    CHECK (tasks_done <= tasks_total),
    -- A reopen stamps when and why together (D24): the reason is required
    -- and non-blank after trimming, at most 1000 characters.
    CHECK ((reopened_at IS NULL) = (reopen_reason IS NULL)),
    CHECK (
        reopen_reason IS NULL
        OR char_length(regexp_replace(reopen_reason, '^\s+|\s+$', '', 'g')) BETWEEN 1 AND 1000
    )
);

-- At most one current closure per goal (D24): a goal is closed while its
-- reopened_at IS NULL row exists; reopening frees the slot for the next.
CREATE UNIQUE INDEX idx_goal_closures_current
    ON goal_closures (goal_id) WHERE reopened_at IS NULL;

-- The history read: every closure of a goal, newest first.
CREATE INDEX idx_goal_closures_goal_id
    ON goal_closures (goal_id, closed_at DESC, id DESC);
