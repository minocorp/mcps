import { useEffect, useState } from 'react';
import {
  Activity,
  BookOpen,
  Compass,
  Menu,
  Moon,
  Search,
  Server as ServerIcon,
  Sun,
  Users,
  Wrench,
} from 'lucide-react';
import { Command } from 'cmdk';
import type { MeResponse } from '@/lib/api';
import { cn } from '@/lib/cn';
import { Button } from '@/components/ui/button';
import { Sheet, SheetContent } from '@/components/ui/sheet';

export type NavTab = 'servers' | 'skills' | 'tools' | 'activity' | 'team';

const NAV_ITEMS: Array<{ id: NavTab; label: string; icon: typeof ServerIcon }> = [
  { id: 'servers', label: 'Servers', icon: ServerIcon },
  { id: 'skills', label: 'Skills', icon: BookOpen },
  { id: 'tools', label: 'Tools', icon: Wrench },
  { id: 'activity', label: 'Activity', icon: Activity },
  { id: 'team', label: 'Team', icon: Users },
];

export function Layout({
  me,
  activeTab,
  onSelectTab,
  onOpenDirectory,
  pendingApprovals,
  children,
}: {
  me: MeResponse;
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  onOpenDirectory: () => void;
  pendingApprovals: number;
  children: React.ReactNode;
}) {
  const [mobileOpen, setMobileOpen] = useState(false);
  const [cmdOpen, setCmdOpen] = useState(false);
  const [dark, setDark] = useState(true);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        setCmdOpen((v) => !v);
      }
      if (e.key === 'Escape') {
        setCmdOpen(false);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const toggleTheme = () => {
    const next = !dark;
    setDark(next);
    document.documentElement.classList.toggle('dark', next);
  };

  const navigate = (tab: NavTab) => {
    onSelectTab(tab);
    setMobileOpen(false);
    setCmdOpen(false);
  };

  const navList = (
    <nav className="flex flex-col gap-0.5 px-2 py-2">
      {NAV_ITEMS.map((item) => {
        const Icon = item.icon;
        const active = activeTab === item.id;
        return (
          <button
            key={item.id}
            type="button"
            onClick={() => navigate(item.id)}
            className={cn(
              'flex items-center justify-between rounded-md px-2.5 py-2 sm:py-1.5 text-[13px] font-medium transition-colors cursor-pointer text-left',
              active
                ? 'bg-[var(--surface-hover)] text-[var(--fg)]'
                : 'text-[var(--fg-muted)] hover:bg-[var(--surface-hover)] hover:text-[var(--fg)]',
            )}
          >
            <span className="inline-flex items-center gap-2">
              <Icon className="h-3.5 w-3.5" />
              {item.label}
            </span>
            {item.id === 'team' && pendingApprovals > 0 && (
              <span className="rounded-full bg-[var(--status-pending)]/15 px-1.5 py-0.5 font-mono text-[10px] text-[var(--status-pending)]">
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
      <aside className="hidden lg:flex lg:w-[220px] lg:shrink-0 lg:flex-col border-r border-[var(--border)] bg-[var(--surface)] sticky top-0 h-screen">
        <div className="flex h-12 items-center justify-between px-3.5 border-b border-[var(--border)]">
          <span className="font-mono text-sm font-semibold tracking-tight">mcps</span>
          <Button variant="ghost" size="icon" onClick={toggleTheme} aria-label="Toggle theme">
            {dark ? <Sun className="h-3.5 w-3.5" /> : <Moon className="h-3.5 w-3.5" />}
          </Button>
        </div>
        <div className="px-2 pt-2">
          <button
            type="button"
            onClick={() => setCmdOpen(true)}
            className="flex w-full items-center justify-between rounded-md border border-[var(--border)] bg-[var(--bg)] px-2.5 py-1.5 text-xs text-[var(--fg-muted)] hover:border-[var(--border-strong)] cursor-pointer"
          >
            <span className="inline-flex items-center gap-1.5">
              <Search className="h-3 w-3" />
              Jump to...
            </span>
            <kbd className="font-mono text-[10px]">⌘K</kbd>
          </button>
        </div>
        <div className="flex-1 overflow-y-auto">{navList}</div>
        <div className="border-t border-[var(--border)] px-3.5 py-2.5 text-xs">
          <div className="truncate font-medium text-[var(--fg)]">{me.user.email}</div>
          <div className="mt-0.5 flex items-center justify-between text-[var(--fg-muted)]">
            <span className="font-mono text-[11px]">{me.user.role}</span>
            <span className="font-mono text-[11px]">{me.auth_mode}</span>
          </div>
        </div>
      </aside>

      <header className="sticky top-0 z-30 flex h-13 items-center justify-between border-b border-[var(--border)] bg-[var(--surface)] px-3 lg:hidden">
        <div className="flex items-center gap-2">
          <Button variant="ghost" size="icon" onClick={() => setMobileOpen(true)} aria-label="Menu">
            <Menu className="h-4 w-4" />
          </Button>
          <span className="font-mono text-sm font-semibold">mcps</span>
        </div>
        <div className="flex items-center gap-1">
          <Button variant="ghost" size="icon" onClick={() => setCmdOpen(true)} aria-label="Search">
            <Search className="h-4 w-4" />
          </Button>
          <Button variant="ghost" size="icon" onClick={toggleTheme} aria-label="Toggle theme">
            {dark ? <Sun className="h-4 w-4" /> : <Moon className="h-4 w-4" />}
          </Button>
        </div>
      </header>

      <Sheet open={mobileOpen} onOpenChange={setMobileOpen}>
        <SheetContent side="left" title="mcps" subtitle={me.user.email}>
          <div className="-mx-2">{navList}</div>
        </SheetContent>
      </Sheet>

      <main className="flex-1 min-w-0">
        <div className="mx-auto w-full max-w-5xl px-4 py-5 sm:px-6 sm:py-6">{children}</div>
      </main>

      {cmdOpen && (
        <div
          className="fixed inset-0 z-50 flex items-start justify-center bg-black/50 pt-[18vh] px-4"
          onClick={() => setCmdOpen(false)}
        >
          <div
            className="w-full max-w-md overflow-hidden rounded-lg border border-[var(--border-strong)] bg-[var(--surface)] shadow-xl"
            onClick={(e) => e.stopPropagation()}
          >
            <Command>
              <Command.Input
                autoFocus
                placeholder="Go to page..."
                className="w-full border-b border-[var(--border)] bg-transparent px-3.5 py-2.5 text-sm text-[var(--fg)] placeholder:text-[var(--fg-muted)] focus:outline-none"
              />
              <Command.List className="max-h-64 overflow-y-auto p-1.5">
                <Command.Empty className="py-6 text-center text-xs text-[var(--fg-muted)]">
                  No results.
                </Command.Empty>
                {NAV_ITEMS.map((item) => (
                  <Command.Item
                    key={item.id}
                    onSelect={() => navigate(item.id)}
                    className="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-[13px] aria-selected:bg-[var(--surface-hover)]"
                  >
                    <item.icon className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                    {item.label}
                  </Command.Item>
                ))}
                <Command.Item
                  onSelect={() => {
                    onOpenDirectory();
                    setCmdOpen(false);
                  }}
                  className="flex cursor-pointer items-center gap-2 rounded-md px-2.5 py-2 text-[13px] aria-selected:bg-[var(--surface-hover)]"
                >
                  <Compass className="h-3.5 w-3.5 text-[var(--fg-muted)]" />
                  Browse MCP Directory
                </Command.Item>
              </Command.List>
            </Command>
          </div>
        </div>
      )}
    </div>
  );
}
