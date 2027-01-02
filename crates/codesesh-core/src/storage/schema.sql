CREATE TABLE cache_meta (
      key TEXT PRIMARY KEY,
      value TEXT NOT NULL
    );

CREATE TABLE source_fingerprints (
      agent_name TEXT NOT NULL,
      kind TEXT NOT NULL,
      entry_key TEXT NOT NULL,
      fingerprint TEXT NOT NULL,
      PRIMARY KEY (agent_name, kind, entry_key)
    );

CREATE TABLE agent_cache (
      agent_name TEXT PRIMARY KEY,
      timestamp INTEGER NOT NULL
    );

CREATE TABLE cache_initialization (
      agent_name TEXT PRIMARY KEY,
      initialized_at INTEGER NOT NULL,
      index_version TEXT NOT NULL,
      last_sync_at INTEGER NOT NULL
    );

CREATE TABLE pending_reindex (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      PRIMARY KEY (source_node_id, agent_name, session_id)
    );

CREATE TABLE sessions (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      sort_index INTEGER NOT NULL DEFAULT 0,
      title TEXT NOT NULL,
      source_path TEXT,
      directory TEXT NOT NULL,
      parent_agent_name TEXT,
      parent_session_id TEXT,
      project_identity_kind TEXT NOT NULL,
      project_identity_key TEXT NOT NULL,
      project_display_name TEXT NOT NULL,
      project_identity_resolver_revision TEXT,
      project_identity_input_signature TEXT,
      time_created INTEGER NOT NULL,
      time_updated INTEGER,
      activity_time INTEGER NOT NULL,
      message_count INTEGER NOT NULL,
      total_input_tokens INTEGER NOT NULL,
      total_output_tokens INTEGER NOT NULL,
      total_cache_read_tokens INTEGER,
      total_cache_create_tokens INTEGER,
      total_cost REAL NOT NULL,
      cost_source TEXT,
      total_tokens INTEGER,
      model_usage_json TEXT,
      smart_tags_json TEXT,
      smart_tags_source_updated_at INTEGER,
      smart_tags_classifier_revision TEXT,
      meta_json TEXT,
      head_meta_json TEXT,
      publication_id TEXT,
      has_unmatched_pricing_meta INTEGER NOT NULL DEFAULT 0,
      has_merged_pricing_models INTEGER NOT NULL DEFAULT 0,
      has_head_pricing_inputs INTEGER NOT NULL DEFAULT 0,
      rust_pricing_revision INTEGER,
      pricing_generation TEXT,
      PRIMARY KEY (source_node_id, agent_name, session_id)
    );

CREATE INDEX idx_sessions_agent_activity_order
      ON sessions(agent_name, activity_time DESC, session_id)
      WHERE publication_id IS NULL;

CREATE INDEX idx_sessions_pricing_state
      ON sessions(
        source_node_id,
        agent_name,
        session_id,
        publication_id,
        rust_pricing_revision,
        pricing_generation
      );

CREATE INDEX idx_sessions_project
      ON sessions(project_identity_kind, project_identity_key, activity_time);

CREATE INDEX idx_sessions_parent
      ON sessions(source_node_id, parent_agent_name, parent_session_id);

CREATE INDEX idx_sessions_unmatched_pricing_meta
      ON sessions(has_unmatched_pricing_meta, activity_time)
      WHERE publication_id IS NULL AND has_unmatched_pricing_meta = 1;

CREATE TABLE messages (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      message_index INTEGER NOT NULL,
      message_id TEXT NOT NULL,
      role TEXT NOT NULL,
      time_created INTEGER NOT NULL,
      time_completed INTEGER,
      agent TEXT,
      mode TEXT,
      model TEXT,
      provider TEXT,
      tokens_json TEXT,
      cost REAL,
      cost_source TEXT,
      parts_json TEXT NOT NULL,
      parts_format_version INTEGER NOT NULL DEFAULT 0,
      content_chain_digest TEXT,
      subagent_id TEXT,
      nickname TEXT,
      automated INTEGER NOT NULL DEFAULT 0,
      content_text TEXT NOT NULL,
      tool_metadata_json TEXT,
      has_tools INTEGER,
      has_non_tool_parts INTEGER,
      PRIMARY KEY (source_node_id, agent_name, session_id, message_index),
      FOREIGN KEY (source_node_id, agent_name, session_id)
        REFERENCES sessions(source_node_id, agent_name, session_id)
        ON DELETE CASCADE
    );

