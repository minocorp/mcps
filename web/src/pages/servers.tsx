import { useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  ArrowRight,
  Compass,
  ExternalLink,
  Eye,
  EyeOff,
  KeyRound,
  Plug,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  SlidersHorizontal,
  Trash2,
  Unlink,
  Wrench,
  X,
} from 'lucide-react';
import { toast } from 'sonner';
import {
  type AccessMode,
  type AuthScope,
  type AuthType,
  type MeResponse,
  type ServerView,
  type TransportKind,
  apiFetch,
} from '@/lib/api';
import { cn } from '@/lib/cn';
import { Button } from '@/components/ui/button';
import { ConfirmDialog } from '@/components/ui/confirm-dialog';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Input, Textarea } from '@/components/ui/input';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { Sheet, SheetContent } from '@/components/ui/sheet';
import { Switch } from '@/components/ui/switch';
import { BrandIcon } from '@/components/mcps/brand-icon';
import { SnippetBox } from '@/components/mcps/snippet-box';
import { ConnectionStatusDot } from '@/components/mcps/status-dot';

type StatusFilter = 'all' | 'connected' | 'needs_setup' | 'disabled';

function deriveSlugFromUrl(raw: string): string {
  try {
    const host = new URL(raw).hostname.toLowerCase();
    const parts = host.split('.').filter((p) => p !== 'mcp' && p !== 'api' && p !== 'www');
    const base = parts[0] ?? host;
    return base
      .replace(/[^a-z0-9]+/g, '-')
      .replace(/^-+|-+$/g, '')
      .slice(0, 48);
  } catch {
    return '';
  }
}

function authLabel(auth: AuthType): string {
  if (auth === 'oauth') return 'OAuth';
  if (auth === 'header') return 'API Key';
  return 'Open';
}

function serverEndpoint(view: ServerView): string {
  const { server } = view;
  if (server.url) return server.url;
  if (server.builtin_kind) return `builtin://${server.builtin_kind}`;
  return `${server.command ?? ''} ${server.args.join(' ')}`.trim();
}

