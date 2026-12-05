-- Projects whose next_version isn't ahead of version (e.g. v0.13.0 -> v0.2.0, left over
-- from the fixed 'v0.2.0' default) get next_version = version +1 minor.
-- CASE guards the int[] casts so non-semver values are never cast.
UPDATE projects
SET next_version =
    (CASE WHEN version ~ '^[vV]' THEN 'v' ELSE '' END)
    || split_part(ltrim(version, 'vV'), '.', 1) || '.'
    || (split_part(ltrim(version, 'vV'), '.', 2)::bigint + 1) || '.0'
WHERE CASE
    WHEN version !~ '^[vV]?[0-9]+\.[0-9]+(\.[0-9]+)?$' THEN false
    WHEN next_version !~ '^[vV]?[0-9]+\.[0-9]+(\.[0-9]+)?$' THEN true
    ELSE string_to_array(ltrim(next_version, 'vV'), '.')::bigint[]
      <= string_to_array(ltrim(version, 'vV'), '.')::bigint[]
END;
