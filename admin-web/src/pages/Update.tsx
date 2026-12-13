// Frissítés: a futó és a legújabb szerververzió, a kiadási jegyzet, és egy gombnyomásos frissítés
// (a szerver maga, vagy Dockerben a frissítő segédtároló). Indítás után a /api/health verzióját
// figyeli, és amikor a szerver az új verzióval válaszol, újratölti az oldalt (a webes felület is
// változhatott).

import { useEffect, useRef, useState } from 'react';

import { api, errorText } from '../api/client';
import { useCheckUpdate, useStartUpdate, useUpdate } from '../api/queries';
import type { Health, UpdateInfo } from '../api/types';
import { Icon } from '../components/Icon';
import { Pending, SkelRows } from '../components/motion';
import { useErrorToast, useToast } from '../components/toast';
import { Alert, Button, Dialog, LoadError, PageHead } from '../components/ui';
import { t } from '../i18n';
import { copyText } from '../lib/clipboard';
import { date, when } from '../lib/format';
import { Markdown } from '../lib/markdown';

const WAIT_LIMIT = 5 * 60_000;

type Wait = { version: string; since: number; failed?: string };

/** A szerver újraindulásának figyelése: kész, ha a /api/health az új verziót adja. */
function useWaitForVersion(wait: Wait | null, onDone: () => void, onTimeout: () => void) {
  const done = useRef(onDone);
  const timeout = useRef(onTimeout);
  done.current = onDone;
  timeout.current = onTimeout;
  useEffect(() => {
    if (!wait || wait.failed) return;
    let stop = false;
    let id: ReturnType<typeof setTimeout>;
    const tick = async () => {
      try {
        const h = await api<Health>('GET', '/api/health', undefined, { allow401: true });
        if (!stop && h.version === wait.version) return done.current();
      } catch {
        // Újraindulás közben nem válaszol: tovább várunk.
      }
      if (stop) return;
      if (Date.now() - wait.since > WAIT_LIMIT) return timeout.current();
      id = setTimeout(() => void tick(), 2_000);
    };
    id = setTimeout(() => void tick(), 2_000);
    return () => {
      stop = true;
      clearTimeout(id);
    };
  }, [wait]);
}

function CopyCommand({ command }: { command: string }) {
  const [copied, setCopied] = useState<boolean | null>(null);
  return (
    <>
      <div className="code secret" style={{ fontSize: 13 }}>
        <span style={{ userSelect: 'all' }}>{command}</span>
        <button type="button" className="btn sm" onClick={() => void copyText(command).then(setCopied)}>
          <Icon name={copied ? 'check' : 'copy'} size={14} />
          {copied ? t.common.copied : t.common.copy}
        </button>
      </div>
      {copied === false && <span className="help e">{t.common.copyFailed}</span>}
    </>
  );
}

function Progress({ info, wait }: { info?: UpdateInfo; wait: Wait | null }) {
  const phase = info?.status.phase;
  const busy = phase === 'downloading' || phase === 'verifying' || phase === 'installing' || phase === 'restarting';
  if (!busy && !wait) return null;
  const label = busy && phase !== 'restarting' ? t.update.phases[phase] : t.update.waiting(wait?.version ?? info?.latest ?? '');
  const percent = phase === 'downloading' ? (info?.status.percent ?? 0) : null;
  return (
    <div className="progress" style={{ marginTop: 14 }} aria-live="polite">
      <div className="what">
        <b>{label}</b>
        {info?.status.message && <span className="mt">{info.status.message}</span>}
      </div>
      <div className="bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent ?? undefined}>
        <i style={{ width: percent === null ? '100%' : `${percent}%`, opacity: percent === null ? 0.5 : 1 }} />
      </div>
      {(phase === 'restarting' || wait) && <span className="m mt">{t.update.waitingHelp}</span>}
    </div>
  );
}

function VersionCard({ info, wait, onStart }: { info: UpdateInfo; wait: Wait | null; onStart: () => void }) {
  const phase = info.status.phase;
  const busy = !!wait || ['downloading', 'verifying', 'installing', 'restarting'].includes(phase);
  const canInstall = info.updateAvailable && (info.mode === 'binary' || info.mode === 'docker');
  return (
    <div className="card" style={{ padding: '20px 20px 16px' }}>
      <div className="ch">
        <h2>{info.updateAvailable && info.latest ? t.update.available(info.latest) : t.update.title}</h2>
      </div>
      <div className="row">
        <div className="grow">{t.update.current}</div>
        <span className="r">
          <b>v{info.current}</b>
        </span>
      </div>
      <div className="row">
        <div className="grow">{t.update.latest}</div>
        <span className="r">
          {info.latest ? (
            <>
              <b>v{info.latest}</b>
              {info.publishedAt && <span className="mt"> · {date(info.publishedAt)}</span>}
            </>
          ) : (
            <span className="mt">{t.update.unknown}</span>
          )}
        </span>
      </div>
      <div className="row">
        <div className="grow">{t.update.mode}</div>
        <span className="r mt">{t.update.modes[info.mode]}</span>
      </div>
      {info.checkedAt && (
        <p className="m mt" style={{ margin: '8px 0 0' }}>
          {t.update.checkedAt(when(info.checkedAt))}
        </p>
      )}
      {info.checkError && (
        <Alert tone="w" small>
          {t.update.checkFailed} {info.checkError}
        </Alert>
      )}
      {info.modeNote && info.mode !== 'docker-manual' && (
        <Alert tone={info.mode === 'binary' ? 'i' : 'w'} small>
          {info.modeNote}
        </Alert>
      )}
      {phase === 'error' && info.status.message && !wait && (
        <Alert tone="e" small>
          {t.update.phases.error} {info.status.message}
        </Alert>
      )}
      {wait?.failed && (
        <Alert tone="e" small>
          {wait.failed}
        </Alert>
      )}
      {!info.updateAvailable && info.latest && !info.checkError && (
        <Alert tone="s" small>
          {t.update.upToDate}
        </Alert>
      )}
      <Progress info={info} wait={wait} />
      {canInstall && info.latest && (
        <div style={{ marginTop: 16 }}>
          <Button className="btn pri" icon="download" busy={busy} busyText={t.update.phases.installing} onClick={onStart}>
            {t.update.install(info.latest)}
          </Button>
        </div>
      )}
      {info.mode === 'docker' && (
        <p className="m mt" style={{ margin: '12px 0 0', whiteSpace: 'normal' }}>
          {t.update.pinNote}
        </p>
      )}
    </div>
  );
}