export function ServersPage({
  me,
  search,
  onNavigate,
}: {
  me: MeResponse;
  search: string;
  onNavigate: (path: string, replace?: boolean) => void;
}) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';

  const [query, setQuery] = useState('');
  const [statusFilter, setStatusFilter] = useState<StatusFilter>('all');
  const [detailSlug, setDetailSlug] = useState<string | null>(null);

  const [addOpen, setAddOpen] = useState(false);
  const [secretTarget, setSecretTarget] = useState<ServerView | null>(null);
  const [secretHeaderName, setSecretHeaderName] = useState('Authorization');
  const [secretHeaderValue, setSecretHeaderValue] = useState('');
  const [showSecret, setShowSecret] = useState(false);
  const [oauthTarget, setOauthTarget] = useState<ServerView | null>(null);
  const [oauthClientId, setOauthClientId] = useState('');
  const [oauthClientSecret, setOauthClientSecret] = useState('');
  const [oauthScopes, setOauthScopes] = useState('');
  const [oauthOmitResource, setOauthOmitResource] = useState(false);
  const [oauthAutoPrompted, setOauthAutoPrompted] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<ServerView | null>(null);
  const [disconnectTarget, setDisconnectTarget] = useState<ServerView | null>(null);
  const [refreshingSlug, setRefreshingSlug] = useState<string | null>(null);

  const [slug, setSlug] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [transport, setTransport] = useState<TransportKind>('http');
  const [url, setUrl] = useState('');
  const [command, setCommand] = useState('');
  const [args, setArgs] = useState('');
  const [authType, setAuthType] = useState<AuthType>('oauth');
  const [authScope, setAuthScope] = useState<AuthScope>('personal');
  const [accessMode, setAccessMode] = useState<AccessMode>('everyone');
  const [allowedGroups, setAllowedGroups] = useState('');

  const resetCustomForm = () => {
    setSlug('');
    setDisplayName('');
    setTransport('http');
    setUrl('');
    setCommand('');
    setArgs('');
    setAuthType('oauth');
    setAuthScope('personal');
    setAccessMode('everyone');
    setAllowedGroups('');
  };

  const openCustomDialog = (prefillUrl?: string) => {
    resetCustomForm();
    if (prefillUrl) {
      setUrl(prefillUrl);
      const derived = deriveSlugFromUrl(prefillUrl);
      setSlug(derived);
      setDisplayName(derived ? derived.charAt(0).toUpperCase() + derived.slice(1) : '');
    }
    setAddOpen(true);
  };

  const openSecretDialog = (view: ServerView) => {
    setSecretHeaderName('Authorization');
    setSecretHeaderValue('');
    setShowSecret(false);
    setSecretTarget(view);
  };

  const openOAuthDialog = (view: ServerView, prompted = false) => {
    setOauthClientId(view.server.oauth_config?.client_id ?? '');
    setOauthClientSecret('');
    setOauthScopes((view.server.oauth_config?.scopes ?? []).join(' '));
    setOauthOmitResource(Boolean(view.server.oauth_config?.omit_resource_param));
    setOauthAutoPrompted(prompted);
    setOauthTarget(view);
  };

  const { data, isLoading } = useQuery({
    queryKey: ['servers'],
    queryFn: () => apiFetch<{ servers: ServerView[] }>('/api/v1/servers'),
  });

  useEffect(() => {
    const params = new URLSearchParams(search);
    const slugParam = params.get('configure_oauth');
    if (!slugParam || !data?.servers) return;
    const match = data.servers.find((v) => v.server.slug === slugParam);
    if (match) {
      openOAuthDialog(match, true);
    }
    params.delete('configure_oauth');
    const qs = params.toString();
    onNavigate(`/servers${qs ? `?${qs}` : ''}`, true);
  }, [search, data?.servers, onNavigate]);

  const createMutation = useMutation({
    mutationFn: () =>
      apiFetch('/api/v1/servers', {
        method: 'POST',
        body: JSON.stringify({
          slug: slug.trim(),
          display_name: displayName.trim() || slug.trim(),
          transport,
          url: transport === 'http' ? url.trim() : null,
          command: transport === 'stdio' ? command.trim() : null,
          args: transport === 'stdio' ? args.split(/\s+/).filter(Boolean) : [],
          auth_type: authType,
          auth_scope: authScope,
          access_mode: accessMode,
          allowed_groups: allowedGroups
            .split(',')
            .map((g) => g.trim())
            .filter(Boolean),
        }),
      }),
    onSuccess: () => {
      toast.success('Server added');
      setAddOpen(false);
      resetCustomForm();
      void qc.invalidateQueries({ queryKey: ['servers'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const refreshMutation = useMutation({
    mutationFn: async (s: string) => {
      setRefreshingSlug(s);
      return apiFetch<{ tool_count: number }>(`/api/v1/servers/${s}/refresh`, { method: 'POST' });
    },
    onSuccess: (res, s) => {
      toast.success(`Refreshed ${s} (${res.tool_count} tools)`);
      void qc.invalidateQueries({ queryKey: ['servers'] });
      void qc.invalidateQueries({ queryKey: ['tools'] });
    },
    onError: (e: Error) => toast.error(e.message),
    onSettled: () => setRefreshingSlug(null),
  });

  const toggleMutation = useMutation({
    mutationFn: ({ s, enabled }: { s: string; enabled: boolean }) =>
      apiFetch(`/api/v1/servers/${s}`, {
        method: 'PATCH',
        body: JSON.stringify({ enabled }),
      }),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['servers'] }),
    onError: (e: Error) => toast.error(e.message),
  });

  const deleteMutation = useMutation({
    mutationFn: (s: string) => apiFetch(`/api/v1/servers/${s}`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Server deleted');
      setDeleteTarget(null);
      setDetailSlug(null);
      void qc.invalidateQueries({ queryKey: ['servers'] });
      void qc.invalidateQueries({ queryKey: ['tools'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const disconnectMutation = useMutation({
    mutationFn: (s: string) => apiFetch(`/api/v1/servers/${s}/credential`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Credential removed');
      setDisconnectTarget(null);
      void qc.invalidateQueries({ queryKey: ['servers'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const saveSecretMutation = useMutation({
    mutationFn: () => {
      if (!secretTarget) {
        return Promise.resolve();
      }
      return apiFetch(`/api/v1/servers/${secretTarget.server.slug}/secret`, {
        method: 'PUT',
        body: JSON.stringify({
          headers: { [secretHeaderName.trim() || 'Authorization']: secretHeaderValue.trim() },
        }),
      });
    },
    onSuccess: () => {
      toast.success('Credential saved');
      setSecretTarget(null);
      setSecretHeaderValue('');
      void qc.invalidateQueries({ queryKey: ['servers'] });
      void qc.invalidateQueries({ queryKey: ['tools'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const saveOAuthConfigMutation = useMutation({
    mutationFn: async (connectAfter: boolean) => {
      if (!oauthTarget) return { connectSlug: null as string | null };
      const targetSlug = oauthTarget.server.slug;
      await apiFetch(`/api/v1/servers/${encodeURIComponent(targetSlug)}`, {
        method: 'PATCH',
        body: JSON.stringify({
          oauth_config: {
            client_id: oauthClientId.trim() || null,
            client_secret: oauthClientSecret.trim() || null,
            scopes: oauthScopes
              .split(/[\s,]+/)
              .map((s) => s.trim())
              .filter(Boolean),
            omit_resource_param: oauthOmitResource,
          },
        }),
      });
      return { connectSlug: connectAfter ? targetSlug : null };
    },
    onSuccess: async (res) => {
      await qc.invalidateQueries({ queryKey: ['servers'] });
      setOauthTarget(null);
      if (res.connectSlug) {
        window.location.href = `/auth/upstream/${encodeURIComponent(res.connectSlug)}/start?return_to=/servers`;
        return;
      }
      toast.success('OAuth settings saved');
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const servers = data?.servers ?? [];
  const detailView = detailSlug
    ? (servers.find((v) => v.server.slug === detailSlug) ?? null)
    : null;

  const stats = useMemo(() => {
    let connected = 0;
    let needsSetup = 0;
    let disabled = 0;
    let totalTools = 0;
    for (const v of servers) {
      totalTools += v.tool_count;
      if (!v.server.enabled) disabled += 1;
      else if (v.status === 'connected') connected += 1;
      else needsSetup += 1;
    }
    return { connected, needsSetup, disabled, totalTools };
  }, [servers]);

  const filteredServers = useMemo(() => {
    const q = query.trim().toLowerCase();
    return servers.filter((v) => {
      if (statusFilter === 'connected' && (!v.server.enabled || v.status !== 'connected')) {
        return false;
      }
      if (statusFilter === 'needs_setup' && (!v.server.enabled || v.status === 'connected')) {
        return false;
      }
      if (statusFilter === 'disabled' && v.server.enabled) {
        return false;
      }
      if (!q) return true;
      return (
        v.server.display_name.toLowerCase().includes(q) ||
        v.server.slug.toLowerCase().includes(q) ||
        serverEndpoint(v).toLowerCase().includes(q)
      );
    });
  }, [servers, query, statusFilter]);

  const canCreateCustom =
    Boolean(slug.trim()) &&
    (transport === 'http' ? Boolean(url.trim()) : Boolean(command.trim()));

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
            Servers
          </h1>
          <p className="mt-1 text-xs text-[var(--fg-muted)]">
            {servers.length === 0 ? (
              'Connect upstream MCP servers once and serve them through one unified endpoint.'
            ) : (
              <span className="inline-flex flex-wrap items-center gap-x-2 gap-y-0.5">
                <span>
                  {stats.connected} connected
                </span>
                {stats.needsSetup > 0 && (
                  <>
                    <span className="text-[var(--fg-subtle)]">·</span>
                    <span className="text-[var(--status-warn)]">
                      {stats.needsSetup} need setup
                    </span>
                  </>
                )}
                <span className="text-[var(--fg-subtle)]">·</span>
                <span className="font-mono">{stats.totalTools} tools</span>
              </span>
            )}
          </p>
        </div>
        {isAdmin && (
          <div className="flex items-center gap-2">
            <Button variant="outline" onClick={() => openCustomDialog()}>
              <Plus className="h-3.5 w-3.5" />
              Custom URL
            </Button>
            <Button variant="primary" onClick={() => onNavigate('/directory')}>
              <Compass className="h-3.5 w-3.5" />
              Add servers
            </Button>
          </div>
        )}
      </div>

      {isLoading && (
        <div className="space-y-3 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-4">
          <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
          <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
        </div>
      )}

      {!isLoading && servers.length === 0 && (
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-5 space-y-4">
            <div className="space-y-1">
              <div className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-subtle)]">
                Step 1
              </div>
              <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                Add your first MCP servers
              </h2>
              <p className="text-xs leading-relaxed text-[var(--fg-muted)]">
                Install one-click suites like Google Workspace or pick from 350+ curated remote,
                built-in Rust, and container servers.
              </p>
            </div>
            {isAdmin ? (
              <div className="flex flex-wrap items-center gap-2">
                <Button variant="primary" size="sm" onClick={() => onNavigate('/directory')}>
                  <Compass className="h-3.5 w-3.5" />
                  Browse Directory
                </Button>
                <Button variant="outline" size="sm" onClick={() => openCustomDialog()}>
                  <Plus className="h-3.5 w-3.5" />
                  Custom URL
                </Button>
              </div>
            ) : (
              <p className="text-xs text-[var(--fg-subtle)]">
                Ask a workspace admin to register servers for your team.
              </p>
            )}
          </div>

          <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-5 space-y-4">
            <div className="space-y-1">
              <div className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-subtle)]">
                Step 2
              </div>
              <h2 className="text-[14px] font-semibold text-[var(--fg)]">
                Connect your coding agents
              </h2>
              <p className="text-xs leading-relaxed text-[var(--fg-muted)]">
                Point Claude Code, Cursor, Codex, or Antigravity to one URL and sign in once with
                OAuth 2.1.
              </p>
            </div>
            <SnippetBox value={me.mcp_url} compact />
            <Button variant="outline" size="sm" onClick={() => onNavigate('/connect')}>
              <Plug className="h-3.5 w-3.5" />
              Open setup guides
              <ArrowRight className="h-3 w-3" />
            </Button>
          </div>
        </div>
      )}

      {!isLoading && servers.length > 0 && (
        <div className="space-y-3">
          <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
            <div className="no-scrollbar flex items-center gap-1 overflow-x-auto">
              {(
                [
                  ['all', `All (${servers.length})`],
                  ['connected', `Connected (${stats.connected})`],
                  ['needs_setup', `Needs setup (${stats.needsSetup})`],
                  ['disabled', `Disabled (${stats.disabled})`],
                ] as const
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  onClick={() => setStatusFilter(id)}
                  className={cn(
                    'whitespace-nowrap rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer',
                    statusFilter === id
                      ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
                      : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
                  )}
                >
                  {label}
                </button>
              ))}
            </div>
            <div className="relative sm:w-64">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--fg-muted)]" />
              <Input
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Filter servers..."
                className="pl-8 pr-8"
              />
              {query && (
                <button
                  type="button"
                  onClick={() => setQuery('')}
                  aria-label="Clear filter"
                  className="absolute right-2 top-1/2 -translate-y-1/2 rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>

          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {filteredServers.length === 0 ? (
              <div className="px-6 py-10 text-center text-xs text-[var(--fg-muted)]">
                No servers match the current filter.
              </div>
            ) : (
              filteredServers.map((view) => {
                const { server } = view;
                const canManageCred = server.auth_scope === 'personal' || isAdmin;
                const needsAction = view.status === 'needs_login' || view.status === 'error';
                const accessLabel =
                  server.access_mode === 'admins'
                    ? 'Admins only'
                    : server.access_mode === 'groups'
                      ? server.allowed_groups.join(', ')
                      : null;

                return (
                  <div
                    key={server.id}
                    role="button"
                    tabIndex={0}
                    onClick={() => setDetailSlug(server.slug)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        setDetailSlug(server.slug);
                      }
                    }}
                    className={cn(
                      'flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between transition-colors hover:bg-[var(--surface-hover)]/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)] cursor-pointer',
                      !server.enabled && 'opacity-65',
                    )}
                  >
                    <div className="flex min-w-0 items-center gap-3">
                      <BrandIcon
                        slug={server.slug}
                        url={server.url}
                        name={server.display_name}
                        size="sm"
                      />
                      <div className="min-w-0 space-y-0.5">
                        <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                          <span className="truncate text-[13px] font-medium text-[var(--fg)]">
                            {server.display_name}
                          </span>
                          <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                            {server.slug}
                          </span>
                          <ConnectionStatusDot status={view.status} />
                        </div>
                        <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs text-[var(--fg-muted)]">
                          <span>{authLabel(server.auth_type)}</span>
                          <span className="text-[var(--fg-subtle)]">·</span>
                          <span className="capitalize">{server.auth_scope}</span>
                          {server.transport !== 'http' && (
                            <>
                              <span className="text-[var(--fg-subtle)]">·</span>
                              <span>{server.transport === 'builtin' ? 'Built-in' : 'stdio'}</span>
                            </>
                          )}
                          <span className="text-[var(--fg-subtle)]">·</span>
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onNavigate(`/tools?server=${encodeURIComponent(server.slug)}`);
                            }}
                            className="font-mono text-[11px] text-[var(--fg-muted)] transition-colors hover:text-[var(--fg)] hover:underline underline-offset-2 cursor-pointer"
                          >
                            {view.tool_count} {view.tool_count === 1 ? 'tool' : 'tools'}
                          </button>
                          {accessLabel && (
                            <>
                              <span className="text-[var(--fg-subtle)]">·</span>
                              <span>{accessLabel}</span>
                            </>
                          )}
                        </div>
                        {view.last_error && (
                          <div className="truncate text-xs text-[var(--status-error)]">
                            {view.last_error}
                          </div>
                        )}
                      </div>
                    </div>

                    <div
                      className="flex items-center gap-2 shrink-0"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {server.auth_type === 'oauth' && canManageCred && needsAction && (
                        <Button variant="primary" size="sm" asChild>
                          <a href={`/auth/upstream/${server.slug}/start?return_to=/servers`}>
                            <ExternalLink className="h-3 w-3" />
                            Connect
                          </a>
                        </Button>
                      )}
                      {server.auth_type === 'header' && canManageCred && needsAction && (
                        <Button
                          variant="primary"
                          size="sm"
                          onClick={() => openSecretDialog(view)}
                        >
                          <KeyRound className="h-3 w-3" />
                          Set key
                        </Button>
                      )}
                      {isAdmin && (
                        <Switch
                          checked={server.enabled}
                          aria-label={`Enable ${server.display_name}`}
                          onCheckedChange={(enabled) =>
                            toggleMutation.mutate({ s: server.slug, enabled })
                          }
                        />
                      )}
                      <Button
                        variant="ghost"
                        size="icon"
                        onClick={() => setDetailSlug(server.slug)}
                        aria-label={`Manage ${server.display_name}`}
                        title="Manage server"
                      >
                        <SlidersHorizontal className="h-3.5 w-3.5" />
                      </Button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>
      )}

      <Sheet open={detailView !== null} onOpenChange={(o) => !o && setDetailSlug(null)}>
        {detailView && (
          <SheetContent
            title={detailView.server.display_name}
            subtitle={detailView.server.slug}
            subtitleMono
            footer={
              <div className="flex items-center justify-between gap-2">
                {isAdmin ? (
                  <Button
                    variant="danger"
                    size="sm"
                    onClick={() => setDeleteTarget(detailView)}
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                    Delete server
                  </Button>
                ) : (
                  <span />
                )}
                <Button variant="outline" size="sm" onClick={() => setDetailSlug(null)}>
                  Done
                </Button>
              </div>
            }
          >
            {(() => {
              const { server } = detailView;
              const canManageCred = server.auth_scope === 'personal' || isAdmin;
              const isRefreshing = refreshingSlug === server.slug;
              return (
                <div className="space-y-5 text-xs">
                  <div className="grid grid-cols-2 gap-3 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3.5">
                    <div>
                      <div className="text-[11px] text-[var(--fg-muted)]">Status</div>
                      <div className="mt-1">
                        <ConnectionStatusDot status={detailView.status} />
                      </div>
                    </div>
                    <div>
                      <div className="text-[11px] text-[var(--fg-muted)]">Tools</div>
                      <div className="mt-1">
                        <button
                          type="button"
                          onClick={() => {
                            setDetailSlug(null);
                            onNavigate(`/tools?server=${encodeURIComponent(server.slug)}`);
                          }}
                          className="inline-flex items-center gap-1 font-mono text-[var(--fg)] hover:underline underline-offset-2 cursor-pointer"
                        >
                          <Wrench className="h-3 w-3 text-[var(--fg-muted)]" />
                          {detailView.tool_count} tools
                        </button>
                      </div>
                    </div>
                    <div>
                      <div className="text-[11px] text-[var(--fg-muted)]">Authentication</div>
                      <div className="mt-1 capitalize text-[var(--fg)]">
                        {authLabel(server.auth_type)} · {server.auth_scope}
                      </div>
                    </div>
                    <div>
                      <div className="text-[11px] text-[var(--fg-muted)]">Transport &amp; Access</div>
                      <div className="mt-1 capitalize text-[var(--fg)]">
                        {server.transport} · {server.access_mode}
                      </div>
                    </div>
                  </div>

                  <SnippetBox
                    label={
                      server.transport === 'builtin'
                        ? 'Built-in connector'
                        : server.transport === 'stdio'
                          ? 'Container command'
                          : 'Endpoint URL'
                    }
                    value={serverEndpoint(detailView)}
                    compact
                  />

                  {detailView.last_error && (
                    <div className="rounded-md border border-[var(--status-error)]/30 bg-[var(--status-error)]/10 p-3 font-mono text-[11px] text-[var(--status-error)] break-words">
                      {detailView.last_error}
                    </div>
                  )}

                  <div className="space-y-2 border-t border-[var(--border)] pt-4">
                    <div className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                      Actions
                    </div>
                    <div className="flex flex-wrap gap-2">
                      {server.auth_type === 'oauth' && canManageCred && (
                        <Button
                          variant={detailView.status === 'connected' ? 'outline' : 'primary'}
                          size="sm"
                          asChild
                        >
                          <a href={`/auth/upstream/${server.slug}/start?return_to=/servers`}>
                            <ExternalLink className="h-3.5 w-3.5" />
                            {detailView.status === 'connected' ? 'Reconnect OAuth' : 'Connect OAuth'}
                          </a>
                        </Button>
                      )}
                      {server.auth_type === 'header' && canManageCred && (
                        <Button
                          variant={detailView.status === 'connected' ? 'outline' : 'primary'}
                          size="sm"
                          onClick={() => openSecretDialog(detailView)}
                        >
                          <KeyRound className="h-3.5 w-3.5" />
                          {detailView.status === 'connected' ? 'Update API key' : 'Set API key'}
                        </Button>
                      )}
                      {detailView.status === 'connected' && (
                        <Button
                          variant="outline"
                          size="sm"
                          disabled={isRefreshing}
                          onClick={() => refreshMutation.mutate(server.slug)}
                        >
                          <RefreshCw
                            className={`h-3.5 w-3.5 ${isRefreshing ? 'animate-spin' : ''}`}
                          />
                          {isRefreshing ? 'Refreshing...' : 'Refresh tools'}
                        </Button>
                      )}
                      {server.auth_type === 'oauth' && isAdmin && (
                        <Button
                          variant="outline"
                          size="sm"
                          onClick={() => openOAuthDialog(detailView)}
                        >
                          <Settings2 className="h-3.5 w-3.5" />
                          OAuth settings
                        </Button>
                      )}
                      {server.auth_type !== 'none' &&
                        detailView.status !== 'needs_login' &&
                        canManageCred && (
                          <Button
                            variant="ghost"
                            size="sm"
                            onClick={() => setDisconnectTarget(detailView)}
                          >
                            <Unlink className="h-3.5 w-3.5" />
                            Disconnect
                          </Button>
                        )}
                    </div>
                  </div>
                </div>
              );
            })()}
          </SheetContent>
        )}
      </Sheet>

      <Dialog open={addOpen} onOpenChange={setAddOpen}>
        <DialogContent
          title="Add custom server"
          description="Register an HTTP or container stdio MCP server."
        >
          <form
            className="space-y-3.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (canCreateCustom && !createMutation.isPending) {
                createMutation.mutate();
              }
            }}
          >
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Slug</span>
                <Input placeholder="linear" value={slug} onChange={(e) => setSlug(e.target.value)} />
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Display name</span>
                <Input
                  placeholder="Linear"
                  value={displayName}
                  onChange={(e) => setDisplayName(e.target.value)}
                />
              </label>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Transport</span>
                <Select value={transport} onValueChange={(v) => setTransport(v as TransportKind)}>
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="http">HTTP</SelectItem>
                    {me.allow_stdio && <SelectItem value="stdio">Container stdio</SelectItem>}
                  </SelectContent>
                </Select>
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Auth</span>
                <Select value={authType} onValueChange={(v) => setAuthType(v as AuthType)}>
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="oauth">OAuth 2.1</SelectItem>
                    <SelectItem value="header">Header / API Key</SelectItem>
                    <SelectItem value="none">None</SelectItem>
                  </SelectContent>
                </Select>
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Scope</span>
                <Select value={authScope} onValueChange={(v) => setAuthScope(v as AuthScope)}>
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="personal">Personal</SelectItem>
                    <SelectItem value="shared">Shared</SelectItem>
                  </SelectContent>
                </Select>
              </label>
            </div>

            {transport === 'http' ? (
              <label className="block space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">MCP URL</span>
                <Input
                  placeholder="https://mcp.linear.app/mcp"
                  value={url}
                  onChange={(e) => setUrl(e.target.value)}
                />
              </label>
            ) : (
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <label className="space-y-1 text-xs">
                  <span className="text-[var(--fg-muted)]">Command</span>
                  <Input
                    placeholder="npx"
                    value={command}
                    onChange={(e) => setCommand(e.target.value)}
                  />
                </label>
                <label className="space-y-1 text-xs">
                  <span className="text-[var(--fg-muted)]">Args</span>
                  <Input
                    placeholder="-y @modelcontextprotocol/server-fetch"
                    value={args}
                    onChange={(e) => setArgs(e.target.value)}
                  />
                </label>
              </div>
            )}

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Access</span>
                <Select value={accessMode} onValueChange={(v) => setAccessMode(v as AccessMode)}>
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="everyone">Everyone</SelectItem>
                    <SelectItem value="admins">Admins only</SelectItem>
                    <SelectItem value="groups">Specific groups</SelectItem>
                  </SelectContent>
                </Select>
              </label>
              {accessMode === 'groups' && (
                <label className="space-y-1 text-xs">
                  <span className="text-[var(--fg-muted)]">Groups (comma-separated)</span>
                  <Input
                    placeholder="eng, ops"
                    value={allowedGroups}
                    onChange={(e) => setAllowedGroups(e.target.value)}
                  />
                </label>
              )}
            </div>

            <div className="flex justify-end gap-2 pt-2">
              <Button type="button" variant="ghost" onClick={() => setAddOpen(false)}>
                Cancel
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={!canCreateCustom || createMutation.isPending}
              >
                Add server
              </Button>
            </div>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={secretTarget !== null} onOpenChange={(o) => !o && setSecretTarget(null)}>
        <DialogContent
          title={`Set credential · ${secretTarget?.server.display_name ?? ''}`}
          description="Encrypted at rest with ChaCha20-Poly1305 and never displayed again."
        >
          <form
            className="space-y-3.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (secretHeaderValue.trim() && !saveSecretMutation.isPending) {
                saveSecretMutation.mutate();
              }
            }}
          >
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Header name</span>
              <Input
                value={secretHeaderName}
                onChange={(e) => setSecretHeaderName(e.target.value)}
              />
            </label>
            <div className="space-y-1 text-xs">
              <div className="flex items-center justify-between">
                <span className="text-[var(--fg-muted)]">Header value</span>
                <button
                  type="button"
                  onClick={() => setShowSecret((v) => !v)}
                  className="inline-flex items-center gap-1 text-[11px] text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                >
                  {showSecret ? <EyeOff className="h-3 w-3" /> : <Eye className="h-3 w-3" />}
                  {showSecret ? 'Hide' : 'Show'}
                </button>
              </div>
              {showSecret ? (
                <Textarea
                  placeholder="Bearer ..."
                  value={secretHeaderValue}
                  onChange={(e) => setSecretHeaderValue(e.target.value)}
                  className="font-mono min-h-20"
                />
              ) : (
                <Input
                  type="password"
                  placeholder="Bearer ..."
                  value={secretHeaderValue}
                  onChange={(e) => setSecretHeaderValue(e.target.value)}
                  className="font-mono"
                />
              )}
            </div>
            <div className="flex justify-end gap-2 pt-2">
              <Button type="button" variant="ghost" onClick={() => setSecretTarget(null)}>
                Cancel
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={!secretHeaderValue.trim() || saveSecretMutation.isPending}
              >
                Save credential
              </Button>
            </div>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={oauthTarget !== null} onOpenChange={(o) => !o && setOauthTarget(null)}>
        <DialogContent
          title={`Configure OAuth · ${oauthTarget?.server.display_name ?? ''}`}
          description={
            oauthAutoPrompted
              ? 'This provider requires a pre-registered OAuth app. Add the callback URL below and enter your credentials (encrypted at rest), or set MCPS_OAUTH_<SLUG>_CLIENT_ID in the server environment.'
              : 'Configure pre-registered OAuth app credentials (encrypted at rest), scopes, or resource parameter behavior.'
          }
        >
          <form
            className="space-y-3.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (!saveOAuthConfigMutation.isPending) {
                saveOAuthConfigMutation.mutate(Boolean(oauthClientId.trim()));
              }
            }}
          >
            <SnippetBox
              label="Redirect URI"
              value={`${me.public_url.replace(/\/$/, '')}/auth/upstream/callback`}
              compact
            />
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Client ID</span>
              <Input
                value={oauthClientId}
                onChange={(e) => setOauthClientId(e.target.value)}
                placeholder="OAuth client_id"
                className="font-mono text-xs"
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">
                Client secret (optional — leave blank to keep existing)
              </span>
              <Input
                type="password"
                value={oauthClientSecret}
                onChange={(e) => setOauthClientSecret(e.target.value)}
                placeholder="OAuth client_secret"
                className="font-mono text-xs"
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Scopes (optional, space-separated)</span>
              <Input
                value={oauthScopes}
                onChange={(e) => setOauthScopes(e.target.value)}
                placeholder="Leave blank for provider defaults"
                className="font-mono text-xs"
              />
            </label>
            <label className="flex items-center justify-between gap-2 text-xs">
              <span className="text-[var(--fg-muted)]">Omit RFC 8707 resource parameter</span>
              <Switch checked={oauthOmitResource} onCheckedChange={setOauthOmitResource} />
            </label>
            <div className="flex justify-end gap-2 pt-2">
              <Button type="button" variant="ghost" onClick={() => setOauthTarget(null)}>
                Cancel
              </Button>
              <Button
                type="button"
                variant="outline"
                disabled={saveOAuthConfigMutation.isPending}
                onClick={() => saveOAuthConfigMutation.mutate(false)}
              >
                Save
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={!oauthClientId.trim() || saveOAuthConfigMutation.isPending}
              >
                Save &amp; Connect
              </Button>
            </div>
          </form>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={disconnectTarget !== null}
        onOpenChange={(o) => !o && setDisconnectTarget(null)}
        title={`Disconnect ${disconnectTarget?.server.display_name ?? ''}?`}
        description="Removes the stored credential for this server. Tools will remain unavailable until reconnected."
        confirmLabel="Disconnect"
        pending={disconnectMutation.isPending}
        onConfirm={() => {
          if (disconnectTarget) disconnectMutation.mutate(disconnectTarget.server.slug);
        }}
      />

      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(o) => !o && setDeleteTarget(null)}
        title={`Delete ${deleteTarget?.server.display_name ?? ''}?`}
        description="Permanently removes this server, its cached tools, and all associated credentials."
        confirmLabel="Delete server"
        pending={deleteMutation.isPending}
        onConfirm={() => {
          if (deleteTarget) deleteMutation.mutate(deleteTarget.server.slug);
        }}
      />
    </div>
  );
}
