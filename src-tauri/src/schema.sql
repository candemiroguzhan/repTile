PRAGMA journal_mode=WAL;
BEGIN;
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS jobs(id TEXT PRIMARY KEY, config TEXT NOT NULL, status TEXT NOT NULL, report TEXT, position INTEGER);
UPDATE jobs SET status='Interrupted' WHERE status IN ('Running','Pausing');
PRAGMA user_version=1;
COMMIT;