import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Play } from 'lucide-react';
import { toast } from 'sonner';
import { type MeResponse, type VisibleTool, apiFetch } from '@/lib/api';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input, Textarea } from '@/components/ui/input';
import { Sheet, SheetContent } from '@/components/ui/sheet';
import { Switch } from '@/components/ui/switch';

export function ToolsPage({ me }: { me: MeResponse }) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState<VisibleTool | null>(null);
  const [rawArgs, setRawArgs] = useState('{}');
  const [output, setOutput] = useState<string | null>(null);

  const { data, isLoading } = useQuery({
    queryKey: ['tools', query],
    queryFn: () =>
      apiFetch<{ tools: VisibleTool[] }>(
        `/api/v1/tools${query.trim() ? `?q=${encodeURIComponent(query.trim())}` : ''}`,
      ),
  });

  const toggleMutation = useMutation({
    mutationFn: ({ server, tool, enabled }: { server: string; tool: string; enabled: boolean }) =>
      apiFetch(`/api/v1/servers/${server}/tools/${encodeURIComponent(tool)}`, {
        method: 'PATCH',
        body: JSON.stringify({ enabled }),
      }),
    onSuccess: () => void qc.invalidateQueries({ queryKey: ['tools'] }),
    onError: (e: Error) => toast.error(e.message),
  });

  const runMutation = useMutation({
    mutationFn: () => {
      if (!selected) {
        return Promise.resolve({ result: null });
      }
      const parsed = JSON.parse(rawArgs);
      return apiFetch<{ result: unknown }>('/api/v1/playground/call', {
        method: 'POST',
        body: JSON.stringify({
          server: selected.server_slug,
          tool: selected.tool.name,
          arguments: parsed,
        }),
      });
    },
    onSuccess: (res) => {
      setOutput(JSON.stringify(res.result, null, 2));
      void qc.invalidateQueries({ queryKey: ['activity'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const tools = data?.tools ?? [];

  return (
    <div className="space-y-5">
      <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Tools</h1>
          <p className="text-xs text-[var(--fg-muted)]">
            {tools.length} cached tools across connected servers. Disable unused tools to keep agent context lean.
          </p>
        </div>
        <Input
          placeholder="Filter tools..."
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          className="sm:w-64"
        />
      </div>

      <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
        {isLoading && <div className="p-6 text-xs text-[var(--fg-muted)]">Loading tools...</div>}
        {!isLoading && tools.length === 0 && (
          <div className="p-8 text-center text-xs text-[var(--fg-muted)]">No tools found.</div>
        )}
        {tools.map((entry) => (
          <div
            key={`${entry.server_id}:${entry.tool.name}`}
            className="flex items-center justify-between gap-3 px-3.5 py-2.5 hover:bg-[var(--surface-hover)]/50 transition-colors"
          >
            <button
              type="button"
              onClick={() => {
                setSelected(entry);
                setRawArgs('{}');
                setOutput(null);
              }}
              className="min-w-0 flex-1 text-left cursor-pointer"
            >
              <div className="flex flex-wrap items-center gap-1.5">
                <span className="font-mono text-[13px] font-medium text-[var(--fg)]">
                  {entry.server_slug}__{entry.tool.name}
                </span>
                {entry.tool.destructive_hint && (
                  <Badge className="border-[var(--status-error)]/30 text-[var(--status-error)]">
                    destructive
                  </Badge>
                )}
                {entry.tool.read_only_hint && <Badge>read-only</Badge>}
              </div>
              {entry.tool.description && (
                <p className="truncate text-xs text-[var(--fg-muted)]">{entry.tool.description}</p>
              )}
            </button>
            {isAdmin && (
              <Switch
                checked={entry.enabled}
                onCheckedChange={(enabled) =>
                  toggleMutation.mutate({
                    server: entry.server_slug,
                    tool: entry.tool.name,
                    enabled,
                  })
                }
              />
            )}
          </div>
        ))}
      </div>

      <Sheet open={selected !== null} onOpenChange={(o) => !o && setSelected(null)}>
        <SheetContent
          title={selected ? `${selected.server_slug}__${selected.tool.name}` : ''}
          subtitle={selected?.tool.description ?? undefined}
        >
          {selected && (
            <div className="space-y-4">
              <div className="space-y-1.5">
                <div className="text-xs font-medium text-[var(--fg-muted)]">Input schema</div>
                <pre className="max-h-56 overflow-auto rounded-md border border-[var(--border)] bg-[var(--bg)] p-2.5 font-mono text-[11px]">
                  {JSON.stringify(selected.tool.input_schema, null, 2)}
                </pre>
              </div>
              <div className="space-y-1.5">
                <div className="text-xs font-medium text-[var(--fg-muted)]">Playground arguments (JSON)</div>
                <Textarea
                  value={rawArgs}
                  onChange={(e) => setRawArgs(e.target.value)}
                  className="font-mono text-xs min-h-28"
                />
                <Button
                  variant="primary"
                  onClick={() => runMutation.mutate()}
                  disabled={runMutation.isPending}
                >
                  <Play className="h-3 w-3" />
                  Run tool
                </Button>
              </div>
              {output !== null && (
                <div className="space-y-1.5">
                  <div className="text-xs font-medium text-[var(--fg-muted)]">Response</div>
                  <pre className="max-h-72 overflow-auto rounded-md border border-[var(--border)] bg-[var(--bg)] p-2.5 font-mono text-[11px]">
                    {output}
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
