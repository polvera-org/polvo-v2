# Database backups

Postgres takes a snapshot every night at 02:00 UTC and keeps it for 14 days. Snapshots are copied
to a second region.

## Recovery

To recover a table, start a scratch instance from the snapshot, export the table with `pg_dump -t`,
and load it into production. Test the steps every quarter.
