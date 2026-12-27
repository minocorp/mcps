import { useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { ExternalLink, Settings2, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import {
  type MeResponse,
  type OAuthProviderView,
  type Role,
  type User,
  apiFetch,
} from '@/lib/api';
import { cn } from '@/lib/cn';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { ConfirmDialog } from '@/components/ui/confirm-dialog';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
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

type SettingsTab = 'providers' | 'users' | 'webhook';

function parseSettingsTab(search: string): SettingsTab {
  const raw = new URLSearchParams(search).get('tab');
  if (raw === 'users' || raw === 'webhook') return raw;
  return 'providers';
}

export function SettingsPage({
  me,
  search,
  onNavigate,
}: {
  me: MeResponse;
  search: string;
  onNavigate: (path: string, replace?: boolean) => void;
}) {
  const qc = useQueryClient();
  const activeTab = parseSettingsTab(search);

  const [webhookUrl, setWebhookUrl] = useState('');
  const [webhookSecret, setWebhookSecret] = useState('');
  const [webhookInitialized, setWebhookInitialized] = useState(false);

  const [providerTarget, setProviderTarget] = useState<OAuthProviderView | null>(null);
  const [provClientId, setProvClientId] = useState('');
  const [provClientSecret, setProvClientSecret] = useState('');
  const [clearTarget, setClearTarget] = useState<OAuthProviderView | null>(null);

  const providersQuery = useQuery({
    queryKey: ['oauth-providers'],
    queryFn: () => apiFetch<{ providers: OAuthProviderView[] }>('/api/v1/oauth-providers'),
  });

  const usersQuery = useQuery({
    queryKey: ['users'],
    queryFn: () => apiFetch<{ users: User[] }>('/api/v1/users'),
  });

  const webhookQuery = useQuery({
    queryKey: ['webhook'],
    queryFn: () => apiFetch<{ url: string; has_secret: boolean }>('/api/v1/webhook'),
  });

  useEffect(() => {
    const params = new URLSearchParams(search);
    const slugParam = params.get('configure_provider');
    if (!slugParam || !providersQuery.data?.providers) return;
    const match = providersQuery.data.providers.find((p) => p.slug === slugParam);
    if (match) {
      setProviderTarget(match);
      setProvClientId(match.source === 'database' ? (match.client_id ?? '') : '');
      setProvClientSecret('');
    }
    params.delete('configure_provider');
    const qs = params.toString();
    onNavigate(`/settings${qs ? `?${qs}` : ''}`, true);
  }, [search, providersQuery.data?.providers, onNavigate]);

  useEffect(() => {
    if (webhookQuery.data && !webhookInitialized) {
      setWebhookUrl(webhookQuery.data.url);
      setWebhookInitialized(true);
    }
  }, [webhookQuery.data, webhookInitialized]);

  const updateUserMutation = useMutation({
    mutationFn: ({
      id,
      role,
      groups,
      disabled,
    }: {
      id: string;
      role?: Role;
      groups?: string[];
      disabled?: boolean;
    }) =>
      apiFetch(`/api/v1/users/${id}`, {
        method: 'PATCH',
        body: JSON.stringify({ role, groups, disabled }),
      }),
    onSuccess: () => {
      toast.success('User updated');
      void qc.invalidateQueries({ queryKey: ['users'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const saveWebhookMutation = useMutation({
    mutationFn: () =>
      apiFetch('/api/v1/webhook', {
        method: 'PUT',
        body: JSON.stringify({ url: webhookUrl.trim(), secret: webhookSecret }),
      }),
    onSuccess: () => {
      toast.success('Webhook saved');
      setWebhookSecret('');
      void qc.invalidateQueries({ queryKey: ['webhook'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const saveProviderMutation = useMutation({
    mutationFn: () => {
      if (!providerTarget) return Promise.resolve();
      return apiFetch(`/api/v1/oauth-providers/${encodeURIComponent(providerTarget.slug)}`, {
        method: 'PUT',
        body: JSON.stringify({
          client_id: provClientId.trim() || null,
          client_secret: provClientSecret.trim() ? provClientSecret.trim() : undefined,
        }),
      });
    },
    onSuccess: () => {
      toast.success('OAuth provider saved');
      setProviderTarget(null);
      setProvClientSecret('');
      void qc.invalidateQueries({ queryKey: ['oauth-providers'] });
      void qc.invalidateQueries({ queryKey: ['directory'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const clearProviderMutation = useMutation({
    mutationFn: (slug: string) =>
      apiFetch(`/api/v1/oauth-providers/${encodeURIComponent(slug)}`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Database OAuth provider cleared');
      setClearTarget(null);
      void qc.invalidateQueries({ queryKey: ['oauth-providers'] });
      void qc.invalidateQueries({ queryKey: ['directory'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const providers = providersQuery.data?.providers ?? [];
  const configuredCount = providers.filter((p) => p.configured).length;
  const users = usersQuery.data?.users ?? [];
  const redirectUri = `${me.public_url.replace(/\/$/, '')}/auth/upstream/callback`;

  const selectTab = (next: SettingsTab) => {
    onNavigate(next === 'providers' ? '/settings' : `/settings?tab=${next}`);
  };

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
          Settings
        </h1>
        <p className="mt-1 text-xs text-[var(--fg-muted)]">
          Manage shared vendor OAuth apps, workspace members, and approval webhooks.
        </p>
      </div>

      <Tabs value={activeTab} onValueChange={(v) => selectTab(v as SettingsTab)}>
        <TabsList>
          <TabsTrigger value="providers">OAuth Apps ({configuredCount})</TabsTrigger>
          <TabsTrigger value="users">Users ({users.length})</TabsTrigger>
          <TabsTrigger value="webhook">Webhook</TabsTrigger>
        </TabsList>

        <TabsContent value="providers" className="pt-5 space-y-4">
          <div className="space-y-3">
            <p className="text-xs text-[var(--fg-muted)]">
              Configure one shared OAuth app per vendor to power all matching servers without
              repeating client credentials. Environment variables (
              <code className="font-mono text-[11px]">MCPS_OAUTH_*_CLIENT_ID</code>) are detected
              automatically alongside encrypted database entries.
            </p>
            <SnippetBox
              label="Authorized Redirect URI (register this in your vendor OAuth app)"
              value={redirectUri}
              compact
            />
          </div>

          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {providersQuery.isLoading && (
              <div className="p-4 space-y-2.5">
                <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            )}
            {providers.map((prov) => (
              <div
                key={prov.slug}
                className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between transition-colors hover:bg-[var(--surface-hover)]/50"
              >
                <div className="flex min-w-0 items-start gap-3">
                  <BrandIcon
                    iconKey={prov.slug}
                    slug={prov.slug}
                    name={prov.display_name}
                    size="sm"
                    className="mt-0.5"
                  />
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[13px] font-medium text-[var(--fg)]">
                        {prov.display_name}
                      </span>
                      {prov.configured ? (
                        <Badge variant="ok">
                          {prov.source === 'env' ? 'Configured (Env)' : 'Configured (DB)'}
                        </Badge>
                      ) : (
                        <span className="text-[11px] text-[var(--fg-subtle)]">
                          · Not configured
                        </span>
                      )}
                    </div>
                    {prov.notes && <p className="text-xs text-[var(--fg-muted)]">{prov.notes}</p>}
                    <div className="flex flex-wrap items-center gap-x-2.5 gap-y-0.5 font-mono text-[11px] text-[var(--fg-subtle)]">
                      <span>{prov.env_prefix}_CLIENT_ID</span>
                      {prov.client_id && (
                        <span className="truncate max-w-[260px]">· {prov.client_id}</span>
                      )}
                    </div>
                  </div>
                </div>
                <div className="flex items-center gap-1.5 shrink-0">
                  {prov.setup_url && (
                    <Button variant="ghost" size="sm" asChild>
                      <a href={prov.setup_url} target="_blank" rel="noreferrer">
                        <ExternalLink className="h-3.5 w-3.5" />
                        Console
                      </a>
                    </Button>
                  )}
                  <Button
                    variant={prov.configured ? 'outline' : 'primary'}
                    size="sm"
                    onClick={() => {
                      setProviderTarget(prov);
                      setProvClientId(prov.source === 'database' ? (prov.client_id ?? '') : '');
                      setProvClientSecret('');
                    }}
                  >
                    <Settings2 className="h-3.5 w-3.5" />
                    {prov.configured ? 'Edit' : 'Configure'}
                  </Button>
                  {prov.source === 'database' && (
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => setClearTarget(prov)}
                      aria-label={`Clear ${prov.display_name}`}
                      title="Clear database credentials"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  )}
                </div>
              </div>
            ))}
          </div>
        </TabsContent>

        <TabsContent value="users" className="pt-5">
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {usersQuery.isLoading && (
              <div className="p-4">
                <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            )}
            {!usersQuery.isLoading && users.length === 0 && (
              <div className="px-6 py-10 text-center text-xs text-[var(--fg-muted)]">
                No users found.
              </div>
            )}
            {users.map((u) => {
              const currentGroups = u.groups.join(', ');
              const isSelf = u.id === me.user.id;
              return (
                <div
                  key={u.id}
                  className={cn(
                    'flex flex-col gap-2.5 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between',
                    u.disabled && 'opacity-55',
                  )}
                >
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="truncate text-[13px] font-medium text-[var(--fg)]">
                        {u.email}
                      </span>
                      {u.disabled && <Badge variant="danger">disabled</Badge>}
                    </div>
                    <div className="text-xs text-[var(--fg-muted)]">
                      {u.name} · {u.auth_source}
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <Input
                      defaultValue={currentGroups}
                      placeholder="groups (eng, ops)"
                      className="w-44"
                      onBlur={(e) => {
                        const next = e.target.value
                          .split(',')
                          .map((g) => g.trim())
                          .filter(Boolean);
                        if (next.join(', ') !== currentGroups) {
                          updateUserMutation.mutate({ id: u.id, groups: next });
                        }
                      }}
                    />
                    <Select
                      value={u.role}
                      disabled={isSelf}
                      onValueChange={(role) =>
                        updateUserMutation.mutate({ id: u.id, role: role as Role })
                      }
                    >
                      <SelectTrigger className="w-28">
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="admin">admin</SelectItem>
                        <SelectItem value="member">member</SelectItem>
                      </SelectContent>
                    </Select>
                    {!isSelf && (
                      <Switch
                        checked={!u.disabled}
                        aria-label={`Active status for ${u.email}`}
                        onCheckedChange={(active) =>
                          updateUserMutation.mutate({ id: u.id, disabled: !active })
                        }
                      />
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </TabsContent>

        <TabsContent value="webhook" className="pt-5">
          <form
            className="max-w-lg space-y-4 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-5"
            onSubmit={(e) => {
              e.preventDefault();
              if (!saveWebhookMutation.isPending) saveWebhookMutation.mutate();
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <div className="space-y-0.5">
                <div className="text-[13px] font-medium text-[var(--fg)]">
                  Approval notification webhook
                </div>
                <div className="text-xs text-[var(--fg-muted)]">
                  Receive an HTTP POST payload whenever an agent requests approval.
                </div>
              </div>
              {webhookQuery.data?.has_secret && <Badge variant="ok">HMAC signed</Badge>}
            </div>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Webhook URL</span>
              <Input
                placeholder="https://hooks.example.com/webhooks/mcps"
                value={webhookUrl}
                onChange={(e) => setWebhookUrl(e.target.value)}
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">
                HMAC signing secret (leave blank to keep existing)
              </span>
              <Input
                type="password"
                placeholder="whsec_..."
                value={webhookSecret}
                onChange={(e) => setWebhookSecret(e.target.value)}
              />
            </label>
            <Button
              type="submit"
              variant="primary"
              size="sm"
              disabled={saveWebhookMutation.isPending}
            >
              Save webhook
            </Button>
          </form>
        </TabsContent>
      </Tabs>

      <Dialog open={providerTarget !== null} onOpenChange={(o) => !o && setProviderTarget(null)}>
        {providerTarget && (
          <DialogContent
            title={`Configure ${providerTarget.display_name}`}
            description="Stored encrypted with ChaCha20-Poly1305 and shared by all servers linked to this provider."
          >
            <form
              className="space-y-3.5"
              onSubmit={(e) => {
                e.preventDefault();
                if (provClientId.trim() && !saveProviderMutation.isPending) {
                  saveProviderMutation.mutate();
                }
              }}
            >
              <SnippetBox label="Authorized Redirect URI" value={redirectUri} compact />
              {providerTarget.slug === 'google' && (
                <SnippetBox
                  label="Enable Google Workspace MCP APIs (optional gcloud helper)"
                  value="gcloud services enable gmailmcp.googleapis.com calendarmcp.googleapis.com drivemcp.googleapis.com docsmcp.googleapis.com sheetsmcp.googleapis.com slidesmcp.googleapis.com chatmcp.googleapis.com tasksmcp.googleapis.com people.googleapis.com"
                  compact
                />
              )}
              <label className="block space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Client ID</span>
                <Input
                  value={provClientId}
                  onChange={(e) => setProvClientId(e.target.value)}
                  placeholder={`${providerTarget.slug} OAuth client_id`}
                  className="font-mono text-xs"
                />
              </label>
              <label className="block space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">
                  Client secret {providerTarget.has_secret ? '(leave blank to keep existing)' : ''}
                </span>
                <Input
                  type="password"
                  value={provClientSecret}
                  onChange={(e) => setProvClientSecret(e.target.value)}
                  placeholder="OAuth client_secret"
                  className="font-mono text-xs"
                />
              </label>
              <div className="flex items-center justify-between gap-2 pt-2">
                {providerTarget.setup_url ? (
                  <a
                    href={providerTarget.setup_url}
                    target="_blank"
                    rel="noreferrer"
                    className="inline-flex items-center gap-1 text-xs text-[var(--fg-muted)] hover:text-[var(--fg)] underline underline-offset-2"
                  >
                    Open developer console
                    <ExternalLink className="h-3 w-3" />
                  </a>
                ) : (
                  <span />
                )}
                <div className="flex gap-2">
                  <Button type="button" variant="ghost" onClick={() => setProviderTarget(null)}>
                    Cancel
                  </Button>
                  <Button
                    type="submit"
                    variant="primary"
                    disabled={!provClientId.trim() || saveProviderMutation.isPending}
                  >
                    Save provider
                  </Button>
                </div>
              </div>
            </form>
          </DialogContent>
        )}
      </Dialog>

      <ConfirmDialog
        open={clearTarget !== null}
        onOpenChange={(o) => !o && setClearTarget(null)}
        title={`Clear ${clearTarget?.display_name ?? ''} credentials?`}
        description="Removes database-stored OAuth credentials. Environment variables, if present, will continue to apply."
        confirmLabel="Clear"
        pending={clearProviderMutation.isPending}
        onConfirm={() => {
          if (clearTarget) clearProviderMutation.mutate(clearTarget.slug);
        }}
      />
    </div>
  );
}
