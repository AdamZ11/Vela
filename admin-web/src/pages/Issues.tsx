// Javításra vár: duplikátumok (összevonás), hiányzó borítók és adatok, olvashatatlan fájlok.

import { useState, type ReactNode } from 'react';

import { errorText } from '../api/client';
import { useDetach, useIssues, useMerge } from '../api/queries';
import type { DuplicateGroup, IssueAlbum, LibraryIssues } from '../api/types';
import { Icon } from '../components/Icon';
import { Collapse, Odometer, Pending, SkelCard } from '../components/motion';
import { useToast } from '../components/toast';
import { Alert, Button, Cover, Dialog, Empty, LoadError, PageHead, QualityTag } from '../components/ui';
import { t } from '../i18n';
import { bytes, when } from '../lib/format';
import { usePresence } from '../lib/motion';
import { navigate } from '../lib/router';

type TabId = keyof typeof t.issues.tabs;

const TABS: { id: TabId; slug: string }[] = [
  { id: 'dup', slug: 'duplikatumok' },
  { id: 'cover', slug: 'hianyzo-borito' },
  { id: 'untagged', slug: 'cimke-nelkul' },
  { id: 'info', slug: 'hianyzo-adat' },
  { id: 'unread', slug: 'olvashatatlan' },
];

function counts(i: LibraryIssues): Record<TabId, number> {
  return {
    dup: i.duplicates.length,
    cover: i.missingCover.count,
    untagged: i.untagged.count,
    info: i.missingInfo.count,
    unread: i.unreadable.count,
  };
}

const albumLine = (a: IssueAlbum) => [a.artist.name, a.year].filter(Boolean).join(' · ');

function InfoBar({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Alert>
      <b>{title}</b>
      {children}
    </Alert>
  );
}

const More = ({ shown, total, what }: { shown: number; total: number; what: string }) =>
  total > shown ? <div className="more">{t.issues.more(total - shown, what)}</div> : null;

const RANK: Record<string, number> = { dsd: 3, hires: 2 };

/** A szerver sorrendje a verziók között (a lejátszóban is így jönnek): minőség, mintavétel, bitmélység. */
const byQuality = (a: IssueAlbum, b: IssueAlbum) =>
  (RANK[b.quality] ?? 1) - (RANK[a.quality] ?? 1) || b.sampleRate - a.sampleRate || (b.bits ?? 0) - (a.bits ?? 0) || a.id - b.id;

/** A csoport albumai közül a legkorábban felvett lesz a cél: az ő adatai és borítója maradnak. */
const mergeTarget = (g: DuplicateGroup) => g.albums.reduce((a, b) => (b.id < a.id ? b : a));

function MergeDialog({ group, onClose }: { group: DuplicateGroup; onClose: () => void }) {
  const merge = useMerge();
  const detach = useDetach();
  const toast = useToast();
  const target = mergeTarget(group);
  const others = group.albums.filter((a) => a.id !== target.id);
  const run = () =>
    merge.mutate(
      { target: target.id, others: others.map((a) => a.id) },
      {
        onSuccess: (merged) => {
          onClose();
          const moved = others.flatMap((a) => a.versionIds);
          toast({
            text: `${t.issues.merged} ${merged.album.title}`,
            detail: t.issues.mergedVersions(merged.versions.length),
            action: {
              label: t.issues.undo,
              icon: 'undo',
              // Az ablak ekkor már bezárult, és bezárt ablaknál a mutate visszajelzései nem futnak le: az ígéretre várunk.
              run: () =>
                void detach.mutateAsync(moved).then(
                  () => toast({ text: t.issues.undone }),
                  (e: unknown) => toast({ text: errorText(e), tone: 'error' }),
                ),
            },
          });
        },
      },
    );
  return (
    <Dialog
      title={t.issues.mergeTitle(group.albums.length)}
      lead={
        <>
          {t.issues.mergeLead1}
          <b>{[target.title, albumLine(target)].filter(Boolean).join(' · ')}</b>
          {t.issues.mergeLead2}
        </>
      }
      width={620}
      onClose={onClose}
      busy={merge.isPending}
    >
      <div className="card" style={{ padding: '6px 16px', background: '#0F0F12' }}>
        {[...group.albums].sort(byQuality).map((a, i) => (
          <div className={i === 0 ? 'row first' : 'row'} key={a.id}>
            <span className="m mt" style={{ width: 64, flex: 'none' }}>
              {t.issues.versionLabel(i)}
            </span>
            <QualityTag quality={a.quality} format={a.format} />
            <span className="m t2 ell" title={a.dir}>
              {a.dir}
            </span>
          </div>
        ))}
      </div>
      <p className="help" style={{ margin: 0, fontSize: 13 }}>
        {t.issues.mergeKeeps}
      </p>
      {merge.isError && <Alert tone="e">{errorText(merge.error)}</Alert>}
      <div className="ft">
        <button type="button" className="btn" onClick={onClose} disabled={merge.isPending}>
          {t.common.cancel}
        </button>
        <Button className="btn pri" icon="merge" busy={merge.isPending} busyText={t.issues.mergeBusy} onClick={run}>
          {t.issues.merge}
        </Button>
      </div>
    </Dialog>
  );
}

