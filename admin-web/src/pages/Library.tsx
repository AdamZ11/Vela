// Zenetár és szkennelés: a figyelt mappák, a futó és az utolsó szkennelés.

import { useState } from 'react';

import { errorText } from '../api/client';
import { useFolders, useRemoveFolder, useScan, useStartScan } from '../api/queries';
import type { Folder, ScanStatus, ScanSummary } from '../api/types';
import { Icon } from '../components/Icon';
import { Collapse, Pending, SkelCard } from '../components/motion';
import { AddFolderDialog, ScanJustDone, ScanProgressCard, scanPercent } from '../components/scan';
import { useToast } from '../components/toast';
import { Alert, Button, Dialog, LoadError, PageHead, Tag, type Tone } from '../components/ui';
import { t } from '../i18n';
import { bytes, hm, num, when } from '../lib/format';
import { usePresence } from '../lib/motion';
import { Link } from '../lib/router';

function FolderState({ folder, scan }: { folder: Folder; scan?: ScanStatus }) {
  if (folder.scanning && scan?.running) {
    const pct = scanPercent(scan.running);
    return <Tag tone="warn">{pct === null ? t.library.scanning : t.library.scanningPct(pct)}</Tag>;
  }
  if (folder.lastScanError)
    return (
      <>
        <Tag tone="bad">{t.library.unavailable}</Tag>
        <div className="help e" style={{ marginTop: 6 }}>
          {folder.lastScanError}
        </div>
      </>
    );
  if (folder.problemCount > 0) return <Tag tone="warn">{t.library.unreadable(folder.problemCount)}</Tag>;
  if (!folder.lastScanAt) return <Tag tone="mute">{t.library.notYet}</Tag>;
  return <Tag tone="ok">{t.library.ok}</Tag>;
}

function FoldersCard({ folders, scan, onRemove }: { folders: Folder[]; scan?: ScanStatus; onRemove: (f: Folder) => void }) {
  const start = useStartScan();
  const toast = useToast();
  const running = !!scan?.running;
  const [rows, gone] = usePresence(folders, (f) => String(f.id));
  return (
    <div className="card tight">
      <div className="ch">
        <h2>{t.library.folders}</h2>
        <span className="r">{t.library.readOnly}</span>
      </div>
      {rows.length === 0 ? (
        <div className="empty">{t.library.noFolders}</div>
      ) : (
        <div className="tbl-wrap">
          <table className="tbl">
            <thead>
              <tr>
                <th>{t.library.cols.path}</th>
                <th className="num">{t.library.cols.albums}</th>
                <th className="num">{t.library.cols.tracks}</th>
                <th className="num">{t.library.cols.size}</th>
                <th>{t.library.cols.last}</th>
                <th>{t.library.cols.state}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {rows.map(({ key, item: f, state }) => {
                const failed = !!f.lastScanError;
                const empty = failed && f.trackCount === 0;
                return (
                  <Collapse as="tr" key={key} state={state} onGone={() => gone(key)}>
                    <td className="m path">{f.path}</td>
                    <td className={empty ? 'num m mt' : 'num m'}>{empty ? '–' : num(f.albumCount)}</td>
                    <td className={empty ? 'num m mt' : 'num m'}>{empty ? '–' : num(f.trackCount)}</td>
                    <td className={empty ? 'num m mt' : 'num m'}>{empty ? '–' : bytes(f.totalBytes)}</td>
                    <td className="m">{f.scanning ? when(new Date().toISOString()) : f.lastScanAt ? when(f.lastScanAt) : '–'}</td>
                    <td>
                      <FolderState folder={f} scan={scan} />
                    </td>
                    <td className="end">
                      {!f.scanning && (
                        <button
                          type="button"
                          className="lnk"
                          style={{ marginRight: 12 }}
                          disabled={running || start.isPending}
                          onClick={() => start.mutate(f.id, { onError: (e) => toast({ text: errorText(e), tone: 'error' }) })}
                        >
                          {failed ? t.library.retry : t.library.scanFolder}
                        </button>
                      )}
                      <button type="button" className="ib" title={t.library.remove} aria-label={`${t.library.remove}: ${f.path}`} onClick={() => onRemove(f)}>
                        <Icon name="trash" size={16} />
                      </button>
                    </td>
                  </Collapse>
                );
              })}
            </tbody>
          </table>
        </div>
      )}
    </div>
  );
}

const RESULT_TONE: Record<string, Tone> = { done: 'ok', stopped: 'mute', failed: 'bad' };

