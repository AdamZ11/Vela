// Metaadatok: a hiányos albumok listája és az album szerkesztője (adatok, borító, számok), online
// egyeztetéssel a MusicBrainzzel. A javítás a szerver adatbázisába kerül, a zenei fájlokhoz nem nyúl.

import { useEffect, useRef, useState, type ChangeEvent, type FormEvent } from 'react';

import { errorText } from '../api/client';
import { fetchRelease, useAlbumMetadata, useMatches, useMetadataAlbums, useResetMetadata, useSaveMetadata, useSettings, useUploadCover } from '../api/queries';
import type { AlbumMetadata, AlbumMetadataUpdate, MetadataAlbum, MetadataFilter, MissingField, ReleaseCandidate, ReleaseDetails } from '../api/types';
import { Icon } from '../components/Icon';
import { Pending, SkelCard, SkelRows } from '../components/motion';
import { useErrorToast, useToast } from '../components/toast';
import { Alert, Button, Cover, Dialog, Field, LoadError, QualityTag, Tag, useTitle } from '../components/ui';
import { t } from '../i18n';
import { bytes, when } from '../lib/format';
import { Link, navigate } from '../lib/router';

const FILTERS: MetadataFilter[] = ['incomplete', 'all', 'edited'];
const PAGE = 100;
/** Ennyi szám látszik elsőre; a többi egy kattintással. */
const TRACKS_SHOWN = 12;
const MAX_UPLOAD = 20 * 1024 * 1024;

function useDebounced<T>(value: T, delay = 250): T {
  const [v, setV] = useState(value);
  useEffect(() => {
    const id = setTimeout(() => setV(value), delay);
    return () => clearTimeout(id);
  }, [value, delay]);
  return v;
}

const albumLine = (a: MetadataAlbum) => [a.artist.name, a.year].filter(Boolean).join(' · ');

/** „a borító, az év és a műfaj” */
function fieldList(fields: MissingField[]): string {
  const names = fields.map((f) => t.metadata.fieldNames[f]);
  return names.length > 1 ? `${names.slice(0, -1).join(', ')}${t.metadata.and}${names[names.length - 1]}` : (names[0] ?? '');
}

const mmss = (ms?: number | null) => {
  if (ms == null) return t.common.none;
  const s = Math.round(ms / 1000);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
};

function AlbumList({ selected }: { selected: number | null }) {
  const [filter, setFilter] = useState<MetadataFilter>('incomplete');
  const [q, setQ] = useState('');
  const [limit, setLimit] = useState(PAGE);
  const query = useDebounced(q);
  const list = useMetadataAlbums(filter, query, limit);
  const page = list.data;
  const counts: Record<MetadataFilter, number> | null = page ? { incomplete: page.incomplete, all: page.all, edited: page.edited } : null;
  const choose = (f: MetadataFilter) => {
    setFilter(f);
    setLimit(PAGE);
  };
  return (
    <section className="md-list" aria-label={t.metadata.title}>
      <h1>{t.metadata.title}</h1>
      <label className="md-search">
        <Icon name="search" size={16} />
        <input
          className="in"
          type="search"
          placeholder={t.metadata.search}
          aria-label={t.metadata.search}
          value={q}
          onChange={(e) => {
            setQ(e.target.value);
            setLimit(PAGE);
          }}
        />
      </label>
      <div className="chips">
        {FILTERS.map((f) => (
          <button key={f} type="button" className={filter === f ? 'chip on' : 'chip'} aria-pressed={filter === f} onClick={() => choose(f)}>
            {t.metadata.filters[f]}
            {counts && <span className="c">{counts[f]}</span>}
          </button>
        ))}
      </div>
      {list.isError && <LoadError error={list.error} onRetry={() => void list.refetch()} />}
      {list.isPending && (
        <Pending>
          <SkelRows rows={5} />
        </Pending>
      )}
      {page && page.items.length === 0 && <div className="empty">{query.trim() ? t.metadata.noMatch : t.metadata.empty[filter]}</div>}
      {page && page.items.length > 0 && (
        <div className="md-items">
          {page.items.map((a) => (
            <Link key={a.id} to={`/metaadatok/${a.id}`} className={a.id === selected ? 'md-item on' : 'md-item'} aria-current={a.id === selected ? 'page' : undefined}>
              <Cover id={a.cover} />
              <span className="grow">
                <b className="ell">{a.title}</b>
                <span className="ell">{albumLine(a)}</span>
              </span>
              {a.missing.length > 0 ? (
                <span title={t.metadata.missingTitle(a.missing.length)}>
                  <Tag tone="warn">{a.missing.length}</Tag>
                </span>
              ) : (
                <Tag tone="ok">{t.metadata.done}</Tag>
              )}
            </Link>
          ))}
          {page.total > page.items.length && (
            <button type="button" className="lnk quiet md-load" onClick={() => setLimit((l) => l + PAGE)}>
              {t.metadata.loadMore(page.total - page.items.length)}
            </button>
          )}
        </div>
      )}
    </section>
  );
}

