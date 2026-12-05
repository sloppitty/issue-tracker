-- Move 'idea' from status to item_type. Existing status='idea' rows become idea items in 'todo'.
ALTER TABLE items DROP CONSTRAINT items_item_type_check;
ALTER TABLE items ADD CONSTRAINT items_item_type_check
    CHECK (item_type IN ('goal', 'idea', 'feature', 'task', 'bug'));

UPDATE items SET item_type = 'idea', status = 'todo' WHERE status = 'idea';

ALTER TABLE items DROP CONSTRAINT items_status_check;
ALTER TABLE items ADD CONSTRAINT items_status_check
    CHECK (status IN ('todo', 'wip', 'review', 'blocked', 'done'));
