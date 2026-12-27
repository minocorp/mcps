import { useEffect, useMemo, useRef, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Check,
  ExternalLink,
  Globe,
  KeyRound,
  Loader2,
  Plus,
  Search,
  X,
} from 'lucide-react';
import { toast } from 'sonner';
import {
  type AccessMode,
  type AuthScope,
  type AuthType,
  type CuratedServer,
  type DirectoryResponse,
  type RegistrySearchResponse,
  type RegistryServer,
  type ServerView,
  apiFetch,
} from '@/lib/api';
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
import { BrandIcon } from '@/components/mcps/brand-icon';
import { ConnectionStatusDot } from '@/components/mcps/status-dot';

const INITIAL_VISIBLE = 40;

type InspectorTarget =
  | { kind: 'curated'; item: CuratedServer }
  | { kind: 'registry'; item: RegistryServer };

function normalizeUrl(raw: string): string {
  return raw.trim().replace(/\/+$/, '').toLowerCase();
}

function authBadgeLabel(auth: AuthType): string {
  if (auth === 'oauth') return 'OAuth';
  if (auth === 'header') return 'API Key';
  return 'Open';
}

function scoreCurated(item: CuratedServer, q: string): number {
  const slug = item.slug.toLowerCase();
  const name = item.name.toLowerCase();
  const desc = item.description.toLowerCase();
  const url = item.url.toLowerCase();
  const tags = item.tags.map((t) => t.toLowerCase());

  let score = 0;
  if (slug === q || name === q) score = 120;
  else if (slug.startsWith(q) || name.startsWith(q)) score = 95;
  else if (name.includes(q) || slug.includes(q)) score = 70;
  else if (tags.some((t) => t === q || t.startsWith(q))) score = 60;
  else if (tags.some((t) => t.includes(q))) score = 45;
  else if (desc.includes(q) || url.includes(q)) score = 25;

  if (score > 0 && item.featured) {
    score += 5;
  }
  return score;
}

