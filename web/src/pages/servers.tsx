import { Suspense, lazy, useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Compass,
  ExternalLink,
  Eye,
  EyeOff,
  KeyRound,
  Plus,
  RefreshCw,
  Settings2,
  Trash2,
  Unlink,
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
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { BrandIcon } from '@/components/mcps/brand-icon';
import { SnippetBox } from '@/components/mcps/snippet-box';
import { ConnectionStatusDot } from '@/components/mcps/status-dot';

const DirectoryView = lazy(() =>
  import('@/components/mcps/directory-view').then((m) => ({ default: m.DirectoryView })),
);

type ServersSubTab = 'connected' | 'directory';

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
  const subTab: ServersSubTab =
    new URLSearchParams(search).get('tab') === 'directory' ? 'directory' : 'connected';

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

  const changeSubTab = (next: ServersSubTab) => {
    onNavigate(next === 'directory' ? '/servers?tab=directory' : '/servers');
  };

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
      changeSubTab('connected');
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
            Connect upstream MCP servers once and expose them through one unified endpoint.
          </p>
        </div>
        {isAdmin && subTab === 'connected' && (
          <div className="flex items-center gap-2">
            <Button variant="outline" onClick={() => openCustomDialog()}>
              <Plus className="h-3.5 w-3.5" />
              Custom URL
            </Button>
            <Button variant="primary" onClick={() => changeSubTab('directory')}>
              <Compass className="h-3.5 w-3.5" />
              Directory
            </Button>
          </div>
        )}
      </div>

      <Tabs value={subTab} onValueChange={(v) => changeSubTab(v as ServersSubTab)}>
        <TabsList>
          <TabsTrigger value="connected">Connected ({servers.length})</TabsTrigger>
          <TabsTrigger value="directory">Directory</TabsTrigger>
        </TabsList>

        <TabsContent value="connected" className="pt-5 space-y-5">
          <SnippetBox label="MCP endpoint" value={me.mcp_url} compact />

          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {isLoading && (
              <div className="space-y-3 p-4">
                <div className="h-11 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                <div className="h-11 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            )}
            {!isLoading && servers.length === 0 && (
              <div className="flex flex-col items-center gap-3 px-6 py-10 text-center">
                <p className="max-w-sm text-xs text-[var(--fg-muted)]">
                  No MCP servers connected yet. Pick from verified remote servers in the Directory
                  or add a custom URL.
                </p>
                {isAdmin && (
                  <div className="flex flex-wrap items-center justify-center gap-2">
                    <Button variant="primary" size="sm" onClick={() => changeSubTab('directory')}>
                      <Compass className="h-3.5 w-3.5" />
                      Browse Directory
                    </Button>
                    <Button variant="outline" size="sm" onClick={() => openCustomDialog()}>
                      <Plus className="h-3.5 w-3.5" />
                      Custom URL
                    </Button>
                  </div>
                )}
              </div>
            )}
            {servers.map((view) => {
              const { server } = view;
              const canManageCred = server.auth_scope === 'personal' || isAdmin;
              const isRefreshing = refreshingSlug === server.slug;
              const accessLabel =
                server.access_mode === 'admins'
                  ? 'Admins only'
                  : server.access_mode === 'groups'
                    ? server.allowed_groups.join(', ')
                    : null;

              return (
                <div
                  key={server.id}
                  className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between transition-colors hover:bg-[var(--surface-hover)]/50"
                >
                  <div className="flex min-w-0 items-start gap-3">
                    <BrandIcon
                      slug={server.slug}
                      url={server.url}
                      name={server.display_name}
                      size="sm"
                      className="mt-0.5"
                    />
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                        <span className="text-[13px] font-medium text-[var(--fg)]">
                          {server.display_name}
                        </span>
                        <span className="font-mono text-xs text-[var(--fg-subtle)]">
                          {server.slug}
                        </span>
                        <ConnectionStatusDot status={view.status} />
                      </div>
                      <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs text-[var(--fg-muted)]">
                        <span>{authLabel(server.auth_type)}</span>
                        <span className="text-[var(--fg-subtle)]">·</span>
                        <span className="capitalize">{server.auth_scope}</span>
                        {server.transport === 'stdio' && (
                          <>
                            <span className="text-[var(--fg-subtle)]">·</span>
                            <span>stdio</span>
                          </>
                        )}
                        {server.transport === 'builtin' && (
                          <>
                            <span className="text-[var(--fg-subtle)]">·</span>
                            <span>built-in</span>
                          </>
                        )}
                        <span className="text-[var(--fg-subtle)]">·</span>
                        <button
                          type="button"
                          onClick={() =>
                            onNavigate(`/tools?server=${encodeURIComponent(server.slug)}`)
                          }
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
                      <div className="truncate font-mono text-[11px] text-[var(--fg-subtle)]">
                        {server.url ??
                          (server.builtin_kind
                            ? `builtin://${server.builtin_kind}`
                            : `${server.command ?? ''} ${server.args.join(' ')}`)}
                      </div>
                      {view.last_error && (
                        <div className="text-xs text-[var(--status-error)]">{view.last_error}</div>
                      )}
                    </div>
                  </div>

                  <div className="flex flex-wrap items-center gap-1.5 shrink-0">
                    {server.auth_type === 'oauth' && canManageCred && (
                      <Button
                        variant={
                          view.status === 'needs_login' || view.status === 'error'
                            ? 'primary'
                            : 'outline'
                        }
                        size="sm"
                        className="min-h-9 sm:min-h-7"
                        asChild
                      >
                        <a href={`/auth/upstream/${server.slug}/start?return_to=/servers`}>
                          <ExternalLink className="h-3 w-3" />
                          {view.status === 'connected' ? 'Reconnect' : 'Connect'}
                        </a>
                      </Button>
                    )}
                    {server.auth_type === 'header' && canManageCred && (
                      <Button
                        variant={view.status === 'needs_login' ? 'primary' : 'outline'}
                        size="sm"
                        className="min-h-9 sm:min-h-7"
                        onClick={() => openSecretDialog(view)}
                      >
                        <KeyRound className="h-3 w-3" />
                        Set key
                      </Button>
                    )}
                    {view.status === 'connected' && (
                      <Button
                        variant="ghost"
                        size="icon"
                        disabled={isRefreshing}
                        onClick={() => refreshMutation.mutate(server.slug)}
                        aria-label={`Refresh ${server.display_name} tools`}
                        title="Refresh tools"
                      >
                        <RefreshCw className={`h-3.5 w-3.5 ${isRefreshing ? 'animate-spin' : ''}`} />
                      </Button>
                    )}
                    {server.auth_type !== 'none' &&
                      view.status !== 'needs_login' &&
                      canManageCred && (
                        <Button
                          variant="ghost"
                          size="icon"
                          onClick={() => setDisconnectTarget(view)}
                          aria-label={`Disconnect ${server.display_name}`}
                          title="Disconnect credential"
                        >
                          <Unlink className="h-3.5 w-3.5" />
                        </Button>
                      )}
                    {server.auth_type === 'oauth' && isAdmin && (
                      <Button
                        variant="ghost"
                        size="icon"
                        onClick={() => openOAuthDialog(view)}
                        aria-label={`Configure OAuth for ${server.display_name}`}
                        title="Configure OAuth app credentials"
                      >
                        <Settings2 className="h-3.5 w-3.5" />
                      </Button>
                    )}
                    {isAdmin && (
                      <>
                        <Switch
                          checked={server.enabled}
                          aria-label={`Enable ${server.display_name}`}
                          onCheckedChange={(enabled) =>
                            toggleMutation.mutate({ s: server.slug, enabled })
                          }
                        />
                        <Button
                          variant="ghost"
                          size="icon"
                          onClick={() => setDeleteTarget(view)}
                          aria-label={`Delete ${server.display_name}`}
                          title="Delete server"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </Button>
                      </>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </TabsContent>

        <TabsContent value="directory" className="pt-5">
          <Suspense
            fallback={
              <div className="space-y-3 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-4">
                <div className="h-11 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                <div className="h-11 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            }
          >
            <DirectoryView
              servers={servers}
              isAdmin={isAdmin}
              allowStdio={me.allow_stdio}
              publicUrl={me.public_url}
              onOpenCustom={openCustomDialog}
              onGoConnected={() => changeSubTab('connected')}
              onOpenSecret={openSecretDialog}
              onNavigate={onNavigate}
            />
          </Suspense>
        </TabsContent>
      </Tabs>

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
