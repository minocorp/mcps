import { useEffect, useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, ChevronDown, ChevronRight, Copy, Loader2, Play, Search, X } from 'lucide-react';
import { toast } from 'sonner';
import { type MeResponse, type VisibleTool, apiFetch } from '@/lib/api';
import { cn } from '@/lib/cn';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Input, Textarea } from '@/components/ui/input';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { Sheet, SheetContent } from '@/components/ui/sheet';
import { Switch } from '@/components/ui/switch';

type QuickFilter = 'all' | 'enabled' | 'destructive';

function buildArgsTemplate(schema: unknown): string {
  if (!schema || typeof schema !== 'object') return '{}';
  const obj = schema as {
    properties?: Record<string, { type?: string; default?: unknown; enum?: unknown[] }>;
    required?: string[];
  };
  const props = obj.properties;
  if (!props || Object.keys(props).length === 0) return '{}';
  const requiredSet = new Set(obj.required ?? []);
  const keys = requiredSet.size > 0 ? [...requiredSet].filter((k) => k in props) : [];
  if (keys.length === 0) return '{}';
  const out: Record<string, unknown> = {};
  for (const key of keys) {
    const def = props[key];
    if (def?.default !== undefined) {
      out[key] = def.default;
    } else if (def?.enum && def.enum.length > 0) {
      out[key] = def.enum[0];
    } else if (def?.type === 'number' || def?.type === 'integer') {
      out[key] = 0;
    } else if (def?.type === 'boolean') {
      out[key] = false;
    } else if (def?.type === 'array') {
      out[key] = [];
    } else if (def?.type === 'object') {
      out[key] = {};
    } else {
      out[key] = '';
    }
  }
  return JSON.stringify(out, null, 2);
}