export function DirectoryView({
  servers,
  isAdmin,
  onOpenCustom,
  onGoConnected,
  onOpenSecret,
}: {
  servers: ServerView[];
  isAdmin: boolean;
  onOpenCustom: (prefillUrl?: string) => void;
  onGoConnected: () => void;
  onOpenSecret: (view: ServerView) => void;
}) {
  const qc = useQueryClient();
  const searchRef = useRef<HTMLInputElement>(null);

  const [query, setQuery] = useState('');
  const [debouncedQuery, setDebouncedQuery] = useState('');
  const [category, setCategory] = useState('all');
  const [showAll, setShowAll] = useState(false);
  const [registryExtra, setRegistryExtra] = useState<RegistryServer[]>([]);
  const [registryCursor, setRegistryCursor] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);

  const [inspector, setInspector] = useState<InspectorTarget | null>(null);
  const [formSlug, setFormSlug] = useState('');
  const [formDisplayName, setFormDisplayName] = useState('');
  const [formAuthType, setFormAuthType] = useState<AuthType>('oauth');
  const [formAuthScope, setFormAuthScope] = useState<AuthScope>('personal');
  const [formAccessMode, setFormAccessMode] = useState<AccessMode>('everyone');
  const [formGroups, setFormGroups] = useState('');
  const [formHeaderName, setFormHeaderName] = useState('Authorization');
  const [formHeaderPrefix, setFormHeaderPrefix] = useState('Bearer ');
  const [formSecretValue, setFormSecretValue] = useState('');
  const [busySlug, setBusySlug] = useState<string | null>(null);

  useEffect(() => {
    const id = window.setTimeout(() => {
      setDebouncedQuery(query.trim());
    }, 280);
    return () => window.clearTimeout(id);
  }, [query]);

  useEffect(() => {
    setRegistryExtra([]);
    setRegistryCursor(null);
  }, [debouncedQuery]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== '/' || e.metaKey || e.ctrlKey || e.altKey) return;
      const tag = (e.target as HTMLElement | null)?.tagName?.toLowerCase();
      if (tag === 'input' || tag === 'textarea' || tag === 'select') return;
      e.preventDefault();
      searchRef.current?.focus();
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const directoryQuery = useQuery({
    queryKey: ['directory'],
    queryFn: () => apiFetch<DirectoryResponse>('/api/v1/directory'),
    staleTime: 10 * 60 * 1000,
  });

  const registryQuery = useQuery({
    queryKey: ['directory-registry', debouncedQuery],
    enabled: debouncedQuery.length >= 2 && !debouncedQuery.startsWith('https://'),
    queryFn: () =>
      apiFetch<RegistrySearchResponse>(
        `/api/v1/directory/registry?q=${encodeURIComponent(debouncedQuery)}`,
      ),
    staleTime: 5 * 60 * 1000,
  });

  const installedBySlug = useMemo(() => {
    const map = new Map<string, ServerView>();
    for (const v of servers) {
      map.set(v.server.slug.toLowerCase(), v);
    }
    return map;
  }, [servers]);

  const installedByUrl = useMemo(() => {
    const map = new Map<string, ServerView[]>();
    for (const v of servers) {
      if (v.server.url) {
        const key = normalizeUrl(v.server.url);
        const list = map.get(key) ?? [];
        list.push(v);
        map.set(key, list);
      }
    }
    return map;
  }, [servers]);

  const findInstalledAll = (slug: string, url: string): ServerView[] => {
    const byUrl = installedByUrl.get(normalizeUrl(url)) ?? [];
    if (byUrl.length > 0) return byUrl;
    const bySlug = installedBySlug.get(slug.toLowerCase());
    return bySlug ? [bySlug] : [];
  };

  const nextAvailableSlug = (baseSlug: string): { slug: string; index: number } => {
    if (!installedBySlug.has(baseSlug.toLowerCase())) {
      return { slug: baseSlug, index: 1 };
    }
    let idx = 2;
    while (installedBySlug.has(`${baseSlug}-${idx}`.toLowerCase())) {
      idx += 1;
    }
    return { slug: `${baseSlug}-${idx}`, index: idx };
  };

  const curated = directoryQuery.data?.servers ?? [];
  const categories = directoryQuery.data?.categories ?? [];

  const categoryCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const item of curated) {
      counts.set(item.category, (counts.get(item.category) ?? 0) + 1);
    }
    return counts;
  }, [curated]);

  const filteredCurated = useMemo(() => {
    const q = query.trim().toLowerCase();
    const byCategory =
      category === 'all' ? curated : curated.filter((item) => item.category === category);

    if (!q) {
      return [...byCategory].sort((a, b) => {
        if (a.featured !== b.featured) return a.featured ? -1 : 1;
        return a.name.localeCompare(b.name);
      });
    }

    return byCategory
      .map((item) => ({ item, score: scoreCurated(item, q) }))
      .filter((entry) => entry.score > 0)
      .sort((a, b) => b.score - a.score || a.item.name.localeCompare(b.item.name))
      .map((entry) => entry.item);
  }, [curated, category, query]);

  const visibleCurated =
    query.trim() || category !== 'all' || showAll
      ? filteredCurated
      : filteredCurated.slice(0, INITIAL_VISIBLE);

  const registryResults = useMemo(() => {
    const base = registryQuery.data?.servers ?? [];
    if (registryExtra.length === 0) return base;
    const seen = new Set(base.map((s) => normalizeUrl(s.url)));
    const merged = [...base];
    for (const item of registryExtra) {
      const k = normalizeUrl(item.url);
      if (!seen.has(k)) {
        seen.add(k);
        merged.push(item);
      }
    }
    return merged;
  }, [registryQuery.data?.servers, registryExtra]);

  const effectiveCursor = registryCursor ?? registryQuery.data?.next_cursor ?? null;
  const isPastedUrl = /^https:\/\/\S+/i.test(query.trim());

  const openInspector = (target: InspectorTarget) => {
    setInspector(target);
    setFormAccessMode('everyone');
    setFormGroups('');
    setFormSecretValue('');
    const next = nextAvailableSlug(target.item.slug);
    setFormSlug(next.slug);
    setFormDisplayName(next.index > 1 ? `${target.item.name} (${next.index})` : target.item.name);
    if (target.kind === 'curated') {
      setFormAuthType(target.item.auth_type);
      setFormAuthScope(target.item.auth_scope);
      setFormHeaderName(target.item.header_name ?? 'Authorization');
      setFormHeaderPrefix(target.item.header_prefix ?? 'Bearer ');
    } else {
      setFormAuthType('oauth');
      setFormAuthScope('personal');
      setFormHeaderName('Authorization');
      setFormHeaderPrefix('Bearer ');
    }
  };

  const quickAddCurated = async (item: CuratedServer) => {
    if (!isAdmin) return;
    if (item.auth_type === 'header') {
      openInspector({ kind: 'curated', item });
      return;
    }

    setBusySlug(item.slug);
    try {
      await apiFetch('/api/v1/servers', {
        method: 'POST',
        body: JSON.stringify({
          slug: item.slug,
          display_name: item.name,
          description: item.description,
          transport: 'http',
          url: item.url,
          auth_type: item.auth_type,
          auth_scope: item.auth_scope,
          access_mode: 'everyone',
          allowed_groups: [],
        }),
      });
      await qc.invalidateQueries({ queryKey: ['servers'] });
      await qc.invalidateQueries({ queryKey: ['tools'] });

      if (item.auth_type === 'oauth') {
        window.location.href = `/auth/upstream/${encodeURIComponent(item.slug)}/start?return_to=/servers`;
        return;
      }
      toast.success(`Added ${item.name}`);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Failed to add server');
    } finally {
      setBusySlug(null);
    }
  };

  const submitInspector = useMutation({
    mutationFn: async () => {
      if (!inspector) return { redirectUrl: null as string | null, name: '' };
      const slug = formSlug.trim();
      const name = formDisplayName.trim() || inspector.item.name;
      const url = inspector.item.url;
      const description = inspector.item.description;
      const existing = installedBySlug.get(slug.toLowerCase());

      if (!existing) {
        await apiFetch('/api/v1/servers', {
          method: 'POST',
          body: JSON.stringify({
            slug,
            display_name: name,
            description,
            transport: 'http',
            url,
            auth_type: formAuthType,
            auth_scope: formAuthScope,
            access_mode: formAccessMode,
            allowed_groups: formGroups
              .split(',')
              .map((g) => g.trim())
              .filter(Boolean),
          }),
        });
      }

      const targetSlug = existing?.server.slug ?? slug;

      if (formAuthType === 'header' && formSecretValue.trim()) {
        const raw = formSecretValue.trim();
        const headerVal =
          formHeaderPrefix && !raw.toLowerCase().startsWith(formHeaderPrefix.trim().toLowerCase())
            ? `${formHeaderPrefix}${raw}`
            : raw;
        await apiFetch(`/api/v1/servers/${encodeURIComponent(targetSlug)}/secret`, {
          method: 'PUT',
          body: JSON.stringify({
            headers: { [formHeaderName.trim() || 'Authorization']: headerVal },
          }),
        });
      }

      if (formAuthType === 'oauth') {
        return {
          redirectUrl: `/auth/upstream/${encodeURIComponent(targetSlug)}/start?return_to=/servers`,
          name,
        };
      }
      return { redirectUrl: null as string | null, name };
    },
    onSuccess: async (res) => {
      await qc.invalidateQueries({ queryKey: ['servers'] });
      await qc.invalidateQueries({ queryKey: ['tools'] });
      setInspector(null);
      setFormSecretValue('');
      if (res.redirectUrl) {
        window.location.href = res.redirectUrl;
        return;
      }
      toast.success(`Added ${res.name}`);
    },
    onError: (err: Error) => toast.error(err.message),
  });

  const loadMoreRegistry = async () => {
    if (!effectiveCursor || loadingMore) return;
    setLoadingMore(true);
    try {
      const next = await apiFetch<RegistrySearchResponse>(
        `/api/v1/directory/registry?q=${encodeURIComponent(debouncedQuery)}&cursor=${encodeURIComponent(effectiveCursor)}`,
      );
      setRegistryExtra((prev) => [...prev, ...next.servers]);
      setRegistryCursor(next.next_cursor);
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Failed to load more results');
    } finally {
      setLoadingMore(false);
    }
  };

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
        <div className="relative flex-1">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--fg-muted)]" />
          <Input
            ref={searchRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={`Search ${curated.length || 160}+ built-in servers & Official MCP Registry...`}
            className="h-9 pl-8 pr-14"
          />
          {query ? (
            <button
              type="button"
              onClick={() => setQuery('')}
              aria-label="Clear search"
              className="absolute right-2.5 top-1/2 -translate-y-1/2 rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--surface-hover)] hover:text-[var(--fg)] cursor-pointer"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          ) : (
            <kbd className="pointer-events-none absolute right-2.5 top-1/2 hidden -translate-y-1/2 rounded border border-[var(--border)] bg-[var(--bg)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--fg-muted)] sm:inline-block">
              /
            </kbd>
          )}
        </div>
        {isAdmin && (
          <Button variant="outline" className="h-9 shrink-0" onClick={() => onOpenCustom()}>
            <Plus className="h-3.5 w-3.5" />
            Custom URL
          </Button>
        )}
      </div>

      {isPastedUrl && isAdmin && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] px-3.5 py-2.5">
          <div className="min-w-0 flex items-center gap-2">
            <Globe className="h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)]" />
            <span className="truncate font-mono text-xs text-[var(--fg)]">{query.trim()}</span>
          </div>
          <Button
            variant="primary"
            size="sm"
            onClick={() => onOpenCustom(query.trim())}
          >
            Add custom MCP URL
          </Button>
        </div>
      )}

      <div className="flex items-center gap-1.5 overflow-x-auto pb-0.5">
        <button
          type="button"
          onClick={() => setCategory('all')}
          className={cn(
            'whitespace-nowrap rounded-md border px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer',
            category === 'all'
              ? 'border-[var(--border-strong)] bg-[var(--surface-hover)] text-[var(--fg)]'
              : 'border-transparent text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
          )}
        >
          All ({curated.length})
        </button>
        {categories.map((cat) => (
          <button
            key={cat.id}
            type="button"
            onClick={() => setCategory(cat.id)}
            className={cn(
              'whitespace-nowrap rounded-md border px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer',
              category === cat.id
                ? 'border-[var(--border-strong)] bg-[var(--surface-hover)] text-[var(--fg)]'
                : 'border-transparent text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
            )}
          >
            {cat.label} ({categoryCounts.get(cat.id) ?? 0})
          </button>
        ))}
      </div>

      {directoryQuery.isLoading ? (
        <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-6 text-xs text-[var(--fg-muted)]">
          Loading directory...
        </div>
      ) : visibleCurated.length > 0 ? (
        <div className="space-y-2.5">
          <div className="grid grid-cols-1 md:grid-cols-2 gap-px overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--border)]">
            {visibleCurated.map((item) => {
              const installedList = findInstalledAll(item.slug, item.url);
              const needsAction = installedList.find(
                (v) => v.status === 'needs_login' || v.status === 'error',
              );
              const isBusy = busySlug === item.slug;
              return (
                <div
                  key={item.slug}
                  onClick={() => openInspector({ kind: 'curated', item })}
                  className="flex items-center justify-between gap-3 bg-[var(--surface)] p-3.5 transition-colors hover:bg-[var(--surface-hover)]/60 cursor-pointer"
                >
                  <div className="flex min-w-0 flex-1 items-center gap-3">
                    <BrandIcon
                      iconKey={item.icon}
                      slug={item.slug}
                      url={item.url}
                      name={item.name}
                      brandColor={item.brand_color}
                      brandColorDark={item.brand_color_dark}
                      brandMono={item.brand_mono}
                    />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-1.5">
                        <span className="truncate text-[13px] font-medium text-[var(--fg)]">
                          {item.name}
                        </span>
                        <Badge className="shrink-0">{authBadgeLabel(item.auth_type)}</Badge>
                      </div>
                      <p className="mt-0.5 truncate text-xs text-[var(--fg-muted)]">
                        {item.description}
                      </p>
                    </div>
                  </div>

                  <div
                    className="flex items-center gap-1 shrink-0"
                    onClick={(e) => e.stopPropagation()}
                  >
                    {installedList.length > 0 ? (
                      <>
                        {needsAction && needsAction.server.auth_type === 'oauth' ? (
                          <Button variant="primary" size="sm" className="min-h-9 sm:min-h-7" asChild>
                            <a
                              href={`/auth/upstream/${needsAction.server.slug}/start?return_to=/servers`}
                            >
                              Connect
                            </a>
                          </Button>
                        ) : needsAction && needsAction.server.auth_type === 'header' ? (
                          <Button
                            variant="outline"
                            size="sm"
                            className="min-h-9 sm:min-h-7"
                            onClick={() => onOpenSecret(needsAction)}
                          >
                            <KeyRound className="h-3 w-3" />
                            Set key
                          </Button>
                        ) : (
                          <Button
                            variant="ghost"
                            size="sm"
                            className="min-h-9 sm:min-h-7 text-[var(--status-ok)]"
                            onClick={onGoConnected}
                          >
                            <Check className="h-3.5 w-3.5" />
                            {installedList.length > 1 ? `${installedList.length} added` : 'Added'}
                          </Button>
                        )}
                        {isAdmin && (
                          <Button
                            variant="ghost"
                            size="icon"
                            className="h-8 w-8 sm:h-7 sm:w-7 text-[var(--fg-muted)] hover:text-[var(--fg)]"
                            onClick={() => openInspector({ kind: 'curated', item })}
                            aria-label={`Add another ${item.name} account`}
                            title="Add another account"
                          >
                            <Plus className="h-3.5 w-3.5" />
                          </Button>
                        )}
                      </>
                    ) : isAdmin ? (
                      <Button
                        variant={item.auth_type === 'oauth' ? 'primary' : 'outline'}
                        size="sm"
                        className="min-h-9 sm:min-h-7"
                        disabled={isBusy}
                        onClick={() => void quickAddCurated(item)}
                      >
                        {isBusy ? (
                          <Loader2 className="h-3 w-3 animate-spin" />
                        ) : item.auth_type === 'oauth' ? (
                          'Add & Connect'
                        ) : (
                          'Add'
                        )}
                      </Button>
                    ) : (
                      <Badge>Admin</Badge>
                    )}
                  </div>
                </div>
              );
            })}
          </div>

          {!query.trim() && category === 'all' && !showAll && filteredCurated.length > INITIAL_VISIBLE && (
            <div className="flex justify-center pt-1">
              <Button variant="outline" size="sm" onClick={() => setShowAll(true)}>
                Show all {filteredCurated.length} built-in servers
              </Button>
            </div>
          )}
        </div>
      ) : (
        <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-6 text-center text-xs text-[var(--fg-muted)]">
          No built-in servers match “{query.trim()}”.
        </div>
      )}

      {debouncedQuery.length >= 2 && !isPastedUrl && (
        <div className="space-y-2.5 pt-2">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <h2 className="text-xs font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                Official MCP Registry
              </h2>
              {registryQuery.isFetching && (
                <Loader2 className="h-3 w-3 animate-spin text-[var(--fg-muted)]" />
              )}
            </div>
            <span className="font-mono text-[11px] text-[var(--fg-muted)]">
              registry.modelcontextprotocol.io
            </span>
          </div>

          {registryQuery.data?.warning && (
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 text-xs text-[var(--fg-muted)]">
              {registryQuery.data.warning}
            </div>
          )}

          {!registryQuery.isLoading && registryResults.length === 0 && !registryQuery.data?.warning && (
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-5 text-center text-xs text-[var(--fg-muted)]">
              No additional remote servers found in the Official MCP Registry.
            </div>
          )}

          {registryResults.length > 0 && (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-px overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--border)]">
              {registryResults.map((item) => {
                const installedList = findInstalledAll(item.slug, item.url);
                return (
                  <div
                    key={`${item.registry_name}-${item.url}`}
                    onClick={() => openInspector({ kind: 'registry', item })}
                    className="flex items-center justify-between gap-3 bg-[var(--surface)] p-3.5 transition-colors hover:bg-[var(--surface-hover)]/60 cursor-pointer"
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-3">
                      <BrandIcon slug={item.slug} url={item.url} name={item.name} />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span className="truncate text-[13px] font-medium text-[var(--fg)]">
                            {item.name}
                          </span>
                          <Badge className="shrink-0">Registry</Badge>
                        </div>
                        <p className="mt-0.5 truncate text-xs text-[var(--fg-muted)]">
                          {item.description || item.registry_name}
                        </p>
                      </div>
                    </div>

                    <div
                      className="flex items-center gap-1 shrink-0"
                      onClick={(e) => e.stopPropagation()}
                    >
                      {installedList.length > 0 ? (
                        <>
                          <Button
                            variant="ghost"
                            size="sm"
                            className="min-h-9 sm:min-h-7 text-[var(--status-ok)]"
                            onClick={onGoConnected}
                          >
                            <Check className="h-3.5 w-3.5" />
                            {installedList.length > 1 ? `${installedList.length} added` : 'Added'}
                          </Button>
                          {isAdmin && (
                            <Button
                              variant="ghost"
                              size="icon"
                              className="h-8 w-8 sm:h-7 sm:w-7 text-[var(--fg-muted)] hover:text-[var(--fg)]"
                              onClick={() => openInspector({ kind: 'registry', item })}
                              aria-label={`Add another ${item.name} account`}
                              title="Add another account"
                            >
                              <Plus className="h-3.5 w-3.5" />
                            </Button>
                          )}
                        </>
                      ) : isAdmin ? (
                        <Button
                          variant="outline"
                          size="sm"
                          className="min-h-9 sm:min-h-7"
                          onClick={() => openInspector({ kind: 'registry', item })}
                        >
                          Add
                        </Button>
                      ) : (
                        <Badge>Admin</Badge>
                      )}
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {effectiveCursor && registryResults.length > 0 && (
            <div className="flex justify-center pt-1">
              <Button variant="outline" size="sm" disabled={loadingMore} onClick={() => void loadMoreRegistry()}>
                {loadingMore ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : 'Load more'}
              </Button>
            </div>
          )}
        </div>
      )}

      {isAdmin && (
        <div className="flex items-center justify-between rounded-lg border border-[var(--border)] bg-[var(--surface)] px-4 py-3 text-xs">
          <span className="text-[var(--fg-muted)]">
            Need a private or self-hosted MCP server?
          </span>
          <Button variant="ghost" size="sm" onClick={() => onOpenCustom()}>
            Add custom URL
          </Button>
        </div>
      )}

      <Sheet open={inspector !== null} onOpenChange={(o) => !o && setInspector(null)}>
        {inspector && (
          <SheetContent
            title={inspector.item.name}
            subtitle={inspector.item.url}
          >
            <div className="space-y-4">
              <div className="flex items-start gap-3">
                <BrandIcon
                  iconKey={inspector.kind === 'curated' ? inspector.item.icon : null}
                  slug={inspector.item.slug}
                  url={inspector.item.url}
                  name={inspector.item.name}
                  brandColor={inspector.kind === 'curated' ? inspector.item.brand_color : undefined}
                  brandColorDark={
                    inspector.kind === 'curated' ? inspector.item.brand_color_dark : undefined
                  }
                  brandMono={inspector.kind === 'curated' ? inspector.item.brand_mono : false}
                />
                <div className="min-w-0 flex-1 space-y-1.5">
                  <p className="text-xs text-[var(--fg)]">{inspector.item.description}</p>
                  {inspector.item.homepage && (
                    <a
                      href={inspector.item.homepage}
                      target="_blank"
                      rel="noreferrer"
                      className="inline-flex items-center gap-1 text-xs text-[var(--fg-muted)] hover:text-[var(--fg)] underline-offset-2 hover:underline"
                    >
                      Documentation
                      <ExternalLink className="h-3 w-3" />
                    </a>
                  )}
                </div>
              </div>

              <div className="rounded-md border border-[var(--border)] bg-[var(--bg)] px-3 py-2 font-mono text-[11px] text-[var(--fg-muted)] break-all">
                {inspector.item.url}
              </div>

              {(() => {
                const existingAccounts = findInstalledAll(inspector.item.slug, inspector.item.url);
                if (existingAccounts.length === 0) return null;
                return (
                  <div className="space-y-1.5 border-t border-[var(--border)] pt-4">
                    <div className="text-[11px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                      Connected instances ({existingAccounts.length})
                    </div>
                    <div className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--bg)] divide-y divide-[var(--border)]">
                      {existingAccounts.map((view) => (
                        <div
                          key={view.server.id}
                          className="flex items-center justify-between gap-2 px-3 py-2 text-xs"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-1.5">
                              <span className="truncate font-medium text-[var(--fg)]">
                                {view.server.display_name}
                              </span>
                              <span className="font-mono text-[11px] text-[var(--fg-muted)]">
                                {view.server.slug}
                              </span>
                            </div>
                            <div className="mt-0.5 flex items-center gap-1.5">
                              <ConnectionStatusDot status={view.status} />
                              <span className="text-[11px] text-[var(--fg-muted)]">
                                {view.server.auth_scope}
                              </span>
                            </div>
                          </div>
                          {view.server.auth_type === 'oauth' &&
                            (view.status === 'needs_login' || view.status === 'error') && (
                              <Button variant="primary" size="sm" asChild>
                                <a
                                  href={`/auth/upstream/${view.server.slug}/start?return_to=/servers`}
                                >
                                  Connect
                                </a>
                              </Button>
                            )}
                          {view.server.auth_type === 'header' &&
                            (view.status === 'needs_login' || view.status === 'error') && (
                              <Button
                                variant="outline"
                                size="sm"
                                onClick={() => {
                                  setInspector(null);
                                  onOpenSecret(view);
                                }}
                              >
                                Set key
                              </Button>
                            )}
                        </div>
                      ))}
                    </div>
                  </div>
                );
              })()}

              {isAdmin ? (
                <div className="space-y-3 border-t border-[var(--border)] pt-4">
                  <div className="text-[11px] font-semibold uppercase tracking-wider text-[var(--fg-muted)]">
                    {findInstalledAll(inspector.item.slug, inspector.item.url).length > 0
                      ? 'Add another account'
                      : 'Configure & add'}
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                    <label className="block space-y-1 text-xs">
                      <span className="text-[var(--fg-muted)]">Display name</span>
                      <Input
                        value={formDisplayName}
                        onChange={(e) => setFormDisplayName(e.target.value)}
                        placeholder={`${inspector.item.name} (Work)`}
                      />
                    </label>
                    <label className="block space-y-1 text-xs">
                      <span className="text-[var(--fg-muted)]">Server slug</span>
                      <Input
                        value={formSlug}
                        onChange={(e) => setFormSlug(e.target.value)}
                        placeholder={`${inspector.item.slug}-work`}
                      />
                    </label>
                  </div>
                  {installedBySlug.has(formSlug.trim().toLowerCase()) && (
                    <p className="text-[11px] text-[var(--status-warn)]">
                      Slug already exists — pick a distinct slug (e.g. {inspector.item.slug}-work)
                      for a separate account.
                    </p>
                  )}

                  <div className="grid grid-cols-2 gap-3">
                    <label className="space-y-1 text-xs">
                      <span className="text-[var(--fg-muted)]">Auth</span>
                      <Select
                        value={formAuthType}
                        onValueChange={(v) => setFormAuthType(v as AuthType)}
                      >
                        <SelectTrigger>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          <SelectItem value="oauth">OAuth 2.1</SelectItem>
                          <SelectItem value="header">Header / API Key</SelectItem>
                          <SelectItem value="none">None (Open)</SelectItem>
                        </SelectContent>
                      </Select>
                    </label>

                    <label className="space-y-1 text-xs">
                      <span className="text-[var(--fg-muted)]">Credential scope</span>
                      <Select
                        value={formAuthScope}
                        onValueChange={(v) => setFormAuthScope(v as AuthScope)}
                      >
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

                  {formAuthType === 'header' && (
                    <div className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--bg)] p-3">
                      <div className="grid grid-cols-2 gap-2.5">
                        <label className="space-y-1 text-xs">
                          <span className="text-[var(--fg-muted)]">Header name</span>
                          <Input
                            value={formHeaderName}
                            onChange={(e) => setFormHeaderName(e.target.value)}
                          />
                        </label>
                        <label className="space-y-1 text-xs">
                          <span className="text-[var(--fg-muted)]">Prefix</span>
                          <Input
                            value={formHeaderPrefix}
                            onChange={(e) => setFormHeaderPrefix(e.target.value)}
                            placeholder="Bearer "
                          />
                        </label>
                      </div>
                      <label className="block space-y-1 text-xs">
                        <span className="text-[var(--fg-muted)]">API key / token</span>
                        <Textarea
                          value={formSecretValue}
                          onChange={(e) => setFormSecretValue(e.target.value)}
                          placeholder="Paste token (encrypted at rest with ChaCha20-Poly1305)"
                          className="min-h-16 font-mono text-xs"
                        />
                      </label>
                    </div>
                  )}

                  <div className="grid grid-cols-1 gap-2.5">
                    <label className="space-y-1 text-xs">
                      <span className="text-[var(--fg-muted)]">Access</span>
                      <Select
                        value={formAccessMode}
                        onValueChange={(v) => setFormAccessMode(v as AccessMode)}
                      >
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
                    {formAccessMode === 'groups' && (
                      <label className="space-y-1 text-xs">
                        <span className="text-[var(--fg-muted)]">Groups (comma-separated)</span>
                        <Input
                          value={formGroups}
                          onChange={(e) => setFormGroups(e.target.value)}
                          placeholder="eng, ops"
                        />
                      </label>
                    )}
                  </div>

                  <div className="flex justify-end gap-2 pt-2">
                    <Button variant="ghost" onClick={() => setInspector(null)}>
                      Cancel
                    </Button>
                    <Button
                      variant="primary"
                      disabled={
                        !formSlug.trim() ||
                        installedBySlug.has(formSlug.trim().toLowerCase()) ||
                        submitInspector.isPending
                      }
                      onClick={() => submitInspector.mutate()}
                    >
                      {submitInspector.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                      {formAuthType === 'oauth'
                        ? 'Add & Connect'
                        : formAuthType === 'header' && formSecretValue.trim()
                          ? 'Add & Save Key'
                          : 'Add server'}
                    </Button>
                  </div>
                </div>
              ) : (
                <div className="rounded-md border border-[var(--border)] bg-[var(--bg)] p-3 text-xs text-[var(--fg-muted)]">
                  Ask a workspace admin to register this server.
                </div>
              )}
            </div>
          </SheetContent>
        )}
      </Sheet>
    </div>
  );
}
