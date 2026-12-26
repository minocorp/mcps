import { useState } from 'react';
import { useQuery } from '@tanstack/react-query';
import { type ActivityRecord, apiFetch } from '@/lib/api';
import { Badge } from '@/components/ui/badge';
import { Input } from '@/components/ui/input';
import { Sheet, SheetContent } from '@/components/ui/sheet';
import { ActivityStatusDot } from '@/components/mcps/status-dot';

export function ActivityPage() {
  const [serverFilter, setServerFilter] = useState('');
  const [selected, setSelected] = useState<ActivityRecord | null>(null);

  const { data, isLoading } = useQuery({
    queryKey: ['activity', serverFilter],
    queryFn: () =>
      apiFetch<{ activity: ActivityRecord[] }>(
        `/api/v1/activity?limit=150${serverFilter.trim() ? `&server=${encodeURIComponent(serverFilter.trim())}` : ''}`,
      ),
  });

  const rows = data?.activity ?? [];

  return (
    <div className="space-y-5">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Activity</h1>
          <p className="text-xs text-[var(--fg-muted)]">
            Live stream of tool invocations across agents. Sensitive fields are automatically redacted.
          </p>
        </div>
        <Input
          placeholder="Filter by server slug..."
          value={serverFilter}
          onChange={(e) => setServerFilter(e.target.value)}
          className="sm:w-56"
        />
      </div>

      <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
        {isLoading && <div className="p-6 text-xs text-[var(--fg-muted)]">Loading activity...</div>}
        {!isLoading && rows.length === 0 && (
          <div className="p-8 text-center text-xs text-[var(--fg-muted)]">
            No tool calls recorded yet.
          </div>
        )}
        {rows.map((item) => (
          <button
            key={item.id}
            type="button"
            onClick={() => setSelected(item)}
            className="flex w-full flex-col gap-1.5 px-3.5 py-2.5 text-left hover:bg-[var(--surface-hover)]/60 transition-colors cursor-pointer sm:flex-row sm:items-center sm:justify-between"
          >
            <div className="min-w-0 space-y-0.5">
              <div className="flex flex-wrap items-center gap-2">
                <ActivityStatusDot status={item.status} />
                <span className="font-mono text-[13px] font-medium truncate">
                  {item.server_slug}__{item.tool_name}
                </span>
                <Badge className="font-mono">{item.agent_name}</Badge>
              </div>
              <div className="flex flex-wrap items-center gap-2 text-xs text-[var(--fg-muted)]">
                <span>{item.user_email ?? 'unknown'}</span>
                {item.error_message && (
                  <span className="truncate text-[var(--status-error)]">{item.error_message}</span>
                )}
              </div>
            </div>
            <div className="flex items-center gap-3 shrink-0 font-mono text-xs text-[var(--fg-muted)]">
              <span>{item.duration_ms}ms</span>
              <span>{new Date(item.created_at).toLocaleTimeString()}</span>
            </div>
          </button>
        ))}
      </div>

      <Sheet open={selected !== null} onOpenChange={(o) => !o && setSelected(null)}>
        <SheetContent
          title={selected ? `${selected.server_slug}__${selected.tool_name}` : ''}
          subtitle={selected ? `${selected.user_email ?? ''} · ${selected.agent_name}` : undefined}
        >
          {selected && (
            <div className="space-y-4 text-xs">
              <div className="grid grid-cols-2 gap-2 rounded-md border border-[var(--border)] bg-[var(--bg)] p-3">
                <div>
                  <div className="text-[var(--fg-muted)]">Status</div>
                  <div className="mt-0.5">
                    <ActivityStatusDot status={selected.status} />
                  </div>
                </div>
                <div>
                  <div className="text-[var(--fg-muted)]">Latency</div>
                  <div className="mt-0.5 font-mono">{selected.duration_ms}ms</div>
                </div>
                <div>
                  <div className="text-[var(--fg-muted)]">Time</div>
                  <div className="mt-0.5 font-mono">
                    {new Date(selected.created_at).toLocaleString()}
                  </div>
                </div>
                {selected.trace_id && (
                  <div>
                    <div className="text-[var(--fg-muted)]">Trace ID</div>
                    <div className="mt-0.5 truncate font-mono">{selected.trace_id}</div>
                  </div>
                )}
              </div>

              {selected.error_message && (
                <div className="space-y-1">
                  <div className="font-medium text-[var(--fg-muted)]">Error</div>
                  <div className="rounded-md border border-[var(--status-error)]/30 bg-[var(--status-error)]/10 p-2.5 font-mono text-[var(--status-error)]">
                    {selected.error_message}
                  </div>
                </div>
              )}

              {selected.args_redacted && (
                <div className="space-y-1">
                  <div className="font-medium text-[var(--fg-muted)]">Arguments (redacted)</div>
                  <pre className="overflow-auto rounded-md border border-[var(--border)] bg-[var(--bg)] p-2.5 font-mono text-[11px]">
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