CREATE TABLE session_model_cost (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      model TEXT NOT NULL,
      cost REAL NOT NULL,
      cost_recorded REAL NOT NULL,
      PRIMARY KEY (source_node_id, agent_name, session_id, model),
      FOREIGN KEY (source_node_id, agent_name, session_id)
        REFERENCES sessions(source_node_id, agent_name, session_id)
        ON DELETE CASCADE
    );

CREATE TABLE session_cost_summary (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      message_count INTEGER NOT NULL DEFAULT 0,
      untimed_message_count INTEGER NOT NULL DEFAULT 0,
      input_tokens INTEGER NOT NULL DEFAULT 0,
      output_tokens INTEGER NOT NULL DEFAULT 0,
      reasoning_tokens INTEGER NOT NULL DEFAULT 0,
      cache_read_tokens INTEGER NOT NULL DEFAULT 0,
      cache_create_tokens INTEGER NOT NULL DEFAULT 0,
      untimed_input_tokens INTEGER NOT NULL DEFAULT 0,
      untimed_output_tokens INTEGER NOT NULL DEFAULT 0,
      untimed_reasoning_tokens INTEGER NOT NULL DEFAULT 0,
      untimed_cache_read_tokens INTEGER NOT NULL DEFAULT 0,
      untimed_cache_create_tokens INTEGER NOT NULL DEFAULT 0,
      message_cost REAL NOT NULL,
      untimed_message_cost REAL NOT NULL,
      PRIMARY KEY (source_node_id, agent_name, session_id),
      FOREIGN KEY (source_node_id, agent_name, session_id)
        REFERENCES sessions(source_node_id, agent_name, session_id)
        ON DELETE CASCADE
    );

CREATE TABLE session_unreconciled_model_usage (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      PRIMARY KEY (source_node_id, agent_name, session_id),
      FOREIGN KEY (source_node_id, agent_name, session_id)
        REFERENCES sessions(source_node_id, agent_name, session_id)
        ON DELETE CASCADE
    ) WITHOUT ROWID;

CREATE TRIGGER session_unreconciled_s_ai
    AFTER INSERT ON sessions
    WHEN new.publication_id IS NULL AND new.model_usage_json IS NOT NULL BEGIN
      INSERT OR IGNORE INTO session_unreconciled_model_usage(source_node_id, agent_name, session_id)
      SELECT new.source_node_id, new.agent_name, new.session_id
      WHERE NOT EXISTS (
        SELECT 1 FROM session_cost_summary c
        WHERE c.source_node_id = new.source_node_id
          AND c.agent_name = new.agent_name
          AND c.session_id = new.session_id
          AND c.untimed_input_tokens <= 0
          AND c.untimed_output_tokens <= 0
          AND c.untimed_reasoning_tokens <= 0
          AND c.untimed_cache_read_tokens <= 0
          AND c.untimed_cache_create_tokens <= 0
          AND MAX(c.input_tokens, 0) = MAX(new.total_input_tokens, 0)
          AND (
            MAX(c.output_tokens, 0) = MAX(new.total_output_tokens, 0)
            OR MAX(c.output_tokens, 0) + MAX(c.reasoning_tokens, 0) = MAX(new.total_output_tokens, 0)
          )
          AND MAX(c.cache_read_tokens, 0) = MAX(COALESCE(new.total_cache_read_tokens, 0), 0)
          AND MAX(c.cache_create_tokens, 0) = MAX(COALESCE(new.total_cache_create_tokens, 0), 0)
          AND MAX(c.input_tokens, 0) + MAX(new.total_output_tokens, 0)
              = MAX(COALESCE(new.total_tokens, MAX(new.total_input_tokens, 0) + MAX(new.total_output_tokens, 0)), 0)
      );
    END;

