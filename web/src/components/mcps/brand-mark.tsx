import { cn } from '@/lib/cn';

export function McpsMark({ className }: { className?: string }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 24 24"
      fill="currentColor"
      aria-hidden="true"
      className={cn('h-5 w-5 shrink-0', className)}
    >
      <path d="M3 3h3l6 6 6-6h3v18h-3V7l-6 6-6-6v14H3V3Z" />
      <rect x="10" y="17" width="4" height="4" />
    </svg>
  );
}

export function McpsLogo({
  size = 'sm',
  className,
}: {
  size?: 'sm' | 'lg';
  className?: string;
}) {
  if (size === 'lg') {
    return (
      <span className={cn('inline-flex flex-col items-center gap-2.5 select-none text-[var(--fg)]', className)}>
        <McpsMark className="h-8 w-8" />
        <span className="text-[18px] leading-none font-semibold tracking-[-0.03em]">
          MCP<span className="-ml-[0.02em] font-medium tracking-[-0.01em]">s</span>
        </span>
      </span>
    );
  }

  return (
    <span className={cn('inline-flex items-center gap-2 select-none text-[var(--fg)]', className)}>
      <McpsMark className="h-[18px] w-[18px]" />
      <span className="text-[15px] leading-none font-semibold tracking-[-0.03em]">
        MCP<span className="-ml-[0.02em] font-medium tracking-[-0.01em]">s</span>
      </span>
    </span>
  );
}
