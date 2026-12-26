import { useEffect, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { Toaster, toast } from 'sonner';
import { type Approval, type MeResponse, apiFetch } from '@/lib/api';
import { Button } from '@/components/ui/button';
import { Layout, type NavTab } from '@/components/mcps/layout';
import { ActivityPage } from '@/pages/activity';
import { ConsentPage } from '@/pages/consent';
import { ServersPage } from '@/pages/servers';
import { SkillsPage } from '@/pages/skills';
import { TeamPage } from '@/pages/team';
import { ToolsPage } from '@/pages/tools';

function initialTab(): NavTab {
  const path = window.location.pathname;
  if (path.startsWith('/skills')) return 'skills';
  if (path.startsWith('/tools')) return 'tools';
  if (path.startsWith('/activity')) return 'activity';
  if (path.startsWith('/team')) return 'team';
  return 'servers';
}

export function App() {
  const qc = useQueryClient();
  const [tab, setTab] = useState<NavTab>(initialTab);
  const [directoryTrigger, setDirectoryTrigger] = useState(0);
  const isConsent = window.location.pathname.startsWith('/consent');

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
    const params = new URLSearchParams(window.location.search);
    const connected = params.get('connected');
    const oauthErr = params.get('oauth_error');
    if (connected) {
      toast.success(`Connected ${connected}`);
      window.history.replaceState({}, '', window.location.pathname);
    }
    if (oauthErr) {
      toast.error(oauthErr);
      window.history.replaceState({}, '', window.location.pathname);
    }
  }, []);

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

  const selectTab = (next: NavTab) => {
    setTab(next);
    window.history.pushState({}, '', `/${next}`);
  };

  const openDirectory = () => {
    setTab('servers');
    setDirectoryTrigger((n) => n + 1);
    window.history.pushState({}, '', '/servers?tab=directory');
  };

  if (meQuery.isLoading) {
    return (
      <div className="flex min-h-screen items-center justify-center text-xs text-[var(--fg-muted)]">
        Loading...
      </div>
    );
  }

  if (meQuery.isError || !meQuery.data) {
    return (
      <div className="flex min-h-screen items-center justify-center px-4">
        <div className="w-full max-w-sm rounded-lg border border-[var(--border)] bg-[var(--surface)] p-5 space-y-3 text-center">
          <div className="font-mono text-sm font-semibold">mcps</div>
          <p className="text-xs text-[var(--fg-muted)]">Sign in to manage your MCP hub.</p>
          <Button variant="primary" className="w-full" asChild>
            <a href="/auth/oidc/login">Sign in with SSO</a>
          </Button>
        </div>
      </div>
    );
  }

  if (isConsent) {
    return (
      <>
        <ConsentPage me={meQuery.data} />
        <Toaster position="bottom-right" />
      </>
    );
  }

  const pendingApprovals = (approvalsQuery.data?.approvals ?? []).filter(
    (a) => a.status === 'pending',
  ).length;

  return (
    <>
      <Layout
        me={meQuery.data}
        activeTab={tab}
        onSelectTab={selectTab}
        onOpenDirectory={openDirectory}
        pendingApprovals={pendingApprovals}
      >
        {tab === 'servers' && <ServersPage me={meQuery.data} directoryTrigger={directoryTrigger} />}
        {tab === 'skills' && <SkillsPage me={meQuery.data} />}
        {tab === 'tools' && <ToolsPage me={meQuery.data} />}
        {tab === 'activity' && <ActivityPage />}
        {tab === 'team' && <TeamPage me={meQuery.data} />}
      </Layout>
      <Toaster position="bottom-right" />
    </>
  );
}
