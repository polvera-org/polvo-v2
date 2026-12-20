-- 0011_merge_duplicate_agent_rows.sql: One row per agent per space.
--
-- Older builds could store one agent twice in the same space: once as `<agent>`
-- and once as `<space_id>:<agent>`. Keep the plain row, move every reference to
-- it, then delete the extra row. Rows are only paired inside one space, so two
-- spaces that each have a `polvo` stay separate.

DROP TABLE IF EXISTS temp.agent_row_merge;

CREATE TEMP TABLE agent_row_merge AS
SELECT dup.id AS dup_id, keep.id AS keep_id, dup.space_id AS space_id
FROM agents dup
JOIN agents keep
  ON keep.space_id = dup.space_id
 AND dup.id = dup.space_id || ':' || keep.id
-- Never keep a row that is itself removed as a duplicate: references moved to it
-- would be deleted with it.
WHERE NOT EXISTS (
    SELECT 1 FROM agents plain
    WHERE plain.space_id = keep.space_id
      AND keep.id = plain.space_id || ':' || plain.id
);

-- Tables with a foreign key to agents(id). These must move before the delete,
-- or ON DELETE CASCADE removes the threads and runs with the extra row.
UPDATE threads SET agent_id = m.keep_id
FROM agent_row_merge m
WHERE threads.agent_id = m.dup_id AND threads.space_id = m.space_id;

UPDATE runs SET agent_id = m.keep_id
FROM agent_row_merge m
WHERE runs.agent_id = m.dup_id AND runs.space_id = m.space_id;

-- Columns that hold an agent id as plain text.
UPDATE spaces SET main_agent_id = m.keep_id
FROM agent_row_merge m
WHERE spaces.main_agent_id = m.dup_id AND spaces.id = m.space_id;

UPDATE usage_records SET agent_id = m.keep_id
FROM agent_row_merge m
WHERE usage_records.agent_id = m.dup_id AND usage_records.space_id = m.space_id;

UPDATE proposals SET agent_id = m.keep_id
FROM agent_row_merge m
WHERE proposals.agent_id = m.dup_id AND proposals.space_id = m.space_id;

UPDATE proposal_notices SET agent_id = m.keep_id
FROM agent_row_merge m
WHERE proposal_notices.agent_id = m.dup_id AND proposal_notices.space_id = m.space_id;

UPDATE plan_runs SET dispatcher_agent_id = m.keep_id
FROM agent_row_merge m
WHERE plan_runs.dispatcher_agent_id = m.dup_id AND plan_runs.space_id = m.space_id;

UPDATE plan_runs SET root_agent_id = m.keep_id
FROM agent_row_merge m
WHERE plan_runs.root_agent_id = m.dup_id AND plan_runs.space_id = m.space_id;

UPDATE plan_runs SET parent_agent_id = m.keep_id
FROM agent_row_merge m
WHERE plan_runs.parent_agent_id = m.dup_id AND plan_runs.space_id = m.space_id;

UPDATE plan_nodes SET agent_id = m.keep_id
FROM agent_row_merge m
JOIN plan_runs p ON p.space_id = m.space_id
WHERE plan_nodes.plan_run_id = p.id AND plan_nodes.agent_id = m.dup_id;

-- Ancestry is a JSON array of agent ids, root first.
UPDATE plan_runs SET ancestry_json = (
    SELECT json_group_array(id) FROM (
        SELECT COALESCE(m.keep_id, item.value) AS id
        FROM json_each(plan_runs.ancestry_json) item
        LEFT JOIN agent_row_merge m ON m.dup_id = item.value
        ORDER BY item.key
    )
)
WHERE json_valid(ancestry_json)
  AND space_id IN (SELECT space_id FROM agent_row_merge);

UPDATE plan_nodes SET ancestry_json = (
    SELECT json_group_array(id) FROM (
        SELECT COALESCE(m.keep_id, item.value) AS id
        FROM json_each(plan_nodes.ancestry_json) item
        LEFT JOIN agent_row_merge m ON m.dup_id = item.value
        ORDER BY item.key
    )
)
WHERE json_valid(ancestry_json)
  AND plan_run_id IN (
    SELECT p.id FROM plan_runs p
    JOIN agent_row_merge m ON m.space_id = p.space_id
  );

UPDATE git_deferred SET agent_id = m.keep_id
FROM agent_row_merge m
WHERE git_deferred.agent_id = m.dup_id AND git_deferred.space_id = m.space_id;

-- (space_id, agent_id) is the primary key here: when both forms were linked,
-- keep the link of the plain id and drop the other.
DELETE FROM space_agent_links
WHERE EXISTS (
    SELECT 1
    FROM agent_row_merge m
    JOIN space_agent_links kept
      ON kept.space_id = m.space_id AND kept.agent_id = m.keep_id
    WHERE m.space_id = space_agent_links.space_id
      AND m.dup_id = space_agent_links.agent_id
);

UPDATE space_agent_links SET agent_id = m.keep_id
FROM agent_row_merge m
WHERE space_agent_links.agent_id = m.dup_id AND space_agent_links.space_id = m.space_id;

DELETE FROM agents
WHERE EXISTS (
    SELECT 1 FROM agent_row_merge m
    WHERE m.dup_id = agents.id AND m.space_id = agents.space_id
);

DROP TABLE agent_row_merge;
