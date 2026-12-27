import { useEffect, useMemo, useRef, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import {
  Check,
  Cpu,
  ExternalLink,
  Globe,
  KeyRound,
  Layers,
  Loader2,
  Plus,
  Search,
  Settings2,
  Terminal,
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
  type SuiteDef,
  type TransportKind,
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
import { Switch } from '@/components/ui/switch';
import { BrandIcon } from '@/components/mcps/brand-icon';
import { SnippetBox } from '@/components/mcps/snippet-box';
import { ConnectionStatusDot } from '@/components/mcps/status-dot';

const INITIAL_VISIBLE = 48;

type TransportFilter = 'all' | TransportKind;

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

function transportBadge(transport: TransportKind): string {
  if (transport === 'builtin') return 'Built-in';
  if (transport === 'stdio') return 'Container';
  return 'Remote';
}

function envOAuthPrefix(slug: string): string {
  return `MCPS_OAUTH_${slug.replace(/[^a-zA-Z0-9]+/g, '_').toUpperCase()}`;
}

function resolveTemplateUrl(template: string, params: Record<string, string>): string {
  return template.replace(/\{([^}]+)\}/g, (_, key: string) => (params[key] ?? '').trim());
}

function scoreCurated(item: CuratedServer, q: string): number {
  const slug = item.slug.toLowerCase();
  const name = item.name.toLowerCase();
  const desc = item.description.toLowerCase();
  const url = (item.url || item.url_template || '').toLowerCase();
  const tags = item.tags.map((t) => t.toLowerCase());

  let score = 0;
  if (slug === q || name === q) score = 120;
  else if (slug.startsWith(q) || name.startsWith(q)) score = 95;
  else if (tags.some((t) => t === q)) score = 85;
  else if (name.includes(q) || slug.includes(q)) score = 70;
  else if (tags.some((t) => t.startsWith(q))) score = 60;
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
  allowStdio,
  publicUrl,
  onOpenCustom,
  onGoConnected,
  onOpenSecret,
  onNavigate,
}: {
  servers: ServerView[];
  isAdmin: boolean;
  allowStdio: boolean;
  publicUrl: string;
  onOpenCustom: (prefillUrl?: string) => void;
  onGoConnected: () => void;
  onOpenSecret: (view: ServerView) => void;
  onNavigate: (path: string, replace?: boolean) => void;
}) {
  const qc = useQueryClient();
  const searchRef = useRef<HTMLInputElement>(null);

  const [query, setQuery] = useState('');
  const [debouncedQuery, setDebouncedQuery] = useState('');
  const [category, setCategory] = useState('all');
  const [transportFilter, setTransportFilter] = useState<TransportFilter>('all');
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
  const [formVariantUrl, setFormVariantUrl] = useState('');
  const [formUrlParams, setFormUrlParams] = useState<Record<string, string>>({});
  const [formConfigParams, setFormConfigParams] = useState<Record<string, string>>({});
  const [formExtraHeaders, setFormExtraHeaders] = useState<Record<string, string>>({});
  const [showCustomOAuth, setShowCustomOAuth] = useState(false);
  const [busySlug, setBusySlug] = useState<string | null>(null);

  const [suiteTarget, setSuiteTarget] = useState<SuiteDef | null>(null);
  const [suiteSelected, setSuiteSelected] = useState<Set<string>>(new Set());
  const [suiteReadOnly, setSuiteReadOnly] = useState(false);
  const [suiteScope, setSuiteScope] = useState<AuthScope>('personal');
  const [suiteGcpProject, setSuiteGcpProject] = useState('');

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
    staleTime: 5 * 60 * 1000,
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
    if (url) {
      const byUrl = installedByUrl.get(normalizeUrl(url)) ?? [];
      if (byUrl.length > 0) return byUrl;
    }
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
  const suites = directoryQuery.data?.suites ?? [];

  const suiteMembers = useMemo(() => {
    const map = new Map<string, CuratedServer[]>();
    for (const item of curated) {
      if (item.suite) {
        const list = map.get(item.suite) ?? [];
        list.push(item);
        map.set(item.suite, list);
      }
    }
    return map;
  }, [curated]);

  const categoryCounts = useMemo(() => {
    const counts = new Map<string, number>();
    for (const item of curated) {
      if (transportFilter !== 'all' && item.transport !== transportFilter) continue;
      counts.set(item.category, (counts.get(item.category) ?? 0) + 1);
    }
    return counts;
  }, [curated, transportFilter]);

  const transportCounts = useMemo(() => {
    const counts = { all: curated.length, http: 0, builtin: 0, stdio: 0 };
    for (const item of curated) {
      counts[item.transport] += 1;
    }
    return counts;
  }, [curated]);

  const filteredCurated = useMemo(() => {
    const q = query.trim().toLowerCase();
    const byTransport =
      transportFilter === 'all'
        ? curated
        : curated.filter((item) => item.transport === transportFilter);
    const byCategory =
      category === 'all' ? byTransport : byTransport.filter((item) => item.category === category);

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
  }, [curated, category, transportFilter, query]);

  const visibleCurated =
    query.trim() || category !== 'all' || transportFilter !== 'all' || showAll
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

  const openSuite = (suite: SuiteDef) => {
    setSuiteTarget(suite);
    setSuiteSelected(new Set(suite.default_selected));
    setSuiteReadOnly(false);
    setSuiteScope('personal');
    setSuiteGcpProject('');
  };

  const openInspector = (target: InspectorTarget) => {
    setInspector(target);
    setFormAccessMode('everyone');
    setFormGroups('');
    setFormSecretValue('');
    setFormClientId('');
    setFormClientSecret('');
    const next = nextAvailableSlug(target.item.slug);
    setFormSlug(next.slug);
    setFormDisplayName(next.index > 1 ? `${target.item.name} (${next.index})` : target.item.name);

    if (target.kind === 'curated') {
      const item = target.item;
      setFormAuthType(item.auth_type);
      setFormAuthScope(item.auth_scope);
      setFormHeaderName(item.header_name ?? 'Authorization');
      setFormHeaderPrefix(item.header_prefix ?? 'Bearer ');
      setFormScopes((item.default_scopes ?? []).join(' '));
      setFormVariantUrl(item.variants?.[0]?.url ?? item.url);

      const uParams: Record<string, string> = {};
      for (const p of item.url_params ?? []) {
        uParams[p.key] = p.default ?? '';
      }
      setFormUrlParams(uParams);

      const cParams: Record<string, string> = {};
      for (const p of item.config_params ?? []) {
        cParams[p.key] = p.default ?? '';
      }
      setFormConfigParams(cParams);

      const eParams: Record<string, string> = {};
      for (const p of item.extra_header_params ?? []) {
        eParams[p.key] = p.default ?? '';
      }
      setFormExtraHeaders(eParams);

      setShowCustomOAuth(Boolean(item.oauth_manual_client && !item.oauth_env_configured));
    } else {
      setFormAuthType('oauth');
      setFormAuthScope('personal');
      setFormHeaderName('Authorization');
      setFormHeaderPrefix('Bearer ');
      setFormScopes('');
      setFormVariantUrl(target.item.url);
      setFormUrlParams({});
      setFormConfigParams({});
      setFormExtraHeaders({});
      setShowCustomOAuth(false);
    }
  };

  const needsFormBeforeAdd = (item: CuratedServer): boolean => {
    if (item.auth_type === 'header') return true;
    if (item.oauth_manual_client && !item.oauth_env_configured) return true;
    if (item.url_template) return true;
    if ((item.config_params ?? []).some((p) => p.required)) return true;
    if ((item.extra_header_params ?? []).some((p) => p.required)) return true;
    if (item.transport === 'stdio' && !allowStdio) return true;
    return false;
  };

  const quickAddCurated = async (item: CuratedServer) => {
    if (!isAdmin) return;
    if (needsFormBeforeAdd(item)) {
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
          transport: item.transport,
          url: item.transport === 'http' ? item.url : null,
          command: item.transport === 'stdio' ? item.command : null,
          args: item.transport === 'stdio' ? (item.args ?? []) : [],
          builtin_kind: item.transport === 'builtin' ? item.builtin_kind : null,
          builtin_config: {},
          auth_type: item.auth_type,
          auth_scope: item.auth_scope,
          oauth_provider: item.oauth_provider ?? null,
          oauth_config:
            item.auth_type === 'oauth' && (item.default_scopes?.length ?? 0) > 0
              ? { scopes: item.default_scopes }
              : undefined,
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
      const description = inspector.item.description;
      const existing = installedBySlug.get(slug.toLowerCase());
      const curatedItem = inspector.kind === 'curated' ? inspector.item : null;
      const transport: TransportKind = curatedItem?.transport ?? 'http';

      let resolvedUrl: string | null = null;
      if (transport === 'http') {
        if (curatedItem?.url_template) {
          resolvedUrl = resolveTemplateUrl(curatedItem.url_template, formUrlParams);
        } else {
          resolvedUrl = formVariantUrl || inspector.item.url;
        }
      }

      const cleanedExtraHeaders: Record<string, string> = {};
      for (const [k, v] of Object.entries(formExtraHeaders)) {
        if (v.trim()) cleanedExtraHeaders[k] = v.trim();
      }

      const cleanedConfig: Record<string, string> = {};
      for (const [k, v] of Object.entries(formConfigParams)) {
        if (v.trim()) cleanedConfig[k] = v.trim();
      }

      const manualOAuthRequired = Boolean(
        curatedItem?.oauth_manual_client && !curatedItem.oauth_env_configured,
      );
      const parsedScopes = formScopes
        .split(/[\s,]+/)
        .map((s) => s.trim())
        .filter(Boolean);
      const oauthConfig =
        formAuthType === 'oauth' &&
        (formClientId.trim() || formClientSecret.trim() || parsedScopes.length > 0)
          ? {
              client_id: formClientId.trim() || null,
              client_secret: formClientSecret.trim() || null,
              scopes: parsedScopes,
            }
          : undefined;

      if (!existing) {
        await apiFetch('/api/v1/servers', {
          method: 'POST',
          body: JSON.stringify({
            slug,
            display_name: name,
            description,
            transport,
            url: resolvedUrl,
            command: transport === 'stdio' ? (curatedItem?.command ?? null) : null,
            args: transport === 'stdio' ? (curatedItem?.args ?? []) : [],
            builtin_kind: transport === 'builtin' ? (curatedItem?.builtin_kind ?? null) : null,
            builtin_config: cleanedConfig,
            extra_headers: cleanedExtraHeaders,
            oauth_provider: curatedItem?.oauth_provider ?? null,
            oauth_env_var: curatedItem?.oauth_env_var ?? null,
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

  const installSuiteMutation = useMutation({
    mutationFn: async () => {
      if (!suiteTarget) return { added: [] as string[], redirect_url: null as string | null };
      const extraHeaders: Record<string, string> = {};
      if (suiteTarget.id === 'google-cloud' && suiteGcpProject.trim()) {
        extraHeaders['X-Goog-User-Project'] = suiteGcpProject.trim();
      }
      return apiFetch<{
        added: string[];
        oauth_slugs: string[];
        redirect_url: string | null;
      }>('/api/v1/directory/suites/install', {
        method: 'POST',
        body: JSON.stringify({
          slugs: Array.from(suiteSelected),
          auth_scope: suiteScope,
          read_only: suiteReadOnly,
          extra_headers: extraHeaders,
        }),
      });
    },
    onSuccess: async (res) => {
      await qc.invalidateQueries({ queryKey: ['servers'] });
      await qc.invalidateQueries({ queryKey: ['tools'] });
      setSuiteTarget(null);
      if (res.redirect_url) {
        window.location.href = res.redirect_url;
        return;
      }
      toast.success(
        res.added.length > 0
          ? `Added ${res.added.length} ${res.added.length === 1 ? 'server' : 'servers'}`
          : 'Selected servers are already added',
      );
      onGoConnected();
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
  const showSuites = !query.trim() && transportFilter === 'all' && category === 'all' && suites.length > 0;

  return (
    <div className="space-y-4">
      <div className="flex flex-col gap-2 sm:flex-row sm:items-center">
        <div className="relative flex-1">
          <Search className="pointer-events-none absolute left-3 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--fg-muted)]" />
          <Input
            ref={searchRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={`Search ${curated.length || 350}+ servers (Gmail, Tailscale, Outlook, AWS...) or paste an MCP URL...`}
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
          <div className="flex items-center gap-2 shrink-0">
            <Button
              variant="outline"
              onClick={() => onNavigate('/team?tab=providers')}
              title="Configure shared OAuth apps (Google, Microsoft, Slack...)"
            >
              <Settings2 className="h-3.5 w-3.5" />
              OAuth Apps
            </Button>
            <Button variant="outline" onClick={() => onOpenCustom()}>
              <Plus className="h-3.5 w-3.5" />
              Custom URL
            </Button>
          </div>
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

      {showSuites && (
        <div className="space-y-2">
          <div className="flex items-center justify-between">
            <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
              One-click suites
            </h2>
            <span className="text-[11px] text-[var(--fg-subtle)]">
              Install and sign in once across multiple servers
            </span>
          </div>
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-2.5">
            {suites.map((suite) => {
              const members = suiteMembers.get(suite.id) ?? [];
              const installedCount = members.filter((m) =>
                installedBySlug.has(m.slug.toLowerCase()),
              ).length;
              return (
                <button
                  key={suite.id}
                  type="button"
                  onClick={() => openSuite(suite)}
                  className="flex flex-col justify-between gap-2.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] p-3.5 text-left transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--surface-hover)]/50 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer"
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="flex items-center gap-2.5 min-w-0">
                      <BrandIcon
                        iconKey={suite.icon}
                        slug={suite.id}
                        name={suite.name}
                        brandColor={suite.brand_color}
                        size="sm"
                      />
                      <div className="min-w-0">
                        <div className="truncate text-[13px] font-medium text-[var(--fg)]">
                          {suite.name}
                        </div>
                        <div className="text-[11px] text-[var(--fg-subtle)]">
                          {members.length} servers
                          {installedCount > 0 ? ` · ${installedCount} added` : ''}
                        </div>
                      </div>
                    </div>
                    {suite.oauth_provider && (
                      <Badge variant={suite.provider_configured ? 'ok' : 'neutral'}>
                        {suite.provider_configured ? 'OAuth ready' : 'Setup app'}
                      </Badge>
                    )}
                  </div>
                  <p className="line-clamp-2 text-xs text-[var(--fg-muted)]">{suite.description}</p>
                </button>
              );
            })}
          </div>
        </div>
      )}

      <div className="flex flex-col gap-2">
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
            All{' '}
            <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
              {transportCounts[transportFilter]}
            </span>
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

        <div className="flex flex-wrap items-center gap-1.5">
          {(
            [
              ['all', 'All types', Layers],
              ['http', `Remote HTTP (${transportCounts.http})`, Globe],
              ['builtin', `Built-in Rust (${transportCounts.builtin})`, Cpu],
              ['stdio', `Container stdio (${transportCounts.stdio})`, Terminal],
            ] as const
          ).map(([key, label, Icon]) => (
            <button
              key={key}
              type="button"
              onClick={() => setTransportFilter(key)}
              className={cn(
                'inline-flex items-center gap-1.5 rounded-md border px-2 py-1 text-[11px] font-medium transition-colors cursor-pointer',
                transportFilter === key
                  ? 'border-[var(--border-strong)] bg-[var(--surface-hover)] text-[var(--fg)]'
                  : 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg-muted)] hover:text-[var(--fg)]',
              )}
            >
              <Icon className="h-3 w-3" />
              {label}
            </button>
          ))}
        </div>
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
                        {item.transport !== 'http' && (
                          <span className="shrink-0 rounded bg-[var(--surface-subtle)] px-1.5 py-0.5 text-[10px] font-medium text-[var(--fg-muted)]">
                            {transportBadge(item.transport)}
                          </span>
                        )}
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
                          (!item.oauth_manual_client || item.oauth_env_configured) &&
                          !item.url_template
                            ? 'primary'
                            : 'outline'
                        }
                        size="sm"
                        disabled={isBusy}
                        onClick={() => void quickAddCurated(item)}
                      >
                        {isBusy ? (
                          <Loader2 className="h-3 w-3 animate-spin" />
                        ) : item.auth_type === 'oauth' &&
                          (!item.oauth_manual_client || item.oauth_env_configured) &&
                          !item.url_template ? (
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

          {!query.trim() &&
            category === 'all' &&
            transportFilter === 'all' &&
            !showAll &&
            filteredCurated.length > INITIAL_VISIBLE && (
              <div className="flex justify-center pt-1">
                <Button variant="outline" size="sm" onClick={() => setShowAll(true)}>
                  Show all {filteredCurated.length} curated servers
                </Button>
              </div>
            )}
        </div>
      ) : (
        <div className="flex flex-col items-center gap-2.5 rounded-lg border border-[var(--border)] bg-[var(--surface)] px-6 py-8 text-center">
          <p className="text-xs text-[var(--fg-muted)]">
            No curated servers match “{query.trim()}”.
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

          {!registryQuery.isLoading &&
            registryResults.length === 0 &&
            !registryQuery.data?.warning && (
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
                        <Button
                          variant="ghost"
                          size="sm"
                          className="text-[var(--status-ok)]"
                          onClick={onGoConnected}
                        >
                          <Check className="h-3.5 w-3.5" />
                          Added
                        </Button>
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

      <Sheet open={suiteTarget !== null} onOpenChange={(o) => !o && setSuiteTarget(null)}>
        {suiteTarget && (
          <SheetContent title={suiteTarget.name} subtitle="One-click suite installer">
            <div className="space-y-4">
              <p className="text-xs leading-relaxed text-[var(--fg-muted)]">
                {suiteTarget.description}
              </p>

              {suiteTarget.oauth_provider && !suiteTarget.provider_configured && (
                <div className="space-y-2.5 rounded-md border border-[var(--status-warn)]/40 bg-[var(--status-warn)]/10 p-3 text-xs">
                  <div className="font-medium text-[var(--fg)]">
                    Configure shared {suiteTarget.oauth_provider} OAuth app first
                  </div>
                  <p className="text-[11px] text-[var(--fg-muted)]">
                    Set one {suiteTarget.oauth_provider} OAuth Client ID and Secret (in Settings or{' '}
                    <code className="font-mono text-[10px]">
                      {envOAuthPrefix(suiteTarget.oauth_provider)}_CLIENT_ID
                    </code>
                    ) so all selected servers connect with a single sign-in.
                  </p>
                  {isAdmin && (
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => {
                        const prov = suiteTarget.oauth_provider ?? 'google';
                        setSuiteTarget(null);
                        onNavigate(`/team?tab=providers&configure_provider=${encodeURIComponent(prov)}`);
                      }}
                    >
                      <Settings2 className="h-3.5 w-3.5" />
                      Configure {suiteTarget.oauth_provider} OAuth App
                    </Button>
                  )}
                </div>
              )}

              <div className="space-y-2">
                <div className="flex items-center justify-between text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
                  <span>Select servers ({suiteSelected.size})</span>
                  <div className="flex gap-2">
                    <button
                      type="button"
                      onClick={() =>
                        setSuiteSelected(
                          new Set((suiteMembers.get(suiteTarget.id) ?? []).map((m) => m.slug)),
                        )
                      }
                      className="text-[11px] normal-case text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                    >
                      All
                    </button>
                    <button
                      type="button"
                      onClick={() => setSuiteSelected(new Set(suiteTarget.default_selected))}
                      className="text-[11px] normal-case text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                    >
                      Recommended
                    </button>
                  </div>
                </div>
                <div className="max-h-72 overflow-y-auto rounded-md border border-[var(--border)] bg-[var(--bg)] divide-y divide-[var(--border)]">
                  {(suiteMembers.get(suiteTarget.id) ?? [])
                    .filter((m) => !m.url_template)
                    .map((member) => {
                      const checked = suiteSelected.has(member.slug);
                      const already = installedBySlug.has(member.slug.toLowerCase());
                      const disabledStdio = member.transport === 'stdio' && !allowStdio;
                      return (
                        <label
                          key={member.slug}
                          className={cn(
                            'flex items-center justify-between gap-2.5 px-3 py-2 text-xs',
                            disabledStdio ? 'opacity-50' : 'cursor-pointer hover:bg-[var(--surface-hover)]/50',
                          )}
                        >
                          <div className="flex items-center gap-2.5 min-w-0">
                            <input
                              type="checkbox"
                              checked={checked}
                              disabled={disabledStdio}
                              onChange={() => {
                                const next = new Set(suiteSelected);
                                if (checked) next.delete(member.slug);
                                else next.add(member.slug);
                                setSuiteSelected(next);
                              }}
                              className="rounded border-[var(--border)]"
                            />
                            <div className="min-w-0">
                              <div className="truncate font-medium text-[var(--fg)]">
                                {member.name}
                              </div>
                              <div className="truncate text-[11px] text-[var(--fg-subtle)]">
                                {member.description}
                              </div>
                            </div>
                          </div>
                          {already && (
                            <span className="shrink-0 text-[10px] font-medium text-[var(--status-ok)]">
                              Added
                            </span>
                          )}
                        </label>
                      );
                    })}
                </div>
              </div>

              {suiteTarget.id === 'google-workspace' && (
                <label className="flex items-center justify-between rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-3 py-2.5 text-xs">
                  <div>
                    <div className="font-medium text-[var(--fg)]">Read-only scopes</div>
                    <div className="text-[11px] text-[var(--fg-muted)]">
                      Restrict Gmail, Calendar, Drive, and Docs to read-only access
                    </div>
                  </div>
                  <Switch checked={suiteReadOnly} onCheckedChange={setSuiteReadOnly} />
                </label>
              )}

              {suiteTarget.id === 'google-cloud' && (
                <div className="space-y-3">
                  <label className="block space-y-1 text-xs">
                    <span className="text-[var(--fg-muted)]">
                      Default GCP Project ID (X-Goog-User-Project, optional)
                    </span>
                    <Input
                      value={suiteGcpProject}
                      onChange={(e) => setSuiteGcpProject(e.target.value)}
                      placeholder="my-gcp-project-id"
                      className="font-mono text-xs"
                    />
                  </label>
                  <label className="block space-y-1 text-xs">
                    <span className="text-[var(--fg-muted)]">Credential scope</span>
                    <Select value={suiteScope} onValueChange={(v) => setSuiteScope(v as AuthScope)}>
                      <SelectTrigger>
                        <SelectValue />
                      </SelectTrigger>
                      <SelectContent>
                        <SelectItem value="personal">Personal (each engineer uses own IAM)</SelectItem>
                        <SelectItem value="shared">Shared (team-wide Google account)</SelectItem>
                      </SelectContent>
                    </Select>
                  </label>
                </div>
              )}

              {isAdmin ? (
                <div className="flex justify-end gap-2 pt-2">
                  <Button type="button" variant="ghost" onClick={() => setSuiteTarget(null)}>
                    Cancel
                  </Button>
                  <Button
                    variant="primary"
                    disabled={suiteSelected.size === 0 || installSuiteMutation.isPending}
                    onClick={() => installSuiteMutation.mutate()}
                  >
                    {installSuiteMutation.isPending && (
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                    )}
                    {suiteTarget.unified_oauth && suiteTarget.provider_configured
                      ? `Install & Sign in (${suiteSelected.size})`
                      : `Install ${suiteSelected.size} servers`}
                  </Button>
                </div>
              ) : (
                <div className="rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3 text-xs text-[var(--fg-muted)]">
                  Ask a workspace admin to install this suite.
                </div>
              )}
            </div>
          </SheetContent>
        )}
      </Sheet>

      <Sheet open={inspector !== null} onOpenChange={(o) => !o && setInspector(null)}>
        {inspector && (
          <SheetContent title={inspector.item.name} subtitle={inspector.item.slug} subtitleMono>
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
                  <div className="flex flex-wrap items-center gap-1.5">
                    {inspector.kind === 'curated' && (
                      <Badge variant="neutral">{transportBadge(inspector.item.transport)}</Badge>
                    )}
                    {inspector.kind === 'curated' && inspector.item.oauth_provider && (
                      <Badge variant={inspector.item.oauth_env_configured ? 'ok' : 'neutral'}>
                        {inspector.item.oauth_provider} OAuth
                      </Badge>
                    )}
                  </div>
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

              {inspector.kind === 'curated' && inspector.item.transport === 'stdio' ? (
                <SnippetBox
                  label="Container stdio command"
                  value={`${inspector.item.command ?? ''} ${(inspector.item.args ?? []).join(' ')}`.trim()}
                  compact
                />
              ) : inspector.kind === 'curated' && inspector.item.transport === 'builtin' ? (
                <SnippetBox
                  label="Built-in Rust connector"
                  value={`builtin://${inspector.item.builtin_kind ?? inspector.item.slug}`}
                  compact
                />
              ) : (
                <SnippetBox
                  label="Endpoint URL"
                  value={
                    inspector.kind === 'curated' && inspector.item.url_template
                      ? resolveTemplateUrl(inspector.item.url_template, formUrlParams) ||
                        inspector.item.url_template
                      : formVariantUrl || inspector.item.url
                  }
                  compact
                />
              )}

              {inspector.kind === 'curated' &&
                inspector.item.transport === 'stdio' &&
                !allowStdio && (
                  <div className="rounded-md border border-[var(--status-warn)]/40 bg-[var(--status-warn)]/10 p-3 text-xs text-[var(--fg-muted)]">
                    Container stdio servers are currently disabled on this instance. Run the{' '}
                    <code className="font-mono text-[11px]">full</code> image or set{' '}
                    <code className="font-mono text-[11px]">MCPS_ALLOW_STDIO=true</code> to enable.
                  </div>
                )}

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

                  {inspector.kind === 'curated' && (inspector.item.variants?.length ?? 0) > 1 && (
                    <label className="block space-y-1 text-xs">
                      <span className="text-[var(--fg-muted)]">Endpoint mode</span>
                      <Select value={formVariantUrl} onValueChange={setFormVariantUrl}>
                        <SelectTrigger>
                          <SelectValue />
                        </SelectTrigger>
                        <SelectContent>
                          {inspector.item.variants?.map((v) => (
                            <SelectItem key={v.id} value={v.url}>
                              {v.label}
                            </SelectItem>
                          ))}
                        </SelectContent>
                      </Select>
                    </label>
                  )}

                  {inspector.kind === 'curated' && (inspector.item.url_params?.length ?? 0) > 0 && (
                    <div className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
                      <div className="text-xs font-medium text-[var(--fg)]">Endpoint parameters</div>
                      {inspector.item.url_params?.map((p) => (
                        <label key={p.key} className="block space-y-1 text-xs">
                          <span className="text-[var(--fg-muted)]">
                            {p.label} {p.required ? '*' : '(optional)'}
                          </span>
                          <Input
                            value={formUrlParams[p.key] ?? ''}
                            onChange={(e) =>
                              setFormUrlParams((prev) => ({ ...prev, [p.key]: e.target.value }))
                            }
                            placeholder={p.placeholder}
                            className="bg-[var(--surface)] font-mono text-xs"
                          />
                        </label>
                      ))}
                    </div>
                  )}

                  {inspector.kind === 'curated' && (inspector.item.config_params?.length ?? 0) > 0 && (
                    <div className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
                      <div className="text-xs font-medium text-[var(--fg)]">
                        Connector configuration
                      </div>
                      {inspector.item.config_params?.map((p) => (
                        <label key={p.key} className="block space-y-1 text-xs">
                          <span className="text-[var(--fg-muted)]">
                            {p.label} {p.required ? '*' : '(optional)'}
                          </span>
                          <Input
                            value={formConfigParams[p.key] ?? ''}
                            onChange={(e) =>
                              setFormConfigParams((prev) => ({ ...prev, [p.key]: e.target.value }))
                            }
                            placeholder={p.placeholder}
                            className="bg-[var(--surface)] font-mono text-xs"
                          />
                        </label>
                      ))}
                    </div>
                  )}

                  {inspector.kind === 'curated' &&
                    (inspector.item.extra_header_params?.length ?? 0) > 0 && (
                      <div className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
                        <div className="text-xs font-medium text-[var(--fg)]">
                          Additional headers
                        </div>
                        {inspector.item.extra_header_params?.map((p) => (
                          <label key={p.key} className="block space-y-1 text-xs">
                            <span className="text-[var(--fg-muted)]">
                              {p.label} {p.required ? '*' : '(optional)'}
                            </span>
                            <Input
                              value={formExtraHeaders[p.key] ?? ''}
                              onChange={(e) =>
                                setFormExtraHeaders((prev) => ({
                                  ...prev,
                                  [p.key]: e.target.value,
                                }))
                              }
                              placeholder={p.placeholder}
                              className="bg-[var(--surface)] font-mono text-xs"
                            />
                          </label>
                        ))}
                      </div>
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

                  {formAuthType === 'oauth' &&
                    inspector.kind === 'curated' &&
                    (inspector.item.scope_presets?.length ?? 0) > 0 && (
                      <div className="space-y-1.5">
                        <div className="text-xs text-[var(--fg-muted)]">Permission preset</div>
                        <div className="flex flex-wrap gap-1.5">
                          {inspector.item.scope_presets?.map((preset) => {
                            const joined = preset.scopes.join(' ');
                            const active = formScopes.trim() === joined;
                            return (
                              <button
                                key={preset.id}
                                type="button"
                                onClick={() => setFormScopes(joined)}
                                className={cn(
                                  'rounded-md border px-2.5 py-1 text-xs font-medium transition-colors cursor-pointer',
                                  active
                                    ? 'border-[var(--border-strong)] bg-[var(--surface-hover)] text-[var(--fg)]'
                                    : 'border-[var(--border)] bg-[var(--surface)] text-[var(--fg-muted)] hover:text-[var(--fg)]',
                                )}
                              >
                                {preset.label}
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    )}

                  {formAuthType === 'oauth' && (
                    <div className="space-y-2.5">
                      {inspector.kind === 'curated' &&
                        inspector.item.oauth_provider &&
                        !inspector.item.oauth_env_configured && (
                          <div className="flex items-center justify-between gap-2 rounded-md border border-[var(--status-warn)]/40 bg-[var(--status-warn)]/10 px-3 py-2 text-xs">
                            <span className="text-[var(--fg-muted)]">
                              Tip: configure shared{' '}
                              <strong className="text-[var(--fg)]">
                                {inspector.item.oauth_provider}
                              </strong>{' '}
                              OAuth app once for all servers.
                            </span>
                            <Button
                              type="button"
                              variant="outline"
                              size="sm"
                              onClick={() => {
                                const prov = inspector.item.oauth_provider ?? 'google';
                                setInspector(null);
                                onNavigate(
                                  `/team?tab=providers&configure_provider=${encodeURIComponent(prov)}`,
                                );
                              }}
                            >
                              Configure
                            </Button>
                          </div>
                        )}

                      {!showCustomOAuth ? (
                        <button
                          type="button"
                          onClick={() => setShowCustomOAuth(true)}
                          className="text-xs text-[var(--fg-muted)] hover:text-[var(--fg)] underline underline-offset-2 cursor-pointer"
                        >
                          Configure custom OAuth client ID or scopes (optional)
                        </button>
                      ) : (
                        <div className="space-y-2.5 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3">
                          <div className="flex items-center justify-between gap-2">
                            <div className="text-xs font-medium text-[var(--fg)]">
                              {inspector.kind === 'curated' &&
                              inspector.item.oauth_manual_client &&
                              !inspector.item.oauth_env_configured
                                ? 'OAuth app credentials required'
                                : 'Custom OAuth app override'}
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
                              Scopes (space-separated)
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
                          <span className="text-[var(--fg-muted)]">
                            {inspector.kind === 'curated' && inspector.item.transport === 'stdio'
                              ? 'Env variable name'
                              : 'Header name'}
                          </span>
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
                      disabled={
                        !formSlug.trim() ||
                        slugConflict ||
                        submitInspector.isPending ||
                        (inspector.kind === 'curated' &&
                          inspector.item.transport === 'stdio' &&
                          !allowStdio)
                      }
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
