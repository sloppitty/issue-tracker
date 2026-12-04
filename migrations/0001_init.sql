CREATE TABLE projects (
    slug         TEXT PRIMARY KEY,
    name         TEXT NOT NULL,
    repo         TEXT NOT NULL DEFAULT '',
    host         TEXT NOT NULL DEFAULT '',
    version      TEXT NOT NULL DEFAULT 'v0.1.0',
    next_version TEXT NOT NULL DEFAULT 'v0.2.0',
    focus        TEXT NOT NULL DEFAULT '',
    summary      TEXT NOT NULL DEFAULT '',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX projects_repo_idx ON projects (repo);

CREATE TABLE items (
    id           BIGSERIAL PRIMARY KEY,
    project_slug TEXT NOT NULL REFERENCES projects (slug) ON DELETE CASCADE,
    item_type    TEXT NOT NULL CHECK (item_type IN ('goal', 'feature', 'task', 'bug')),
    status       TEXT NOT NULL DEFAULT 'todo' CHECK (status IN ('idea', 'todo', 'wip', 'blocked', 'done')),
    priority     TEXT NOT NULL DEFAULT 'p2' CHECK (priority IN ('p1', 'p2', 'p3')),
    parent_id    BIGINT REFERENCES items (id) ON DELETE SET NULL,
    title        TEXT NOT NULL,
    body         TEXT NOT NULL DEFAULT '',
    agent        TEXT NOT NULL DEFAULT 'human',
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX items_project_slug_idx ON items (project_slug);
CREATE INDEX items_parent_id_idx ON items (parent_id);

CREATE TABLE item_links (
    from_id  BIGINT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    to_id    BIGINT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    relation TEXT NOT NULL CHECK (relation IN ('blocks', 'relates_to')),
    PRIMARY KEY (from_id, to_id, relation)
);
CREATE INDEX item_links_to_id_idx ON item_links (to_id);

CREATE TABLE events (
    id         BIGSERIAL PRIMARY KEY,
    item_id    BIGINT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    actor      TEXT NOT NULL DEFAULT 'human',
    body       TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX events_item_id_idx ON events (item_id);
