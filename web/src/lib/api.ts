export type Role = 'admin' | 'member';
export type TransportKind = 'http' | 'stdio' | 'builtin';
export type AuthType = 'none' | 'header' | 'oauth';
export type AuthScope = 'shared' | 'personal';
export type AccessMode = 'everyone' | 'admins' | 'groups';
export type ConnectionStatus = 'connected' | 'needs_login' | 'expiring' | 'error' | 'disabled';
export type RuleAction = 'allow' | 'ask' | 'deny';
export type ApproverRole = 'self_or_admin' | 'admin';
export type ApprovalStatus = 'pending' | 'approved' | 'denied' | 'expired' | 'consumed';
export type ActivityStatus = 'ok' | 'error' | 'denied' | 'auth_required' | 'pending_approval' | 'timeout';

export interface User {
  id: string;
  email: string;
  name: string;
  role: Role;
  groups: string[];
  auth_source: string;
  disabled: boolean;
  created_at: string;
  last_seen: string | null;
}

export interface MeResponse {
  user: User;
  auth_mode: 'local' | 'cloudflare' | 'oidc';
  public_url: string;
  mcp_url: string;
  allow_stdio: boolean;
}

export interface OAuthServerConfig {
  client_id?: string | null;
  client_secret?: string | null;
  scopes?: string[];
  resource_url?: string | null;
  extra_auth_params?: Record<string, string>;
  omit_resource_param?: boolean;
}

export interface Server {
  id: string;
  slug: string;
  display_name: string;
  description: string;
  transport: TransportKind;
  url: string | null;
  command: string | null;
  args: string[];
  cwd: string | null;
  env_keys: string[];
  auth_type: AuthType;
  auth_scope: AuthScope;
  oauth_config?: OAuthServerConfig;
  oauth_provider?: string | null;
  extra_headers?: Record<string, string>;
  builtin_kind?: string | null;
  builtin_config?: Record<string, unknown>;
  oauth_env_var?: string | null;
  access_mode: AccessMode;
  allowed_groups: string[];
  enabled: boolean;
  timeout_ms: number;
  created_at: string;
  updated_at: string;
}

export interface ServerView {
  server: Server;
  status: ConnectionStatus;
  tool_count: number;
  expires_at: string | null;
  last_error: string | null;
}

export interface CachedTool {
  name: string;
  description: string | null;
  input_schema: Record<string, unknown>;
  destructive_hint: boolean;
  read_only_hint: boolean;
}

export interface VisibleTool {
  server_id: string;
  server_slug: string;
  enabled: boolean;
  tool: CachedTool;
}

export interface SkillSource {
  id: string;
  slug: string;
  source_type: 'git' | 'upstream';
  repo_url: string | null;
  branch: string | null;
  access_mode: AccessMode;
  allowed_groups: string[];
  enabled: boolean;
  last_synced_at: string | null;
  last_commit: string | null;
  last_error: string | null;
  created_at: string;
}

export interface SkillFile {
  source_id: string;
  source_slug: string;
  skill_name: string;
  rel_path: string;
  description: string;
  content: string;
  byte_size: number;
  sha256: string;
  updated_at: string;
}

export interface Rule {
  id: string;
  target_role: string;
  target_group: string | null;
  server_glob: string;
  tool_glob: string;
  destructive_only: boolean;
  action: RuleAction;
  approver_role: ApproverRole;
  note: string;
  created_at: string;
}

export interface Approval {
  id: string;
  requester_id: string;
  requester_email: string | null;
  agent_name: string;
  server_id: string;
  server_slug: string | null;
  tool_name: string;
  args_hash: string | null;
  args_preview: Record<string, unknown> | null;
  reason: string;
  status: ApprovalStatus;
  decision_note: string | null;
  expires_at: string;
  created_at: string;
  decided_at: string | null;
}

export interface ActivityRecord {
  id: number;
  user_id: string | null;
  user_email: string | null;
  agent_name: string;
  server_slug: string;
  tool_name: string;
  status: ActivityStatus;
  duration_ms: number;
  approval_id: string | null;
  args_redacted: Record<string, unknown> | null;
  error_message: string | null;
  trace_id: string | null;
  created_at: string;
}

export interface ApiKeySummary {
  id: string;
  user_id: string;
  name: string;
  key_prefix: string;
  last_used_at: string | null;
  revoked_at: string | null;
  created_at: string;
}

export interface AgentSessionSummary {
  id: string;
  client_id: string;
  client_name: string;
  user_id: string;
  last_used_at: string | null;
  revoked_at: string | null;
  created_at: string;
}

export interface ParamSpec {
  key: string;
  label: string;
  placeholder: string;
  default?: string | null;
  required: boolean;
  description?: string | null;
}

export interface EndpointVariant {
  id: string;
  label: string;
  url: string;
}

export interface ScopePreset {
  id: string;
  label: string;
  scopes: string[];
}

export interface CuratedServer {
  slug: string;
  name: string;
  category: string;
  transport: TransportKind;
  url: string;
  url_template?: string | null;
  url_params?: ParamSpec[];
  variants?: EndpointVariant[];
  command?: string | null;
  args?: string[];
  builtin_kind?: string | null;
  config_params?: ParamSpec[];
  auth_type: AuthType;
  auth_scope: AuthScope;
  oauth_provider?: string | null;
  default_scopes?: string[];
  scope_presets?: ScopePreset[];
  header_name?: string | null;
  header_prefix?: string | null;
  extra_header_params?: ParamSpec[];
  oauth_env_var?: string | null;
  description: string;
  homepage: string;
  brand_color: string;
  brand_color_dark?: string | null;
  brand_mono: boolean;
  icon?: string | null;
  featured: boolean;
  oauth_manual_client?: boolean;
  oauth_app_url?: string | null;
  oauth_env_configured?: boolean;
  suite?: string | null;
  tags: string[];
}

export interface CategoryDef {
  id: string;
  label: string;
}

export interface SuiteDef {
  id: string;
  name: string;
  description: string;
  icon: string;
  brand_color: string;
  oauth_provider?: string | null;
  unified_oauth: boolean;
  default_selected: string[];
  provider_configured: boolean;
}

export interface OAuthProviderView {
  slug: string;
  display_name: string;
  configured: boolean;
  source: 'database' | 'env' | 'none';
  client_id: string | null;
  has_secret: boolean;
  authorization_endpoint: string | null;
  token_endpoint: string | null;
  issuer: string | null;
  omit_resource_param: boolean;
  default_extra_auth_params: Record<string, string>;
  setup_url: string | null;
  notes: string;
  env_prefix: string;
}

export interface DirectoryResponse {
  servers: CuratedServer[];
  categories: CategoryDef[];
  suites: SuiteDef[];
}

export interface RegistryServer {
  registry_name: string;
  slug: string;
  name: string;
  description: string;
  url: string;
  homepage: string | null;
  version: string | null;
}

export interface RegistrySearchResponse {
  servers: RegistryServer[];
  next_cursor: string | null;
  warning?: string | null;
}

export class ApiHttpError extends Error {
  status: number;

  constructor(message: string, status: number) {
    super(message);
    this.name = 'ApiHttpError';
    this.status = status;
  }
}

export async function apiFetch<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    credentials: 'same-origin',
    headers: {
      'content-type': 'application/json',
      ...(init?.headers ?? {}),
    },
    ...init,
  });

  if (res.status === 204) {
    return undefined as T;
  }

  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    const message = typeof data?.error === 'string' ? data.error : `Request failed (${res.status})`;
    throw new ApiHttpError(message, res.status);
  }
  return data as T;
}
