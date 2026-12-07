-- Runtime settings edited from the dashboard. A row here overrides the matching env var;
-- deleting it falls back to the env var, then the built-in default.
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
