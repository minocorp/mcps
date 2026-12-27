import { useState } from 'react';
import { Check, Copy } from 'lucide-react';
import { Button } from '@/components/ui/button';
import { cn } from '@/lib/cn';

export function SnippetBox({
  label,
  value,
  compact = false,
  className,
}: {
  label?: string;
  value: string;
  compact?: boolean;
  className?: string;
}) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(value);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1500);
    } catch {
      return;
    }
  };

  return (
    <div className={cn('space-y-1.5', className)}>
      {label && <div className="text-xs text-[var(--fg-muted)]">{label}</div>}
      <div
        className={cn(
          'flex items-center justify-between gap-2 rounded-md border border-[var(--border)] bg-[var(--surface-subtle)]',
          compact ? 'px-2.5 py-1.5' : 'px-3 py-2',
        )}
      >
        <code className="no-scrollbar min-w-0 flex-1 overflow-x-auto whitespace-nowrap font-mono text-xs text-[var(--fg)]">
          {value}
        </code>
        <Button
          variant="ghost"
          size="icon"
          onClick={() => void handleCopy()}
          aria-label="Copy to clipboard"
          title="Copy"
        >
          {copied ? (
            <Check className="h-3.5 w-3.5 text-[var(--status-ok)]" />
          ) : (
            <Copy className="h-3.5 w-3.5" />
          )}
        </Button>
      </div>
    </div>
  );
}