function ManualCard({ info }: { info: UpdateInfo }) {
  return (
    <div className="card" style={{ padding: '20px 20px 16px' }}>
      <div className="ch">
        <h2>{t.update.manualTitle}</h2>
      </div>
      <p className="mt" style={{ margin: '0 0 8px', fontSize: 13 }}>
        {t.update.manualText}
      </p>
      <CopyCommand command={info.command ?? 'docker compose pull server && docker compose up -d'} />
      <p className="mt" style={{ margin: '12px 0 0', fontSize: 13 }}>
        {t.update.pinNote}
      </p>
      <h3 style={{ margin: '18px 0 6px', fontSize: 14 }}>{t.update.helperTitle}</h3>
      <p className="mt" style={{ margin: 0, fontSize: 13 }}>
        {t.update.helperText}
      </p>
    </div>
  );
}

function NotesCard({ info }: { info: UpdateInfo }) {
  if (!info.latest) return null;
  return (
    <div className="card" style={{ padding: '20px 20px 16px' }}>
      <div className="ch">
        <h2>
          {t.update.notes} · v{info.latest}
        </h2>
        {info.releaseUrl && (
          <a className="lnk" href={info.releaseUrl} target="_blank" rel="noopener noreferrer">
            {t.update.onGithub}
          </a>
        )}
      </div>
      {info.notes?.trim() ? <Markdown text={info.notes} /> : <p className="mt">{t.update.noNotes}</p>}
    </div>
  );
}

export function Update() {
  const [wait, setWait] = useState<Wait | null>(null);
  const update = useUpdate(!!wait && !wait.failed);
  const check = useCheckUpdate();
  const start = useStartUpdate();
  const toast = useToast();
  const errorToast = useErrorToast();
  const [confirm, setConfirm] = useState(false);
  const info = update.data;

  // A szerver jelezte a hibát (pl. nem egyezett az ellenőrzőösszeg), vagy a segédtároló
  // visszaállította a régi szervert: nincs mire várni.
  useEffect(() => {
    if (!wait || wait.failed || !info) return;
    if (info.status.phase === 'error') setWait(null);
    const h = info.helper;
    if (h?.state === 'hiba' && h.at && new Date(h.at).getTime() >= wait.since - 5_000) {
      setWait({ ...wait, failed: `${t.update.helperFailed} ${h.message ?? ''}` });
    }
  }, [info, wait]);

  useWaitForVersion(
    wait,
    () => {
      toast({ text: t.update.done(wait?.version ?? ''), tone: 'ok' });
      setTimeout(() => window.location.reload(), 1_500);
    },
    () => setWait((w) => (w ? { ...w, failed: t.update.timeout } : w)),
  );

  const run = () => {
    const version = info?.latest;
    if (!version) return;
    start.mutate(undefined, {
      onSuccess: () => {
        setConfirm(false);
        setWait({ version, since: Date.now() });
      },
      onError: (e) => {
        setConfirm(false);
        errorToast.show(errorText(e));
      },
    });
  };

  return (
    <>
      <PageHead
        title={t.update.title}
        sub={t.update.sub}
        actions={
          info && info.mode !== 'disabled' ? (
            <Button
              icon="scan"
              busy={check.isPending}
              busyText={t.update.checking}
              disabled={!!wait && !wait.failed}
              onClick={() => check.mutate(undefined, { onError: (e) => errorToast.show(errorText(e)) })}
            >
              {t.update.checkNow}
            </Button>
          ) : undefined
        }
      />
      {update.isError && !info && !wait && <LoadError error={update.error} onRetry={() => void update.refetch()} />}
      {update.isPending && (
        <Pending>
          <SkelRows rows={3} />
        </Pending>
      )}
      {info && (
        <div className="g2" style={{ alignItems: 'start' }}>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            <VersionCard info={info} wait={wait} onStart={() => setConfirm(true)} />
            {info.mode === 'docker-manual' && <ManualCard info={info} />}
          </div>
          <NotesCard info={info} />
        </div>
      )}
      {confirm && info?.latest && (
        <Dialog title={t.update.confirmTitle(info.latest)} onClose={() => setConfirm(false)} busy={start.isPending}>
          <p className="lead">{info.mode === 'docker' ? t.update.confirmDocker : t.update.confirmBinary}</p>
          <div className="ft">
            <Button onClick={() => setConfirm(false)} disabled={start.isPending}>
              {t.common.cancel}
            </Button>
            <Button className="btn pri" icon="download" busy={start.isPending} onClick={run}>
              {t.update.confirm}
            </Button>
          </div>
        </Dialog>
      )}
    </>
  );
}