function LastScanCard({ last }: { last?: ScanSummary | null }) {
  return (
    <div className="card">
      <div className="ch">
        <h2>
          {t.library.lastScan}
          <ScanJustDone last={last} />
        </h2>
        {last && (
          <span className="r m">
            {when(last.startedAt)} → {hm(last.finishedAt)}
          </span>
        )}
      </div>
      {!last ? (
        <div className="help">{t.library.noScanYet}</div>
      ) : (
        <>
          <div className="row">
            <span className="t2">{t.library.seen}</span>
            <span className="r m">{num(last.filesSeen)}</span>
          </div>
          <div className="row">
            <span className="t2">{t.library.read}</span>
            <span className="r m">{num(last.filesRead)}</span>
          </div>
          <div className="row">
            <span className="t2">{t.library.failed}</span>
            <span className="r">
              <span className="m" style={last.filesFailed > 0 ? { color: 'var(--warn)', marginRight: 12 } : undefined}>
                {num(last.filesFailed)}
              </span>
              {last.filesFailed > 0 && (
                <Link to="/javitas/olvashatatlan" className="lnk">
                  {t.issues.title}
                </Link>
              )}
            </span>
          </div>
          <div className="row">
            <span className="t2">{t.library.result}</span>
            <span className="r">
              <Tag tone={RESULT_TONE[last.status] ?? 'mute'}>{t.library.results[last.status] ?? last.status}</Tag>
            </span>
          </div>
          {last.error && (
            <div style={{ marginTop: 8 }}>
              <Alert tone="e">{last.error}</Alert>
            </div>
          )}
        </>
      )}
    </div>
  );
}

function FormatsCard() {
  return (
    <div className="card">
      <div className="ch">
        <h2>{t.library.formats}</h2>
      </div>
      <div className="chips" style={{ gap: 8 }}>
        <Tag tone="hr">FLAC</Tag>
        <Tag tone="hr">MKA</Tag>
        <Tag tone="dsdq">DSF</Tag>
        <Tag tone="dsdq">DFF</Tag>
        <Tag tone="cdq">WAV</Tag>
        <Tag tone="cdq">AIFF</Tag>
        <Tag tone="cdq">M4A · ALAC</Tag>
      </div>
      <p className="help" style={{ fontSize: 13, margin: '14px 0 0', color: 'var(--t2)' }}>
        {t.library.formatsText1}
        <span className="m">folder.jpg</span> / <span className="m">cover.jpg</span>
        {t.library.formatsText2}
      </p>
    </div>
  );
}

function RemoveFolderDialog({ folder, onClose }: { folder: Folder; onClose: () => void }) {
  const remove = useRemoveFolder();
  const toast = useToast();
  return (
    <Dialog title={t.library.removeTitle(folder.path)} lead={t.library.removeLead(folder.albumCount)} width={500} onClose={onClose} busy={remove.isPending}>
      {remove.isError && <Alert tone="e">{errorText(remove.error)}</Alert>}
      <div className="ft">
        <button type="button" className="btn" onClick={onClose} disabled={remove.isPending} autoFocus>
          {t.common.cancel}
        </button>
        <Button
          className="btn dngp"
          busy={remove.isPending}
          busyText={t.library.removeBusy}
          onClick={() =>
            remove.mutate(folder.id, {
              onSuccess: () => {
                onClose();
                toast({ text: t.library.removed(folder.path) });
              },
            })
          }
        >
          {t.library.removeSubmit}
        </Button>
      </div>
    </Dialog>
  );
}

export function Library() {
  const folders = useFolders();
  const scan = useScan();
  const start = useStartScan();
  const toast = useToast();
  const [adding, setAdding] = useState(false);
  const [removing, setRemoving] = useState<Folder | null>(null);
  const running = scan.data?.running ?? null;
  const dailyAt = scan.data?.dailyAt;

  return (
    <>
      <PageHead
        title={t.library.title}
        sub={t.library.sub}
        actions={
          <>
            {scan.data && (
              <span className="pill" title={t.library.dailyHint}>
                <Icon name="clock" size={15} />
                {dailyAt ? t.library.daily(dailyAt) : t.library.dailyOff}
              </span>
            )}
            <Button
              icon="scan"
              disabled={!!running || folders.data?.length === 0}
              busy={start.isPending}
              onClick={() => start.mutate(undefined, { onError: (e) => toast({ text: errorText(e), tone: 'error' }) })}
            >
              {t.overview.startScan}
            </Button>
            <Button className="btn pri" icon="plus" onClick={() => setAdding(true)}>
              {t.overview.addFolder}
            </Button>
          </>
        }
      />
      {running && <ScanProgressCard progress={running} />}
      {folders.isError && <LoadError error={folders.error} onRetry={() => void folders.refetch()} />}
      {folders.isPending && (
        <Pending>
          <SkelCard rows={3} />
        </Pending>
      )}
      {folders.data && <FoldersCard folders={folders.data} scan={scan.data} onRemove={setRemoving} />}
      <div className="g2 wl">
        {scan.isError ? <LoadError error={scan.error} /> : <LastScanCard last={scan.data?.last} />}
        <FormatsCard />
      </div>
      {adding && <AddFolderDialog onClose={() => setAdding(false)} />}
      {removing && <RemoveFolderDialog folder={removing} onClose={() => setRemoving(null)} />}
    </>
  );
}
