import { useMemo, useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Check, Copy, Plus, RefreshCw, Search, Trash2, X } from 'lucide-react';
import { toast } from 'sonner';
import { type MeResponse, type SkillFile, type SkillSource, apiFetch } from '@/lib/api';
import { cn } from '@/lib/cn';
import { Button } from '@/components/ui/button';
import { ConfirmDialog } from '@/components/ui/confirm-dialog';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Sheet, SheetContent } from '@/components/ui/sheet';

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  return `${(kb / 1024).toFixed(1)} MB`;
}

export function SkillsPage({ me }: { me: MeResponse }) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';
  const [addOpen, setAddOpen] = useState(false);
  const [selectedFile, setSelectedFile] = useState<SkillFile | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<SkillSource | null>(null);
  const [syncingSlug, setSyncingSlug] = useState<string | null>(null);
  const [copiedContent, setCopiedContent] = useState(false);
  const [skillQuery, setSkillQuery] = useState('');

  const [slug, setSlug] = useState('');
  const [repoUrl, setRepoUrl] = useState('');
  const [branch, setBranch] = useState('main');
  const [authToken, setAuthToken] = useState('');

  const { data, isLoading } = useQuery({
    queryKey: ['skills'],
    queryFn: () => apiFetch<{ sources: SkillSource[]; files: SkillFile[] }>('/api/v1/skills'),
  });

  const addMutation = useMutation({
    mutationFn: () =>
      apiFetch('/api/v1/skills', {
        method: 'POST',
        body: JSON.stringify({
          slug: slug.trim(),
          repo_url: repoUrl.trim(),
          branch: branch.trim() || 'main',
          auth_token: authToken.trim() || null,
        }),
      }),
    onSuccess: () => {
      toast.success('Skill repository synced');
      setAddOpen(false);
      setSlug('');
      setRepoUrl('');
      setBranch('main');
      setAuthToken('');
      void qc.invalidateQueries({ queryKey: ['skills'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const syncMutation = useMutation({
    mutationFn: async (s: string) => {
      setSyncingSlug(s);
      return apiFetch<{ file_count: number }>(`/api/v1/skills/${s}/sync`, { method: 'POST' });
    },
    onSuccess: (r, s) => {
      toast.success(`Synced ${s} (${r.file_count} files)`);
      void qc.invalidateQueries({ queryKey: ['skills'] });
    },
    onError: (e: Error) => toast.error(e.message),
    onSettled: () => setSyncingSlug(null),
  });

  const deleteMutation = useMutation({
    mutationFn: (s: string) => apiFetch(`/api/v1/skills/${s}`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Skill repository removed');
      setDeleteTarget(null);
      void qc.invalidateQueries({ queryKey: ['skills'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const sources = data?.sources ?? [];
  const totalDocs = (data?.files ?? []).filter((f) => f.rel_path === 'SKILL.md').length;
  const skillDocs = useMemo(() => {
    const all = (data?.files ?? []).filter((f) => f.rel_path === 'SKILL.md');
    const q = skillQuery.trim().toLowerCase();
    if (!q) return all;
    return all.filter(
      (f) =>
        f.skill_name.toLowerCase().includes(q) ||
        f.source_slug.toLowerCase().includes(q) ||
        f.description.toLowerCase().includes(q),
    );
  }, [data?.files, skillQuery]);

  const copySkillContent = async (content: string) => {
    try {
      await navigator.clipboard.writeText(content);
      setCopiedContent(true);
      window.setTimeout(() => setCopiedContent(false), 1500);
    } catch {
      return;
    }
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h1 className="text-[18px] leading-6 font-semibold tracking-[-0.02em] text-[var(--fg)]">
            Skills
          </h1>
          <p className="mt-1 text-xs text-[var(--fg-muted)]">
            Sync Git repositories containing <code className="font-mono">SKILL.md</code> files and
            serve them to connected agents over SEP-2640.
          </p>
        </div>
        {isAdmin && (
          <Button variant="primary" onClick={() => setAddOpen(true)}>
            <Plus className="h-3.5 w-3.5" />
            Add repository
          </Button>
        )}
      </div>

      <div className="space-y-2">
        <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
          Repositories ({sources.length})
        </h2>
        <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
          {isLoading && (
            <div className="space-y-3 p-4">
              <div className="h-10 rounded-md bg-[var(--surface-subtle)] animate-pulse" />
            </div>
          )}
          {!isLoading && sources.length === 0 && (
            <div className="flex flex-col items-center gap-3 px-6 py-10 text-center">
              <p className="max-w-sm text-xs text-[var(--fg-muted)]">
                No skill repositories connected yet. Add any public or private Git repo with
                directories containing <code className="font-mono">SKILL.md</code>.
              </p>
              {isAdmin && (
                <Button variant="primary" size="sm" onClick={() => setAddOpen(true)}>
                  <Plus className="h-3.5 w-3.5" />
                  Add repository
                </Button>
              )}
            </div>
          )}
          {sources.map((src) => {
            const isSyncing = syncingSlug === src.slug;
            return (
              <div
                key={src.id}
                className="flex flex-col gap-2.5 px-4 py-3.5 sm:flex-row sm:items-center sm:justify-between transition-colors hover:bg-[var(--surface-hover)]/50"
              >
                <div className="min-w-0 space-y-1">
                  <div className="flex flex-wrap items-center gap-x-2 gap-y-0.5">
                    <span
                      className={cn(
                        'h-1.5 w-1.5 rounded-full shrink-0',
                        src.last_error ? 'bg-[var(--status-error)]' : 'bg-[var(--status-ok)]',
                      )}
                    />
                    <span className="text-[13px] font-medium text-[var(--fg)]">{src.slug}</span>
                    {src.last_commit && (
                      <span className="font-mono text-[11px] text-[var(--fg-subtle)]">
                        {src.last_commit.slice(0, 7)}
                      </span>
                    )}
                  </div>
                  <div className="truncate pl-3.5 font-mono text-[11px] text-[var(--fg-muted)]">
                    {src.repo_url} · {src.branch ?? 'main'}
                  </div>
                  {src.last_error && (
                    <div className="pl-3.5 text-xs text-[var(--status-error)]">
                      {src.last_error}
                    </div>
                  )}
                </div>
                {isAdmin && (
                  <div className="flex items-center gap-1.5 shrink-0">
                    <Button
                      variant="outline"
                      size="sm"
                      onClick={() => syncMutation.mutate(src.slug)}
                      disabled={isSyncing}
                    >
                      <RefreshCw className={`h-3 w-3 ${isSyncing ? 'animate-spin' : ''}`} />
                      {isSyncing ? 'Syncing' : 'Sync'}
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon"
                      onClick={() => setDeleteTarget(src)}
                      aria-label={`Remove ${src.slug}`}
                      title="Remove repository"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </Button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      </div>

      {totalDocs > 0 && (
        <div className="space-y-3">
          <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
            <h2 className="text-[11px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
              Published skills ({totalDocs})
            </h2>
            <div className="relative sm:w-64">
              <Search className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-[var(--fg-muted)]" />
              <Input
                value={skillQuery}
                onChange={(e) => setSkillQuery(e.target.value)}
                placeholder="Filter skills..."
                className="pl-8 pr-8"
              />
              {skillQuery && (
                <button
                  type="button"
                  onClick={() => setSkillQuery('')}
                  aria-label="Clear filter"
                  className="absolute right-2 top-1/2 -translate-y-1/2 rounded p-0.5 text-[var(--fg-muted)] hover:text-[var(--fg)] cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>

          {skillDocs.length === 0 ? (
            <div className="rounded-lg border border-[var(--border)] bg-[var(--surface)] p-6 text-center text-xs text-[var(--fg-muted)]">
              No skills match “{skillQuery.trim()}”.
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)]">
              {skillDocs.map((file, idx) => {
                const total = skillDocs.length;
                const isLastRowDesktop = idx >= total - (total % 2 === 0 ? 2 : 1);
                const isLastRowMobile = idx === total - 1;
                return (
                  <button
                    key={`${file.source_id}:${file.skill_name}`}
                    type="button"
                    onClick={() => {
                      setCopiedContent(false);
                      setSelectedFile(file);
                    }}
                    className={cn(
                      'flex flex-col gap-1 px-4 py-3.5 text-left transition-colors hover:bg-[var(--surface-hover)]/60 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-[var(--focus-ring)] cursor-pointer border-[var(--border)]',
                      !isLastRowMobile && 'border-b',
                      isLastRowDesktop && 'md:border-b-0',
                      idx % 2 === 0 && 'md:border-r',
                    )}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <span className="truncate font-mono text-[13px] font-medium text-[var(--fg)]">
                        {file.skill_name}
                      </span>
                      <span className="shrink-0 font-mono text-[11px] text-[var(--fg-subtle)]">
                        {file.source_slug} · {formatBytes(file.byte_size)}
                      </span>
                    </div>
                    {file.description && (
                      <p className="line-clamp-2 text-xs text-[var(--fg-muted)]">
                        {file.description}
                      </p>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}

      <Sheet open={selectedFile !== null} onOpenChange={(o) => !o && setSelectedFile(null)}>
        <SheetContent
          title={selectedFile?.skill_name ?? ''}
          subtitle={
            selectedFile
              ? `skill://${selectedFile.source_slug}/${selectedFile.skill_name}/SKILL.md`
              : undefined
          }
          subtitleMono
          footer={
            selectedFile && (
              <div className="flex items-center justify-between gap-2">
                <span className="truncate font-mono text-[11px] text-[var(--fg-subtle)]">
                  {formatBytes(selectedFile.byte_size)} · sha256:{selectedFile.sha256.slice(0, 12)}
                </span>
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => void copySkillContent(selectedFile.content)}
                >
                  {copiedContent ? (
                    <Check className="h-3.5 w-3.5 text-[var(--status-ok)]" />
                  ) : (
                    <Copy className="h-3.5 w-3.5" />
                  )}
                  {copiedContent ? 'Copied' : 'Copy SKILL.md'}
                </Button>
              </div>
            )
          }
        >
          {selectedFile && (
            <pre className="whitespace-pre-wrap rounded-md border border-[var(--border)] bg-[var(--surface-subtle)] p-3.5 font-mono text-xs leading-relaxed text-[var(--fg)] overflow-x-auto">
              {selectedFile.content}
            </pre>
          )}
        </SheetContent>
      </Sheet>

      <Dialog open={addOpen} onOpenChange={setAddOpen}>
        <DialogContent
          title="Add skill repository"
          description="Clones directories containing SKILL.md files."
        >
          <form
            className="space-y-3.5"
            onSubmit={(e) => {
              e.preventDefault();
              if (slug.trim() && repoUrl.trim() && !addMutation.isPending) {
                addMutation.mutate();
              }
            }}
          >
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Slug</span>
                <Input placeholder="acme" value={slug} onChange={(e) => setSlug(e.target.value)} />
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Branch</span>
                <Input value={branch} onChange={(e) => setBranch(e.target.value)} />
              </label>
            </div>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Repository URL</span>
              <Input
                placeholder="https://github.com/acme/skills.git"
                value={repoUrl}
                onChange={(e) => setRepoUrl(e.target.value)}
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Access token (optional, private repos)</span>
              <Input
                type="password"
                placeholder="ghp_..."
                value={authToken}
                onChange={(e) => setAuthToken(e.target.value)}
              />
            </label>
            <div className="flex justify-end gap-2 pt-2">
              <Button type="button" variant="ghost" onClick={() => setAddOpen(false)}>
                Cancel
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={!slug.trim() || !repoUrl.trim() || addMutation.isPending}
              >
                Add &amp; sync
              </Button>
            </div>
          </form>
        </DialogContent>
      </Dialog>

      <ConfirmDialog
        open={deleteTarget !== null}
        onOpenChange={(o) => !o && setDeleteTarget(null)}
        title={`Remove ${deleteTarget?.slug ?? ''}?`}
        description="Removes this skill repository and unpublishes its skills from connected agents."
        confirmLabel="Remove repository"
        pending={deleteMutation.isPending}
        onConfirm={() => {
          if (deleteTarget) deleteMutation.mutate(deleteTarget.slug);
        }}
      />
    </div>
  );
}