CREATE TRIGGER session_unreconciled_s_au
    AFTER UPDATE OF publication_id, model_usage_json, total_input_tokens, total_output_tokens, total_tokens, total_cache_read_tokens, total_cache_create_tokens ON sessions BEGIN
      DELETE FROM session_unreconciled_model_usage
      WHERE source_node_id = old.source_node_id
        AND agent_name = old.agent_name
        AND session_id = old.session_id;
      INSERT OR IGNORE INTO session_unreconciled_model_usage(source_node_id, agent_name, session_id)
      SELECT new.source_node_id, new.agent_name, new.session_id
      WHERE new.publication_id IS NULL AND new.model_usage_json IS NOT NULL
        AND NOT EXISTS (
          SELECT 1 FROM session_cost_summary c
          WHERE c.source_node_id = new.source_node_id
            AND c.agent_name = new.agent_name
            AND c.session_id = new.session_id
            AND c.untimed_input_tokens <= 0
            AND c.untimed_output_tokens <= 0
            AND c.untimed_reasoning_tokens <= 0
            AND c.untimed_cache_read_tokens <= 0
            AND c.untimed_cache_create_tokens <= 0
            AND MAX(c.input_tokens, 0) = MAX(new.total_input_tokens, 0)
            AND (
              MAX(c.output_tokens, 0) = MAX(new.total_output_tokens, 0)
              OR MAX(c.output_tokens, 0) + MAX(c.reasoning_tokens, 0) = MAX(new.total_output_tokens, 0)
            )
            AND MAX(c.cache_read_tokens, 0) = MAX(COALESCE(new.total_cache_read_tokens, 0), 0)
            AND MAX(c.cache_create_tokens, 0) = MAX(COALESCE(new.total_cache_create_tokens, 0), 0)
            AND MAX(c.input_tokens, 0) + MAX(new.total_output_tokens, 0)
                = MAX(COALESCE(new.total_tokens, MAX(new.total_input_tokens, 0) + MAX(new.total_output_tokens, 0)), 0)
        );
    END;

CREATE TRIGGER session_unreconciled_c_ai
    AFTER INSERT ON session_cost_summary BEGIN
      DELETE FROM session_unreconciled_model_usage
      WHERE source_node_id = new.source_node_id
        AND agent_name = new.agent_name
        AND session_id = new.session_id
        AND EXISTS (
          SELECT 1 FROM sessions s
          WHERE s.source_node_id = new.source_node_id
            AND s.agent_name = new.agent_name
            AND s.session_id = new.session_id
            AND new.untimed_input_tokens <= 0
            AND new.untimed_output_tokens <= 0
            AND new.untimed_reasoning_tokens <= 0
            AND new.untimed_cache_read_tokens <= 0
            AND new.untimed_cache_create_tokens <= 0
            AND MAX(new.input_tokens, 0) = MAX(s.total_input_tokens, 0)
            AND (
              MAX(new.output_tokens, 0) = MAX(s.total_output_tokens, 0)
              OR MAX(new.output_tokens, 0) + MAX(new.reasoning_tokens, 0) = MAX(s.total_output_tokens, 0)
            )
            AND MAX(new.cache_read_tokens, 0) = MAX(COALESCE(s.total_cache_read_tokens, 0), 0)
            AND MAX(new.cache_create_tokens, 0) = MAX(COALESCE(s.total_cache_create_tokens, 0), 0)
            AND MAX(new.input_tokens, 0) + MAX(s.total_output_tokens, 0)
                = MAX(COALESCE(s.total_tokens, MAX(s.total_input_tokens, 0) + MAX(s.total_output_tokens, 0)), 0)
        );
      INSERT OR IGNORE INTO session_unreconciled_model_usage(source_node_id, agent_name, session_id)
      SELECT s.source_node_id, s.agent_name, s.session_id
      FROM sessions s
      WHERE s.source_node_id = new.source_node_id
        AND s.agent_name = new.agent_name
        AND s.session_id = new.session_id
        AND s.publication_id IS NULL
        AND s.model_usage_json IS NOT NULL
        AND (
          new.untimed_input_tokens > 0
          OR new.untimed_output_tokens > 0
          OR new.untimed_reasoning_tokens > 0
          OR new.untimed_cache_read_tokens > 0
          OR new.untimed_cache_create_tokens > 0
          OR MAX(new.input_tokens, 0) <> MAX(s.total_input_tokens, 0)
          OR (
            MAX(new.output_tokens, 0) <> MAX(s.total_output_tokens, 0)
            AND MAX(new.output_tokens, 0) + MAX(new.reasoning_tokens, 0) <> MAX(s.total_output_tokens, 0)
          )
          OR MAX(new.cache_read_tokens, 0) <> MAX(COALESCE(s.total_cache_read_tokens, 0), 0)
          OR MAX(new.cache_create_tokens, 0) <> MAX(COALESCE(s.total_cache_create_tokens, 0), 0)
          OR MAX(new.input_tokens, 0) + MAX(s.total_output_tokens, 0)
              <> MAX(COALESCE(s.total_tokens, MAX(s.total_input_tokens, 0) + MAX(s.total_output_tokens, 0)), 0)
        );
    END;

