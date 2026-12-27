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
import { SnippetBox } from '@/components/mcps/snippet-box';
import { ConnectionStatusDot } from '@/components/mcps/status-dot';

const INITIAL_VISIBLE = 40;

type InspectorTarget =
  | { kind: 'curated'; item: CuratedServer }
  | { kind: 'registry'; item: RegistryServer };

function normalizeUrl(raw: string): string {
  return raw.trim().replace(/\/+$/, '').toLowerCase();
}

function authLabel(auth: AuthType, manualClient?: boolean, envConfigured?: boolean): string {
  if (auth === 'oauth') return manualClient && !envConfigured ? 'OAuth (App)' : 'OAuth';
  if (auth === 'header') return 'API Key';
  return 'Open';
}

function envOAuthPrefix(slug: string): string {
  return `MCPS_OAUTH_${slug.replace(/[^a-zA-Z0-9]+/g, '_').toUpperCase()}`;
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
  publicUrl,
  onOpenCustom,
  onGoConnected,
  onOpenSecret,
}: {
  servers: ServerView[];
  isAdmin: boolean;
  publicUrl: string;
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
  const [formClientId, setFormClientId] = useState('');
  const [formClientSecret, setFormClientSecret] = useState('');
  const [formScopes, setFormScopes] = useState('');
  const [showCustomOAuth, setShowCustomOAuth] = useState(false);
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
    setFormClientId('');
    setFormClientSecret('');
    setFormScopes('');
    const next = nextAvailableSlug(target.item.slug);
    setFormSlug(next.slug);
    setFormDisplayName(next.index > 1 ? `${target.item.name} (${next.index})` : target.item.name);
    if (target.kind === 'curated') {
      setFormAuthType(target.item.auth_type);
      setFormAuthScope(target.item.auth_scope);
      setFormHeaderName(target.item.header_name ?? 'Authorization');
      setFormHeaderPrefix(target.item.header_prefix ?? 'Bearer ');
      setShowCustomOAuth(
        Boolean(target.item.oauth_manual_client && !target.item.oauth_env_configured),
      );
    } else {
      setFormAuthType('oauth');
      setFormAuthScope('personal');
      setFormHeaderName('Authorization');
      setFormHeaderPrefix('Bearer ');
      setShowCustomOAuth(false);
    }
  };

  const quickAddCurated = async (item: CuratedServer) => {
    if (!isAdmin) return;
    if (item.auth_type === 'header' || (item.oauth_manual_client && !item.oauth_env_configured)) {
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

      const manualOAuthRequired =
        inspector.kind === 'curated' &&
        Boolean(inspector.item.oauth_manual_client && !inspector.item.oauth_env_configured);
      const oauthConfig =
        formAuthType === 'oauth' &&
        (formClientId.trim() || formClientSecret.trim() || formScopes.trim())
          ? {
              client_id: formClientId.trim() || null,
              client_secret: formClientSecret.trim() || null,
              scopes: formScopes
                .split(/[\s,]+/)
                .map((s) => s.trim())
                .filter(Boolean),
            }
          : undefined;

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
            oauth_config: oauthConfig,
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

      if (formAuthType === 'oauth' && (!manualOAuthRequired || formClientId.trim())) {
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

  const slugConflict = installedBySlug.has(formSlug.trim().toLowerCase());

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
        <div className="relative flex-1">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--fg-muted)]" />
          <Input
            ref={searchRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={`Search ${curated.length || 160}+ built-in servers or paste an MCP URL...`}
            className="pl-8 pr-12"
          />
          {query ? (
            <button
              type="button"
              onClick={() => setQuery('')}
              aria-label="Clear search"
              className="absolute right-2 top-1/2 -translate-y-1/2 rounded p-0.5 text-[var(--fg-muted)] hover:bg-[var(--surface-hover)] hover:text-[var(--fg)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          ) : (
            <kbd className="pointer-events-none absolute right-2.5 top-1/2 hidden -translate-y-1/2 rounded border border-[var(--border)] bg-[var(--surface)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--fg-subtle)] sm:inline-block">
              /
            </kbd>
          )}
        </div>
        {isAdmin && (
          <Button variant="outline" className="shrink-0" onClick={() => onOpenCustom()}>
            <Plus className="h-3.5 w-3.5" />
            Custom URL
          </Button>
        )}
      </div>

      {!isAdmin && (
        <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] px-3.5 py-2.5 text-xs text-[var(--fg-muted)]">
          Browse available servers below. Workspace admins can add new servers to this hub.
        </div>
      )}

      {isPastedUrl && isAdmin && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] px-4 py-2.5">
          <div className="min-w-0 flex items-center gap-2">
            <Globe className="h-3.5 w-3.5 shrink-0 text-[var(--fg-muted)]" />
            <span className="truncate font-mono text-xs text-[var(--fg)]">{query.trim()}</span>
          </div>
          <Button variant="primary" size="sm" onClick={() => onOpenCustom(query.trim())}>
            Add custom MCP URL
          </Button>
        </div>
      )}

      <div className="no-scrollbar flex items-center gap-1 overflow-x-auto md:flex-wrap pb-0.5">
        <button
          type="button"
          onClick={() => setCategory('all')}
          className={cn(
            'whitespace-nowrap rounded-md px-2 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer',
            category === 'all'
              ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
              : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
          )}
        >
          All <span className="font-mono text-[11px] text-[var(--fg-subtle)]">{curated.length}</span>
        </button>
        {categories.map((cat) => (
          <button
            key={cat.id}
            type="button"
            onClick={() => setCategory(cat.id)}
            className={cn(
              'whitespace-nowrap rounded-md px-2 py-1 text-xs font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer',
              category === cat.id
                ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
                : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/60 hover:text-[var(--fg)]',
            )}
          >
            {cat.label}{' '}
            <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
              {categoryCounts.get(cat.id) ?? 0}
            </span>
          </button>
        ))}
      </div>

      {directoryQuery.isLoading ? (
        <div className="space-y-3 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-4">
          <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
          <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
          <div className="h-12 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
        </div>
      ) : visibleCurated.length > 0 ? (
        <div className="space-y-3">
          <div className="grid grid-cols-1 md:grid-cols-2 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)]">
            {visibleCurated.map((item, idx) => {
              const installedList = findInstalledAll(item.slug, item.url);
              const needsAction = installedList.find(
                (v) => v.status === 'needs_login' || v.status === 'error',
              );
              const isBusy = busySlug === item.slug;
              const total = visibleCurated.length;
              const isLastRowDesktop = idx >= total - (total % 2 === 0 ? 2 : 1);
              const isLastRowMobile = idx === total - 1;

              return (
                <div
                  key={item.slug}
                  role="button"
                  tabIndex={0}
                  onClick={() => openInspector({ kind: 'curated', item })}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      openInspector({ kind: 'curated', item });
                    }
                  }}
                  className={cn(
                    'flex items-center justify-between gap-3 px-4 py-3.5 transition-colors hover:bg-[var(--surface-hover)]/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)] cursor-pointer border-[var(--border)]',
                    !isLastRowMobile && 'border-b',
                    isLastRowDesktop && 'md:border-b-0',
                    idx % 2 === 0 && 'md:border-r',
                  )}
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
                        <span className="shrink-0 text-[11px] text-[var(--fg-subtle)]">
                          · {authLabel(item.auth_type, item.oauth_manual_client, item.oauth_env_configured)}
                        </span>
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
                          <Button variant="primary" size="sm" asChild>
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
                            onClick={() => onOpenSecret(needsAction)}
                          >
                            <KeyRound className="h-3 w-3" />
                            Set key
                          </Button>
                        ) : (
                          <Button
                            variant="ghost"
                            size="sm"
                            className="text-[var(--status-ok)]"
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
                        variant={
                          item.auth_type === 'oauth' &&
                          (!item.oauth_manual_client || item.oauth_env_configured)
                            ? 'primary'
                            : 'outline'
                        }
                        size="sm"
                        disabled={isBusy}
                        onClick={() => void quickAddCurated(item)}
                      >
                        {isBusy ? (
                          <Loader2 className="h-3 w-3 animate-spin" />
                        ) : item.auth_type === 'oauth' && !item.oauth_manual_client ? (
                          'Add & Connect'
                        ) : (
                          'Add'
                        )}
                      </Button>
                    ) : null}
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
        <div className="flex flex-col items-center gap-2.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-6 py-8 text-center">
          <p className="text-xs text-[var(--fg-muted)]">
            No built-in servers match “{query.trim()}”.
          </p>
          {isAdmin && (
            <Button variant="outline" size="sm" onClick={() => onOpenCustom()}>
              <Plus className="h-3.5 w-3.5" />
              Add custom URL
            </Button>
          )}
        </div>
      )}

      {debouncedQuery.length >= 2 && !isPastedUrl && (
        <div className="space-y-2.5 pt-2">
          <div className="flex items-center justify-between">
            <div className="flex items-center gap-2">
              <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                Official MCP Registry
              </h2>
              {registryQuery.isFetching && (
                <Loader2 className="h-3 w-3 animate-spin text-[var(--fg-muted)]" />
              )}
            </div>
            <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
              registry.modelcontextprotocol.io
            </span>
          </div>

          {registryQuery.data?.warning && (
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] px-4 py-3 text-xs text-[var(--fg-muted)]">
              {registryQuery.data.warning}
            </div>
          )}

          {!registryQuery.isLoading && registryResults.length === 0 && !registryQuery.data?.warning && (
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-5 text-center text-xs text-[var(--fg-muted)]">
              No additional remote servers found in the Official MCP Registry.
            </div>
          )}

          {registryResults.length > 0 && (
            <div className="grid grid-cols-1 md:grid-cols-2 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)]">
              {registryResults.map((item, idx) => {
                const installedList = findInstalledAll(item.slug, item.url);
                const total = registryResults.length;
                const isLastRowDesktop = idx >= total - (total % 2 === 0 ? 2 : 1);
                const isLastRowMobile = idx === total - 1;

                return (
                  <div
                    key={`${item.registry_name}-${item.url}`}
                    role="button"
                    tabIndex={0}
                    onClick={() => openInspector({ kind: 'registry', item })}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter' || e.key === ' ') {
                        e.preventDefault();
                        openInspector({ kind: 'registry', item });
                      }
                    }}
                    className={cn(
                      'flex items-center justify-between gap-3 px-4 py-3.5 transition-colors hover:bg-[var(--surface-hover)]/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)] cursor-pointer border-[var(--border)]',
                      !isLastRowMobile && 'border-b',
                      isLastRowDesktop && 'md:border-b-0',
                      idx % 2 === 0 && 'md:border-r',
                    )}
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-3">
                      <BrandIcon slug={item.slug} url={item.url} name={item.name} />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span className="truncate text-[13px] font-medium text-[var(--fg)]">
                            {item.name}
                          </span>
                          <span className="shrink-0 text-[11px] text-[var(--fg-subtle)]">
                            · Registry
                          </span>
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
                            className="text-[var(--status-ok)]"
                            onClick={onGoConnected}
                          >
                            <Check className="h-3.5 w-3.5" />
                            {installedList.length > 1 ? `${installedList.length} added` : 'Added'}
                          </Button>
                          {isAdmin && (
                            <Button
                              variant="ghost"
                              size="icon"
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
                          onClick={() => openInspector({ kind: 'registry', item })}
                        >
                          Add
                        </Button>
                      ) : null}
                    </div>
                  </div>
                );
              })}
            </div>
          )}

          {effectiveCursor && registryResults.length > 0 && (
            <div className="flex justify-center pt-1">
              <Button
                variant="outline"
                size="sm"
                disabled={loadingMore}
                onClick={() => void loadMoreRegistry()}
              >
                {loadingMore ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : 'Load more'}
              </Button>
            </div>
          )}
        </div>
      )}

      <Sheet open={inspector !== null} onOpenChange={(o) => !o && setInspector(null)}>
        {inspector && (
          <SheetContent
            title={inspector.item.name}
            subtitle={inspector.item.slug}
            subtitleMono
          >
            <div className="space-y-5">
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
                  <p className="text-xs leading-relaxed text-[var(--fg)]">
                    {inspector.item.description}
                  </p>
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

              <SnippetBox label="Endpoint URL" value={inspector.item.url} compact />

              {(() => {
                const existingAccounts = findInstalledAll(inspector.item.slug, inspector.item.url);
                if (existingAccounts.length === 0) return null;
                return (
                  <div className="space-y-2 border-t border-[var(--border)] pt-4">
                    <div className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                      Connected instances ({existingAccounts.length})
                    </div>
                    <div className="overflow-hidden rounded-md border border-[var(--border)] bg-[var(--bg)] divide-y divide-[var(--border)]">
                      {existingAccounts.map((view) => (
                        <div
                          key={view.server.id}
                          className="flex items-center justify-between gap-2 px-3 py-2.5 text-xs"
                        >
                          <div className="min-w-0">
                            <div className="flex items-center gap-1.5">
                              <span className="truncate font-medium text-[var(--fg)]">
                                {view.server.display_name}
                              </span>
                              <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                                {view.server.slug}
                              </span>
                            </div>
                            <div className="mt-0.5 flex items-center gap-1.5">
                              <ConnectionStatusDot status={view.status} />
                              <span className="text-[11px] capitalize text-[var(--fg-muted)]">
                                · {view.server.auth_scope}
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
                <form
                  className="space-y-3.5 border-t border-[var(--border)] pt-4"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (formSlug.trim() && !slugConflict && !submitInspector.isPending) {
                      submitInspector.mutate();
                    }
                  }}
                >
                  <div className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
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
                  {slugConflict && (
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

                  {formAuthType === 'oauth' && (
                    <div className="space-y-2.5">
                      {!showCustomOAuth ? (
                        <button
                          type="button"
                          onClick={() => setShowCustomOAuth(true)}
                          className="text-xs text-[var(--fg-muted)] hover:text-[var(--fg)] underline underline-offset-2 cursor-pointer"
                        >
                          Configure custom OAuth client ID (optional)
                        </button>
                      ) : (
                        <div className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
                          <div className="flex items-center justify-between gap-2">
                            <div className="text-xs font-medium text-[var(--fg)]">
                              {inspector.kind === 'curated' &&
                              inspector.item.oauth_manual_client &&
                              !inspector.item.oauth_env_configured
                                ? 'OAuth app credentials required'
                                : 'Custom OAuth app credentials'}
                            </div>
                            {inspector.kind === 'curated' && inspector.item.oauth_app_url && (
                              <a
                                href={inspector.item.oauth_app_url}
                                target="_blank"
                                rel="noreferrer"
                                className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--fg)] hover:underline underline-offset-2 shrink-0"
                              >
                                Create OAuth app
                                <ExternalLink className="h-3 w-3" />
                              </a>
                            )}
                          </div>
                          <p className="text-[11px] text-[var(--fg-muted)]">
                            This provider requires a pre-registered OAuth app. Register the callback
                            URL below, then paste your credentials (encrypted at rest) or inject{' '}
                            <code className="font-mono text-[10px]">
                              {envOAuthPrefix(formSlug.trim() || inspector.item.slug)}_CLIENT_ID
                            </code>
                            .
                          </p>
                          <SnippetBox
                            label="Redirect URI"
                            value={`${publicUrl.replace(/\/$/, '')}/auth/upstream/callback`}
                            compact
                          />
                          <label className="block space-y-1 text-xs">
                            <span className="text-[var(--fg-muted)]">Client ID</span>
                            <Input
                              value={formClientId}
                              onChange={(e) => setFormClientId(e.target.value)}
                              placeholder="OAuth client_id"
                              className="bg-[var(--surface)] font-mono text-xs"
                            />
                          </label>
                          <label className="block space-y-1 text-xs">
                            <span className="text-[var(--fg-muted)]">Client secret (optional)</span>
                            <Input
                              type="password"
                              value={formClientSecret}
                              onChange={(e) => setFormClientSecret(e.target.value)}
                              placeholder="OAuth client_secret"
                              className="bg-[var(--surface)] font-mono text-xs"
                            />
                          </label>
                          <label className="block space-y-1 text-xs">
                            <span className="text-[var(--fg-muted)]">
                              Scopes (optional, space-separated)
                            </span>
                            <Input
                              value={formScopes}
                              onChange={(e) => setFormScopes(e.target.value)}
                              placeholder="Leave blank for provider defaults"
                              className="bg-[var(--surface)] font-mono text-xs"
                            />
                          </label>
                        </div>
                      )}
                    </div>
                  )}

                  {formAuthType === 'header' && (
                    <div className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
                      <div className="grid grid-cols-2 gap-2.5">
                        <label className="space-y-1 text-xs">
                          <span className="text-[var(--fg-muted)]">Header name</span>
                          <Input
                            value={formHeaderName}
                            onChange={(e) => setFormHeaderName(e.target.value)}
                            className="bg-[var(--surface)]"
                          />
                        </label>
                        <label className="space-y-1 text-xs">
                          <span className="text-[var(--fg-muted)]">Prefix</span>
                          <Input
                            value={formHeaderPrefix}
                            onChange={(e) => setFormHeaderPrefix(e.target.value)}
                            placeholder="Bearer "
                            className="bg-[var(--surface)]"
                          />
                        </label>
                      </div>
                      <label className="block space-y-1 text-xs">
                        <span className="text-[var(--fg-muted)]">API key / token</span>
                        <Textarea
                          value={formSecretValue}
                          onChange={(e) => setFormSecretValue(e.target.value)}
                          placeholder="Paste token (encrypted at rest)"
                          className="min-h-16 bg-[var(--surface)] font-mono text-xs"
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
                    <Button type="button" variant="ghost" onClick={() => setInspector(null)}>
                      Cancel
                    </Button>
                    <Button
                      type="submit"
                      variant="primary"
                      disabled={!formSlug.trim() || slugConflict || submitInspector.isPending}
                    >
                      {submitInspector.isPending && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
                      {formAuthType === 'oauth' &&
                      !(
                        inspector.kind === 'curated' &&
                        inspector.item.oauth_manual_client &&
                        !inspector.item.oauth_env_configured &&
                        !formClientId.trim()
                      )
                        ? 'Add & Connect'
                        : formAuthType === 'header' && formSecretValue.trim()
                          ? 'Add & Save Key'
                          : 'Add server'}
                    </Button>
                  </div>
                </form>
              ) : (
                <div className="rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3 text-xs text-[var(--fg-muted)]">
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
