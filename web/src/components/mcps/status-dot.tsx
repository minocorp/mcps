import type { ActivityStatus, ApprovalStatus, ConnectionStatus } from '@/lib/api';

const CONNECTION_MAP: Record<ConnectionStatus, { label: string; color: string }> = {
  connected: { label: 'Connected', color: 'var(--status-ok)' },
  needs_login: { label: 'Needs login', color: 'var(--status-warn)' },
  expiring: { label: 'Expiring', color: 'var(--status-warn)' },
  error: { label: 'Error', color: 'var(--status-error)' },
  disabled: { label: 'Disabled', color: 'var(--fg-muted)' },
};

const ACTIVITY_MAP: Record<ActivityStatus, { label: string; color: string }> = {
  ok: { label: 'ok', color: 'var(--status-ok)' },
  error: { label: 'error', color: 'var(--status-error)' },
  denied: { label: 'denied', color: 'var(--status-error)' },
  auth_required: { label: 'auth', color: 'var(--status-warn)' },
  pending_approval: { label: 'pending', color: 'var(--status-pending)' },
  timeout: { label: 'timeout', color: 'var(--status-warn)' },
};

const APPROVAL_MAP: Record<ApprovalStatus, { label: string; color: string }> = {
  pending: { label: 'Pending', color: 'var(--status-pending)' },
  approved: { label: 'Approved', color: 'var(--status-ok)' },
  denied: { label: 'Denied', color: 'var(--status-error)' },
  expired: { label: 'Expired', color: 'var(--fg-muted)' },
  consumed: { label: 'Used', color: 'var(--fg-muted)' },
};

export function ConnectionStatusDot({ status }: { status: ConnectionStatus }) {
  const info = CONNECTION_MAP[status];
  return (
    <span className="inline-flex items-center gap-1.5 text-xs text-[var(--fg-muted)]">
      <span className="h-1.5 w-1.5 rounded-full" style={{ backgroundColor: info.color }} />
      <span>{info.label}</span>
    </span>
  );
}

export function ActivityStatusDot({ status }: { status: ActivityStatus }) {
  const info = ACTIVITY_MAP[status];
  return (
    <span className="inline-flex items-center gap-1.5 font-mono text-xs" style={{ color: info.color }}>
      <span className="h-1.5 w-1.5 rounded-full" style={{ backgroundColor: info.color }} />
      {info.label}
    </span>
  );
}

export function ApprovalStatusDot({ status }: { status: ApprovalStatus }) {
  const info = APPROVAL_MAP[status];
  return (
    <span className="inline-flex items-center gap-1.5 text-xs" style={{ color: info.color }}>
      <span className="h-1.5 w-1.5 rounded-full" style={{ backgroundColor: info.color }} />
      {info.label}
    </span>
  );
}
