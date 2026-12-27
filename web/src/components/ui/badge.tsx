import * as React from 'react';
import { type VariantProps, cva } from 'class-variance-authority';
import { cn } from '@/lib/cn';

const badgeVariants = cva(
  'inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium leading-4 whitespace-nowrap',
  {
    variants: {
      variant: {
        neutral: 'bg-[var(--surface-subtle)] text-[var(--fg-muted)]',
        ok: 'bg-[var(--status-ok)]/12 text-[var(--status-ok)]',
        warn: 'bg-[var(--status-warn)]/12 text-[var(--status-warn)]',
        danger: 'bg-[var(--status-error)]/12 text-[var(--status-error)]',
        pending: 'bg-[var(--status-pending)]/12 text-[var(--status-pending)]',
      },
    },
    defaultVariants: {
      variant: 'neutral',
    },
  },
);

export function Badge({
  variant,
  className,
  children,
}: {
  variant?: VariantProps<typeof badgeVariants>['variant'];
  className?: string;
  children: React.ReactNode;
}) {
  return <span className={cn(badgeVariants({ variant }), className)}>{children}</span>;
}
