import { useEffect, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, ExternalLink, Plus, Settings2, ShieldAlert, Trash2, X } from 'lucide-react';
import { toast } from 'sonner';
import {
  type AgentSessionSummary,
  type ApiKeySummary,
  type Approval,
  type ApproverRole,
  type MeResponse,
  type OAuthProviderView,
  type Role,
  type Rule,
  type RuleAction,
  type ServerView,
  type User,
  apiFetch,
} from '@/lib/api';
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
import { SnippetBox } from '@/components/mcps/snippet-box';
import { ApprovalStatusDot } from '@/components/mcps/status-dot';

type TeamSubTab = 'connect' | 'approvals' | 'rules' | 'users' | 'providers' | 'webhook';

function parseTeamTab(search: string, isAdmin: boolean): TeamSubTab {
  const raw = new URLSearchParams(search).get('tab');
  if (raw === 'approvals' || raw === 'rules') return raw;
  if (isAdmin && (raw === 'users' || raw === 'providers' || raw === 'webhook')) return raw;
  return 'connect';
}

export function TeamPage({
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
  const activeTab = parseTeamTab(search, isAdmin);

  const [ruleOpen, setRuleOpen] = useState(false);
  const [serverGlob, setServerGlob] = useState('*');
  const [toolGlob, setToolGlob] = useState('delete_*');
  const [ruleAction, setRuleAction] = useState<RuleAction>('ask');
  const [ruleRole, setRuleRole] = useState('*');
  const [approverRole, setApproverRole] = useState<ApproverRole>('self_or_admin');
  const [destructiveOnly, setDestructiveOnly] = useState(false);
  const [ruleNote, setRuleNote] = useState('');

  const [reqOpen, setReqOpen] = useState(false);
  const [reqServer, setReqServer] = useState('');
  const [reqTool, setReqTool] = useState('*');
  const [reqMinutes, setReqMinutes] = useState('30');
  const [reqReason, setReqReason] = useState('');

  const [newKeyName, setNewKeyName] = useState('');
  const [createdToken, setCreatedToken] = useState<string | null>(null);

  const [webhookUrl, setWebhookUrl] = useState('');
  const [webhookSecret, setWebhookSecret] = useState('');
  const [webhookInitialized, setWebhookInitialized] = useState(false);

  const [providerTarget, setProviderTarget] = useState<OAuthProviderView | null>(null);
  const [provClientId, setProvClientId] = useState('');
  const [provClientSecret, setProvClientSecret] = useState('');

  const [confirmAction, setConfirmAction] = useState<{
    title: string;
    description: string;
    confirmLabel: string;
    run: () => void;
  } | null>(null);

  const approvalsQuery = useQuery({
    queryKey: ['approvals'],
    queryFn: () => apiFetch<{ approvals: Approval[] }>('/api/v1/approvals'),
  });

  const rulesQuery = useQuery({
    queryKey: ['rules'],
    queryFn: () => apiFetch<{ rules: Rule[] }>('/api/v1/rules'),
  });

  const keysQuery = useQuery({
    queryKey: ['keys'],
    queryFn: () =>
      apiFetch<{ keys: ApiKeySummary[]; agents: AgentSessionSummary[] }>('/api/v1/keys'),
  });

  const serversQuery = useQuery({
    queryKey: ['servers'],
    queryFn: () => apiFetch<{ servers: ServerView[] }>('/api/v1/servers'),
  });

  const usersQuery = useQuery({
    queryKey: ['users'],
    enabled: isAdmin,
    queryFn: () => apiFetch<{ users: User[] }>('/api/v1/users'),
  });

  const webhookQuery = useQuery({
    queryKey: ['webhook'],
    enabled: isAdmin,
    queryFn: () => apiFetch<{ url: string; has_secret: boolean }>('/api/v1/webhook'),
  });

  const providersQuery = useQuery({
    queryKey: ['oauth-providers'],
    enabled: isAdmin,
    queryFn: () => apiFetch<{ providers: OAuthProviderView[] }>('/api/v1/oauth-providers'),
  });

  useEffect(() => {
    if (!isAdmin) return;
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
    onNavigate(`/team${qs ? `?${qs}` : ''}`, true);
  }, [isAdmin, search, providersQuery.data?.providers, onNavigate]);

  useEffect(() => {
    if (webhookQuery.data && !webhookInitialized) {
      setWebhookUrl(webhookQuery.data.url);
      setWebhookInitialized(true);
    }
  }, [webhookQuery.data, webhookInitialized]);

  const decideMutation = useMutation({
    mutationFn: ({
      id,
      approved,
      grantMinutes,
    }: {
      id: string;
      approved: boolean;
      grantMinutes?: number;
    }) =>
      apiFetch(`/api/v1/approvals/${id}/decide`, {
        method: 'POST',
        body: JSON.stringify({ approved, grant_minutes: grantMinutes }),
      }),
    onSuccess: () => {
      toast.success('Approval updated');
      void qc.invalidateQueries({ queryKey: ['approvals'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const requestAccessMutation = useMutation({
    mutationFn: () =>
      apiFetch('/api/v1/approvals', {
        method: 'POST',
        body: JSON.stringify({
          server_slug: reqServer,
          tool_name: reqTool.trim() || '*',
          duration_minutes: Number(reqMinutes) || 30,
          reason: reqReason.trim(),
        }),
      }),
    onSuccess: () => {
      toast.success('Access requested');
      setReqOpen(false);
      setReqReason('');
      void qc.invalidateQueries({ queryKey: ['approvals'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const createRuleMutation = useMutation({
    mutationFn: () =>
      apiFetch('/api/v1/rules', {
        method: 'POST',
        body: JSON.stringify({
          target_role: ruleRole,
          server_glob: serverGlob.trim() || '*',
          tool_glob: toolGlob.trim() || '*',
          destructive_only: destructiveOnly,
          action: ruleAction,
          approver_role: approverRole,
          note: ruleNote.trim(),
        }),
      }),
    onSuccess: () => {
      toast.success('Rule added');
      setRuleOpen(false);
      setRuleNote('');
      void qc.invalidateQueries({ queryKey: ['rules'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const deleteRuleMutation = useMutation({
    mutationFn: (id: string) => apiFetch(`/api/v1/rules/${id}`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Rule deleted');
      setConfirmAction(null);
      void qc.invalidateQueries({ queryKey: ['rules'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const createKeyMutation = useMutation({
    mutationFn: () =>
      apiFetch<{ key: ApiKeySummary; token: string }>('/api/v1/keys', {
        method: 'POST',
        body: JSON.stringify({ name: newKeyName.trim() }),
      }),
    onSuccess: (res) => {
      setCreatedToken(res.token);
      setNewKeyName('');
      void qc.invalidateQueries({ queryKey: ['keys'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const revokeKeyMutation = useMutation({
    mutationFn: (id: string) => apiFetch(`/api/v1/keys/${id}`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('API key revoked');
      setConfirmAction(null);
      void qc.invalidateQueries({ queryKey: ['keys'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const revokeAgentMutation = useMutation({
    mutationFn: (id: string) => apiFetch(`/api/v1/agents/${id}`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Agent session revoked');
      setConfirmAction(null);
      void qc.invalidateQueries({ queryKey: ['keys'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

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
      setConfirmAction(null);
      void qc.invalidateQueries({ queryKey: ['oauth-providers'] });
      void qc.invalidateQueries({ queryKey: ['directory'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const approvals = approvalsQuery.data?.approvals ?? [];
  const pendingCount = approvals.filter((a) => a.status === 'pending').length;
  const rules = rulesQuery.data?.rules ?? [];
  const keys = keysQuery.data?.keys ?? [];
  const agents = keysQuery.data?.agents ?? [];
  const users = usersQuery.data?.users ?? [];
  const servers = serversQuery.data?.servers ?? [];
  const providers = providersQuery.data?.providers ?? [];
  const configuredProvidersCount = providers.filter((p) => p.configured).length;

  const selectTab = (next: TeamSubTab) => {
    onNavigate(next === 'connect' ? '/team' : `/team?tab=${next}`);
  };

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
          Team &amp; Access
        </h1>
        <p className="mt-1 text-xs text-[var(--fg-muted)]">
          Connect coding agents, issue API keys, configure rules, and manage approvals.
        </p>
      </div>

      <Tabs value={activeTab} onValueChange={(v) => selectTab(v as TeamSubTab)}>
        <TabsList>
          <TabsTrigger value="connect">Connect &amp; Keys</TabsTrigger>
          <TabsTrigger value="approvals">Approvals ({pendingCount})</TabsTrigger>
          <TabsTrigger value="rules">Rules ({rules.length})</TabsTrigger>
          {isAdmin && <TabsTrigger value="users">Users ({users.length})</TabsTrigger>}
          {isAdmin && (
            <TabsTrigger value="providers">OAuth Apps ({configuredProvidersCount})</TabsTrigger>
          )}
          {isAdmin && <TabsTrigger value="webhook">Webhook</TabsTrigger>}
        </TabsList>

        <TabsContent value="connect" className="pt-5 space-y-6">
          <div className="space-y-3">
            <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
              Connect coding agents
            </h2>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
              <SnippetBox label="MCP URL (OAuth 2.1)" value={me.mcp_url} compact />
              <SnippetBox label="CLI quick connect" value={`mcps connect ${me.mcp_url}`} compact />
            </div>
          </div>

          <div className="space-y-2.5">
            <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
              OAuth connected agents
            </h2>
            <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
              {keysQuery.isLoading && (
                <div className="p-4">
                  <div className="h-9 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                </div>
              )}
              {!keysQuery.isLoading && agents.length === 0 && (
                <div className="px-4 py-6 text-xs text-[var(--fg-muted)]">
                  No OAuth agent sessions yet.
                </div>
              )}
              {agents.map((a) => (
                <div
                  key={a.id}
                  className={`flex items-center justify-between gap-3 px-4 py-3 ${a.revoked_at ? 'opacity-55' : ''}`}
                >
                  <div className="min-w-0">
                    <div className="text-[13px] font-medium text-[var(--fg)]">{a.client_name}</div>
                    <div className="font-mono text-[11px] text-[var(--fg-subtle)]">
                      {a.revoked_at
                        ? 'revoked'
                        : a.last_used_at
                          ? `last used ${new Date(a.last_used_at).toLocaleString()}`
                          : 'active'}
                    </div>
                  </div>
                  {!a.revoked_at && (
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() =>
                        setConfirmAction({
                          title: `Revoke ${a.client_name}?`,
                          description:
                            'Immediately disconnects this agent session. It will need to re-authorize.',
                          confirmLabel: 'Revoke session',
                          run: () => revokeAgentMutation.mutate(a.id),
                        })
                      }
                    >
                      Revoke
                    </Button>
                  )}
                </div>
              ))}
            </div>
          </div>

          <div className="space-y-2.5">
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
              <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                Static API keys
              </h2>
              <form
                className="flex items-center gap-2"
                onSubmit={(e) => {
                  e.preventDefault();
                  if (newKeyName.trim() && !createKeyMutation.isPending) {
                    createKeyMutation.mutate();
                  }
                }}
              >
                <Input
                  placeholder="Key name (e.g. macbook-pi)"
                  value={newKeyName}
                  onChange={(e) => setNewKeyName(e.target.value)}
                  className="sm:w-52"
                />
                <Button
                  type="submit"
                  variant="primary"
                  size="sm"
                  disabled={!newKeyName.trim() || createKeyMutation.isPending}
                >
                  Create key
                </Button>
              </form>
            </div>

            {createdToken && (
              <div className="rounded-lg border border-[var(--status-warn)]/35 bg-[var(--status-warn)]/10 p-3.5 space-y-2">
                <div className="flex items-center justify-between gap-2">
                  <span className="text-xs font-medium text-[var(--fg)]">
                    Copy this key now — it will not be shown again.
                  </span>
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => setCreatedToken(null)}
                    aria-label="Dismiss key"
                  >
                    <X className="h-3.5 w-3.5" />
                  </Button>
                </div>
                <SnippetBox value={createdToken} compact />
              </div>
            )}

            <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
              {keysQuery.isLoading && (
                <div className="p-4">
                  <div className="h-9 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                </div>
              )}
              {!keysQuery.isLoading && keys.length === 0 && (
                <div className="px-4 py-6 text-xs text-[var(--fg-muted)]">
                  No static keys issued.
                </div>
              )}
              {keys.map((k) => (
                <div
                  key={k.id}
                  className={`flex items-center justify-between gap-3 px-4 py-3 ${k.revoked_at ? 'opacity-55' : ''}`}
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                      <span className="text-[13px] font-medium text-[var(--fg)]">{k.name}</span>
                      <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                        mcps_{k.key_prefix}_...
                      </span>
                    </div>
                    <div className="font-mono text-[11px] text-[var(--fg-subtle)]">
                      {k.revoked_at
                        ? 'revoked'
                        : k.last_used_at
                          ? `used ${new Date(k.last_used_at).toLocaleString()}`
                          : 'never used'}
                    </div>
                  </div>
                  {!k.revoked_at && (
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() =>
                        setConfirmAction({
                          title: `Revoke key "${k.name}"?`,
                          description:
                            'Clients using this API key will immediately lose access to /mcp.',
                          confirmLabel: 'Revoke key',
                          run: () => revokeKeyMutation.mutate(k.id),
                        })
                      }
                    >
                      Revoke
                    </Button>
                  )}
                </div>
              ))}
            </div>
          </div>
        </TabsContent>

        <TabsContent value="approvals" className="pt-5 space-y-4">
          <div className="flex justify-end">
            <Button variant="outline" size="sm" onClick={() => setReqOpen(true)}>
              <ShieldAlert className="h-3.5 w-3.5" />
              Request timed access
            </Button>
          </div>
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {approvalsQuery.isLoading && (
              <div className="p-4">
                <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            )}
            {!approvalsQuery.isLoading && approvals.length === 0 && (
              <div className="px-6 py-10 text-center text-xs text-[var(--fg-muted)]">
                No approval requests.
              </div>
            )}
            {approvals.map((a) => (
              <div key={a.id} className="px-4 py-3.5 space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <ApprovalStatusDot status={a.status} />
                    <span className="font-mono text-[13px]">
                      <span className="text-[var(--fg-subtle)]">
                        {a.server_slug ?? a.server_id}__
                      </span>
                      <span className="font-medium text-[var(--fg)]">{a.tool_name}</span>
                    </span>
                    <span className="text-[11px] text-[var(--fg-subtle)]">
                      · {a.args_hash ? 'single call' : 'timed grant'}
                    </span>
                  </div>
                  <span className="text-xs text-[var(--fg-muted)]">
                    {a.requester_email ?? a.requester_id} · {a.agent_name}
                  </span>
                </div>
                {a.reason && <div className="text-xs text-[var(--fg-muted)]">{a.reason}</div>}
                {a.args_preview && (
                  <pre className="overflow-auto rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-2.5 font-mono text-[11px]">
                    {JSON.stringify(a.args_preview, null, 2)}
                  </pre>
                )}
                {a.status === 'pending' && (
                  <div className="flex flex-wrap gap-2">
                    <Button
                      variant="primary"
                      size="sm"
                      className="min-h-10 sm:min-h-8"
                      disabled={decideMutation.isPending}
                      onClick={() => decideMutation.mutate({ id: a.id, approved: true })}
                    >
                      <Check className="h-3.5 w-3.5" />
                      Approve once
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      className="min-h-10 sm:min-h-8"
                      disabled={decideMutation.isPending}
                      onClick={() =>
                        decideMutation.mutate({ id: a.id, approved: true, grantMinutes: 30 })
                      }
                    >
                      Approve 30m
                    </Button>
                    <Button
                      variant="danger"
                      size="sm"
                      className="min-h-10 sm:min-h-8"
                      disabled={decideMutation.isPending}
                      onClick={() => decideMutation.mutate({ id: a.id, approved: false })}
                    >
                      <X className="h-3.5 w-3.5" />
                      Deny
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </TabsContent>

        <TabsContent value="rules" className="pt-5 space-y-4">
          {isAdmin && (
            <div className="flex justify-end">
              <Button variant="primary" size="sm" onClick={() => setRuleOpen(true)}>
                <Plus className="h-3.5 w-3.5" />
                Add rule
              </Button>
            </div>
          )}
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {rulesQuery.isLoading && (
              <div className="p-4">
                <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            )}
            {!rulesQuery.isLoading && rules.length === 0 && (
              <div className="px-6 py-10 text-center text-xs text-[var(--fg-muted)]">
                No rules configured. Enabled tools default to allow.
              </div>
            )}
            {rules.map((r) => (
              <div
                key={r.id}
                className="flex items-center justify-between gap-3 px-4 py-3 transition-colors hover:bg-[var(--surface-hover)]/50"
              >
                <div className="min-w-0 space-y-0.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge
                      variant={
                        r.action === 'deny' ? 'danger' : r.action === 'ask' ? 'warn' : 'ok'
                      }
                    >
                      {r.action}
                    </Badge>
                    <span className="font-mono text-[13px] text-[var(--fg)]">
                      {r.server_glob}:{r.tool_glob}
                    </span>
                    <span className="text-xs text-[var(--fg-muted)]">
                      · role:{r.target_role}
                      {r.destructive_only ? ' · destructive only' : ''}
                    </span>
                  </div>
                  {r.note && <div className="text-xs text-[var(--fg-muted)]">{r.note}</div>}
                </div>
                {isAdmin && (
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() =>
                      setConfirmAction({
                        title: 'Delete rule?',
                        description: `Removes the ${r.action} rule matching ${r.server_glob}:${r.tool_glob}.`,
                        confirmLabel: 'Delete rule',
                        run: () => deleteRuleMutation.mutate(r.id),
                      })
                    }
                    aria-label="Delete rule"
                    title="Delete rule"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                )}
              </div>
            ))}
          </div>
        </TabsContent>

        {isAdmin && (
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
                return (
                  <div
                    key={u.id}
                    className={`flex flex-col gap-2.5 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between ${u.disabled ? 'opacity-55' : ''}`}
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
                    </div>
                  </div>
                );
              })}
            </div>
          </TabsContent>
        )}

        {isAdmin && (
          <TabsContent value="providers" className="pt-5 space-y-4">
            <div className="space-y-3">
              <div className="text-xs text-[var(--fg-muted)]">
                Configure one shared OAuth app per vendor (such as Google or Microsoft) to power all
                matching servers without repeating client credentials. Environment variables (
                <code className="font-mono text-[11px]">MCPS_OAUTH_*_CLIENT_ID</code>) work
                automatically alongside database entries.
              </div>
              <SnippetBox
                label="Authorized Redirect URI (register this in your OAuth app)"
                value={`${me.public_url.replace(/\/$/, '')}/auth/upstream/callback`}
                compact
              />
            </div>

            <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
              {providersQuery.isLoading && (
                <div className="p-4">
                  <div className="h-11 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                </div>
              )}
              {providers.map((prov) => (
                <div
                  key={prov.slug}
                  className="flex flex-col gap-3 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between transition-colors hover:bg-[var(--surface-hover)]/50"
                >
                  <div className="min-w-0 space-y-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="text-[13px] font-medium text-[var(--fg)]">
                        {prov.display_name}
                      </span>
                      <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                        {prov.slug}
                      </span>
                      {prov.configured ? (
                        <Badge variant="ok">
                          {prov.source === 'env' ? 'Configured (Env)' : 'Configured (DB)'}
                        </Badge>
                      ) : (
                        <Badge variant="neutral">Not configured</Badge>
                      )}
                    </div>
                    {prov.notes && <p className="text-xs text-[var(--fg-muted)]">{prov.notes}</p>}
                    <div className="flex flex-wrap items-center gap-x-3 gap-y-1 font-mono text-[11px] text-[var(--fg-subtle)]">
                      <span>{prov.env_prefix}_CLIENT_ID</span>
                      {prov.client_id && (
                        <span className="truncate max-w-[260px]">client: {prov.client_id}</span>
                      )}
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
                        onClick={() =>
                          setConfirmAction({
                            title: `Clear ${prov.display_name} credentials?`,
                            description:
                              'Removes the database-stored OAuth app credentials. Env vars, if present, will still apply.',
                            confirmLabel: 'Clear',
                            run: () => clearProviderMutation.mutate(prov.slug),
                          })
                        }
                        aria-label={`Clear ${prov.display_name}`}
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </Button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </TabsContent>
        )}

        {isAdmin && (
          <TabsContent value="webhook" className="pt-5">
            <form
              className="max-w-lg space-y-4 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-5"
              onSubmit={(e) => {
                e.preventDefault();
                if (!saveWebhookMutation.isPending) saveWebhookMutation.mutate();
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <div className="text-[13px] font-medium text-[var(--fg)]">
                  Approval notification webhook
                </div>
                {webhookQuery.data?.has_secret && <Badge variant="ok">HMAC configured</Badge>}
              </div>
              <label className="block space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Webhook URL</span>
                <Input
                  placeholder="https://buzz.minocorp.io/api/webhooks/..."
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
                  value={webhookSecret}
                  onChange={(e) => setWebhookSecret(e.target.value)}
                />
              </label>
              <Button type="submit" variant="primary" size="sm" disabled={saveWebhookMutation.isPending}>
                Save webhook
              </Button>
            </form>
          </TabsContent>
        )}
      </Tabs>

      <Dialog open={ruleOpen} onOpenChange={setRuleOpen}>
        <DialogContent title="Add rule" description="Evaluated in priority order: deny > ask > allow.">
          <form
            className="space-y-3.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (!createRuleMutation.isPending) createRuleMutation.mutate();
            }}
          >
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Server glob</span>
                <Input value={serverGlob} onChange={(e) => setServerGlob(e.target.value)} />
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Tool glob</span>
                <Input value={toolGlob} onChange={(e) => setToolGlob(e.target.value)} />
              </label>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Action</span>
                <Select value={ruleAction} onValueChange={(v) => setRuleAction(v as RuleAction)}>
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="ask">ask</SelectItem>
                    <SelectItem value="deny">deny</SelectItem>
                    <SelectItem value="allow">allow</SelectItem>
                  </SelectContent>
                </Select>
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Applies to</span>
                <Select value={ruleRole} onValueChange={setRuleRole}>
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="*">everyone</SelectItem>
                    <SelectItem value="member">member</SelectItem>
                    <SelectItem value="admin">admin</SelectItem>
                  </SelectContent>
                </Select>
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Approver</span>
                <Select
                  value={approverRole}
                  onValueChange={(v) => setApproverRole(v as ApproverRole)}
                >
                  <SelectTrigger>
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="self_or_admin">self or admin</SelectItem>
                    <SelectItem value="admin">admin only</SelectItem>
                  </SelectContent>
                </Select>
              </label>
            </div>
            <label className="flex items-center justify-between text-xs">
              <span className="text-[var(--fg-muted)]">Only match destructive tools</span>
              <Switch checked={destructiveOnly} onCheckedChange={setDestructiveOnly} />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Note</span>
              <Input
                placeholder="Require confirmation before refunds"
                value={ruleNote}
                onChange={(e) => setRuleNote(e.target.value)}
              />
            </label>
            <div className="flex justify-end gap-2 pt-2">
              <Button type="button" variant="ghost" onClick={() => setRuleOpen(false)}>
                Cancel
              </Button>
              <Button type="submit" variant="primary" disabled={createRuleMutation.isPending}>
                Add rule
              </Button>
            </div>
          </form>
        </DialogContent>
      </Dialog>

      <Dialog open={reqOpen} onOpenChange={setReqOpen}>
        <DialogContent
          title="Request timed access"
          description="Request temporary access to a restricted server or tool."
        >
          <form
            className="space-y-3.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (reqServer && reqReason.trim() && !requestAccessMutation.isPending) {
                requestAccessMutation.mutate();
              }
            }}
          >
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Server</span>
              <Select value={reqServer} onValueChange={setReqServer}>
                <SelectTrigger>
                  <SelectValue placeholder="Choose server" />
                </SelectTrigger>
                <SelectContent>
                  {servers.map((v) => (
                    <SelectItem key={v.server.id} value={v.server.slug}>
                      {v.server.display_name} ({v.server.slug})
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </label>
            <div className="grid grid-cols-2 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Tool (* for all)</span>
                <Input value={reqTool} onChange={(e) => setReqTool(e.target.value)} />
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Minutes</span>
                <Input
                  type="number"
                  min={1}
                  max={480}
                  value={reqMinutes}
                  onChange={(e) => setReqMinutes(e.target.value)}
                />
              </label>
            </div>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Reason</span>
              <Input
                placeholder="Refund duplicate order #412"
                value={reqReason}
                onChange={(e) => setReqReason(e.target.value)}
              />
            </label>
            <div className="flex justify-end gap-2 pt-2">
              <Button type="button" variant="ghost" onClick={() => setReqOpen(false)}>
                Cancel
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={!reqServer || !reqReason.trim() || requestAccessMutation.isPending}
              >
                Submit request
              </Button>
            </div>
          </form>
        </DialogContent>
      </Dialog>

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
              <SnippetBox
                label="Authorized Redirect URI"
                value={`${me.public_url.replace(/\/$/, '')}/auth/upstream/callback`}
                compact
              />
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
        open={confirmAction !== null}
        onOpenChange={(o) => !o && setConfirmAction(null)}
        title={confirmAction?.title ?? ''}
        description={confirmAction?.description ?? ''}
        confirmLabel={confirmAction?.confirmLabel ?? 'Confirm'}
        pending={
          deleteRuleMutation.isPending ||
          revokeKeyMutation.isPending ||
          revokeAgentMutation.isPending ||
          clearProviderMutation.isPending
        }
        onConfirm={() => confirmAction?.run()}
      />
    </div>
  );
}