CREATE TRIGGER session_unreconciled_c_au
    AFTER UPDATE ON session_cost_summary BEGIN
      DELETE FROM session_unreconciled_model_usage
      WHERE source_node_id = new.source_node_id
        AND agent_name = new.agent_name
        AND session_id = new.session_id;
      INSERT OR IGNORE INTO session_unreconciled_model_usage(source_node_id, agent_name, session_id)
      SELECT s.source_node_id, s.agent_name, s.session_id
      FROM sessions s
      WHERE s.source_node_id = new.source_node_id
        AND s.agent_name = new.agent_name
        AND s.session_id = new.session_id
        AND s.publication_id IS NULL
        AND s.model_usage_json IS NOT NULL
        AND (
          new.untimed_input_tokens > 0
          OR new.untimed_output_tokens > 0
          OR new.untimed_reasoning_tokens > 0
          OR new.untimed_cache_read_tokens > 0
          OR new.untimed_cache_create_tokens > 0
          OR MAX(new.input_tokens, 0) <> MAX(s.total_input_tokens, 0)
          OR (
            MAX(new.output_tokens, 0) <> MAX(s.total_output_tokens, 0)
            AND MAX(new.output_tokens, 0) + MAX(new.reasoning_tokens, 0) <> MAX(s.total_output_tokens, 0)
          )
          OR MAX(new.cache_read_tokens, 0) <> MAX(COALESCE(s.total_cache_read_tokens, 0), 0)
          OR MAX(new.cache_create_tokens, 0) <> MAX(COALESCE(s.total_cache_create_tokens, 0), 0)
          OR MAX(new.input_tokens, 0) + MAX(s.total_output_tokens, 0)
              <> MAX(COALESCE(s.total_tokens, MAX(s.total_input_tokens, 0) + MAX(s.total_output_tokens, 0)), 0)
        );
    END;

CREATE TRIGGER session_unreconciled_c_ad
    AFTER DELETE ON session_cost_summary BEGIN
      INSERT OR IGNORE INTO session_unreconciled_model_usage(source_node_id, agent_name, session_id)
      SELECT s.source_node_id, s.agent_name, s.session_id
      FROM sessions s
      WHERE s.source_node_id = old.source_node_id
        AND s.agent_name = old.agent_name
        AND s.session_id = old.session_id
        AND s.publication_id IS NULL
        AND s.model_usage_json IS NOT NULL;
    END;

CREATE TABLE session_usage_bucket (
      bucket_start INTEGER NOT NULL,
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      model TEXT NOT NULL,
      cost_source TEXT NOT NULL,
      message_count INTEGER NOT NULL,
      input_tokens INTEGER NOT NULL,
      output_tokens INTEGER NOT NULL,
      reasoning_tokens INTEGER NOT NULL,
      cache_read_tokens INTEGER NOT NULL,
      cache_create_tokens INTEGER NOT NULL,
      cost REAL NOT NULL,
      PRIMARY KEY (bucket_start, source_node_id, agent_name, session_id, model, cost_source),
      FOREIGN KEY (source_node_id, agent_name, session_id)
        REFERENCES sessions(source_node_id, agent_name, session_id)
        ON DELETE CASCADE
    ) WITHOUT ROWID;

CREATE INDEX idx_session_usage_bucket_session
  ON session_usage_bucket(source_node_id, agent_name, session_id);

CREATE INDEX idx_session_usage_bucket_unpriced
  ON session_usage_bucket(source_node_id, agent_name, session_id, bucket_start, model, input_tokens, output_tokens, reasoning_tokens, cache_read_tokens, cache_create_tokens)
  WHERE cost_source = '' AND model <> '';

CREATE INDEX idx_session_usage_bucket_model
  ON session_usage_bucket(model, bucket_start, input_tokens, output_tokens, reasoning_tokens)
  WHERE model <> '';

CREATE TABLE message_tools (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      message_index INTEGER NOT NULL,
      tool_name TEXT NOT NULL,
      PRIMARY KEY (source_node_id, agent_name, session_id, message_index, tool_name),
      FOREIGN KEY (source_node_id, agent_name, session_id, message_index)
        REFERENCES messages(source_node_id, agent_name, session_id, message_index)
        ON DELETE CASCADE
    );

CREATE INDEX idx_message_tools_filter
      ON message_tools(tool_name, source_node_id, agent_name, session_id);

