import { useState } from 'react';
import { Loader2 } from 'lucide-react';
import { toast } from 'sonner';
import { type MeResponse, apiFetch } from '@/lib/api';
import { Button } from '@/components/ui/button';
import { McpsMark } from '@/components/mcps/brand-mark';

function parseOrigin(raw: string): string | null {
  try {
    return new URL(raw).origin;
  } catch {
    return null;
  }
}

export function ConsentPage({ me }: { me: MeResponse }) {
  const params = new URLSearchParams(window.location.search);
  const clientId = params.get('client_id') ?? '';
  const clientName = params.get('client_name') ?? 'MCP Client';
  const redirectUri = params.get('redirect_uri') ?? '';
  const codeChallenge = params.get('code_challenge') ?? '';
  const state = params.get('state');
  const [submitting, setSubmitting] = useState(false);

  const missingParams = !clientId || !redirectUri;
  const origin = parseOrigin(redirectUri);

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
      <div className="w-full max-w-sm rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] p-6 space-y-5">
        <div className="flex items-center gap-3">
          <McpsMark className="h-7 w-7 text-[var(--fg)]" />
          <div className="min-w-0">
            <h1 className="truncate text-[15px] font-semibold tracking-[-0.01em] text-[var(--fg)]">
              Authorize {clientName}
            </h1>
            <p className="truncate text-xs text-[var(--fg-muted)]">{me.user.email}</p>
          </div>
        </div>

        {missingParams ? (
          <div className="rounded-md border border-[var(--status-error)]/30 bg-[var(--status-error)]/10 p-3 text-xs text-[var(--status-error)]">
            Invalid authorization request. Missing client or redirect parameters.
          </div>
        ) : (
          <>
            <p className="text-xs leading-relaxed text-[var(--fg-muted)]">
              Allow <span className="font-medium text-[var(--fg)]">{clientName}</span> to access
              your connected MCP servers and skills through{' '}
              <span className="font-mono text-[var(--fg)]">/mcp</span>.
            </p>

            <div className="space-y-1 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] px-3 py-2.5">
              <div className="text-[11px] text-[var(--fg-muted)]">Redirect target</div>
              {origin && (
                <div className="font-mono text-xs font-medium text-[var(--fg)] break-all">
                  {origin}
                </div>
              )}
              <div className="font-mono text-[11px] text-[var(--fg-muted)] break-all">
                {redirectUri}
              </div>
            </div>
          </>
        )}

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
            disabled={submitting || missingParams}
            onClick={() => void approve()}
          >
            {submitting && <Loader2 className="h-3.5 w-3.5 animate-spin" />}
            {submitting ? 'Authorizing...' : 'Allow'}
          </Button>
        </div>
      </div>
    </div>
  );
}
