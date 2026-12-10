-- Roadmap 3.6 (D4): one canonical row per task relationship.

ALTER TABLE task_relations
    ADD CONSTRAINT task_relations_no_self_relation CHECK (source_task_id <> target_task_id);

-- One row per unordered pair, per type: duplicates and direct reverse loops
-- are impossible at the database level with no race window.
CREATE UNIQUE INDEX task_relations_unique_blocks_pair
    ON task_relations (LEAST(source_task_id, target_task_id), GREATEST(source_task_id, target_task_id))
    WHERE relation_type = 'blocks';

CREATE UNIQUE INDEX task_relations_unique_relates_to_pair
    ON task_relations (LEAST(source_task_id, target_task_id), GREATEST(source_task_id, target_task_id))
    WHERE relation_type = 'relates_to';
