import { useState } from 'react';
import { ShieldCheck } from 'lucide-react';
import { toast } from 'sonner';
import { type MeResponse, apiFetch } from '@/lib/api';
import { Button } from '@/components/ui/button';

export function ConsentPage({ me }: { me: MeResponse }) {
  const params = new URLSearchParams(window.location.search);
  const clientId = params.get('client_id') ?? '';
  const clientName = params.get('client_name') ?? 'MCP Client';
  const redirectUri = params.get('redirect_uri') ?? '';
  const codeChallenge = params.get('code_challenge') ?? '';
  const state = params.get('state');
  const [submitting, setSubmitting] = useState(false);

  const approve = async () => {
    setSubmitting(true);
    try {
      const res = await apiFetch<{ redirect_url: string }>('/auth/mcp/authorize', {
        method: 'POST',
        body: JSON.stringify({
          client_id: clientId,
          redirect_uri: redirectUri,
          code_challenge: codeChallenge,
          state,
        }),
      });
      window.location.href = res.redirect_url;
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Authorization failed');
      setSubmitting(false);
    }
  };

  return (
    <div className="flex min-h-screen items-center justify-center bg-[var(--bg)] px-4">
      <div className="w-full max-w-sm rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] p-5 space-y-4">
        <div className="flex items-center gap-2.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-md border border-[var(--border)] bg-[var(--bg)]">
            <ShieldCheck className="h-4 w-4" />
          </div>
          <div>
            <h1 className="text-sm font-semibold">Authorize {clientName}</h1>
            <p className="text-xs text-[var(--fg-muted)]">{me.user.email}</p>
          </div>
        </div>

        <p className="text-xs text-[var(--fg-muted)]">
          Allow <span className="font-medium text-[var(--fg)]">{clientName}</span> to access your
          connected MCP servers and skills via <span className="font-mono">/mcp</span>.
        </p>

        <div className="rounded-md border border-[var(--border)] bg-[var(--bg)] px-2.5 py-2 font-mono text-[11px] text-[var(--fg-muted)] truncate">
          {redirectUri}
        </div>

        <div className="flex gap-2">
          <Button
            variant="ghost"
            className="flex-1"
            onClick={() => {
              window.location.href = '/';
            }}
          >
            Cancel
          </Button>
          <Button
            variant="primary"
            className="flex-1"
            disabled={submitting || !clientId || !redirectUri}
            onClick={approve}
          >
            Allow
          </Button>
        </div>
      </div>
    </div>
  );
}
