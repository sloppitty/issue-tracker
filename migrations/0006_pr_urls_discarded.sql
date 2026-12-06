-- 'discarded': closed without shipping. Kept for history, unlike a delete.
ALTER TABLE items DROP CONSTRAINT items_status_check;
ALTER TABLE items ADD CONSTRAINT items_status_check
    CHECK (status IN ('todo', 'wip', 'review', 'blocked', 'done', 'discarded'));

-- Pull requests that deliver an item. The server marks the item done once all are merged.
ALTER TABLE items ADD COLUMN pr_urls TEXT[] NOT NULL DEFAULT '{}';

-- Items already in review usually carry their PR URL as a note (`trk set <id> review "<url>"`).
UPDATE items i SET pr_urls = sub.urls
FROM (
    SELECT e.item_id, array_agg(DISTINCT m[1]) AS urls
    FROM events e, regexp_matches(e.body, '(https://github\.com/[^/\s]+/[^/\s]+/pull/[0-9]+)', 'g') AS m
    GROUP BY e.item_id
) sub
WHERE i.id = sub.item_id AND i.status = 'review';
