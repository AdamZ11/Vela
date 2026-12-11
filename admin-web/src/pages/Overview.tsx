// Áttekintés: a zenetár számai, a formátumok, a szkennelés, a javítandók és az aktív eszközök.

import { useState, type CSSProperties, type ReactNode } from 'react';

import { errorText } from '../api/client';
import { issueCount, useFolders, useIssues, useScan, useServer, useSessions, useStartScan, useUsers } from '../api/queries';
import type { LibraryIssues, Me, ScanStatus, ServerInfo, Session, User } from '../api/types';
import { Icon, type IconName } from '../components/Icon';
import { Pending, SkelCard, SkelStats } from '../components/motion';
import { AddFolderDialog, ScanJustDone, ScanProgressCard } from '../components/scan';
import { useToast } from '../components/toast';
import { Button, LoadError, PageHead, Tag, userName } from '../components/ui';
import { t } from '../i18n';
import { byLastSeen, deviceIcon, isActiveNow } from '../lib/devices';
import { bytesScaled, elapsed, hours, num, percent, when } from '../lib/format';
import { useCountUp } from '../lib/motion';
import { Link } from '../lib/router';
import { NewUserFlow } from './Users';

const QUALITY_COLORS: Record<string, string> = { hires: 'var(--hires)', cd: 'var(--cd)', dsd: 'var(--violet)' };
const QUALITY_ORDER = ['hires', 'cd', 'dsd'];

const whole = (v: number) => num(Math.round(v));

/** Számkártya; a szám nulláról fut fel az értékéig. */
function Stat({ label, value, format = whole, unit, sub }: { label: string; value: number | null; format?: (v: number) => string; unit?: string; sub: string }) {
  const shown = useCountUp(value ?? 0);
  return (
    <div className="card">
      <div className="k">{label}</div>
      <div className="v">
        {value === null ? '–' : format(shown)}
        {unit && <small>{unit}</small>}
      </div>
      <div className="s">{sub}</div>
    </div>
  );
}

function Stats({ server, folders, users, sessions, firstRun, scanning }: {
  server: ServerInfo;
  folders: number;
  users?: User[];
  sessions?: Session[];
  firstRun: boolean;
  scanning: boolean;
}) {
  const lib = server.library;
  const size = bytesScaled(lib.totalBytes);
  return (
    <div className="g4">
      <Stat label={t.overview.albums} value={lib.albums} sub={firstRun && scanning ? t.overview.growing : t.overview.versions(lib.versions)} />
      <Stat label={t.overview.tracks} value={lib.tracks} sub={t.overview.hours(hours(lib.durationMs))} />
      <Stat label={t.overview.size} value={size.value} format={size.format} unit={size.unit} sub={t.overview.folders(folders)} />
      <Stat
        label={t.overview.users}
        value={users ? users.length : null}
        sub={users?.length === 1 ? t.overview.onlyYou : t.overview.devices(sessions?.length ?? 0)}
      />
    </div>
  );
}

function Formats({ server }: { server: ServerInfo }) {
  const total = server.qualities.reduce((n, q) => n + q.tracks, 0);
  const shares = [...server.qualities].sort((a, b) => QUALITY_ORDER.indexOf(a.quality) - QUALITY_ORDER.indexOf(b.quality));
  return (
    <div className="card">
      <div className="ch">
        <h2>{t.overview.formats}</h2>
        <span className="r">{t.overview.formatsBy}</span>
      </div>
      {total === 0 ? (
        <div className="help">{t.overview.noTracks}</div>
      ) : (
        <>
          <div className="qstack" role="img" aria-label={shares.map((q) => `${t.overview.qualities[q.quality] ?? q.quality}: ${percent(q.tracks, total)}%`).join(', ')}>
            {shares.map((q, i) => (
              <i key={q.quality} style={{ flex: q.tracks, background: QUALITY_COLORS[q.quality] ?? 'var(--t3)', '--i': i } as CSSProperties} />
            ))}
          </div>
          <div className="lgd">
            {shares.map((q) => (
              <span key={q.quality}>
                <i className="sq" style={{ background: QUALITY_COLORS[q.quality] ?? 'var(--t3)' }} />
                {t.overview.qualities[q.quality] ?? q.quality} · {percent(q.tracks, total)}%
              </span>
            ))}
          </div>
        </>
      )}
    </div>
  );
}

function Row({ label, children, icon }: { label: string; children: ReactNode; icon?: IconName }) {
  return (
    <div className="row">
      {icon && <Icon name={icon} size={16} style={{ color: 'var(--t2)' }} />}
      <span className={icon ? undefined : 't2'}>{label}</span>
      <span className="r m">{children}</span>
    </div>
  );
}

