-- Nothing reads or writes these tables. The wiki index lives in its own
-- `wiki-index/` database, and checkpoints are Git commits.
-- `git_leases`, `git_checkouts` and `git_deferred` stay: a database from an
-- earlier version may hold the only record of a copy with unmerged work.

DROP TABLE IF EXISTS wiki_links;
DROP TABLE IF EXISTS wiki_notes;
DROP TABLE IF EXISTS wiki_index_state;
DROP TABLE IF EXISTS git_checkpoints;