type TrackForm = { title: string; artist: string };
type Form = {
  title: string;
  artist: string;
  year: string;
  genre: string;
  label: string;
  catalogNumber: string;
  musicbrainzReleaseId: string;
  releaseType: string;
  tracks: Record<number, TrackForm>;
};

/** A kiadás típusai, ahogy a szerver várja; a felirat a fordításban. */
const RELEASE_TYPES = ['album', 'live', 'ep', 'single'];
type NewCover = { kind: 'upload'; id: string; width?: number | null; height?: number | null } | { kind: 'musicbrainz'; releaseId: string; releaseGroupId?: string | null };

const formOf = (a: AlbumMetadata): Form => ({
  title: a.title,
  artist: a.artist,
  year: a.year == null ? '' : String(a.year),
  genre: a.genre ?? '',
  label: a.label ?? '',
  catalogNumber: a.catalogNumber ?? '',
  musicbrainzReleaseId: a.musicbrainzReleaseId ?? '',
  releaseType: a.releaseType,
  tracks: Object.fromEntries(a.tracks.map((tr) => [tr.id, { title: tr.title, artist: tr.artist ?? '' }])),
});

const sameForm = (a: Form, b: Form) => JSON.stringify(a) === JSON.stringify(b);

function problems(f: Form) {
  const year = f.year.trim();
  const yearOk = !year || (/^\d{4}$/.test(year) && Number(year) >= 1000 && Number(year) <= 2100);
  return {
    title: f.title.trim() ? null : t.metadata.errors.title,
    artist: f.artist.trim() ? null : t.metadata.errors.artist,
    year: yearOk ? null : t.metadata.errors.year,
    tracks: Object.entries(f.tracks)
      .filter(([, tr]) => !tr.title.trim())
      .map(([id]) => Number(id)),
  };
}

function updateOf(a: AlbumMetadata, f: Form, cover: NewCover | null): AlbumMetadataUpdate {
  const opt = (s: string) => s.trim() || null;
  const tracks = a.tracks
    .filter((tr) => {
      const e = f.tracks[tr.id];
      return e && (e.title !== tr.title || e.artist !== (tr.artist ?? ''));
    })
    .map((tr) => ({ id: tr.id, title: f.tracks[tr.id]!.title, artist: opt(f.tracks[tr.id]!.artist) }));
  return {
    title: f.title,
    artist: f.artist,
    year: f.year.trim() ? Number(f.year) : null,
    genre: opt(f.genre),
    label: opt(f.label),
    catalogNumber: opt(f.catalogNumber),
    musicbrainzReleaseId: opt(f.musicbrainzReleaseId),
    releaseType: f.releaseType,
    coverUpload: cover?.kind === 'upload' ? cover.id : null,
    coverMusicbrainz: cover?.kind === 'musicbrainz' ? { releaseId: cover.releaseId, releaseGroupId: cover.releaseGroupId ?? null } : null,
    tracks,
  };
}

