// A futó szkennelés kártyája és a mappa hozzáadása (az Áttekintésen és a Zenetár oldalon is).

import { useState, type FormEvent } from 'react';

import { errorText } from '../api/client';
import { useAddFolder, useStopScan } from '../api/queries';
import type { ScanProgress, ScanSummary } from '../api/types';
import { t } from '../i18n';
import { percent } from '../lib/format';
import { Bars } from './Logo';
import { Alert, Button, Dialog, Field } from './ui';
import { useToast } from './toast';

/** Hány százaléknál tart (a fájlok keresése közben még nem tudható). */
export function scanPercent(p: ScanProgress): number | null {
  if (p.phase === 'walking' || p.filesTotal === 0) return null;
  if (p.phase === 'cleaning') return 100;
  return percent(p.filesDone, p.filesTotal);
}

export function scanDetails(p: ScanProgress): string {
  const parts = [p.currentFolder ?? t.scan.allFolders];
  parts.push(p.phase === 'walking' ? t.scan.found(p.filesTotal) : t.scan.files(p.filesDone, p.filesTotal));
  parts.push(t.scan.phases[p.phase] ?? p.phase);
  if (p.filesFailed > 0) parts.push(t.scan.failed(p.filesFailed));
  return parts.join(' · ');
}

/** Pár másodpercig egy kirajzolódó pipa jelzi, hogy a szkennelés épp most ért véget. */
export function ScanJustDone({ last }: { last?: ScanSummary | null }) {
  if (!last || last.status !== 'done' || Date.now() - Date.parse(last.finishedAt) > 30_000) return null;
  return (
    <svg className="just-done" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M5 12.5l4.5 4.5L19 7.5" pathLength={1} />
    </svg>
  );
}

export function ScanProgressCard({ progress, first = false }: { progress: ScanProgress; first?: boolean }) {
  const stop = useStopScan();
  const toast = useToast();
  const pct = scanPercent(progress);
  return (
    <div className="card progress live" aria-live="polite">
      <div className="top">
        <Bars live />
        <div className="what">
          <b>{first ? t.scan.first : t.scan.running}</b>
          <div className="m mt ell">{scanDetails(progress)}</div>
        </div>
        {pct !== null && <div className="pct">{pct}%</div>}
        <Button
          icon="stop"
          busy={stop.isPending}
          busyText={t.scan.stopping}
          onClick={() => stop.mutate(undefined, { onError: (e) => toast({ text: errorText(e), tone: 'error' }) })}
        >
          {t.scan.stop}
        </Button>
      </div>
      <div className={pct === null ? 'bar wait' : 'bar'} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}>
        <i style={{ width: `${pct ?? 0}%` }} />
      </div>
    </div>
  );
}

export function AddFolderDialog({ onClose }: { onClose: () => void }) {
  const [path, setPath] = useState('');
  const add = useAddFolder();
  const submit = (e: FormEvent) => {
    e.preventDefault();
    if (!path.trim()) return;
    add.mutate(path.trim(), { onSuccess: onClose });
  };
  return (
    <Dialog title={t.library.addTitle} lead={t.library.addLead} onClose={onClose} busy={add.isPending}>
      <form onSubmit={submit} style={{ display: 'contents' }}>
        <Field label={t.library.addPath} error={add.isError ? errorText(add.error) : null}>
          <input
            className="in mono"
            value={path}
            onChange={(e) => {
              setPath(e.target.value);
              if (add.isError) add.reset();
            }}
            placeholder="/zene/…"
            spellCheck={false}
            autoCapitalize="none"
            autoFocus
          />
        </Field>
        <Alert>
          {t.library.addHint1}
          <span className="m">compose.yaml</span>
          {t.library.addHint2}
          <span className="m">/zene</span>
          {t.library.addHint3}
        </Alert>
        <div className="ft">
          <button type="button" className="btn" onClick={onClose} disabled={add.isPending}>
            {t.common.cancel}
          </button>
          <Button type="submit" className="btn pri" busy={add.isPending} busyText={t.library.addBusy} disabled={!path.trim()}>
            {t.library.addSubmit}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}