function Duplicates({ groups }: { groups: DuplicateGroup[] }) {
  const [merging, setMerging] = useState<DuplicateGroup | null>(null);
  // Összevonás után a kártya félrecsúszik és összecsukódik; visszavonáskor újra kinyílik.
  const [cards, gone] = usePresence(groups, (g) => g.albums.map((a) => a.id).join('-'));
  return (
    <>
      <InfoBar title={t.issues.dupInfoTitle}> {t.issues.dupInfo}</InfoBar>
      {cards.length === 0 && (
        <div className="card">
          <Empty>{t.issues.empty.dup}</Empty>
        </div>
      )}
      {cards.map(({ key, item: g, state }) => {
        const head = mergeTarget(g);
        const cover = g.albums.find((a) => a.cover)?.cover;
        return (
          <Collapse className="card" style={{ padding: '18px 20px 8px' }} key={key} state={state} onGone={() => gone(key)}>
            <div className="ch">
              <div style={{ display: 'flex', alignItems: 'center', gap: 14, minWidth: 0 }}>
                <Cover id={cover} />
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 15, fontWeight: 600 }}>{head.title}</div>
                  <div className="t2" style={{ fontSize: 13, marginTop: 2 }}>
                    {[albumLine(head), t.issues.copies(g.albums.length)].filter(Boolean).join(' · ')}
                  </div>
                </div>
              </div>
              <button type="button" className="btn pri sm" onClick={() => setMerging(g)}>
                <Icon name="merge" size={14} />
                {t.issues.merge}
              </button>
            </div>
            {g.albums.map((a) => (
              <div className="row" key={a.id}>
                <QualityTag quality={a.quality} format={a.format} />
                <span className="m t2 grow ell" title={a.dir}>
                  {a.dir}
                </span>
                <span className="m mt" style={{ whiteSpace: 'nowrap' }}>
                  {t.issues.trackInfo(a.trackCount, bytes(a.totalBytes))}
                </span>
              </div>
            ))}
          </Collapse>
        );
      })}
      {merging && <MergeDialog group={merging} onClose={() => setMerging(null)} />}
    </>
  );
}

function AlbumGrid({ albums, total, empty }: { albums: IssueAlbum[]; total: number; empty: string }) {
  if (albums.length === 0)
    return (
      <div className="card">
        <Empty>{empty}</Empty>
      </div>
    );
  return (
    <>
      <div className="g3">
        {albums.map((a) => (
          <div className="card" style={{ display: 'flex', gap: 14, alignItems: 'center', padding: '14px 16px' }} key={a.id}>
            <Cover id={a.cover} size={56} />
            <div style={{ minWidth: 0 }}>
              <div style={{ fontWeight: 600, fontSize: 14 }} className="ell">
                {a.title}
              </div>
              <div className="t2 ell" style={{ fontSize: 13, marginTop: 2 }}>
                {a.artist.name || t.issues.unknownArtist}
              </div>
              <div className="m mt ell" style={{ marginTop: 6 }} title={a.dir}>
                {a.dir}
              </div>
            </div>
          </div>
        ))}
      </div>
      <More shown={albums.length} total={total} what={t.issues.moreAlbums} />
    </>
  );
}

