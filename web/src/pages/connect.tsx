import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Copy, Plus, X } from 'lucide-react';
import { toast } from 'sonner';
import {
  type AgentSessionSummary,
  type ApiKeySummary,
  type MeResponse,
  apiFetch,
} from '@/lib/api';
import { cn } from '@/lib/cn';
import { Button } from '@/components/ui/button';
import { ConfirmDialog } from '@/components/ui/confirm-dialog';
import { Input } from '@/components/ui/input';
import { SnippetBox } from '@/components/mcps/snippet-box';

type ClientGuideId = 'cli' | 'claude' | 'cursor' | 'codex' | 'json';

const CLIENT_GUIDES: Array<{ id: ClientGuideId; label: string }> = [
  { id: 'cli', label: 'CLI (Auto)' },
  { id: 'claude', label: 'Claude Code' },
  { id: 'cursor', label: 'Cursor' },
  { id: 'codex', label: 'Codex' },
  { id: 'json', label: 'MCP JSON' },
];

function buildClientSnippet(id: ClientGuideId, mcpUrl: string, publicUrl: string): {
  title: string;
  hint: string;
  code: string;
} {
  switch (id) {
    case 'cli':
      return {
        title: 'Configure all installed coding agents in one command',
        hint: 'Supports Antigravity, Claude Code, Codex, Cursor, OpenCode, and pi.',
        code: `mcps connect ${mcpUrl}`,
      };
    case 'claude':
      return {
        title: 'Add to Claude Code over Streamable HTTP (OAuth 2.1)',
        hint: 'Claude Code automatically triggers 1-click browser SSO on first connect.',
        code: `claude mcp add --transport http mcps ${mcpUrl}`,
      };
    case 'cursor':
      return {
        title: 'Add to ~/.cursor/mcp.json',
        hint: 'Cursor natively supports OAuth 2.1 with this endpoint.',
        code: JSON.stringify(
          {
            mcpServers: {
              mcps: {
                url: mcpUrl,
              },
            },
          },
          null,
          2,
        ),
      };
    case 'codex':
      return {
        title: 'Add to ~/.codex/config.toml',
        hint: 'Use mcps connect for automatic TOML merge without overwriting existing settings.',
        code: `[mcp_servers.mcps]\nurl = "${mcpUrl}"`,
      };
    case 'json':
      return {
        title: 'Standard MCP client configuration',
        hint: `Import existing configs into this hub anytime with: mcps import ${publicUrl}`,
        code: JSON.stringify(
          {
            mcpServers: {
              mcps: {
                url: mcpUrl,
                headers: {
                  Authorization: 'Bearer <YOUR_API_KEY_IF_NO_OAUTH>',
                },
              },
            },
          },
          null,
          2,
        ),
      };
  }
}

