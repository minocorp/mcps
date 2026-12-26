CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      JSONB NOT NULL,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE users (
    id          UUID PRIMARY KEY,
    email       TEXT NOT NULL UNIQUE,
    name        TEXT NOT NULL,
    role        TEXT NOT NULL CHECK (role IN ('admin', 'member')),
    groups      TEXT[] NOT NULL DEFAULT '{}',
    auth_source TEXT NOT NULL,
    external_id TEXT,
    disabled    BOOLEAN NOT NULL DEFAULT FALSE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    last_seen   TIMESTAMPTZ
);

CREATE TABLE servers (
    id              UUID PRIMARY KEY,
    slug            TEXT NOT NULL UNIQUE,
    display_name    TEXT NOT NULL,
    description     TEXT NOT NULL DEFAULT '',
    transport       TEXT NOT NULL CHECK (transport IN ('http', 'stdio')),
    url             TEXT,
    command         TEXT,
    args            TEXT[] NOT NULL DEFAULT '{}',
    cwd             TEXT,
    env_keys        TEXT[] NOT NULL DEFAULT '{}',
    auth_type       TEXT NOT NULL CHECK (auth_type IN ('none', 'header', 'oauth')),
    auth_scope      TEXT NOT NULL CHECK (auth_scope IN ('shared', 'personal')),
    oauth_config    JSONB NOT NULL DEFAULT '{}',
    access_mode     TEXT NOT NULL DEFAULT 'everyone' CHECK (access_mode IN ('everyone', 'admins', 'groups')),
    allowed_groups  TEXT[] NOT NULL DEFAULT '{}',
    enabled         BOOLEAN NOT NULL DEFAULT TRUE,
    timeout_ms      INTEGER NOT NULL DEFAULT 30000,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE credentials (
    id                UUID PRIMARY KEY,
    server_id         UUID NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    user_id           UUID REFERENCES users(id) ON DELETE CASCADE,
    kind              TEXT NOT NULL CHECK (kind IN ('header', 'oauth21')),
    encrypted_payload BYTEA NOT NULL,
    expires_at        TIMESTAMPTZ,
    scopes            TEXT,
    last_error        TEXT,
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX idx_cred_shared ON credentials(server_id) WHERE user_id IS NULL;
CREATE UNIQUE INDEX idx_cred_personal ON credentials(server_id, user_id) WHERE user_id IS NOT NULL;

CREATE TABLE upstream_oauth_states (
    state         TEXT PRIMARY KEY,
    server_id     UUID NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    user_id       UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    code_verifier BYTEA NOT NULL,
    return_to     TEXT NOT NULL,
    expires_at    TIMESTAMPTZ NOT NULL
);

CREATE TABLE oauth_clients (
    client_id     TEXT PRIMARY KEY,
    client_name   TEXT NOT NULL,
    redirect_uris TEXT[] NOT NULL,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE oauth_codes (
    code           TEXT PRIMARY KEY,
    client_id      TEXT NOT NULL REFERENCES oauth_clients(client_id) ON DELETE CASCADE,
    user_id        UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    redirect_uri   TEXT NOT NULL,
    code_challenge TEXT NOT NULL,
    expires_at     TIMESTAMPTZ NOT NULL
);

CREATE TABLE agent_sessions (
    id                 UUID PRIMARY KEY,
    client_id          TEXT NOT NULL REFERENCES oauth_clients(client_id) ON DELETE CASCADE,
    client_name        TEXT NOT NULL,
    user_id            UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    access_token_hash  TEXT NOT NULL UNIQUE,
    refresh_token_hash TEXT NOT NULL UNIQUE,
    access_expires_at  TIMESTAMPTZ NOT NULL,
    refresh_expires_at TIMESTAMPTZ NOT NULL,
    last_used_at       TIMESTAMPTZ,
    revoked_at         TIMESTAMPTZ,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE api_keys (
    id           UUID PRIMARY KEY,
    user_id      UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    name         TEXT NOT NULL,
    key_prefix   TEXT NOT NULL UNIQUE,
    key_hash     TEXT NOT NULL,
    last_used_at TIMESTAMPTZ,
    revoked_at   TIMESTAMPTZ,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE skill_sources (
    id             UUID PRIMARY KEY,
    slug           TEXT NOT NULL UNIQUE,
    source_type    TEXT NOT NULL CHECK (source_type IN ('git', 'upstream')),
    repo_url       TEXT,
    branch         TEXT DEFAULT 'main',
    server_id      UUID REFERENCES servers(id) ON DELETE CASCADE,
    encrypted_auth BYTEA,
    access_mode    TEXT NOT NULL DEFAULT 'everyone' CHECK (access_mode IN ('everyone', 'admins', 'groups')),
    allowed_groups TEXT[] NOT NULL DEFAULT '{}',
    enabled        BOOLEAN NOT NULL DEFAULT TRUE,
    last_synced_at TIMESTAMPTZ,
    last_commit    TEXT,
    last_error     TEXT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE skill_files (
    source_id   UUID NOT NULL REFERENCES skill_sources(id) ON DELETE CASCADE,
    skill_name  TEXT NOT NULL,
    rel_path    TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    content     TEXT NOT NULL,
    byte_size   INTEGER NOT NULL,
    sha256      TEXT NOT NULL,
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (source_id, skill_name, rel_path)
);

CREATE TABLE catalog_cache (
    server_id      UUID NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    scope_key      TEXT NOT NULL,
    tools          JSONB NOT NULL DEFAULT '[]',
    resources      JSONB NOT NULL DEFAULT '[]',
    prompts        JSONB NOT NULL DEFAULT '[]',
    schema_hash    TEXT NOT NULL,
    fetched_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    PRIMARY KEY (server_id, scope_key)
);

CREATE TABLE tool_overrides (
    server_id UUID NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    tool_name TEXT NOT NULL,
    enabled   BOOLEAN NOT NULL DEFAULT TRUE,
    PRIMARY KEY (server_id, tool_name)
);

CREATE TABLE rules (
    id               UUID PRIMARY KEY,
    target_role      TEXT NOT NULL DEFAULT '*' CHECK (target_role IN ('*', 'admin', 'member')),
    target_group     TEXT,
    server_glob      TEXT NOT NULL,
    tool_glob        TEXT NOT NULL,
    destructive_only BOOLEAN NOT NULL DEFAULT FALSE,
    action           TEXT NOT NULL CHECK (action IN ('allow', 'ask', 'deny')),
    approver_role    TEXT NOT NULL DEFAULT 'self_or_admin' CHECK (approver_role IN ('self_or_admin', 'admin')),
    note             TEXT NOT NULL DEFAULT '',
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE approvals (
    id             UUID PRIMARY KEY,
    requester_id   UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    agent_name     TEXT NOT NULL,
    server_id      UUID NOT NULL REFERENCES servers(id) ON DELETE CASCADE,
    tool_name      TEXT NOT NULL,
    args_hash      TEXT,
    args_preview   JSONB,
    reason         TEXT NOT NULL DEFAULT '',
    status         TEXT NOT NULL CHECK (status IN ('pending', 'approved', 'denied', 'expired', 'consumed')),
    decided_by     UUID REFERENCES users(id) ON DELETE SET NULL,
    decision_note  TEXT,
    expires_at     TIMESTAMPTZ NOT NULL,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
    decided_at     TIMESTAMPTZ
);
CREATE INDEX idx_approvals_pending ON approvals(status, expires_at) WHERE status = 'pending';
CREATE INDEX idx_approvals_active ON approvals(requester_id, server_id, tool_name, expires_at) WHERE status = 'approved';

CREATE TABLE activity (
    id            BIGSERIAL PRIMARY KEY,
    user_id       UUID REFERENCES users(id) ON DELETE SET NULL,
    user_email    TEXT,
    agent_name    TEXT NOT NULL,
    server_slug   TEXT NOT NULL,
    tool_name     TEXT NOT NULL,
    status        TEXT NOT NULL CHECK (status IN ('ok', 'error', 'denied', 'auth_required', 'pending_approval', 'timeout')),
    duration_ms   INTEGER NOT NULL,
    approval_id   UUID REFERENCES approvals(id) ON DELETE SET NULL,
    args_redacted JSONB,
    error_message TEXT,
    trace_id      TEXT,
    created_at    TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX idx_activity_created ON activity(created_at DESC);
CREATE INDEX idx_activity_server ON activity(server_slug, created_at DESC);
CREATE INDEX idx_activity_user ON activity(user_id, created_at DESC);
