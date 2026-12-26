import * as React from 'react';
import { cn } from '@/lib/cn';

export function Badge({
  className,
  children,
}: {
  className?: string;
  children: React.ReactNode;
}) {
  return (
    <span
      className={cn(
        'inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium border border-[var(--border)] bg-[var(--bg)] text-[var(--fg-muted)]',
        className,
      )}
    >
      {children}
    </span>
  );
}
