import { useMemo, useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { Check, Copy, Search, X } from 'lucide-react';
import { type ActivityRecord, type ActivityStatus, apiFetch } from '@/lib/api';
import { cn } from '@/lib/cn';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Sheet, SheetContent } from '@/components/ui/sheet';
import { ActivityStatusDot } from '@/components/mcps/status-dot';

type StatusFilter = 'all' | 'ok' | 'errors' | 'denied' | 'pending';

const STATUS_FILTERS: Array<{ id: StatusFilter; label: string }> = [
  { id: 'all', label: 'All' },
  { id: 'ok', label: 'OK' },
  { id: 'errors', label: 'Errors' },
  { id: 'denied', label: 'Denied' },
  { id: 'pending', label: 'Pending' },
];

function matchesStatus(status: ActivityStatus, filter: StatusFilter): boolean {
  if (filter === 'all') return true;
  if (filter === 'ok') return status === 'ok';
  if (filter === 'errors') {
    return status === 'error' || status === 'timeout' || status === 'auth_required';
  }
  if (filter === 'denied') return status === 'denied';
  return status === 'pending_approval';
}

function formatCompactTime(iso: string): string {
  const date = new Date(iso);
  const diffSec = Math.floor((Date.now() - date.getTime()) / 1000);
  if (diffSec < 60 && diffSec >= 0) return `${diffSec}s ago`;
  if (diffSec < 3600 && diffSec >= 0) return `${Math.floor(diffSec / 60)}m ago`;
  if (diffSec < 86400 && diffSec >= 0) return `${Math.floor(diffSec / 3600)}h ago`;
  return date.toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function ActivityPage() {
  const [query, setQuery] = useState('');
  const [statusFilter, setStatusFilter] = useState<StatusFilter>('all');
  const [selected, setSelected] = useState<ActivityRecord | null>(null);
  const [copiedField, setCopiedField] = useState<string | null>(null);

  const { data, isLoading } = useQuery({
    queryKey: ['activity'],
    queryFn: () => apiFetch<{ activity: ActivityRecord[] }>('/api/v1/activity?limit=200'),
  });

  const all = data?.activity ?? [];

  const counts = useMemo(() => {
    const out: Record<StatusFilter, number> = {
      all: all.length,
      ok: 0,
      errors: 0,
      denied: 0,
      pending: 0,
    };
    for (const item of all) {
      if (matchesStatus(item.status, 'ok')) out.ok += 1;
      else if (matchesStatus(item.status, 'errors')) out.errors += 1;
      else if (matchesStatus(item.status, 'denied')) out.denied += 1;
      else if (matchesStatus(item.status, 'pending')) out.pending += 1;
    }
    return out;
  }, [all]);

  const rows = useMemo(() => {
    const q = query.trim().toLowerCase();
    return all.filter((item) => {
      if (!matchesStatus(item.status, statusFilter)) return false;
      if (!q) return true;
      return (
        item.server_slug.toLowerCase().includes(q) ||
        item.tool_name.toLowerCase().includes(q) ||
        item.agent_name.toLowerCase().includes(q) ||
        (item.user_email ?? '').toLowerCase().includes(q)
      );
    });
  }, [all, statusFilter, query]);

  const copyText = async (field: string, value: string) => {
    try {
      await navigator.clipboard.writeText(value);
      setCopiedField(field);
      window.setTimeout(() => setCopiedField(null), 1500);
    } catch {
      return;
    }
  };

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <div className="flex items-center gap-2">
            <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
              Activity
            </h1>
            <span className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface)] px-2 py-0.5 text-[11px] font-medium text-[var(--fg-muted)]">
              <span className="h-1.5 w-1.5 rounded-full bg-[var(--status-ok)] animate-pulse" />
              Live
            </span>
          </div>
          <p className="mt-1 text-xs text-[var(--fg-muted)]">
            Real-time audit stream of tool invocations across connected agents. Sensitive arguments
            are redacted.
          </p>
        </div>
      </div>

      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        <div className="no-scrollbar flex items-center gap-1 overflow-x-auto">
          {STATUS_FILTERS.map((f) => (
            <button
              key={f.id}
              type="button"
              onClick={() => setStatusFilter(f.id)}
              className={cn(
                'whitespace-nowrap rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer',
                statusFilter === f.id
                  ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
                  : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
              )}
            >
              {f.label}{' '}
              <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                {counts[f.id]}
              </span>
            </button>
          ))}
        </div>
        <div className="relative sm:w-64">
          <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--fg-muted)]" />
          <Input
            placeholder="Filter server, tool, or agent..."
            value={query}
            onChange={(e) => setQuery(e.target.value)}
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
        {isLoading && (
          <div className="space-y-2.5 p-4">
            <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
            <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
          </div>
        )}
        {!isLoading && rows.length === 0 && (
          <div className="px-6 py-10 text-center text-xs text-[var(--fg-muted)]">
            {all.length === 0
              ? 'No tool calls recorded yet. Invocations from connected agents or the Tools playground will stream here.'
              : 'No events match the current filter.'}
          </div>
        )}
        {rows.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => {
              setCopiedField(null);
              setSelected(item);
            }}
            className="flex w-full flex-col gap-1.5 px-4 py-2.5 text-left transition-colors hover:bg-[var(--surface-hover)]/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)] cursor-pointer sm:flex-row sm:items-center sm:justify-between"
          >
            <div className="min-w-0 space-y-0.5">
              <div className="flex flex-wrap items-center gap-2">
                <ActivityStatusDot status={item.status} />
                <span className="truncate font-mono text-[13px]">
                  <span className="text-[var(--fg-subtle)]">{item.server_slug}__</span>
                  <span className="font-medium text-[var(--fg)]">{item.tool_name}</span>
                </span>
              </div>
              <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-xs text-[var(--fg-muted)]">
                <span>{item.user_email ?? 'unknown'}</span>
                <span className="text-[var(--fg-subtle)]">·</span>
                <span className="font-mono text-[11px]">{item.agent_name}</span>
                {item.error_message && (
                  <>
                    <span className="text-[var(--fg-subtle)]">·</span>
                    <span className="truncate text-[var(--status-error)]">
                      {item.error_message}
                    </span>
                  </>
                )}
              </div>
            </div>
            <div className="flex items-center gap-3 shrink-0 font-mono text-[11px] text-[var(--fg-subtle)]">
              <span>{item.duration_ms}ms</span>
              <span title={new Date(item.created_at).toLocaleString()}>
                {formatCompactTime(item.created_at)}
              </span>
            </div>
          </button>
        ))}
      </div>

      <Sheet open={selected !== null} onOpenChange={(o) => !o && setSelected(null)}>
        <SheetContent
          title={selected ? `${selected.server_slug}__${selected.tool_name}` : ''}
          subtitle={
            selected ? `${selected.user_email ?? 'unknown'} · ${selected.agent_name}` : undefined
          }
        >
          {selected && (
            <div className="space-y-4 text-xs">
              <div className="grid grid-cols-2 gap-3 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3.5">
                <div>
                  <div className="text-[11px] text-[var(--fg-muted)]">Status</div>
                  <div className="mt-1">
                    <ActivityStatusDot status={selected.status} />
                  </div>
                </div>
                <div>
                  <div className="text-[11px] text-[var(--fg-muted)]">Latency</div>
                  <div className="mt-1 font-mono text-[var(--fg)]">{selected.duration_ms}ms</div>
                </div>
                <div>
                  <div className="text-[11px] text-[var(--fg-muted)]">Timestamp</div>
                  <div className="mt-1 font-mono text-[var(--fg)]">
                    {new Date(selected.created_at).toLocaleString()}
                  </div>
                </div>
                {selected.trace_id && (
                  <div>
                    <div className="flex items-center justify-between text-[11px] text-[var(--fg-muted)]">
                      <span>Trace ID</span>
                      <button
                        type="button"
                        onClick={() => void copyText('trace', selected.trace_id ?? '')}
                        className="text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                        aria-label="Copy trace ID"
                      >
                        {copiedField === 'trace' ? (
                          <Check className="h-3 w-3 text-[var(--status-ok)]" />
                        ) : (
                          <Copy className="h-3 w-3" />
                        )}
                      </button>
                    </div>
                    <div className="mt-1 truncate font-mono text-[var(--fg)]">
                      {selected.trace_id}
                    </div>
                  </div>
                )}
              </div>

              {selected.error_message && (
                <div className="space-y-1.5">
                  <div className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                    Error
                  </div>
                  <div className="rounded-md border border-[var(--status-error)]/30 bg-[var(--status-error)]/10 p-3 font-mono text-[var(--status-error)] break-words">
                    {selected.error_message}
                  </div>
                </div>
              )}

              {selected.args_redacted && (
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                      Arguments (redacted)
                    </span>
                    <Button
                      variant="ghost"
                      size="sm"
                      onClick={() =>
                        void copyText('args', JSON.stringify(selected.args_redacted, null, 2))
                      }
                    >
                      {copiedField === 'args' ? (
                        <Check className="h-3 w-3 text-[var(--status-ok)]" />
                      ) : (
                        <Copy className="h-3 w-3" />
                      )}
                      {copiedField === 'args' ? 'Copied' : 'Copy'}
                    </Button>
                  </div>
                  <pre className="overflow-auto rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3 font-mono text-[11px] leading-relaxed">
                    {JSON.stringify(selected.args_redacted, null, 2)}
                  </pre>
                </div>
              )}
            </div>
          )}
        </SheetContent>
      </Sheet>
    </div>
  );
}