function ScanCard({ scan }: { scan: ScanStatus }) {
  const start = useStartScan();
  const toast = useToast();
  const last = scan.last;
  return (
    <div className="card">
      <div className="ch">
        <h2>
          {t.overview.scan}
          <ScanJustDone last={last} />
        </h2>
        <Button
          className="btn sm"
          icon="scan"
          disabled={!!scan.running}
          busy={start.isPending}
          onClick={() => start.mutate(undefined, { onError: (e) => toast({ text: errorText(e), tone: 'error' }) })}
        >
          {t.overview.scanNow}
        </Button>
      </div>
      <Row label={t.overview.last}>{last ? `${when(last.finishedAt)} · ${elapsed(last.startedAt, last.finishedAt)}` : t.overview.never}</Row>
      {last && (
        <>
          <Row label={t.overview.seen}>{num(last.filesSeen)}</Row>
          <Row label={t.overview.read}>{num(last.filesRead)}</Row>
          <div className="row">
            <span className="t2">{t.overview.failed}</span>
            <span className="r m" style={last.filesFailed > 0 ? { color: 'var(--warn)' } : undefined}>
              {num(last.filesFailed)}
            </span>
          </div>
        </>
      )}
      <Row label={t.overview.next}>{scan.nextRunAt ? when(scan.nextRunAt) : t.overview.notScheduled}</Row>
    </div>
  );
}

function IssuesCard({ issues }: { issues: LibraryIssues }) {
  const total = issueCount(issues);
  const rows: [IconName, string, number, string][] = [
    ['merge', t.issues.rows.dup, issues.duplicates.length, 'duplikatumok'],
    ['image', t.issues.rows.cover, issues.missingCover.count, 'hianyzo-borito'],
    ['tag', t.issues.rows.untagged, issues.untagged.count, 'cimke-nelkul'],
    ['music', t.issues.rows.info, issues.missingInfo.count, 'hianyzo-adat'],
    ['filex', t.issues.rows.unread, issues.unreadable.count, 'olvashatatlan'],
  ];
  return (
    <div className="card">
      <div className="ch">
        <h2>{t.overview.issues}</h2>
        <Tag tone={total > 0 ? 'warn' : 'ok'}>{t.overview.issueItems(total)}</Tag>
      </div>
      {rows.map(([icon, label, n, slug]) => (
        <div className="row" key={slug}>
          <Icon name={icon} size={16} style={{ color: 'var(--t2)' }} />
          <Link to={`/javitas/${slug}`} style={{ textDecoration: 'none' }}>
            {label}
          </Link>
          <span className="r m">{num(n)}</span>
        </div>
      ))}
      <div style={{ marginTop: 12 }}>
        <Link to="/javitas" className="lnk">
          {t.overview.openIssues}
        </Link>
      </div>
    </div>
  );
}

function DevicesCard({ sessions, users }: { sessions: Session[]; users: User[] }) {
  const names = new Map(users.map((u) => [u.id, userName(u)]));
  const recent = [...sessions].sort(byLastSeen).slice(0, 4);
  const waiting = users.filter((u) => u.mustChangePassword && !u.disabled).slice(0, 2);
  return (
    <div className="card">
      <div className="ch">
        <h2>{t.overview.recent}</h2>
      </div>
      {recent.length === 0 && waiting.length === 0 && <div className="help">{t.overview.noDevices}</div>}
      {recent.map((s) => (
        <div className="row" key={s.id}>
          <Icon name={deviceIcon(s)} size={16} style={{ color: 'var(--t2)' }} />
          <span className="grow ell">
            {names.get(s.userId) ?? s.username} · {s.deviceName}
          </span>
          <span className="m" style={isActiveNow(s) ? { color: 'var(--okt)' } : undefined}>
            {when(s.lastSeenAt)}
          </span>
        </div>
      ))}
      {waiting.map((u) => (
        <div className="row" key={`u${u.id}`}>
          <Icon name="key" size={16} style={{ color: 'var(--warn)' }} />
          <span className="grow ell">{u.lastLoginAt ? t.overview.waitsForPassword(userName(u)) : t.overview.notLoggedIn(userName(u))}</span>
          <Tag tone="warn">{t.overview.tempBadge}</Tag>
        </div>
      ))}
      <div style={{ marginTop: 12 }}>
        <Link to="/felhasznalok" className="lnk">
          {t.overview.openUsers}
        </Link>
      </div>
    </div>
  );
}