function MissingInfo({ issues }: { issues: LibraryIssues['missingInfo'] }) {
  return (
    <>
      <InfoBar title={t.issues.infoInfoTitle}>{t.issues.infoInfo}</InfoBar>
      {issues.items.length === 0 ? (
        <div className="card">
          <Empty>{t.issues.empty.info}</Empty>
        </div>
      ) : (
        <div className="card" style={{ padding: '12px 8px 8px' }}>
          <div className="tbl-wrap">
            <table className="tbl">
              <thead>
                <tr>
                  <th>{t.issues.cols.track}</th>
                  <th>{t.issues.cols.album}</th>
                  <th>{t.issues.cols.missing}</th>
                  <th>{t.issues.cols.file}</th>
                </tr>
              </thead>
              <tbody>
                {issues.items.map((tr) => (
                  <tr key={tr.id}>
                    <td>{tr.title}</td>
                    <td className="t2">
                      {tr.albumTitle} · {tr.albumArtist}
                    </td>
                    <td style={{ color: 'var(--warn)' }}>
                      {!tr.artist && tr.year == null ? t.issues.missingBoth : !tr.artist ? t.issues.missingArtist : t.issues.missingYear}
                    </td>
                    <td className="m mt path">{tr.fileName}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
      <More shown={issues.items.length} total={issues.count} what={t.issues.moreTracks} />
    </>
  );
}

function Unreadable({ issues }: { issues: LibraryIssues['unreadable'] }) {
  return (
    <>
      <InfoBar title={t.issues.unreadInfoTitle}>{t.issues.unreadInfo}</InfoBar>
      {issues.items.length === 0 ? (
        <div className="card">
          <Empty>{t.issues.empty.unread}</Empty>
        </div>
      ) : (
        <div className="card" style={{ padding: '12px 8px 8px' }}>
          <div className="tbl-wrap">
            <table className="tbl">
              <thead>
                <tr>
                  <th>{t.issues.cols.file}</th>
                  <th>{t.issues.cols.error}</th>
                  <th>{t.issues.cols.seen}</th>
                </tr>
              </thead>
              <tbody>
                {issues.items.map((f) => (
                  <tr key={f.path}>
                    <td className="m path">{f.path}</td>
                    <td style={{ color: 'var(--badt)' }}>{f.message}</td>
                    <td className="m mt">{when(f.seenAt)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
      <More shown={issues.items.length} total={issues.count} what={t.issues.moreFiles} />
    </>
  );
}

export function Issues({ tab }: { tab?: string }) {
  const issues = useIssues();
  const data = issues.data;
  const n = data ? counts(data) : null;
  // Cím nélkül az első nem üres fül nyílik meg.
  const current = TABS.find((x) => x.slug === tab) ?? (n && TABS.find((x) => n[x.id] > 0)) ?? TABS[0]!;
  return (
    <>
      <PageHead title={t.issues.title} sub={t.issues.sub} />
      <div className="chips" role="tablist">
        {TABS.map((x) => (
          <button
            key={x.id}
            type="button"
            role="tab"
            aria-selected={x.id === current.id}
            className={x.id === current.id ? 'chip on' : 'chip'}
            onClick={() => navigate(`/javitas/${x.slug}`, { replace: true })}
          >
            {t.issues.tabs[x.id]}
            {n && (
              <span className="c">
                <Odometer value={n[x.id]} />
              </span>
            )}
          </button>
        ))}
      </div>
      {issues.isError && <LoadError error={issues.error} onRetry={() => void issues.refetch()} />}
      {issues.isPending && (
        <Pending>
          <SkelCard rows={2} />
          <SkelCard rows={2} />
        </Pending>
      )}
      {data && current.id === 'dup' && <Duplicates groups={data.duplicates} />}
      {data && current.id === 'cover' && (
        <>
          <InfoBar title={t.issues.coverInfoTitle}>
            {t.issues.coverInfo1}
            <span className="m">folder.jpg</span>
            {t.issues.coverInfo2}
            <span className="m">cover.jpg</span>
            {t.issues.coverInfo3}
          </InfoBar>
          <AlbumGrid albums={data.missingCover.items} total={data.missingCover.count} empty={t.issues.empty.cover} />
        </>
      )}
      {data && current.id === 'untagged' && (
        <>
          <InfoBar title={t.issues.untaggedInfoTitle}>{t.issues.untaggedInfo}</InfoBar>
          <AlbumGrid albums={data.untagged.items} total={data.untagged.count} empty={t.issues.empty.untagged} />
        </>
      )}
      {data && current.id === 'info' && <MissingInfo issues={data.missingInfo} />}
      {data && current.id === 'unread' && <Unreadable issues={data.unreadable} />}
    </>
  );
}
