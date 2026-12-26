import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Plus, ShieldAlert, Trash2, X } from 'lucide-react';
import { toast } from 'sonner';
import {
  type AgentSessionSummary,
  type ApiKeySummary,
  type Approval,
  type ApproverRole,
  type MeResponse,
  type Role,
  type Rule,
  type RuleAction,
  type ServerView,
  type User,
  apiFetch,
} from '@/lib/api';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select';
import { Switch } from '@/components/ui/switch';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { SnippetBox } from '@/components/mcps/snippet-box';
import { ApprovalStatusDot } from '@/components/mcps/status-dot';

export function TeamPage({ me }: { me: MeResponse }) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';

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
  const [webhookLoaded, setWebhookLoaded] = useState(false);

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

  useQuery({
    queryKey: ['webhook'],
    enabled: isAdmin && !webhookLoaded,
    queryFn: async () => {
      const res = await apiFetch<{ url: string; has_secret: boolean }>('/api/v1/webhook');
      setWebhookUrl(res.url);
      setWebhookLoaded(true);
      return res;
    },
  });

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
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['rules'] }),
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
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['keys'] }),
    onError: (e: Error) => toast.error(e.message),
  });

  const revokeAgentMutation = useMutation({
    mutationFn: (id: string) => apiFetch(`/api/v1/agents/${id}`, { method: 'DELETE' }),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['keys'] }),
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
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['users'] }),
    onError: (e: Error) => toast.error(e.message),
  });

  const saveWebhookMutation = useMutation({
    mutationFn: () =>
      apiFetch('/api/v1/webhook', {
        method: 'PUT',
        body: JSON.stringify({ url: webhookUrl, secret: webhookSecret }),
      }),
    onSuccess: () => toast.success('Webhook saved'),
    onError: (e: Error) => toast.error(e.message),
  });

  const approvals = approvalsQuery.data?.approvals ?? [];
  const rules = rulesQuery.data?.rules ?? [];
  const keys = keysQuery.data?.keys ?? [];
  const agents = keysQuery.data?.agents ?? [];
  const users = usersQuery.data?.users ?? [];
  const servers = serversQuery.data?.servers ?? [];

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-lg font-semibold tracking-tight">Team &amp; Access</h1>
        <p className="text-xs text-[var(--fg-muted)]">
          Manage connected agents, static keys, guardrail rules, approvals, and team roles.
        </p>
      </div>

      <Tabs defaultValue="connect">
        <TabsList>
          <TabsTrigger value="connect">Connect &amp; Keys</TabsTrigger>
          <TabsTrigger value="approvals">
            Approvals ({approvals.filter((a) => a.status === 'pending').length})
          </TabsTrigger>
          <TabsTrigger value="rules">Rules ({rules.length})</TabsTrigger>
          {isAdmin && <TabsTrigger value="users">Users ({users.length})</TabsTrigger>}
          {isAdmin && <TabsTrigger value="webhook">Webhook</TabsTrigger>}
        </TabsList>

        <TabsContent value="connect" className="pt-4 space-y-5">
          <div className="space-y-3 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-4">
            <div className="text-xs font-medium text-[var(--fg)]">Connect coding agents</div>
            <SnippetBox label="MCP URL (OAuth 2.1 — Antigravity, Claude Code, Codex, Cursor, OpenCode)" value={me.mcp_url} />
            <SnippetBox label="One-command CLI connect" value={`mcps connect ${me.mcp_url}`} />
          </div>

          <div className="space-y-2">
            <h2 className="text-xs font-medium uppercase tracking-wide text-[var(--fg-muted)]">
              OAuth connected agents
            </h2>
            <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
              {agents.length === 0 && (
                <div className="p-5 text-xs text-[var(--fg-muted)]">No OAuth agent sessions yet.</div>
              )}
              {agents.map((a) => (
                <div key={a.id} className="flex items-center justify-between gap-3 px-3.5 py-2.5">
                  <div className="min-w-0">
                    <div className="text-[13px] font-medium">{a.client_name}</div>
                    <div className="font-mono text-[11px] text-[var(--fg-muted)]">
                      {a.revoked_at ? 'revoked' : a.last_used_at ? `last used ${new Date(a.last_used_at).toLocaleString()}` : 'active'}
                    </div>
                  </div>
                  {!a.revoked_at && (
                    <Button variant="ghost" size="sm" onClick={() => revokeAgentMutation.mutate(a.id)}>
                      Revoke
                    </Button>
                  )}
                </div>
              ))}
            </div>
          </div>

          <div className="space-y-2">
            <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
              <h2 className="text-xs font-medium uppercase tracking-wide text-[var(--fg-muted)]">
                Static API keys (CI, scripts, pi)
              </h2>
              <div className="flex items-center gap-2">
                <Input
                  placeholder="Key name (e.g. macbook-pi)"
                  value={newKeyName}
                  onChange={(e) => setNewKeyName(e.target.value)}
                  className="sm:w-52"
                />
                <Button
                  variant="primary"
                  size="sm"
                  disabled={!newKeyName.trim() || createKeyMutation.isPending}
                  onClick={() => createKeyMutation.mutate()}
                >
                  Create key
                </Button>
              </div>
            </div>

            {createdToken && (
              <div className="rounded-lg border border-[var(--status-warn)]/40 bg-[var(--status-warn)]/10 p-3 space-y-2">
                <div className="text-xs font-medium">Copy this key now — it will not be shown again.</div>
                <SnippetBox value={createdToken} />
              </div>
            )}

            <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
              {keys.length === 0 && (
                <div className="p-5 text-xs text-[var(--fg-muted)]">No static keys issued.</div>
              )}
              {keys.map((k) => (
                <div key={k.id} className="flex items-center justify-between gap-3 px-3.5 py-2.5">
                  <div className="min-w-0">
                    <div className="flex items-center gap-2">
                      <span className="text-[13px] font-medium">{k.name}</span>
                      <Badge className="font-mono">mcps_{k.key_prefix}_...</Badge>
                    </div>
                    <div className="font-mono text-[11px] text-[var(--fg-muted)]">
                      {k.revoked_at ? 'revoked' : k.last_used_at ? `used ${new Date(k.last_used_at).toLocaleString()}` : 'never used'}
                    </div>
                  </div>
                  {!k.revoked_at && (
                    <Button variant="ghost" size="sm" onClick={() => revokeKeyMutation.mutate(k.id)}>
                      Revoke
                    </Button>
                  )}
                </div>
              ))}
            </div>
          </div>
        </TabsContent>

        <TabsContent value="approvals" className="pt-4 space-y-4">
          <div className="flex justify-end">
            <Button variant="outline" size="sm" onClick={() => setReqOpen(true)}>
              <ShieldAlert className="h-3.5 w-3.5" />
              Request timed access
            </Button>
          </div>
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {approvals.length === 0 && (
              <div className="p-8 text-center text-xs text-[var(--fg-muted)]">
                No approval requests.
              </div>
            )}
            {approvals.map((a) => (
              <div key={a.id} className="p-3.5 space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <ApprovalStatusDot status={a.status} />
                    <span className="font-mono text-[13px] font-medium">
                      {a.server_slug ?? a.server_id}__{a.tool_name}
                    </span>
                    <Badge>{a.args_hash ? 'single call' : 'timed grant'}</Badge>
                  </div>
                  <span className="text-xs text-[var(--fg-muted)]">
                    {a.requester_email ?? a.requester_id} · {a.agent_name}
                  </span>
                </div>
                {a.reason && <div className="text-xs text-[var(--fg-muted)]">{a.reason}</div>}
                {a.args_preview && (
                  <pre className="overflow-auto rounded-md border border-[var(--border)] bg-[var(--bg)] p-2 font-mono text-[11px]">
                    {JSON.stringify(a.args_preview, null, 2)}
                  </pre>
                )}
                {a.status === 'pending' && (
                  <div className="flex flex-wrap gap-2">
                    <Button
                      variant="primary"
                      size="sm"
                      className="min-h-10 sm:min-h-8"
                      onClick={() => decideMutation.mutate({ id: a.id, approved: true })}
                    >
                      <Check className="h-3.5 w-3.5" />
                      Approve once
                    </Button>
                    <Button
                      variant="outline"
                      size="sm"
                      className="min-h-10 sm:min-h-8"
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

        <TabsContent value="rules" className="pt-4 space-y-4">
          {isAdmin && (
            <div className="flex justify-end">
              <Button variant="primary" size="sm" onClick={() => setRuleOpen(true)}>
                <Plus className="h-3.5 w-3.5" />
                Add rule
              </Button>
            </div>
          )}
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {rules.length === 0 && (
              <div className="p-8 text-center text-xs text-[var(--fg-muted)]">
                No rules configured. All enabled tools default to allow.
              </div>
            )}
            {rules.map((r) => (
              <div key={r.id} className="flex items-center justify-between gap-3 px-3.5 py-2.5">
                <div className="min-w-0 space-y-0.5">
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge
                      className={
                        r.action === 'deny'
                          ? 'text-[var(--status-error)] border-[var(--status-error)]/30'
                          : r.action === 'ask'
                            ? 'text-[var(--status-warn)] border-[var(--status-warn)]/30'
                            : 'text-[var(--status-ok)]'
                      }
                    >
                      {r.action}
                    </Badge>
                    <span className="font-mono text-[13px]">
                      {r.server_glob}:{r.tool_glob}
                    </span>
                    <Badge>role:{r.target_role}</Badge>
                    {r.destructive_only && <Badge>destructive only</Badge>}
                  </div>
                  {r.note && <div className="text-xs text-[var(--fg-muted)]">{r.note}</div>}
                </div>
                {isAdmin && (
                  <Button
                    variant="ghost"
                    size="icon"
                    onClick={() => deleteRuleMutation.mutate(r.id)}
                    aria-label="Delete rule"
                  >
                    <Trash2 className="h-3.5 w-3.5" />
                  </Button>
                )}
              </div>
            ))}
          </div>
        </TabsContent>

        {isAdmin && (
          <TabsContent value="users" className="pt-4">
            <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
              {users.map((u) => (
                <div
                  key={u.id}
                  className="flex flex-col gap-2.5 p-3.5 sm:flex-row sm:items-center sm:justify-between"
                >
                  <div className="min-w-0">
                    <div className="font-medium text-[13px] truncate">{u.email}</div>
                    <div className="text-xs text-[var(--fg-muted)]">
                      {u.name} · {u.auth_source}
                    </div>
                  </div>
                  <div className="flex flex-wrap items-center gap-2">
                    <Input
                      defaultValue={u.groups.join(', ')}
                      placeholder="groups (eng, ops)"
                      className="w-40"
                      onBlur={(e) => {
                        const groups = e.target.value
                          .split(',')
                          .map((g) => g.trim())
                          .filter(Boolean);
                        updateUserMutation.mutate({ id: u.id, groups });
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
              ))}
            </div>
          </TabsContent>
        )}

        {isAdmin && (
          <TabsContent value="webhook" className="pt-4">
            <div className="max-w-lg space-y-3 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-4">
              <div className="text-xs font-medium">Approval notification webhook (Buzz / Slack)</div>
              <label className="block space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Webhook URL</span>
                <Input
                  placeholder="https://buzz.minocorp.io/api/webhooks/..."
                  value={webhookUrl}
                  onChange={(e) => setWebhookUrl(e.target.value)}
                />
              </label>
              <label className="block space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">HMAC signing secret (optional)</span>
                <Input
                  type="password"
                  value={webhookSecret}
                  onChange={(e) => setWebhookSecret(e.target.value)}
                />
              </label>
              <Button variant="primary" size="sm" onClick={() => saveWebhookMutation.mutate()}>
                Save webhook
              </Button>
            </div>
          </TabsContent>
        )}
      </Tabs>

      <Dialog open={ruleOpen} onOpenChange={setRuleOpen}>
        <DialogContent title="Add Rule" description="Evaluated as deny > ask > allow.">
          <div className="space-y-3">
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
                <span className="text-[var(--fg-muted)]">Applies to role</span>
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
              <span className="text-[var(--fg-muted)]">Only match destructiveHint tools</span>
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
              <Button variant="ghost" onClick={() => setRuleOpen(false)}>
                Cancel
              </Button>
              <Button variant="primary" onClick={() => createRuleMutation.mutate()}>
                Add rule
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>

      <Dialog open={reqOpen} onOpenChange={setReqOpen}>
        <DialogContent title="Request Timed Access" description="Request temporary access to a restricted server or tool.">
          <div className="space-y-3">
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Server</span>
              <Select value={reqServer} onValueChange={setReqServer}>
                <SelectTrigger>
                  <SelectValue placeholder="Choose server" />
                </SelectTrigger>
                <SelectContent>
                  {servers.map((v) => (
                    <SelectItem key={v.server.id} value={v.server.slug}>
                      {v.server.slug}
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
                <Input value={reqMinutes} onChange={(e) => setReqMinutes(e.target.value)} />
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
              <Button variant="ghost" onClick={() => setReqOpen(false)}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={!reqServer || !reqReason.trim()}
                onClick={() => requestAccessMutation.mutate()}
              >
                Submit request
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}