function FirstSteps({ server, scan, folders, users, onNewUser }: { server: ServerInfo; scan: ScanStatus; folders: number; users: number; onNewUser: () => void }) {
  const scanned = server.library.tracks > 0 && !scan.running;
  const step2 = scan.running ? t.overview.step2Running : folders === 0 ? t.overview.step2Empty : scanned ? t.overview.step2Done : t.overview.step2Running;
  return (
    <div className="card" style={{ maxWidth: 760 }}>
      <div className="ch">
        <h2>{t.overview.firstSteps}</h2>
      </div>
      <div className="steps">
        <div className="step">
          <div className="ico done">
            <Icon name="check" size={14} />
          </div>
          <div className="txt">
            <b>{t.overview.step1}</b>
            <span>{t.overview.step1Text}</span>
          </div>
        </div>
        <div className="step">
          <div className={scanned ? 'ico done' : 'ico now'}>{scanned ? <Icon name="check" size={14} /> : '2'}</div>
          <div className="txt">
            <b>{t.overview.step2}</b>
            <span>{step2}</span>
          </div>
          <Link to="/zenetar" className="lnk">
            {t.overview.libraryLink}
          </Link>
        </div>
        <div className="step">
          <div className={users > 1 ? 'ico done' : 'ico'}>{users > 1 ? <Icon name="check" size={14} /> : '3'}</div>
          <div className="txt">
            <b>{t.overview.step3}</b>
            <span>{t.overview.step3Text}</span>
          </div>
          <button type="button" className="btn sm" onClick={onNewUser}>
            <Icon name="plus" size={14} />
            {t.overview.newUser}
          </button>
        </div>
        <div className="step">
          <div className="ico">4</div>
          <div className="txt">
            <b>{t.overview.step4}</b>
            <span>{t.overview.step4Text}</span>
          </div>
        </div>
      </div>
    </div>
  );
}

/** Egy még betöltődő kártya helye a rácsban (a helye akkor is megmarad, ha a vázlat még nem látszik). */
const Slot = () => (
  <div>
    <Pending>
      <SkelCard rows={4} />
    </Pending>
  </div>
);

export function Overview({ me, firstRun }: { me: Me; firstRun: boolean }) {
  const server = useServer();
  const scan = useScan();
  const folders = useFolders();
  const issues = useIssues();
  const users = useUsers();
  const sessions = useSessions();
  const start = useStartScan();
  const toast = useToast();
  const [adding, setAdding] = useState(false);
  const [newUser, setNewUser] = useState(false);

  const running = scan.data?.running ?? null;
  // Első indulás: épp most állította be, vagy még üres a zenetár és nincs más felhasználó.
  const welcome = firstRun || (server.data?.library.tracks === 0 && (users.data?.length ?? 0) <= 1);

  const actions = (
    <>
      <Button
        icon="scan"
        disabled={!!running}
        busy={start.isPending}
        onClick={() => start.mutate(undefined, { onError: (e) => toast({ text: errorText(e), tone: 'error' }) })}
      >
        {t.overview.startScan}
      </Button>
      <Button className="btn pri" icon="plus" onClick={() => setAdding(true)}>
        {t.overview.addFolder}
      </Button>
    </>
  );

  return (
    <>
      {welcome ? (
        <PageHead
          title={t.overview.welcome(userName(me.user))}
          sub={running ? t.overview.welcomeSub : (folders.data?.length ?? 0) > 0 ? t.overview.welcomeSubDone : t.overview.welcomeSubIdle}
          actions={(folders.data?.length ?? 1) === 0 ? actions : undefined}
        />
      ) : (
        <PageHead title={t.overview.title} sub={t.overview.sub} actions={actions} />
      )}
      {running && <ScanProgressCard progress={running} first={welcome} />}
      {server.isError && <LoadError error={server.error} onRetry={() => void server.refetch()} />}
      {server.isPending && (
        <Pending>
          <SkelStats />
          <SkelCard rows={1} />
        </Pending>
      )}
      {server.data && (
        <Stats
          server={server.data}
          folders={folders.data?.length ?? 0}
          users={users.data}
          sessions={sessions.data}
          firstRun={welcome}
          scanning={!!running}
        />
      )}
      {welcome && server.data && scan.data && (
        <FirstSteps
          server={server.data}
          scan={scan.data}
          folders={folders.data?.length ?? 0}
          users={users.data?.length ?? 1}
          onNewUser={() => setNewUser(true)}
        />
      )}
      {!welcome && server.data && <Formats server={server.data} />}
      {!welcome && (
        <div className="g3">
          {scan.data ? <ScanCard scan={scan.data} /> : scan.isError ? <LoadError error={scan.error} /> : <Slot />}
          {issues.data ? <IssuesCard issues={issues.data} /> : issues.isError ? <LoadError error={issues.error} /> : <Slot />}
          {sessions.data && users.data ? (
            <DevicesCard sessions={sessions.data} users={users.data} />
          ) : sessions.isError ? (
            <LoadError error={sessions.error} />
          ) : (
            <Slot />
          )}
        </div>
      )}
      {adding && <AddFolderDialog onClose={() => setAdding(false)} />}
      {newUser && <NewUserFlow onClose={() => setNewUser(false)} />}
    </>
  );
}
