-- knowledge.v1: the tables a Lingara dialogue reads (embed ADR 18.12.26a).
-- Add your own tables beside these. Do not alter these four: a reader that
-- finds them changed treats the whole file as absent.
CREATE TABLE lingara_meta (
  name  TEXT NOT NULL PRIMARY KEY,
  value TEXT NOT NULL
);
INSERT INTO lingara_meta (name, value) VALUES ('schema', 'knowledge.v1');

-- One row per NPC: the dialogue's own id (its slug, not a Platform id) and an NPC id of its cast.
CREATE TABLE npc (
  dialogue TEXT NOT NULL,
  npc      TEXT NOT NULL,
  PRIMARY KEY (dialogue, npc)
);

-- One thing that can be known: a value for a declared string fact.
CREATE TABLE entry (
  dialogue TEXT NOT NULL,
  id       TEXT NOT NULL,
  fact     TEXT NOT NULL,
  body     TEXT NOT NULL CHECK (length(body) BETWEEN 1 AND 120),
  PRIMARY KEY (dialogue, id)
);

-- Which NPC knows which entry. The lowest rank is chosen first.
CREATE TABLE npc_knows (
  dialogue TEXT    NOT NULL,
  npc      TEXT    NOT NULL,
  entry    TEXT    NOT NULL,
  rank     INTEGER NOT NULL DEFAULT 0 CHECK (rank >= 0),
  PRIMARY KEY (dialogue, npc, entry),
  FOREIGN KEY (dialogue, npc)   REFERENCES npc (dialogue, npc),
  FOREIGN KEY (dialogue, entry) REFERENCES entry (dialogue, id)
);
