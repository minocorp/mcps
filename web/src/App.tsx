import { Suspense, lazy, useCallback, useEffect, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { RefreshCw } from 'lucide-react';
import { Toaster, toast } from 'sonner';
import { ApiHttpError, type Approval, type MeResponse, type ServerView, apiFetch } from '@/lib/api';
import { useTheme } from '@/lib/theme';
import { Button } from '@/components/ui/button';
import { McpsLogo } from '@/components/mcps/brand-mark';
import { Layout, type NavTab } from '@/components/mcps/layout';
import { ActivityPage } from '@/pages/activity';
import { ConnectPage } from '@/pages/connect';
import { ConsentPage } from '@/pages/consent';
import { GovernancePage } from '@/pages/governance';
import { ServersPage } from '@/pages/servers';
import { SettingsPage } from '@/pages/settings';
import { SkillsPage } from '@/pages/skills';
import { ToolsPage } from '@/pages/tools';

const DirectoryPage = lazy(() =>
  import('@/pages/directory').then((m) => ({ default: m.DirectoryPage })),
);

interface RouteState {
  pathname: string;
  search: string;
}

function readRoute(): RouteState {
  return {
    pathname: window.location.pathname,
    search: window.location.search,
  };
}

function tabFromRoute(route: RouteState, isAdmin: boolean): NavTab {
  const { pathname, search } = route;
  const sub = new URLSearchParams(search).get('tab');

  if (pathname.startsWith('/directory')) return 'directory';
  if (pathname.startsWith('/servers') && sub === 'directory') return 'directory';
  if (pathname.startsWith('/skills')) return 'skills';
  if (pathname.startsWith('/tools')) return 'tools';
  if (pathname.startsWith('/activity')) return 'activity';
  if (pathname.startsWith('/approvals') || pathname.startsWith('/rules')) return 'approvals';
  if (pathname.startsWith('/connect')) return 'connect';
  if (pathname.startsWith('/settings')) return isAdmin ? 'settings' : 'connect';
  if (pathname.startsWith('/team')) {
    if (sub === 'approvals' || sub === 'rules') return 'approvals';
    if (isAdmin && (sub === 'providers' || sub === 'users' || sub === 'webhook')) {
      return 'settings';
    }
    return 'connect';
  }
  return 'servers';
}

function pageTitle(route: RouteState, signedIn: boolean, isAdmin: boolean): string {
  if (!signedIn) return 'Sign in · MCPs';
  if (route.pathname.startsWith('/consent')) {
    const client = new URLSearchParams(route.search).get('client_name');
    return client ? `Authorize ${client} · MCPs` : 'Authorize · MCPs';
  }
  const tab = tabFromRoute(route, isAdmin);
  switch (tab) {
    case 'directory':
      return 'Directory · MCPs';
    case 'skills':
      return 'Skills · MCPs';
    case 'tools':
      return 'Tools · MCPs';
    case 'activity':
      return 'Activity · MCPs';
    case 'approvals':
      return 'Approvals · MCPs';
    case 'connect':
      return 'Connect · MCPs';
    case 'settings':
      return 'Settings · MCPs';
    default:
      return 'Servers · MCPs';
  }
}

export function App() {
  const qc = useQueryClient();
  const { theme, toggleTheme } = useTheme();
  const [route, setRoute] = useState<RouteState>(readRoute);

  const navigate = useCallback((path: string, replace = false) => {
    const target = new URL(path, window.location.origin);
    if (replace) {
      window.history.replaceState({}, '', `${target.pathname}${target.search}`);
    } else {
      window.history.pushState({}, '', `${target.pathname}${target.search}`);
    }
    setRoute({ pathname: target.pathname, search: target.search });
  }, []);

  useEffect(() => {
    const onPopState = () => setRoute(readRoute());
    window.addEventListener('popstate', onPopState);
    return () => window.removeEventListener('popstate', onPopState);
  }, []);

  const meQuery = useQuery({
    queryKey: ['me'],
    queryFn: () => apiFetch<MeResponse>('/api/v1/me'),
    retry: false,
  });

  const serversQuery = useQuery({
    queryKey: ['servers'],
    enabled: Boolean(meQuery.data),
    queryFn: () => apiFetch<{ servers: ServerView[] }>('/api/v1/servers'),
  });

  const approvalsQuery = useQuery({
    queryKey: ['approvals'],
    enabled: Boolean(meQuery.data),
    queryFn: () => apiFetch<{ approvals: Approval[] }>('/api/v1/approvals'),
  });

  const isAdmin = meQuery.data?.user.role === 'admin';

  useEffect(() => {
    document.title = pageTitle(route, Boolean(meQuery.data), Boolean(isAdmin));
  }, [route, meQuery.data, isAdmin]);

  useEffect(() => {
    const params = new URLSearchParams(window.location.search);
    const connected = params.get('connected');
    const oauthErr = params.get('oauth_error');
    if (connected) {
      toast.success(`Connected ${connected}`);
      params.delete('connected');
      const qs = params.toString();
      navigate(`${window.location.pathname}${qs ? `?${qs}` : ''}`, true);
    }
    if (oauthErr) {
      toast.error(oauthErr);
      params.delete('oauth_error');
      const qs = params.toString();
      navigate(`${window.location.pathname}${qs ? `?${qs}` : ''}`, true);
    }
  }, [navigate]);

  useEffect(() => {
    if (!meQuery.data) return;
    const es = new EventSource('/api/v1/events');
    es.addEventListener('mcps', (ev) => {
      try {
        const parsed = JSON.parse((ev as MessageEvent).data) as { type: string };
        if (parsed.type === 'activity_logged') {
          void qc.invalidateQueries({ queryKey: ['activity'] });
        } else if (parsed.type === 'server_updated') {
          void qc.invalidateQueries({ queryKey: ['servers'] });
          void qc.invalidateQueries({ queryKey: ['tools'] });
        } else if (parsed.type === 'approval_requested' || parsed.type === 'approval_decided') {
          void qc.invalidateQueries({ queryKey: ['approvals'] });
          if (parsed.type === 'approval_requested') {
            toast.info('New approval request');
          }
        } else if (parsed.type === 'skills_synced') {
          void qc.invalidateQueries({ queryKey: ['skills'] });
        }
      } catch {
        return;
      }
    });
    return () => es.close();
  }, [meQuery.data, qc]);

  const toaster = (
    <Toaster
      theme={theme}
      position="bottom-right"
      toastOptions={{
        style: {
          background: 'var(--surface)',
          color: 'var(--fg)',
          border: '1px solid var(--border-strong)',
          boxShadow: 'var(--shadow-popover)',
        },
      }}
    />
  );

  if (meQuery.isLoading) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-[var(--bg)]">
        <McpsLogo size="sm" className="opacity-60" />
      </div>
    );
  }

  if (meQuery.isError || !meQuery.data) {
    const isAuthError =
      meQuery.error instanceof ApiHttpError &&
      (meQuery.error.status === 401 || meQuery.error.status === 403);

    return (
      <>
        <div className="flex min-h-screen items-center justify-center bg-[var(--bg)] px-4">
          <div className="w-full max-w-xs rounded-lg border border-[var(--border)] bg-[var(--surface)] p-6 space-y-5 text-center">
            <McpsLogo size="lg" />
            {isAuthError || !meQuery.isError ? (
              <>
                <p className="text-xs text-[var(--fg-muted)]">
                  Sign in to manage your MCP servers and skills.
                </p>
                <Button variant="primary" className="w-full" asChild>
                  <a href="/auth/oidc/login">Sign in with SSO</a>
                </Button>
              </>
            ) : (
              <>
                <p className="text-xs text-[var(--fg-muted)]">
                  Unable to reach the server. Check your connection and try again.
                </p>
                <Button
                  variant="outline"
                  className="w-full"
                  onClick={() => void meQuery.refetch()}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  Retry
                </Button>
              </>
            )}
          </div>
        </div>
        {toaster}
      </>
    );
  }

  if (route.pathname.startsWith('/consent')) {
    return (
      <>
        <ConsentPage me={meQuery.data} />
        {toaster}
      </>
    );
  }

  const tab = tabFromRoute(route, isAdmin);
  const serverCount = serversQuery.data?.servers.length ?? 0;
  const pendingApprovals = (approvalsQuery.data?.approvals ?? []).filter(
    (a) => a.status === 'pending',
  ).length;

  return (
    <>
      <Layout
        me={meQuery.data}
        activeTab={tab}
        onNavigate={(p) => navigate(p)}
        serverCount={serverCount}
        pendingApprovals={pendingApprovals}
        theme={theme}
        onToggleTheme={toggleTheme}
      >
        {tab === 'servers' && (
          <ServersPage me={meQuery.data} search={route.search} onNavigate={navigate} />
        )}
        {tab === 'directory' && (
          <Suspense
            fallback={
              <div className="space-y-4">
                <div className="h-8 w-40 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
                <div className="h-44 rounded-lg bg-[var(--surface-subtle)] animate-pulse" />
              </div>
            }
          >
            <DirectoryPage me={meQuery.data} search={route.search} onNavigate={navigate} />
          </Suspense>
        )}
        {tab === 'skills' && <SkillsPage me={meQuery.data} />}
        {tab === 'tools' && <ToolsPage me={meQuery.data} search={route.search} />}
        {tab === 'activity' && <ActivityPage />}
        {tab === 'approvals' && (
          <GovernancePage
            me={meQuery.data}
            pathname={route.pathname}
            search={route.search}
            onNavigate={navigate}
          />
        )}
        {tab === 'connect' && <ConnectPage me={meQuery.data} />}
        {tab === 'settings' && isAdmin && (
          <SettingsPage me={meQuery.data} search={route.search} onNavigate={navigate} />
        )}
      </Layout>
      {toaster}
    </>
  );
}
