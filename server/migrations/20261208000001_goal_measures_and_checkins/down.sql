-- Roadmap 3.18 (D24): drop the measured-goals storage again.
DROP TABLE goal_checkins;
ALTER TABLE goals DROP CONSTRAINT goals_measure_shape;
ALTER TABLE goals
    DROP COLUMN checkin_cadence,
    DROP COLUMN start_date,
    DROP COLUMN measure_target_value,
    DROP COLUMN measure_start_value,
    DROP COLUMN measure_unit,
    DROP COLUMN measure_kind;