/** A kiadás adatai a szerkesztőbe; a számok címe csak akkor, ha ugyanannyi szám van. */
function fillFrom(a: AlbumMetadata, f: Form, d: ReleaseDetails): { form: Form; tracksFilled: boolean } {
  const form: Form = {
    ...f,
    title: d.title,
    artist: d.artist,
    year: d.year == null ? f.year : String(d.year),
    genre: d.genre ?? f.genre,
    label: d.label ?? f.label,
    catalogNumber: d.catalogNumber ?? f.catalogNumber,
    musicbrainzReleaseId: d.id,
    releaseType: d.releaseType ?? f.releaseType,
    tracks: { ...f.tracks },
  };
  const tracksFilled = d.tracks.length === a.tracks.length;
  if (tracksFilled)
    a.tracks.forEach((tr, i) => {
      const m = d.tracks[i]!;
      const cur = f.tracks[tr.id] ?? { title: tr.title, artist: '' };
      // Ha a szám előadója az albumé, és eddig sem volt külön megadva, üresen marad.
      form.tracks[tr.id] = { title: m.title, artist: cur.artist === '' && m.artist === d.artist ? '' : m.artist };
    });
  return { form, tracksFilled };
}

// Egyszerre legfeljebb két bélyegkép töltődik: a lassan válaszoló Cover Art Archive ne foglalja
// le a böngésző összes kapcsolatát a szerver felé (a többi kérés addig várna).
const THUMB_SLOTS = 2;
let thumbsLoading = 0;
const thumbQueue: (() => void)[] = [];

/** Sorba áll egy bélyegképhelyért; a visszakapott függvény elengedi (többször is hívható). */
function thumbSlot(start: () => void): () => void {
  let state: 'waiting' | 'loading' | 'done' = 'waiting';
  const run = () => {
    state = 'loading';
    thumbsLoading++;
    start();
  };
  if (thumbsLoading < THUMB_SLOTS) run();
  else thumbQueue.push(run);
  return () => {
    if (state === 'waiting') thumbQueue.splice(thumbQueue.indexOf(run), 1);
    if (state === 'loading') {
      thumbsLoading--;
      thumbQueue.shift()?.();
    }
    state = 'done';
  };
}

function CandidateCover({ id }: { id: string }) {
  const [state, setState] = useState<'waiting' | 'loading' | 'failed'>('waiting');
  const release = useRef<() => void>(() => {});
  useEffect(() => {
    release.current = thumbSlot(() => setState('loading'));
    return () => release.current();
  }, []);
  if (state !== 'loading')
    return (
      <div className="art none" aria-hidden="true">
        {state === 'failed' && <Icon name="image" size={16} />}
      </div>
    );
  return (
    <img
      className="art"
      src={`/api/metadata/releases/${encodeURIComponent(id)}/cover?size=thumb`}
      alt=""
      width={48}
      height={48}
      onLoad={() => release.current()}
      onError={() => {
        release.current();
        setState('failed');
      }}
    />
  );
}

