import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Eye, EyeOff, Plus, Settings2 } from 'lucide-react';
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
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Input, Textarea } from '@/components/ui/input';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { DirectoryView } from '@/components/mcps/directory-view';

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

export function DirectoryPage({
  me,
  onNavigate,
}: {
  me: MeResponse;
  search: string;
  onNavigate: (path: string, replace?: boolean) => void;
}) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';

  const [addOpen, setAddOpen] = useState(false);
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

  const [secretTarget, setSecretTarget] = useState<ServerView | null>(null);
  const [secretHeaderName, setSecretHeaderName] = useState('Authorization');
  const [secretHeaderValue, setSecretHeaderValue] = useState('');
  const [showSecret, setShowSecret] = useState(false);

  const serversQuery = useQuery({
    queryKey: ['servers'],
    queryFn: () => apiFetch<{ servers: ServerView[] }>('/api/v1/servers'),
  });

  const openCustomDialog = (prefillUrl?: string) => {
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
      void qc.invalidateQueries({ queryKey: ['servers'] });
      onNavigate('/servers');
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const saveSecretMutation = useMutation({
    mutationFn: () => {
      if (!secretTarget) return Promise.resolve();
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

  const servers = serversQuery.data?.servers ?? [];
  const canCreateCustom =
    Boolean(slug.trim()) &&
    (transport === 'http' ? Boolean(url.trim()) : Boolean(command.trim()));

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
            Directory
          </h1>
          <p className="mt-1 text-xs text-[var(--fg-muted)]">
            One-click suites and verified Remote HTTP, Built-in Rust, and Container MCP servers.
          </p>
        </div>
        {isAdmin && (
          <div className="flex items-center gap-2">
            <Button
              variant="outline"
              onClick={() => onNavigate('/settings?tab=providers')}
              title="Configure shared OAuth apps (Google, Microsoft, Slack...)"
            >
              <Settings2 className="h-3.5 w-3.5" />
              OAuth Apps
            </Button>
            <Button variant="primary" onClick={() => openCustomDialog()}>
              <Plus className="h-3.5 w-3.5" />
              Custom URL
            </Button>
          </div>
        )}
      </div>

      <DirectoryView
        servers={servers}
        isAdmin={isAdmin}
        allowStdio={me.allow_stdio}
        publicUrl={me.public_url}
        onOpenCustom={openCustomDialog}
        onGoConnected={() => onNavigate('/servers')}
        onOpenSecret={openSecretDialog}
        onNavigate={onNavigate}
      />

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
    </div>
  );
}
