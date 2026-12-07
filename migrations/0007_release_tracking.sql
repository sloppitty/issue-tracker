-- Which release shipped each item. Not backfilled: items closed before this migration keep
-- done_at NULL and are never assigned a release automatically.
--   done_at set, released_in NULL  -> on main, waiting for the next release
--   released_in set                 -> shipped in that tag
ALTER TABLE items
    ADD COLUMN done_at     TIMESTAMPTZ,
    ADD COLUMN released_in TEXT;

-- Stamp done_at on every path that closes an item (API, PR watcher, promote) in one place.
-- Goals and ideas aren't shipped work, so they never wait for a release.
CREATE FUNCTION items_track_done() RETURNS trigger AS $$
BEGIN
    IF TG_OP = 'UPDATE' AND NEW.status IS NOT DISTINCT FROM OLD.status THEN
        RETURN NEW;
    END IF;
    IF NEW.status = 'done' AND NEW.item_type IN ('feature', 'task', 'bug') THEN
        NEW.done_at := now();
    ELSE
        -- Reopened or discarded: no longer on main or in a release.
        NEW.done_at := NULL;
        NEW.released_in := NULL;
    END IF;
    RETURN NEW;
END;
$$ LANGUAGE plpgsql;

CREATE TRIGGER items_track_done BEFORE INSERT OR UPDATE OF status ON items
    FOR EACH ROW EXECUTE FUNCTION items_track_done();

CREATE INDEX items_unreleased_idx ON items (project_slug)
    WHERE status = 'done' AND done_at IS NOT NULL AND released_in IS NULL;