function MatchDialog({ album, form, onPick, onClose }: { album: AlbumMetadata; form: Form; onPick: (d: ReleaseDetails) => void; onClose: () => void }) {
  const settings = useSettings();
  const unknownArtist = album.missing.includes('artist') && form.artist === album.artist;
  const [title, setTitle] = useState(form.title);
  const [artist, setArtist] = useState(unknownArtist ? '' : form.artist);
  const [search, setSearch] = useState({ title: form.title, artist: unknownArtist ? '' : form.artist });
  const on = settings.data?.onlineMetadata === true;
  const matches = useMatches(album.id, on ? search : null);
  const [choosing, setChoosing] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const submit = (e: FormEvent) => {
    e.preventDefault();
    setSearch({ title: title.trim() || album.title, artist: artist.trim() });
  };
  const choose = (c: ReleaseCandidate) => {
    setChoosing(c.id);
    setError(null);
    fetchRelease(c.id).then(
      (d) => {
        setChoosing(null);
        onPick(d);
      },
      (e: unknown) => {
        setChoosing(null);
        setError(errorText(e));
      },
    );
  };
  return (
    <Dialog title={t.metadata.match.title} lead={on ? t.metadata.match.lead : undefined} width={720} onClose={onClose} busy={choosing !== null}>
      {settings.isError && <LoadError error={settings.error} onRetry={() => void settings.refetch()} />}
      {settings.data && !on && (
        <Alert tone="w">
          <b>{t.metadata.match.offTitle}</b> {t.metadata.match.offText}{' '}
          <Link to="/beallitasok" className="lnk" onClick={onClose}>
            {t.metadata.match.offLink}
          </Link>
        </Alert>
      )}
      {on && (
        <>
          <form className="md-msearch" onSubmit={submit}>
            <input className="in" value={title} aria-label={t.metadata.match.albumTitle} placeholder={t.metadata.match.albumTitle} onChange={(e) => setTitle(e.target.value)} />
            <input className="in" value={artist} aria-label={t.metadata.match.artist} placeholder={t.metadata.match.artistPh} onChange={(e) => setArtist(e.target.value)} />
            <Button type="submit" icon="search" busy={matches.isFetching} busyText={t.metadata.match.searching}>
              {t.metadata.match.search}
            </Button>
          </form>
          {matches.isError && <Alert tone="e">{errorText(matches.error)}</Alert>}
          {error && <Alert tone="e">{error}</Alert>}
          {matches.isPending && matches.isFetching && (
            <Pending>
              <SkelRows rows={4} />
            </Pending>
          )}
          {matches.data && matches.data.length === 0 && <div className="empty">{t.metadata.match.none}</div>}
          {matches.data && matches.data.length > 0 && (
            <div className="md-cands">
              {matches.data.map((c) => (
                <div className="md-cand" key={c.id}>
                  <CandidateCover id={c.id} />
                  <span className="grow">
                    <b className="ell">{c.title}</b>
                    <span className="ell t2">{c.artist}</span>
                    <span className="m mt ell">
                      {[c.releaseType ? t.metadata.releaseTypes[c.releaseType] : null, c.date, c.country, c.format, c.label, c.catalogNumber].filter(Boolean).join(' · ')}
                    </span>
                  </span>
                  <span title={c.trackCount === album.tracks.length ? t.metadata.match.sameTracks : undefined}>
                    <Tag tone={c.trackCount === album.tracks.length ? 'ok' : 'mute'}>{t.metadata.match.tracks(c.trackCount)}</Tag>
                  </span>
                  <Button className="btn sm" busy={choosing === c.id} busyText={t.metadata.match.choosing} disabled={choosing !== null} onClick={() => choose(c)}>
                    {t.metadata.match.choose}
                  </Button>
                </div>
              ))}
            </div>
          )}
        </>
      )}
      <div className="ft">
        <button type="button" className="btn" onClick={onClose} disabled={choosing !== null}>
          {t.common.cancel}
        </button>
      </div>
    </Dialog>
  );
}

function ResetDialog({ album, onClose }: { album: AlbumMetadata; onClose: () => void }) {
  const reset = useResetMetadata();
  const toast = useToast();
  const run = () =>
    reset.mutate(album.id, {
      onSuccess: (r) => {
        onClose();
        if (r.albumId !== null && r.albumId !== undefined) {
          toast({ text: t.metadata.resetDone, detail: t.metadata.resetRead });
          if (r.albumId !== album.id) navigate(`/metaadatok/${r.albumId}`, { replace: true });
        } else toast({ text: t.metadata.resetDone, detail: r.scanStarted ? t.metadata.resetScan : t.metadata.resetLater });
      },
    });
  return (
    <Dialog title={t.metadata.resetTitle} lead={t.metadata.resetLead} onClose={onClose} busy={reset.isPending}>
      {reset.isError && <Alert tone="e">{errorText(reset.error)}</Alert>}
      <div className="ft">
        <button type="button" className="btn" onClick={onClose} disabled={reset.isPending}>
          {t.common.cancel}
        </button>
        <Button className="btn pri" icon="undo" busy={reset.isPending} busyText={t.metadata.resetBusy} onClick={run}>
          {t.metadata.reset}
        </Button>
      </div>
    </Dialog>
  );
}

