-- 'review': work is finished but not merged to main yet. Close as 'done' only once it lands.
ALTER TABLE items DROP CONSTRAINT items_status_check;
ALTER TABLE items ADD CONSTRAINT items_status_check
    CHECK (status IN ('idea', 'todo', 'wip', 'review', 'blocked', 'done'));
