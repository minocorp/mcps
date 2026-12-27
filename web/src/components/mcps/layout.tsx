import { useEffect, useState } from 'react';
import * as DialogPrimitive from '@radix-ui/react-dialog';
import {
  Activity,
  BookOpen,
  Compass,
  Copy,
  KeyRound,
  Menu,
  Moon,
  Search,
  Server as ServerIcon,
  ShieldCheck,
  Sun,
  Users,
  Wrench,
} from 'lucide-react';
import { Command } from 'cmdk';
import { toast } from 'sonner';
import type { MeResponse } from '@/lib/api';
import { cn } from '@/lib/cn';
import type { ThemeMode } from '@/lib/theme';
import { Button } from '@/components/ui/button';
import { Sheet, SheetContent } from '@/components/ui/sheet';
import { McpsLogo } from '@/components/mcps/brand-mark';

export type NavTab = 'servers' | 'skills' | 'tools' | 'activity' | 'team';

const NAV_ITEMS: Array<{ id: NavTab; label: string; icon: typeof ServerIcon }> = [
  { id: 'servers', label: 'Servers', icon: ServerIcon },
  { id: 'skills', label: 'Skills', icon: BookOpen },
  { id: 'tools', label: 'Tools', icon: Wrench },
  { id: 'activity', label: 'Activity', icon: Activity },
  { id: 'team', label: 'Team', icon: Users },
];

function isMacPlatform(): boolean {
  if (typeof navigator === 'undefined') return true;
  return /mac|iphone|ipad/i.test(navigator.platform || navigator.userAgent);
}