function CoverPanel({
  album,
  cover,
  matched,
  onCover,
}: {
  album: AlbumMetadata;
  cover: NewCover | null;
  matched: ReleaseDetails | null;
  onCover: (c: NewCover | null) => void;
}) {
  const upload = useUploadCover();
  const errorToast = useErrorToast();
  const file = useRef<HTMLInputElement>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => setFailed(false), [cover]);
  const pick = (e: ChangeEvent<HTMLInputElement>) => {
    const f = e.target.files?.[0];
    e.target.value = '';
    if (!f) return;
    if (f.size > MAX_UPLOAD) return errorToast.show(t.metadata.errors.tooBig);
    upload.mutate(f, { onSuccess: (u) => onCover({ kind: 'upload', id: u.id, width: u.width, height: u.height }), onError: (e) => errorToast.show(errorText(e)) });
  };
  let src: string | null = null;
  let caption: string;
  if (cover?.kind === 'upload') {
    src = `/api/covers/${encodeURIComponent(cover.id)}?size=256`;
    caption = [cover.width && cover.height ? `${cover.width} × ${cover.height}` : null, t.metadata.cover.newUpload].filter(Boolean).join(' · ');
  } else if (cover?.kind === 'musicbrainz') {
    const group = cover.releaseGroupId ? `?group=${encodeURIComponent(cover.releaseGroupId)}` : '';
    src = `/api/metadata/releases/${encodeURIComponent(cover.releaseId)}/cover${group}`;
    caption = t.metadata.cover.newMusicbrainz;
  } else {
    src = album.cover ? `/api/covers/${encodeURIComponent(album.cover)}?size=256` : null;
    const size = album.coverWidth && album.coverHeight ? `${album.coverWidth} × ${album.coverHeight}` : null;
    const from = album.coverFile ?? (album.coverSource ? t.metadata.cover.sources[album.coverSource] : null);
    caption = album.cover ? [size, from].filter(Boolean).join(' · ') : t.metadata.cover.none;
  }
  // A választott kiadás borítója: ha az albumnak nincs, rögtön ez lesz; ha van, egy gombbal.
  const offerMatched = matched && !(cover?.kind === 'musicbrainz' && cover.releaseId === matched.id);
  return (
    <div className="md-cover">
      {src && !failed ? (
        <img className="art" src={src} alt="" width={200} height={200} onError={() => setFailed(true)} />
      ) : (
        <div className={album.missing.includes('cover') ? 'art none warn' : 'art none'} aria-hidden="true">
          <Icon name="image" size={40} />
        </div>
      )}
      {failed && cover?.kind === 'musicbrainz' ? <Alert tone="w" small>{t.metadata.cover.notFound}</Alert> : <div className="cap">{caption}</div>}
      <input ref={file} type="file" accept="image/jpeg,image/png" hidden onChange={pick} />
      <Button busy={upload.isPending} busyText={t.metadata.cover.uploading} onClick={() => file.current?.click()}>
        {t.metadata.cover.replace}
      </Button>
      {offerMatched && (
        <button type="button" className="lnk quiet" onClick={() => onCover({ kind: 'musicbrainz', releaseId: matched.id, releaseGroupId: matched.releaseGroupId })}>
          {t.metadata.cover.fromMusicbrainz}
        </button>
      )}
    </div>
  );
}

