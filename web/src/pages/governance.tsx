import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Plus, ShieldAlert, Trash2, X } from 'lucide-react';
import { toast } from 'sonner';
import {
  type Approval,
  type ApproverRole,
  type MeResponse,
  type Rule,
  type RuleAction,
  type ServerView,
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
import { ApprovalStatusDot } from '@/components/mcps/status-dot';

type GovernanceTab = 'approvals' | 'rules';

function parseGovernanceTab(pathname: string, search: string): GovernanceTab {
  if (pathname.startsWith('/rules')) return 'rules';
  const raw = new URLSearchParams(search).get('tab');
  return raw === 'rules' ? 'rules' : 'approvals';
}

export function GovernancePage({
  me,
  pathname,
  search,
  onNavigate,
}: {
  me: MeResponse;
  pathname: string;
  search: string;
  onNavigate: (path: string, replace?: boolean) => void;
}) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';
  const activeTab = parseGovernanceTab(pathname, search);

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

  const [deleteRuleTarget, setDeleteRuleTarget] = useState<Rule | null>(null);

  const approvalsQuery = useQuery({
    queryKey: ['approvals'],
    queryFn: () => apiFetch<{ approvals: Approval[] }>('/api/v1/approvals'),
  });

  const rulesQuery = useQuery({
    queryKey: ['rules'],
    queryFn: () => apiFetch<{ rules: Rule[] }>('/api/v1/rules'),
  });

  const serversQuery = useQuery({
    queryKey: ['servers'],
    queryFn: () => apiFetch<{ servers: ServerView[] }>('/api/v1/servers'),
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
    onSuccess: () => {
      toast.success('Rule deleted');
      setDeleteRuleTarget(null);
      void qc.invalidateQueries({ queryKey: ['rules'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const approvals = approvalsQuery.data?.approvals ?? [];
  const pendingCount = approvals.filter((a) => a.status === 'pending').length;
  const rules = rulesQuery.data?.rules ?? [];
  const servers = serversQuery.data?.servers ?? [];

  const selectTab = (next: GovernanceTab) => {
    onNavigate(next === 'rules' ? '/approvals?tab=rules' : '/approvals');
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
            Approvals &amp; Rules
          </h1>
          <p className="mt-1 text-xs text-[var(--fg-muted)]">
            Review sensitive tool invocations and define policy guardrails across agents.
          </p>
        </div>
        <div className="flex items-center gap-2">
          {activeTab === 'approvals' ? (
            <Button variant="outline" onClick={() => setReqOpen(true)}>
              <ShieldAlert className="h-3.5 w-3.5" />
              Request timed access
            </Button>
          ) : (
            isAdmin && (
              <Button variant="primary" onClick={() => setRuleOpen(true)}>
                <Plus className="h-3.5 w-3.5" />
                Add rule
              </Button>
            )
          )}
        </div>
      </div>

      <Tabs value={activeTab} onValueChange={(v) => selectTab(v as GovernanceTab)}>
        <TabsList>
          <TabsTrigger value="approvals">
            Approvals{pendingCount > 0 ? ` (${pendingCount})` : ''}
          </TabsTrigger>
          <TabsTrigger value="rules">Rules ({rules.length})</TabsTrigger>
        </TabsList>

        <TabsContent value="approvals" className="pt-5">
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {approvalsQuery.isLoading && (
              <div className="p-4">
                <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            )}
            {!approvalsQuery.isLoading && approvals.length === 0 && (
              <div className="flex flex-col items-center gap-2.5 px-6 py-10 text-center">
                <p className="text-xs text-[var(--fg-muted)]">
                  No approval requests yet. Add an <code className="font-mono">ask</code> rule to
                  gate sensitive tools before execution.
                </p>
                {isAdmin && (
                  <Button variant="outline" size="sm" onClick={() => selectTab('rules')}>
                    Configure rules
                  </Button>
                )}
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
          <div className="text-xs text-[var(--fg-muted)]">
            Rules are evaluated in strict priority order:{' '}
            <code className="font-mono text-[var(--fg)]">deny &gt; ask &gt; allow</code>. Enabled
            tools default to allow when no rule matches.
          </div>

          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {rulesQuery.isLoading && (
              <div className="p-4">
                <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            )}
            {!rulesQuery.isLoading && rules.length === 0 && (
              <div className="flex flex-col items-center gap-2.5 px-6 py-10 text-center">
                <p className="text-xs text-[var(--fg-muted)]">
                  No rules configured yet. All enabled tools currently run without approval prompts.
                </p>
                {isAdmin && (
                  <Button variant="primary" size="sm" onClick={() => setRuleOpen(true)}>
                    <Plus className="h-3.5 w-3.5" />
                    Add first rule
                  </Button>
                )}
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
                    onClick={() => setDeleteRuleTarget(r)}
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
      </Tabs>

      <Dialog open={ruleOpen} onOpenChange={setRuleOpen}>
        <DialogContent
          title="Add rule"
          description="Evaluated in priority order: deny > ask > allow."
        >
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
                placeholder="Require confirmation before destructive writes"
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

      <ConfirmDialog
        open={deleteRuleTarget !== null}
        onOpenChange={(o) => !o && setDeleteRuleTarget(null)}
        title="Delete rule?"
        description={
          deleteRuleTarget
            ? `Removes the ${deleteRuleTarget.action} rule matching ${deleteRuleTarget.server_glob}:${deleteRuleTarget.tool_glob}.`
            : ''
        }
        confirmLabel="Delete rule"
        pending={deleteRuleMutation.isPending}
        onConfirm={() => {
          if (deleteRuleTarget) deleteRuleMutation.mutate(deleteRuleTarget.id);
        }}
      />
    </div>
  );
}