CREATE TABLE session_file_activity (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      project_identity_key TEXT NOT NULL,
      path TEXT NOT NULL,
      kind TEXT NOT NULL,
      count INTEGER NOT NULL,
      latest_time INTEGER NOT NULL,
      PRIMARY KEY (source_node_id, agent_name, session_id, project_identity_key, path, kind),
      FOREIGN KEY (source_node_id, agent_name, session_id)
        REFERENCES sessions(source_node_id, agent_name, session_id)
        ON DELETE CASCADE
    );

CREATE INDEX idx_file_activity_latest
      ON session_file_activity(latest_time DESC, count DESC, path);

CREATE INDEX idx_file_activity_agent_latest
      ON session_file_activity(agent_name, latest_time DESC, count DESC, path);

CREATE INDEX idx_file_activity_project_latest_ordered
      ON session_file_activity(project_identity_key, latest_time DESC, count DESC, path);

CREATE INDEX idx_file_activity_non_ascii_latest
      ON session_file_activity(latest_time DESC, count DESC, path)
      WHERE path GLOB '*[^ -~]*';

CREATE INDEX idx_file_activity_kind
      ON session_file_activity(kind, latest_time DESC, count DESC, path);

CREATE VIRTUAL TABLE session_file_activity_path_fts USING fts5(
      path,
      content='session_file_activity',
      content_rowid='rowid',
      tokenize='trigram'
    );

CREATE TRIGGER session_file_activity_path_ai
    AFTER INSERT ON session_file_activity BEGIN
      INSERT INTO session_file_activity_path_fts(rowid, path)
      VALUES (new.rowid, new.path);
    END;

CREATE TRIGGER session_file_activity_path_ad
    AFTER DELETE ON session_file_activity BEGIN
      INSERT INTO session_file_activity_path_fts(session_file_activity_path_fts, rowid, path)
      VALUES ('delete', old.rowid, old.path);
    END;

CREATE TRIGGER session_file_activity_path_au
    AFTER UPDATE OF path ON session_file_activity BEGIN
      INSERT INTO session_file_activity_path_fts(session_file_activity_path_fts, rowid, path)
      VALUES ('delete', old.rowid, old.path);
      INSERT INTO session_file_activity_path_fts(rowid, path)
      VALUES (new.rowid, new.path);
    END;

CREATE TABLE session_documents (
      source_node_id TEXT NOT NULL DEFAULT 'local',
      id INTEGER PRIMARY KEY AUTOINCREMENT,
      agent_name TEXT NOT NULL,
      session_id TEXT NOT NULL,
      title TEXT NOT NULL,
      content_hash TEXT NOT NULL,
      indexed_message_count INTEGER NOT NULL,
      detail_version TEXT NOT NULL DEFAULT '',
      indexed_at INTEGER NOT NULL,
      UNIQUE(source_node_id, agent_name, session_id)
    );

CREATE VIRTUAL TABLE message_fts USING fts5(
      content_text,
      code_tokens,
      content='',
      contentless_delete=1
    );

CREATE VIRTUAL TABLE session_title_fts USING fts5(
      title,
      code_tokens,
      content='',
      contentless_delete=1
    );

CREATE TABLE message_locator (
      message_rowid INTEGER PRIMARY KEY,
      session_rowid INTEGER NOT NULL,
      message_index INTEGER NOT NULL
    );

CREATE TRIGGER message_locator_ai
    AFTER INSERT ON messages BEGIN
      INSERT OR REPLACE INTO message_locator(message_rowid, session_rowid, message_index)
      SELECT new.rowid, s.rowid, new.message_index
      FROM sessions s
      WHERE s.source_node_id = new.source_node_id
        AND s.agent_name = new.agent_name
        AND s.session_id = new.session_id;
    END;

CREATE TRIGGER message_locator_ad
    AFTER DELETE ON messages BEGIN
      DELETE FROM message_locator WHERE message_rowid = old.rowid;
    END;

CREATE VIEW project_groups_v AS
      SELECT
        project_identity_kind AS identity_kind,
        project_identity_key AS identity_key,
        MIN(project_display_name) AS display_name,
        GROUP_CONCAT(DISTINCT agent_name) AS sources_csv,
        COUNT(*) AS session_count,
        MAX(activity_time) AS last_activity
      FROM sessions
      WHERE (parent_agent_name IS NULL OR parent_session_id IS NULL) AND (publication_id IS NULL)
      GROUP BY project_identity_kind, project_identity_key;
