import { useState } from 'react';
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { Plus, RefreshCw, Trash2 } from 'lucide-react';
import { toast } from 'sonner';
import { type MeResponse, type SkillFile, type SkillSource, apiFetch } from '@/lib/api';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Dialog, DialogContent } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Sheet, SheetContent } from '@/components/ui/sheet';

export function SkillsPage({ me }: { me: MeResponse }) {
  const qc = useQueryClient();
  const isAdmin = me.user.role === 'admin';
  const [addOpen, setAddOpen] = useState(false);
  const [selectedFile, setSelectedFile] = useState<SkillFile | null>(null);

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
      setAuthToken('');
      void qc.invalidateQueries({ queryKey: ['skills'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const syncMutation = useMutation({
    mutationFn: (s: string) =>
      apiFetch<{ file_count: number }>(`/api/v1/skills/${s}/sync`, { method: 'POST' }),
    onSuccess: (r, s) => {
      toast.success(`Synced ${s} (${r.file_count} files)`);
      void qc.invalidateQueries({ queryKey: ['skills'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const deleteMutation = useMutation({
    mutationFn: (s: string) => apiFetch(`/api/v1/skills/${s}`, { method: 'DELETE' }),
    onSuccess: () => {
      toast.success('Skill source removed');
      void qc.invalidateQueries({ queryKey: ['skills'] });
    },
    onError: (e: Error) => toast.error(e.message),
  });

  const sources = data?.sources ?? [];
  const skillDocs = (data?.files ?? []).filter((f) => f.rel_path === 'SKILL.md');

  return (
    <div className="space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Skills</h1>
          <p className="text-xs text-[var(--fg-muted)]">
            Served over /mcp via SEP-2640 (io.modelcontextprotocol/skills) with sha256 manifests.
          </p>
        </div>
        {isAdmin && (
          <Button variant="primary" onClick={() => setAddOpen(true)}>
            <Plus className="h-3.5 w-3.5" />
            Add repository
          </Button>
        )}
      </div>

      <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
        {isLoading && <div className="p-6 text-xs text-[var(--fg-muted)]">Loading skills...</div>}
        {!isLoading && sources.length === 0 && (
          <div className="p-6 text-center text-xs text-[var(--fg-muted)]">
            No skill repositories registered yet.
          </div>
        )}
        {sources.map((src) => (
          <div
            key={src.id}
            className="flex flex-col gap-2 p-3.5 sm:flex-row sm:items-center sm:justify-between"
          >
            <div className="min-w-0 space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-medium">{src.slug}</span>
                {src.last_commit && <Badge className="font-mono">{src.last_commit}</Badge>}
              </div>
              <div className="truncate font-mono text-[11px] text-[var(--fg-muted)]">
                {src.repo_url} ({src.branch ?? 'main'})
              </div>
              {src.last_error && (
                <div className="text-xs text-[var(--status-error)]">{src.last_error}</div>
              )}
            </div>
            {isAdmin && (
              <div className="flex items-center gap-1.5">
                <Button
                  variant="outline"
                  size="sm"
                  onClick={() => syncMutation.mutate(src.slug)}
                  disabled={syncMutation.isPending}
                >
                  <RefreshCw className="h-3 w-3" />
                  Sync
                </Button>
                <Button
                  variant="ghost"
                  size="icon"
                  onClick={() => deleteMutation.mutate(src.slug)}
                  aria-label="Delete"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </Button>
              </div>
            )}
          </div>
        ))}
      </div>

      {skillDocs.length > 0 && (
        <div className="space-y-2">
          <h2 className="text-xs font-medium uppercase tracking-wide text-[var(--fg-muted)]">
            Published skills ({skillDocs.length})
          </h2>
          <div className="overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface)] divide-y divide-[var(--border)]">
            {skillDocs.map((file) => (
              <button
                key={`${file.source_id}:${file.skill_name}`}
                type="button"
                onClick={() => setSelectedFile(file)}
                className="flex w-full flex-col gap-1 p-3 text-left hover:bg-[var(--surface-hover)] transition-colors cursor-pointer sm:flex-row sm:items-center sm:justify-between"
              >
                <div className="min-w-0">
                  <div className="flex items-center gap-2">
                    <span className="font-mono text-[13px] font-medium">{file.skill_name}</span>
                    <Badge>{file.source_slug}</Badge>
                  </div>
                  <p className="truncate text-xs text-[var(--fg-muted)]">{file.description}</p>
                </div>
                <span className="shrink-0 font-mono text-[11px] text-[var(--fg-muted)]">
                  {file.sha256.slice(0, 12)} · {file.byte_size}B
                </span>
              </button>
            ))}
          </div>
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
        >
          {selectedFile && (
            <div className="space-y-3">
              <div className="font-mono text-[11px] text-[var(--fg-muted)]">
                sha256: {selectedFile.sha256}
              </div>
              <pre className="whitespace-pre-wrap rounded-md border border-[var(--border)] bg-[var(--bg)] p-3 font-mono text-xs overflow-x-auto">
                {selectedFile.content}
              </pre>
            </div>
          )}
        </SheetContent>
      </Sheet>

      <Dialog open={addOpen} onOpenChange={setAddOpen}>
        <DialogContent title="Add Git Skill Repository" description="Clones directories containing SKILL.md.">
          <div className="space-y-3">
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Slug</span>
                <Input placeholder="minocorp" value={slug} onChange={(e) => setSlug(e.target.value)} />
              </label>
              <label className="space-y-1 text-xs">
                <span className="text-[var(--fg-muted)]">Branch</span>
                <Input value={branch} onChange={(e) => setBranch(e.target.value)} />
              </label>
            </div>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Repository URL</span>
              <Input
                placeholder="https://github.com/minocorp/skills.git"
                value={repoUrl}
                onChange={(e) => setRepoUrl(e.target.value)}
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-[var(--fg-muted)]">Access token (optional, for private repos)</span>
              <Input
                type="password"
                placeholder="ghp_..."
                value={authToken}
                onChange={(e) => setAuthToken(e.target.value)}
              />
            </label>
            <div className="flex justify-end gap-2 pt-2">
              <Button variant="ghost" onClick={() => setAddOpen(false)}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={!slug.trim() || !repoUrl.trim() || addMutation.isPending}
                onClick={() => addMutation.mutate()}
              >
                Add &amp; sync
              </Button>
            </div>
          </div>
        </DialogContent>
      </Dialog>
    </div>
  );
}
