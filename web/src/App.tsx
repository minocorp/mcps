import { useCallback, useEffect, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { RefreshCw } from 'lucide-react';
import { Toaster, toast } from 'sonner';
import { ApiHttpError, type Approval, type MeResponse, apiFetch } from '@/lib/api';
import { useTheme } from '@/lib/theme';
import { Button } from '@/components/ui/button';
import { McpsLogo } from '@/components/mcps/brand-mark';
import { Layout, type NavTab } from '@/components/mcps/layout';
import { ActivityPage } from '@/pages/activity';
import { ConsentPage } from '@/pages/consent';
import { ServersPage } from '@/pages/servers';
import { SkillsPage } from '@/pages/skills';
import { TeamPage } from '@/pages/team';
import { ToolsPage } from '@/pages/tools';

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

function tabFromPath(pathname: string): NavTab {
  if (pathname.startsWith('/skills')) return 'skills';
  if (pathname.startsWith('/tools')) return 'tools';
  if (pathname.startsWith('/activity')) return 'activity';
  if (pathname.startsWith('/team')) return 'team';
  return 'servers';
}

function pageTitle(route: RouteState, signedIn: boolean): string {
  if (!signedIn) return 'Sign in · MCPs';
  if (route.pathname.startsWith('/consent')) {
    const client = new URLSearchParams(route.search).get('client_name');
    return client ? `Authorize ${client} · MCPs` : 'Authorize · MCPs';
  }
  const tab = tabFromPath(route.pathname);
  if (tab === 'servers') {
    const sub = new URLSearchParams(route.search).get('tab');
    return sub === 'directory' ? 'Directory · MCPs' : 'Servers · MCPs';
  }
  if (tab === 'skills') return 'Skills · MCPs';
  if (tab === 'tools') return 'Tools · MCPs';
  if (tab === 'activity') return 'Activity · MCPs';
  return 'Team · MCPs';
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

  const approvalsQuery = useQuery({
    queryKey: ['approvals'],
    enabled: Boolean(meQuery.data),
    queryFn: () => apiFetch<{ approvals: Approval[] }>('/api/v1/approvals'),
  });

  useEffect(() => {
    document.title = pageTitle(route, Boolean(meQuery.data));
  }, [route, meQuery.data]);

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

  const tab = tabFromPath(route.pathname);
  const pendingApprovals = (approvalsQuery.data?.approvals ?? []).filter(
    (a) => a.status === 'pending',
  ).length;

  return (
    <>
      <Layout
        me={meQuery.data}
        activeTab={tab}
        onNavigate={(p) => navigate(p)}
        pendingApprovals={pendingApprovals}
        theme={theme}
        onToggleTheme={toggleTheme}
      >
        {tab === 'servers' && (
          <ServersPage me={meQuery.data} search={route.search} onNavigate={navigate} />
        )}
        {tab === 'skills' && <SkillsPage me={meQuery.data} />}
        {tab === 'tools' && <ToolsPage me={meQuery.data} search={route.search} />}
        {tab === 'activity' && <ActivityPage />}
        {tab === 'team' && (
          <TeamPage me={meQuery.data} search={route.search} onNavigate={navigate} />
        )}
      </Layout>
      {toaster}
    </>
  );
}