export function Layout({
  me,
  activeTab,
  onNavigate,
  pendingApprovals,
  theme,
  onToggleTheme,
  children,
}: {
  me: MeResponse;
  activeTab: NavTab;
  onNavigate: (path: string) => void;
  pendingApprovals: number;
  theme: ThemeMode;
  onToggleTheme: () => void;
  children: React.ReactNode;
}) {
  const [mobileOpen, setMobileOpen] = useState(false);
  const [cmdOpen, setCmdOpen] = useState(false);
  const shortcutLabel = isMacPlatform() ? '⌘K' : 'Ctrl K';
  const activeLabel = NAV_ITEMS.find((i) => i.id === activeTab)?.label ?? 'Servers';

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCmdOpen((v) => !v);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const go = (path: string) => {
    onNavigate(path);
    setMobileOpen(false);
    setCmdOpen(false);
  };

  const copyMcpUrl = async () => {
    try {
      await navigator.clipboard.writeText(me.mcp_url);
      toast.success('Copied MCP endpoint');
    } catch {
      toast.error('Failed to copy');
    }
    setCmdOpen(false);
  };

  const navList = (
    <nav aria-label="Primary" className="flex flex-col gap-0.5 px-2.5 py-2">
      {NAV_ITEMS.map((item) => {
        const Icon = item.icon;
        const active = activeTab === item.id;
        const targetPath =
          item.id === 'team' && pendingApprovals > 0 ? '/team?tab=approvals' : `/${item.id}`;
        return (
          <button
            key={item.id}
            type="button"
            onClick={() => go(targetPath)}
            aria-current={active ? 'page' : undefined}
            className={cn(
              'flex items-center justify-between rounded-md px-2.5 py-2 sm:py-1.5 text-[13px] font-medium transition-colors focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer text-left',
              active
                ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
                : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)]/70 hover:text-[var(--fg)]',
            )}
          >
            <span className="inline-flex items-center gap-2.5">
              <Icon className="h-3.5 w-3.5 shrink-0" />
              {item.label}
            </span>
            {item.id === 'team' && pendingApprovals > 0 && (
              <span className="rounded-full bg-[var(--status-pending)]/14 px-1.5 py-0.5 font-mono text-[10px] leading-none text-[var(--status-pending)]">
                {pendingApprovals}
              </span>
            )}
          </button>
        );
      })}
    </nav>
  );

  return (
    <div className="min-h-screen bg-[var(--bg)] text-[var(--fg)] flex flex-col lg:flex-row">
      <aside className="hidden lg:flex lg:w-[224px] lg:shrink-0 lg:flex-col border-r border-[var(--border)] bg-[var(--surface)] sticky top-0 h-screen">
        <div className="flex h-12 items-center justify-between px-4 border-b border-[var(--border)]">
          <button
            type="button"
            onClick={() => go('/servers')}
            className="rounded-md focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer"
            aria-label="MCPs home"
          >
            <McpsLogo size="sm" />
          </button>
          <Button
            variant="ghost"
            size="icon"
            onClick={onToggleTheme}
            aria-label={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}
            title={theme === 'dark' ? 'Light mode' : 'Dark mode'}
          >
            {theme === 'dark' ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
          </Button>
        </div>

        <div className="px-2.5 pt-2.5 pb-1">
          <button
            type="button"
            onClick={() => setCmdOpen(true)}
            className="flex h-8 w-full items-center justify-between rounded-md border border-[var(--border)] bg-[var(--bg)] px-2.5 text-xs text-[var(--fg-muted)] transition-colors hover:border-[var(--border-strong)] hover:text-[var(--fg)] focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--focus-ring)] cursor-pointer"
          >
            <span className="inline-flex items-center gap-2">
              <Search className="h-3.5 w-3.5" />
              Search...
            </span>
            <kbd className="font-mono text-[10px] text-[var(--fg-subtle)]">{shortcutLabel}</kbd>
          </button>
        </div>

        <div className="flex-1 overflow-y-auto">{navList}</div>

        <div className="border-t border-[var(--border)] px-4 py-3 text-xs">
          <div className="truncate font-medium text-[var(--fg)]">{me.user.email}</div>
          <div className="mt-0.5 text-[11px] capitalize text-[var(--fg-muted)]">{me.user.role}</div>
        </div>
      </aside>

      <header className="sticky top-0 z-30 flex h-12 items-center justify-between border-b border-[var(--border)] bg-[var(--surface)]/90 backdrop-blur-md px-3 lg:hidden">
        <div className="flex items-center gap-2.5">
          <Button variant="ghost" size="icon" onClick={() => setMobileOpen(true)} aria-label="Menu">
            <Menu className="h-4 w-4" />
          </Button>
          <McpsLogo size="sm" />
          <span className="text-[var(--fg-subtle)]">/</span>
          <span className="text-[13px] font-medium text-[var(--fg-muted)]">{activeLabel}</span>
        </div>
        <div className="flex items-center gap-1">
          <Button variant="ghost" size="icon" onClick={() => setCmdOpen(true)} aria-label="Search">
            <Search className="h-4 w-4" />
          </Button>
          <Button
            variant="ghost"
            size="icon"
            onClick={onToggleTheme}
            aria-label={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}
          >
            {theme === 'dark' ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </Button>
        </div>
      </header>

      <Sheet open={mobileOpen} onOpenChange={setMobileOpen}>
        <SheetContent side="left" title="MCPs" subtitle={`${me.user.email} · ${me.user.role}`}>
          <div className="-mx-2.5">{navList}</div>
        </SheetContent>
      </Sheet>

      <main className="flex-1 min-w-0">
        <div className="mx-auto w-full max-w-5xl px-4 py-6 sm:px-8 sm:py-8">{children}</div>
      </main>

      <DialogPrimitive.Root open={cmdOpen} onOpenChange={setCmdOpen}>
        <DialogPrimitive.Portal>
          <DialogPrimitive.Overlay className="fixed inset-0 z-50 bg-[var(--overlay)] backdrop-blur-[1px]" />
          <DialogPrimitive.Content
            style={{ boxShadow: 'var(--shadow-dialog)' }}
            aria-label="Command menu"
            className="fixed left-1/2 top-[18vh] z-50 w-[calc(100vw-2rem)] max-w-md -translate-x-1/2 overflow-hidden rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] focus:outline-none"
          >
            <DialogPrimitive.Title className="sr-only">Command menu</DialogPrimitive.Title>
            <Command>
              <Command.Input
                autoFocus
                placeholder="Jump to page or action..."
                className="w-full border-b border-[var(--border)] bg-transparent px-3.5 py-2.5 text-[13px] text-[var(--fg)] placeholder:text-[var(--fg-subtle)] focus:outline-none"
              />
              <Command.List className="max-h-72 overflow-y-auto p-1.5">
                <Command.Empty className="py-6 text-center text-xs text-[var(--fg-muted)]">
                  No results.
                </Command.Empty>
                <Command.Group
                  heading="Navigation"
                  className="[&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1.5 [&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-[var(--fg-subtle)]"
                >
                  {NAV_ITEMS.map((item) => (
                    <Command.Item
                      key={item.id}
                      onSelect={() => go(`/${item.id}`)}
                      className="flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--fg)] aria-selected:bg-[var(--surface-hover)]"
                    >
                      <item.icon className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                      {item.label}
                    </Command.Item>
                  ))}
                  <Command.Item
                    onSelect={() => go('/servers?tab=directory')}
                    className="flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--fg)] aria-selected:bg-[var(--surface-hover)]"
                  >
                    <Compass className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                    Browse Directory
                  </Command.Item>
                  <Command.Item
                    onSelect={() => go('/team?tab=approvals')}
                    className="flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--fg)] aria-selected:bg-[var(--surface-hover)]"
                  >
                    <ShieldCheck className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                    Approvals
                  </Command.Item>
                  <Command.Item
                    onSelect={() => go('/team?tab=connect')}
                    className="flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--fg)] aria-selected:bg-[var(--surface-hover)]"
                  >
                    <KeyRound className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                    API Keys &amp; Agents
                  </Command.Item>
                </Command.Group>
                <Command.Group
                  heading="Actions"
                  className="mt-1 [&_[cmdk-group-heading]]:px-2.5 [&_[cmdk-group-heading]]:py-1.5 [&_[cmdk-group-heading]]:text-[11px] [&_[cmdk-group-heading]]:font-medium [&_[cmdk-group-heading]]:text-[var(--fg-subtle)]"
                >
                  <Command.Item
                    onSelect={() => void copyMcpUrl()}
                    className="flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--fg)] aria-selected:bg-[var(--surface-hover)]"
                  >
                    <Copy className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                    Copy MCP endpoint URL
                  </Command.Item>
                  <Command.Item
                    onSelect={() => {
                      onToggleTheme();
                      setCmdOpen(false);
                    }}
                    className="flex cursor-pointer items-center gap-2.5 rounded-md px-2.5 py-2 text-[13px] text-[var(--fg)] aria-selected:bg-[var(--surface-hover)]"
                  >
                    {theme === 'dark' ? (
                      <Sun className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                    ) : (
                      <Moon className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                    )}
                    Switch to {theme === 'dark' ? 'light' : 'dark'} mode
                  </Command.Item>
                </Command.Group>
              </Command.List>
            </Command>
          </DialogPrimitive.Content>
        </DialogPrimitive.Portal>
      </DialogPrimitive.Root>
    </div>
  );
}