function EditorForm({ album }: { album: AlbumMetadata }) {
  const save = useSaveMetadata();
  const toast = useToast();
  const [form, setForm] = useState(() => formOf(album));
  const [cover, setCover] = useState<NewCover | null>(null);
  const [matched, setMatched] = useState<ReleaseDetails | null>(null);
  const [tried, setTried] = useState(false);
  const [allTracks, setAllTracks] = useState(false);
  const [matching, setMatching] = useState(false);
  const [resetting, setResetting] = useState(false);
  // Az album új adatai (mentés, visszaállítás után) a szerkesztőbe kerülnek.
  useEffect(() => {
    setForm(formOf(album));
    setCover(null);
    setMatched(null);
    setTried(false);
  }, [album]);
  useTitle(`${album.title} · ${t.metadata.title}`);

  const dirty = cover !== null || !sameForm(form, formOf(album));
  const p = problems(form);
  const invalid = !!(p.title || p.artist || p.year || p.tracks.length);
  const shown = tried ? p : { title: null, artist: null, year: null, tracks: [] as number[] };
  const set = (k: Exclude<keyof Form, 'tracks'>) => (e: ChangeEvent<HTMLInputElement>) => setForm((f) => ({ ...f, [k]: e.target.value }));
  const setTrack = (id: number, k: keyof TrackForm) => (e: ChangeEvent<HTMLInputElement>) =>
    setForm((f) => ({ ...f, tracks: { ...f.tracks, [id]: { ...f.tracks[id]!, [k]: e.target.value } } }));
  // Hiányzó adat, amit még nem töltöttek ki: borostyán keret.
  const warn = (field: MissingField, value: string, original: string) => (album.missing.includes(field) && value.trim() === original.trim() ? 'in warn' : 'in');

  const submit = () => {
    setTried(true);
    if (invalid) return;
    save.mutate(
      { id: album.id, ...updateOf(album, form, cover) },
      { onSuccess: () => toast({ text: t.metadata.saved, detail: t.metadata.savedDetail }) },
    );
  };
  const cancel = () => {
    setForm(formOf(album));
    setCover(null);
    setTried(false);
  };
  const pick = (d: ReleaseDetails) => {
    const { form: next, tracksFilled } = fillFrom(album, form, d);
    setForm(next);
    setMatched(d);
    if (!album.cover && cover === null) setCover({ kind: 'musicbrainz', releaseId: d.id, releaseGroupId: d.releaseGroupId });
    setMatching(false);
    toast({ text: t.metadata.match.filled, detail: tracksFilled ? t.metadata.match.filledDetail : t.metadata.match.tracksSkipped, tone: 'info' });
  };

  const multiDisc = new Set(album.tracks.map((tr) => tr.discNo ?? 1)).size > 1;
  const tracks = allTracks ? album.tracks : album.tracks.slice(0, TRACKS_SHOWN);
  const no = (tr: AlbumMetadata['tracks'][number]) => `${multiDisc && tr.discNo ? `${tr.discNo}-` : ''}${tr.trackNo ?? t.common.none}`;
  return (
    <section className="md-ed" aria-label={album.title}>
      <div className="md-head">
        <div className="grow">
          <h2>{album.title}</h2>
          <div className="m mt md-path">
            {album.dir} · {t.metadata.files(album.fileCount, bytes(album.totalBytes))}
          </div>
        </div>
        <div className="acts">
          <button type="button" className="btn" onClick={() => setMatching(true)}>
            <Icon name="search" size={16} />
            {t.metadata.online}
          </button>
          <button type="button" className="btn" onClick={cancel} disabled={!dirty || save.isPending}>
            {t.common.cancel}
          </button>
          <Button className="btn pri" busy={save.isPending} busyText={t.metadata.saving} disabled={!dirty} onClick={submit}>
            {t.metadata.save}
          </Button>
        </div>
      </div>
      {album.missing.length > 0 && (
        <Alert tone="w">
          {t.metadata.missing(fieldList(album.missing))}
          {t.metadata.missingOnline}
        </Alert>
      )}
      {tried && invalid && <Alert tone="e">{t.metadata.errors.fix}</Alert>}
      {save.isError && <Alert tone="e">{errorText(save.error)}</Alert>}
      {album.versionCount > 1 && <Alert small>{t.metadata.versions(album.versionCount)}</Alert>}
      <div className="md-body">
        <CoverPanel album={album} cover={cover} matched={matched} onCover={setCover} />
        <div className="md-fields">
          <Field label={t.metadata.albumTitle} error={shown.title}>
            <input className="in" value={form.title} onChange={set('title')} />
          </Field>
          <Field label={t.metadata.albumArtist} error={shown.artist}>
            <input className={warn('artist', form.artist, album.artist)} value={form.artist} onChange={set('artist')} />
          </Field>
          <Field label={t.metadata.year} error={shown.year}>
            <input className={warn('year', form.year, '')} value={form.year} inputMode="numeric" placeholder={t.metadata.yearPh} onChange={set('year')} />
          </Field>
          <Field label={t.metadata.genre}>
            <input className={warn('genre', form.genre, '')} value={form.genre} placeholder={t.metadata.genrePh} onChange={set('genre')} />
          </Field>
          <Field label={t.metadata.label}>
            <input className="in" value={form.label} placeholder={t.metadata.labelPh} onChange={set('label')} />
          </Field>
          <Field label={t.metadata.catalog}>
            <input className="in" value={form.catalogNumber} placeholder={t.metadata.catalogPh} onChange={set('catalogNumber')} />
          </Field>
          <div className="fl" role="radiogroup" aria-label={t.metadata.releaseType}>
            <span>{t.metadata.releaseType}</span>
            <div className="chips">
              {RELEASE_TYPES.map((r) => (
                <button
                  key={r}
                  type="button"
                  role="radio"
                  aria-checked={form.releaseType === r}
                  className={form.releaseType === r ? 'chip on' : 'chip'}
                  onClick={() => setForm((f) => ({ ...f, releaseType: r }))}
                >
                  {t.metadata.releaseTypes[r]}
                </button>
              ))}
            </div>
          </div>
          {form.musicbrainzReleaseId && (
            <div className="md-mb">
              <span>{t.metadata.musicbrainz}</span>
              <a className="m" href={`https://musicbrainz.org/release/${encodeURIComponent(form.musicbrainzReleaseId)}`} target="_blank" rel="noreferrer noopener" title={t.metadata.musicbrainzOpen}>
                {form.musicbrainzReleaseId}
              </a>
              <button type="button" className="lnk quiet" onClick={() => setForm((f) => ({ ...f, musicbrainzReleaseId: '' }))}>
                {t.metadata.musicbrainzClear}
              </button>
            </div>
          )}
        </div>
      </div>
      {album.editedAt && (
        <div className="md-note">
          <Icon name="pencil" size={14} />
          <span>{t.metadata.edited(when(album.editedAt))}</span>
          <button type="button" className="lnk quiet" onClick={() => setResetting(true)}>
            {t.metadata.reset}
          </button>
        </div>
      )}
      <div className="card md-tracks">
        <div className="tbl-wrap">
          <table className="tbl">
            <thead>
              <tr>
                <th>{t.metadata.th.no}</th>
                <th>{t.metadata.th.title}</th>
                <th>{t.metadata.th.artist}</th>
                <th>{t.metadata.th.format}</th>
                <th className="end">{t.metadata.th.time}</th>
              </tr>
            </thead>
            <tbody>
              {tracks.map((tr) => {
                const f = form.tracks[tr.id] ?? { title: tr.title, artist: tr.artist ?? '' };
                const bad = shown.tracks.includes(tr.id);
                return (
                  <tr key={tr.id}>
                    <td className="m mt">{no(tr)}</td>
                    <td>
                      <input
                        className={bad ? 'in sm err' : 'in sm'}
                        value={f.title}
                        aria-label={t.metadata.trackTitle(no(tr))}
                        aria-invalid={bad || undefined}
                        title={bad ? t.metadata.errors.track : undefined}
                        onChange={setTrack(tr.id, 'title')}
                      />
                    </td>
                    <td>
                      <input className="in sm" value={f.artist} placeholder={form.artist} aria-label={t.metadata.trackArtist(no(tr))} onChange={setTrack(tr.id, 'artist')} />
                    </td>
                    <td>
                      <QualityTag quality={tr.quality} format={tr.format} />
                    </td>
                    <td className="m mt end">{mmss(tr.durationMs)}</td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
        {!allTracks && album.tracks.length > TRACKS_SHOWN && (
          <button type="button" className="lnk quiet md-load" onClick={() => setAllTracks(true)}>
            {t.metadata.moreTracks(album.tracks.length - TRACKS_SHOWN)}
          </button>
        )}
      </div>
      {matching && <MatchDialog album={album} form={form} onPick={pick} onClose={() => setMatching(false)} />}
      {resetting && <ResetDialog album={album} onClose={() => setResetting(false)} />}
    </section>
  );
}

function Editor({ id }: { id: number }) {
  const album = useAlbumMetadata(id);
  if (album.isError)
    return (
      <section className="md-ed">
        <LoadError error={album.error} onRetry={() => void album.refetch()} />
      </section>
    );
  if (!album.data)
    return (
      <section className="md-ed">
        <Pending>
          <SkelCard rows={6} />
        </Pending>
      </section>
    );
  return <EditorForm key={album.data.id} album={album.data} />;
}

function Placeholder() {
  useTitle(t.metadata.title);
  return (
    <section className="md-ed">
      <div className="card md-pick">
        <Icon name="pencil" size={22} />
        <b>{t.metadata.pick}</b>
        <span>{t.metadata.pickHelp}</span>
      </div>
    </section>
  );
}

export function Metadata({ id }: { id?: string }) {
  const selected = id && /^\d+$/.test(id) ? Number(id) : null;
  return (
    <div className="md">
      <AlbumList selected={selected} />
      {selected === null ? <Placeholder /> : <Editor id={selected} />}
    </div>
  );
}
