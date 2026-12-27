CREATE TABLE oauth_providers (
    slug                       TEXT PRIMARY KEY,
    display_name               TEXT NOT NULL,
    authorization_endpoint     TEXT,
    token_endpoint             TEXT,
    issuer                     TEXT,
    client_id                  TEXT,
    encrypted_client_secret    TEXT,
    default_extra_auth_params  JSONB NOT NULL DEFAULT '{}',
    omit_resource_param        BOOLEAN NOT NULL DEFAULT FALSE,
    token_endpoint_auth_method TEXT,
    setup_url                  TEXT,
    created_at                 TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at                 TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE provider_credentials (
    id                UUID PRIMARY KEY,
    provider_slug     TEXT NOT NULL,
    user_id           UUID REFERENCES users(id) ON DELETE CASCADE,
    encrypted_payload BYTEA NOT NULL,
    expires_at        TIMESTAMPTZ,
    scopes            TEXT,
    last_error        TEXT,
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX idx_prov_cred_shared ON provider_credentials(provider_slug) WHERE user_id IS NULL;
CREATE UNIQUE INDEX idx_prov_cred_personal ON provider_credentials(provider_slug, user_id) WHERE user_id IS NOT NULL;

ALTER TABLE servers
    DROP CONSTRAINT servers_transport_check,
    ADD CONSTRAINT servers_transport_check CHECK (transport IN ('http', 'stdio', 'builtin')),
    ADD COLUMN oauth_provider TEXT,
    ADD COLUMN extra_headers  JSONB NOT NULL DEFAULT '{}',
    ADD COLUMN builtin_kind   TEXT,
    ADD COLUMN builtin_config JSONB NOT NULL DEFAULT '{}',
    ADD COLUMN oauth_env_var  TEXT;