export function ToolsPage({ me, search }: { me: MeResponse; search: string }) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';
  const initialServer = new URLSearchParams(search).get('server') ?? 'all';

  const [query, setQuery] = useState('');
  const [debouncedQuery, setDebouncedQuery] = useState('');
  const [serverFilter, setServerFilter] = useState(initialServer);
  const [quickFilter, setQuickFilter] = useState<QuickFilter>('all');
  const [selected, setSelected] = useState<VisibleTool | null>(null);
  const [showSchema, setShowSchema] = useState(false);
  const [rawArgs, setRawArgs] = useState('{}');
  const [jsonError, setJsonError] = useState<string | null>(null);
  const [output, setOutput] = useState<string | null>(null);
  const [copiedOutput, setCopiedOutput] = useState(false);

  useEffect(() => {
    const next = new URLSearchParams(search).get('server');
    if (next) {
      setServerFilter(next);
    }
  }, [search]);

  useEffect(() => {
    const id = window.setTimeout(() => {
      setDebouncedQuery(query.trim());
    }, 220);
    return () => window.clearTimeout(id);
  }, [query]);

  const { data, isLoading } = useQuery({
    queryKey: ['tools', debouncedQuery],
    queryFn: () =>
      apiFetch<{ tools: VisibleTool[] }>(
        `/api/v1/tools${debouncedQuery ? `?q=${encodeURIComponent(debouncedQuery)}` : ''}`,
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
    mutationFn: async () => {
      if (!selected) {
        return { result: null };
      }
      let parsed: unknown;
      try {
        parsed = JSON.parse(rawArgs);
      } catch (err) {
        const msg = err instanceof Error ? err.message : 'Invalid JSON';
        setJsonError(msg);
        throw new Error(msg);
      }
      setJsonError(null);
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
      setCopiedOutput(false);
      setOutput(JSON.stringify(res.result, null, 2));
      void qc.invalidateQueries({ queryKey: ['activity'] });
    },
    onError: (e: Error) => {
      if (!jsonError) toast.error(e.message);
    },
  });

  const allTools = data?.tools ?? [];

  const serverSlugs = useMemo(() => {
    const set = new Set<string>();
    for (const t of allTools) {
      set.add(t.server_slug);
    }
    return [...set].sort();
  }, [allTools]);

  const tools = useMemo(() => {
    return allTools.filter((t) => {
      if (serverFilter !== 'all' && t.server_slug !== serverFilter) return false;
      if (quickFilter === 'enabled' && !t.enabled) return false;
      if (quickFilter === 'destructive' && !t.tool.destructive_hint) return false;
      return true;
    });
  }, [allTools, serverFilter, quickFilter]);

  const groupedTools = useMemo(() => {
    const map = new Map<string, VisibleTool[]>();
    for (const t of tools) {
      const list = map.get(t.server_slug) ?? [];
      list.push(t);
      map.set(t.server_slug, list);
    }
    return [...map.entries()].sort((a, b) => a[0].localeCompare(b[0]));
  }, [tools]);

  const enabledCount = useMemo(() => allTools.filter((t) => t.enabled).length, [allTools]);
  const destructiveCount = useMemo(
    () => allTools.filter((t) => t.tool.destructive_hint).length,
    [allTools],
  );

  const openPlayground = (entry: VisibleTool) => {
    setSelected(entry);
    setRawArgs(buildArgsTemplate(entry.tool.input_schema));
    setShowSchema(false);
    setJsonError(null);
    setOutput(null);
    setCopiedOutput(false);
  };

  const copyOutput = async () => {
    if (output === null) return;
    try {
      await navigator.clipboard.writeText(output);
      setCopiedOutput(true);
      window.setTimeout(() => setCopiedOutput(false), 1500);
    } catch {
      return;
    }
  };

  const renderToolRow = (entry: VisibleTool) => (
    <div
      key={`${entry.server_id}:${entry.tool.name}`}
      className={cn(
        'flex items-center justify-between gap-3 px-4 py-2.5 transition-colors hover:bg-[var(--surface-hover)]/50',
        !entry.enabled && 'opacity-55',
      )}
    >
      <button
        type="button"
        onClick={() => openPlayground(entry)}
        className="min-w-0 flex-1 rounded-sm text-left focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer"
      >
        <div className="flex flex-wrap items-center gap-1.5">
          <span className="font-mono text-[13px]">
            {serverFilter !== 'all' || groupedTools.length <= 1 ? (
              <>
                <span className="text-[var(--fg-subtle)]">{entry.server_slug}__</span>
                <span className="font-medium text-[var(--fg)]">{entry.tool.name}</span>
              </>
            ) : (
              <span className="font-medium text-[var(--fg)]">{entry.tool.name}</span>
            )}
          </span>
          {entry.tool.destructive_hint && <Badge variant="danger">destructive</Badge>}
          {entry.tool.read_only_hint && (
            <span className="text-[11px] text-[var(--fg-subtle)]">· read-only</span>
          )}
        </div>
        {entry.tool.description && (
          <p className="mt-0.5 truncate text-xs text-[var(--fg-muted)]">
            {entry.tool.description}
          </p>
        )}
      </button>
      {isAdmin && (
        <Switch
          checked={entry.enabled}
          aria-label={`Enable ${entry.server_slug}__${entry.tool.name}`}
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
  );

  return (
    <div className="space-y-5">
      <div>
        <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
          Tools
        </h1>
        <p className="mt-1 text-xs text-[var(--fg-muted)]">
          {enabledCount} enabled of {allTools.length} tools across {serverSlugs.length}{' '}
          {serverSlugs.length === 1 ? 'server' : 'servers'}. Click any tool to test it in the
          playground.
        </p>
      </div>

      <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
        <div className="flex flex-wrap items-center gap-1">
          {(
            [
              ['all', `All (${allTools.length})`],
              ['enabled', `Enabled (${enabledCount})`],
              ['destructive', `Destructive (${destructiveCount})`],
            ] as const
          ).map(([id, label]) => (
            <button
              key={id}
              type="button"
              onClick={() => setQuickFilter(id)}
              className={cn(
                'whitespace-nowrap rounded-md px-2.5 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer',
                quickFilter === id
                  ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
                  : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
              )}
            >
              {label}
            </button>
          ))}
        </div>

        <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
          {serverSlugs.length > 1 && (
            <Select value={serverFilter} onValueChange={setServerFilter}>
              <SelectTrigger className="sm:w-44">
                <SelectValue placeholder="All servers" />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">All servers</SelectItem>
                {serverSlugs.map((slug) => (
                  <SelectItem key={slug} value={slug}>
                    {slug}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          )}
          <div className="relative sm:w-64">
            <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--fg-muted)]" />
            <Input
              placeholder="Filter tools..."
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
      </div>

      {isLoading ? (
        <div className="space-y-2.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-4">
          <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
          <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
          <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
        </div>
      ) : tools.length === 0 ? (
        <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] px-6 py-10 text-center text-xs text-[var(--fg-muted)]">
          No tools found. Connect a server to inspect and test its tools here.
        </div>
      ) : serverFilter === 'all' && groupedTools.length > 1 ? (
        <div className="space-y-4">
          {groupedTools.map(([slug, items]) => {
            const onCount = items.filter((i) => i.enabled).length;
            return (
              <div key={slug} className="space-y-1.5">
                <div className="flex items-center justify-between px-0.5">
                  <span className="font-mono text-xs font-medium text-[var(--fg)]">{slug}</span>
                  <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                    {onCount}/{items.length} enabled
                  </span>
                </div>
                <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
                  {items.map(renderToolRow)}
                </div>
              </div>
            );
          })}
        </div>
      ) : (
        <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
          {tools.map(renderToolRow)}
        </div>
      )}

      <Sheet open={selected !== null} onOpenChange={(o) => !o && setSelected(null)}>
        <SheetContent
          title={selected ? `${selected.server_slug}__${selected.tool.name}` : ''}
          subtitle={selected?.tool.description ?? undefined}
          footer={
            selected && (
              <div className="flex items-center justify-between gap-2">
                <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                  ⌘↵ to run
                </span>
                <div className="flex items-center gap-2">
                  <Button variant="ghost" size="sm" onClick={() => setSelected(null)}>
                    Close
                  </Button>
                  <Button
                    variant="primary"
                    size="sm"
                    onClick={() => runMutation.mutate()}
                    disabled={runMutation.isPending}
                  >
                    {runMutation.isPending ? (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <Play className="h-3.5 w-3.5" />
                    )}
                    {runMutation.isPending ? 'Running...' : 'Run tool'}
                  </Button>
                </div>
              </div>
            )
          }
        >
          {selected && (
            <div className="space-y-4">
              <div className="space-y-2">
                <div className="flex items-center justify-between">
                  <span className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                    Arguments (JSON)
                  </span>
                  <button
                    type="button"
                    onClick={() => setRawArgs(buildArgsTemplate(selected.tool.input_schema))}
                    className="text-[11px] text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                  >
                    Reset template
                  </button>
                </div>
                <Textarea
                  value={rawArgs}
                  onChange={(e) => {
                    setRawArgs(e.target.value);
                    if (jsonError) setJsonError(null);
                  }}
                  onKeyDown={(e) => {
                    if ((e.metaKey || e.ctrlKey) && e.key === 'Enter' && !runMutation.isPending) {
                      e.preventDefault();
                      runMutation.mutate();
                    }
                  }}
                  className="font-mono text-xs min-h-32"
                />
                {jsonError && (
                  <div className="text-xs text-[var(--status-error)]">{jsonError}</div>
                )}
              </div>

              {output !== null && (
                <div className="space-y-1.5">
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                      Response
                    </span>
                    <Button variant="ghost" size="sm" onClick={() => void copyOutput()}>
                      {copiedOutput ? (
                        <Check className="h-3 w-3 text-[var(--status-ok)]" />
                      ) : (
                        <Copy className="h-3 w-3" />
                      )}
                      {copiedOutput ? 'Copied' : 'Copy'}
                    </Button>
                  </div>
                  <pre className="max-h-72 overflow-auto rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3 font-mono text-[11px] leading-relaxed">
                    {output}
                  </pre>
                </div>
              )}

              <div className="border-t border-[var(--border)] pt-3">
                <button
                  type="button"
                  onClick={() => setShowSchema((v) => !v)}
                  className="flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                >
                  {showSchema ? (
                    <ChevronDown className="h-3.5 w-3.5" />
                  ) : (
                    <ChevronRight className="h-3.5 w-3.5" />
                  )}
                  Input schema
                </button>
                {showSchema && (
                  <pre className="mt-2 max-h-64 overflow-auto rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3 font-mono text-[11px] leading-relaxed">
                    {JSON.stringify(selected.tool.input_schema, null, 2)}
                  </pre>
                )}
              </div>
            </div>
          )}
        </SheetContent>
      </Sheet>
    </div>
  );
}
