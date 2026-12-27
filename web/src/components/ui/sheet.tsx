import * as React from 'react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import { X } from 'lucide-react';
import { cn } from '@/lib/cn';

export const Sheet = DialogPrimitive.Root;
export const SheetTrigger = DialogPrimitive.Trigger;
export const SheetClose = DialogPrimitive.Close;

export function SheetContent({
  className,
  title,
  subtitle,
  subtitleMono = false,
  side = 'right',
  footer,
  children,
}: {
  className?: string;
  title: string;
  subtitle?: string;
  subtitleMono?: boolean;
  side?: 'right' | 'left';
  footer?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <DialogPrimitive.Portal>
      <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-[var(--overlay)] backdrop-blur-[1px]" />
      <DialogPrimitive.Content
        style={{ boxShadow: 'var(--shadow-dialog)' }}
        className={cn(
          'fixed top-0 bottom-0 z-50 flex w-full sm:max-w-lg flex-col border-[var(--border-strong)] bg-[var(--surface)] focus:outline-none',
          side === 'right' ? 'right-0 border-l' : 'left-0 border-r sm:max-w-xs',
          className,
        )}
      >
        <div className="flex shrink-0 items-start justify-between gap-3 border-b border-[var(--border)] px-5 py-4">
          <div className="min-w-0">
            <DialogPrimitive.Title className="truncate text-[15px] leading-5 font-semibold tracking-[-0.01em] text-[var(--fg)]">
              {title}
            </DialogPrimitive.Title>
            {subtitle && (
              <DialogPrimitive.Description
                className={cn(
                  'mt-0.5 text-xs text-[var(--fg-muted)]',
                  subtitleMono ? 'truncate font-mono' : 'line-clamp-2',
                )}
              >
                {subtitle}
              </DialogPrimitive.Description>
            )}
          </div>
          <DialogPrimitive.Close
            aria-label="Close"
            className="rounded-md p-1 text-[var(--fg-muted)] transition-colors hover:bg-[var(--surface-hover)] hover:text-[var(--fg)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer"
          >
            <X className="h-4 w-4" />
          </DialogPrimitive.Close>
        </div>
        <div className="flex-1 overflow-y-auto px-5 py-4">{children}</div>
        {footer && (
          <div className="shrink-0 border-t border-[var(--border)] bg-[var(--surface)] px-5 py-3.5">
            {footer}
          </div>
        )}
      </DialogPrimitive.Content>
    </DialogPrimitive.Portal>
  );
}