export function ConnectPage({ me }: { me: MeResponse }) {
  const qc = useQueryClient();
  const [clientTab, setClientTab] = useState<ClientGuideId>('cli');
  const [copiedCode, setCopiedCode] = useState(false);
  const [newKeyName, setNewKeyName] = useState('');
  const [createdToken, setCreatedToken] = useState<string | null>(null);
  const [confirmAction, setConfirmAction] = useState<{
    title: string;
    description: string;
    confirmLabel: string;
    run: () => void;
  } | null>(null);

  const keysQuery = useQuery({
    queryKey: ['keys'],
    queryFn: () =>
      apiFetch<{ keys: ApiKeySummary[]; agents: AgentSessionSummary[] }>('/api/v1/keys'),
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

  const keys = keysQuery.data?.keys ?? [];
  const agents = keysQuery.data?.agents ?? [];
  const snippet = buildClientSnippet(clientTab, me.mcp_url, me.public_url);

  const copyCode = async () => {
    try {
      await navigator.clipboard.writeText(snippet.code);
      setCopiedCode(true);
      toast.success('Copied snippet');
      window.setTimeout(() => setCopiedCode(false), 1500);
    } catch {
      toast.error('Failed to copy');
    }
  };

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
          Connect &amp; Keys
        </h1>
        <p className="mt-1 text-xs text-[var(--fg-muted)]">
          Point coding agents to one unified MCP endpoint with automatic OAuth 2.1 or static keys.
        </p>
      </div>

      <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-4 sm:p-5 space-y-4">
        <SnippetBox label="Unified MCP endpoint" value={me.mcp_url} compact />

        <div className="space-y-3 border-t border-[var(--border)] pt-4">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="no-scrollbar flex items-center gap-1 overflow-x-auto">
              {CLIENT_GUIDES.map((g) => (
                <button
                  key={g.id}
                  type="button"
                  onClick={() => {
                    setClientTab(g.id);
                    setCopiedCode(false);
                  }}
                  className={cn(
                    'whitespace-nowrap rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer',
                    clientTab === g.id
                      ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
                      : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
                  )}
                >
                  {g.label}
                </button>
              ))}
            </div>
            <Button variant="outline" size="sm" onClick={() => void copyCode()}>
              {copiedCode ? (
                <Check className="h-3 w-3 text-[var(--status-ok)]" />
              ) : (
                <Copy className="h-3 w-3" />
              )}
              {copiedCode ? 'Copied' : 'Copy'}
            </Button>
          </div>

          <div className="space-y-1.5">
            <div className="text-xs font-medium text-[var(--fg)]">{snippet.title}</div>
            <pre className="overflow-x-auto rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3 font-mono text-xs leading-relaxed text-[var(--fg)]">
              {snippet.code}
            </pre>
            <p className="text-[11px] text-[var(--fg-subtle)]">{snippet.hint}</p>
          </div>
        </div>
      </div>

      <div className="space-y-2.5">
        <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
          OAuth agent sessions ({agents.filter((a) => !a.revoked_at).length})
        </h2>
        <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
          {keysQuery.isLoading && (
            <div className="p-4">
              <div className="h-9 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
            </div>
          )}
          {!keysQuery.isLoading && agents.length === 0 && (
            <div className="px-4 py-6 text-xs text-[var(--fg-muted)]">
              No OAuth agent sessions yet. Connect an agent above to authorize with one click.
            </div>
          )}
          {agents.map((a) => (
            <div
              key={a.id}
              className={cn(
                'flex items-center justify-between gap-3 px-4 py-3',
                a.revoked_at && 'opacity-55',
              )}
            >
              <div className="min-w-0">
                <div className="flex items-center gap-2">
                  <span
                    className={cn(
                      'h-1.5 w-1.5 rounded-full shrink-0',
                      a.revoked_at ? 'bg-[var(--fg-subtle)]' : 'bg-[var(--status-ok)]',
                    )}
                  />
                  <span className="truncate text-[13px] font-medium text-[var(--fg)]">
                    {a.client_name}
                  </span>
                </div>
                <div className="mt-0.5 pl-3.5 font-mono text-[11px] text-[var(--fg-subtle)]">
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
            Static API keys ({keys.filter((k) => !k.revoked_at).length})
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
              placeholder="Key name (e.g. ci-runner)"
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
              <Plus className="h-3.5 w-3.5" />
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
              No static keys issued. Create one for headless CI scripts or clients without OAuth.
            </div>
          )}
          {keys.map((k) => (
            <div
              key={k.id}
              className={cn(
                'flex items-center justify-between gap-3 px-4 py-3',
                k.revoked_at && 'opacity-55',
              )}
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

      <ConfirmDialog
        open={confirmAction !== null}
        onOpenChange={(o) => !o && setConfirmAction(null)}
        title={confirmAction?.title ?? ''}
        description={confirmAction?.description ?? ''}
        confirmLabel={confirmAction?.confirmLabel ?? 'Confirm'}
        pending={revokeKeyMutation.isPending || revokeAgentMutation.isPending}
        onConfirm={() => confirmAction?.run()}
      />
    </div>
  );
}
