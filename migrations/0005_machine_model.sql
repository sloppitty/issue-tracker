-- Track which machine and model worked on each item and recorded each event.
ALTER TABLE items
    ADD COLUMN machine TEXT NOT NULL DEFAULT '',
    ADD COLUMN model   TEXT NOT NULL DEFAULT '';

ALTER TABLE events
    ADD COLUMN machine TEXT NOT NULL DEFAULT '',
    ADD COLUMN model   TEXT NOT NULL DEFAULT '';
