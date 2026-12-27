-- Trim spaces around stored tags and their first colon (issue #294).
-- A memory is left as it is when that would give it a second project, or
-- give a project a second root: an edit would be refused for the same reason.
CREATE TABLE _tag_cleanup AS
WITH ws(c) AS (SELECT char(9,10,11,12,13,32,133,160,5760,8192,8193,8194,8195,8196,8197,8198,8199,8200,8201,8202,8232,8233,8239,8287,12288))
SELECT memory_id, tag,
       CASE WHEN instr(tag, ':') = 0 THEN trim(tag, c)
            ELSE trim(substr(tag, 1, instr(tag, ':') - 1), c) || ':' || trim(substr(tag, instr(tag, ':') + 1), c)
       END AS clean
FROM memory_tags, ws;

CREATE TABLE _tag_cleanup_ids AS
SELECT DISTINCT memory_id FROM _tag_cleanup WHERE clean != tag;

DELETE FROM _tag_cleanup_ids WHERE memory_id IN (
    SELECT memory_id FROM _tag_cleanup WHERE clean LIKE 'project:%'
    GROUP BY memory_id HAVING COUNT(DISTINCT clean) > 1);

CREATE TABLE _tag_cleanup_roots AS
SELECT r.memory_id, COALESCE(MIN(p.clean), '') AS scope
FROM (SELECT DISTINCT memory_id FROM _tag_cleanup WHERE clean = 'role:root') r
LEFT JOIN _tag_cleanup p ON p.memory_id = r.memory_id AND p.clean LIKE 'project:%'
GROUP BY r.memory_id;

DELETE FROM _tag_cleanup_ids WHERE memory_id IN (
    SELECT a.memory_id FROM _tag_cleanup_roots a
    JOIN _tag_cleanup_roots b ON b.scope = a.scope AND b.memory_id != a.memory_id);

INSERT OR IGNORE INTO memory_tags (memory_id, tag)
SELECT memory_id, clean FROM _tag_cleanup
WHERE clean != tag AND memory_id IN (SELECT memory_id FROM _tag_cleanup_ids);

DELETE FROM memory_tags WHERE EXISTS (
    SELECT 1 FROM _tag_cleanup c JOIN _tag_cleanup_ids i ON i.memory_id = c.memory_id
    WHERE c.memory_id = memory_tags.memory_id AND c.tag = memory_tags.tag AND c.clean != c.tag);

UPDATE memories SET updated_at = updated_at + 1, hive_content_hash = NULL
WHERE id IN (SELECT memory_id FROM _tag_cleanup_ids);

DROP TABLE _tag_cleanup_roots;
DROP TABLE _tag_cleanup_ids;
DROP TABLE _tag_cleanup;
