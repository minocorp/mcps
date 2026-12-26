import { Suspense, lazy, useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Compass, ExternalLink, KeyRound, Plus, RefreshCw, Trash2, Unlink } from 'lucide-react';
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
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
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

function initialSubTab(): ServersSubTab {
  const params = new URLSearchParams(window.location.search);
  return params.get('tab') === 'directory' ? 'directory' : 'connected';
}

function deriveSlugFromUrl(raw: string): string {
  try {
    const host = new URL(raw).hostname.toLowerCase();
    const parts = host.split('.').filter((p) => p !== 'mcp' && p !== 'api' && p !== 'www');
    const base = parts[0] ?? host;
    return base.replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 48);
  } catch {
    return '';
  }
}

export function ServersPage({
  me,
  directoryTrigger,
}: {
  me: MeResponse;
  directoryTrigger?: number;
}) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';
  const [subTab, setSubTab] = useState<ServersSubTab>(initialSubTab);
  const [addOpen, setAddOpen] = useState(false);
  const [secretTarget, setSecretTarget] = useState<ServerView | null>(null);
  const [secretHeaderName, setSecretHeaderName] = useState('Authorization');
  const [secretHeaderValue, setSecretHeaderValue] = useState('');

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

  useEffect(() => {
    if (directoryTrigger && directoryTrigger > 0) {
      setSubTab('directory');
    }
  }, [directoryTrigger]);

  const changeSubTab = (next: ServersSubTab) => {
    setSubTab(next);
    const nextUrl = next === 'directory' ? '/servers?tab=directory' : '/servers';
    window.history.replaceState({}, '', nextUrl);
  };

  const openCustomDialog = (prefillUrl?: string) => {
    if (prefillUrl) {
      setTransport('http');
      setUrl(prefillUrl);
      const derived = deriveSlugFromUrl(prefillUrl);
      setSlug(derived);
      setDisplayName(derived ? derived.charAt(0).toUpperCase() + derived.slice(1) : '');
    }
    setAddOpen(true);
  };

  const { data, isLoading } = useQuery({
    queryKey: ['servers'],
    queryFn: () => apiFetch<{ servers: ServerView[] }>('/api/v1/servers'),
  });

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
      setSlug('');
      setDisplayName('');
      setUrl('');
      setCommand('');
      setArgs('');
      changeSubTab('connected');
      void qc.invalidateQueries({ queryKey: ['servers'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const refreshMutation = useMutation({
    mutationFn: (s: string) =>
      apiFetch<{ tool_count: number }>(`/api/v1/servers/${s}/refresh`, { method: 'POST' }),
    onSuccess: (res, s) => {
      toast.success(`Refreshed ${s} (${res.tool_count} tools)`);
      void qc.invalidateQueries({ queryKey: ['servers'] });
      void qc.invalidateQueries({ queryKey: ['tools'] });
    },
    onError: (e: Error) => toast.error(e.message),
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
      void qc.invalidateQueries({ queryKey: ['servers'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const disconnectMutation = useMutation({
    mutationFn: (s: string) => apiFetch(`/api/v1/servers/${s}/credential`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Disconnected');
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
          headers: { [secretHeaderName.trim()]: secretHeaderValue.trim() },
        }),
      });
    },
    onSuccess: () => {
      toast.success('Credential saved');
      setSecretTarget(null);
      setSecretHeaderValue('');
      void qc.invalidateQueries({ queryKey: ['servers'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const servers = data?.servers ?? [];

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Servers</h1>
          <p className="text-xs text-[var(--fg-muted)]">
            Connect once here. All agents use your single MCP endpoint.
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
              Browse Directory
            </Button>
          </div>
        )}
      </div>

      <SnippetBox label="Unified MCP endpoint" value={me.mcp_url} />

      <Tabs value={subTab} onValueChange={(v) => changeSubTab(v as ServersSubTab)}>
        <TabsList>
          <TabsTrigger value="connected">Connected ({servers.length})</TabsTrigger>
          <TabsTrigger value="directory">Directory</TabsTrigger>
        </TabsList>

        <TabsContent value="connected" className="pt-4">
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {isLoading && (
              <div className="p-6 text-xs text-[var(--fg-muted)]">Loading servers...</div>
            )}
            {!isLoading && servers.length === 0 && (
              <div className="flex flex-col items-center gap-3 p-8 text-center">
                <p className="text-xs text-[var(--fg-muted)]">
                  No MCP servers registered yet. Pick from 160+ verified servers in the Directory or
                  add a custom URL.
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
              return (
                <div
                  key={server.id}
                  className="flex flex-col gap-3 p-3.5 sm:flex-row sm:items-center sm:justify-between hover:bg-[var(--surface-hover)]/50 transition-colors"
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
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="font-medium text-[var(--fg)]">{server.display_name}</span>
                        <span className="font-mono text-xs text-[var(--fg-muted)]">
                          {server.slug}
                        </span>
                        <ConnectionStatusDot status={view.status} />
                      </div>
                      <div className="flex flex-wrap items-center gap-1.5 text-xs text-[var(--fg-muted)]">
                        <Badge>
                          {server.auth_type} · {server.auth_scope}
                        </Badge>
                        <Badge>{server.transport}</Badge>
                        <Badge>{view.tool_count} tools</Badge>
                        {server.access_mode !== 'everyone' && (
                          <Badge>
                            {server.access_mode === 'admins'
                              ? 'admins'
                              : server.allowed_groups.join(', ')}
                          </Badge>
                        )}
                      </div>
                      <div className="truncate font-mono text-[11px] text-[var(--fg-muted)]">
                        {server.url ?? `${server.command ?? ''} ${server.args.join(' ')}`}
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
                        asChild
                      >
                        <a href={`/auth/upstream/${server.slug}/start?return_to=/servers`}>
                          <ExternalLink className="h-3 w-3" />
                          {view.status === 'connected' ? 'Reconnect' : 'Connect'}
                        </a>
                      </Button>
                    )}
                    {server.auth_type === 'header' && canManageCred && (
                      <Button variant="outline" size="sm" onClick={() => setSecretTarget(view)}>
                        <KeyRound className="h-3 w-3" />
                        Set secret
                      </Button>
                    )}
                    {view.status === 'connected' && (
                      <Button
                        variant="ghost"
                        size="icon"
                        onClick={() => refreshMutation.mutate(server.slug)}
                        aria-label="Refresh tools"
                      >
                        <RefreshCw className="h-3.5 w-3.5" />
                      </Button>
                    )}
                    {server.auth_type !== 'none' &&
                      view.status !== 'needs_login' &&
                      canManageCred && (
                        <Button
                          variant="ghost"
                          size="icon"
                          onClick={() => disconnectMutation.mutate(server.slug)}
                          aria-label="Disconnect"
                        >
                          <Unlink className="h-3.5 w-3.5" />
                        </Button>
                      )}
                    {isAdmin && (
                      <>
                        <Switch
                          checked={server.enabled}
                          onCheckedChange={(enabled) =>
                            toggleMutation.mutate({ s: server.slug, enabled })
                          }
                        />
                        <Button
                          variant="ghost"
                          size="icon"
                          onClick={() => deleteMutation.mutate(server.slug)}
                          aria-label="Delete server"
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

        <TabsContent value="directory" className="pt-4">
          <Suspense
            fallback={
              <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-6 text-xs text-[var(--fg-muted)]">
                Loading directory...
              </div>
            }
          >
            <DirectoryView
              servers={servers}
              isAdmin={isAdmin}
              onOpenCustom={openCustomDialog}
              onGoConnected={() => changeSubTab('connected')}
              onOpenSecret={(view) => setSecretTarget(view)}
            />
          </Suspense>
        </TabsContent>
      </Tabs>

      <Dialog open={addOpen} onOpenChange={setAddOpen}>
        <DialogContent
          title="Add MCP Server"
          description="Register an HTTP or container stdio MCP server."
        >
          <div className="space-y-3">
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
              <Button variant="ghost" onClick={() => setAddOpen(false)}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={!slug.trim() || createMutation.isPending}
                onClick={() => createMutation.mutate()}
              >
                Add server
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={secretTarget !== null} onOpenChange={(o) => !o && setSecretTarget(null)}>
        <DialogContent
          title={`Set secret — ${secretTarget?.server.display_name ?? ''}`}
          description="Encrypted with ChaCha20-Poly1305 and never returned after saving."
        >
          <div className="space-y-3">
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Header name</span>
              <Input
                value={secretHeaderName}
                onChange={(e) => setSecretHeaderName(e.target.value)}
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Header value</span>
              <Textarea
                placeholder="Bearer ..."
                value={secretHeaderValue}
                onChange={(e) => setSecretHeaderValue(e.target.value)}
                className="font-mono min-h-20"
              />
            </label>
            <div className="flex justify-end gap-2 pt-2">
              <Button variant="ghost" onClick={() => setSecretTarget(null)}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={!secretHeaderValue.trim() || saveSecretMutation.isPending}
                onClick={() => saveSecretMutation.mutate()}
              >
                Save secret
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}
