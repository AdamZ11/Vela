// Zeneelemzés: hol tart az elemző, mit tud már a szerver a számokról, a zenetár térképe és az
// erőforrások (szüneteltetés, csak éjszaka, lejátszás közben).

import { useEffect, useMemo, useRef, useState } from 'react';

import { errorText } from '../api/client';
import { useAnalysis, useLibraryMap, useReanalyze, useSettings, useUpdateSettings } from '../api/queries';
import type { AnalysisStatus, LibraryMap, Settings, SettingsPatch } from '../api/types';
import { Bars } from '../components/Logo';
import { Pending, SkelCard } from '../components/motion';
import { useErrorToast, useToast } from '../components/toast';
import { Alert, Button, Dialog, LoadError, PageHead, Toggle } from '../components/ui';
import { t } from '../i18n';
import { duration, num, percent, when } from '../lib/format';

type Feature = keyof AnalysisStatus['features'];
const FEATURES: Feature[] = ['tempo', 'key', 'loudness', 'mood', 'genre', 'similarity'];

/** A térkép színei a leggyakoribb műfajoknak (a többi szürke). */
const GENRE_COLORS = ['#F0C46A', '#F5906B', '#EC6F9B', '#A78BFA', '#60A5FA', '#4ADE80'];
const OTHER_COLOR = '#6B6B74';

const genreName = (g: string) => t.analysis.genres[g] ?? g;

/** A két szakasz együtt: minden számnak két lépése van. */
function overall(st: AnalysisStatus): number {
  const done = st.signal.done + st.signal.failed + st.model.done + st.model.failed;
  return percent(done, st.tracks * 2);
}

function Progress({ st }: { st: AnalysisStatus }) {
  const threads = st.workers.reduce((n, w) => n + Math.max(1, w.threads), 0);
  const pct = overall(st);
  const live = st.state === 'running';
  const details: string[] = [];
  if (st.tracks > 0) details.push(t.analysis.counts(num(st.model.done), num(st.tracks)));
  // Lejátszás közben nem áll meg, csak lassít: futás közben is látszik az oka.
  if (st.waiting && (st.state === 'waiting' || st.waiting === 'playback')) details.push(t.analysis.waits[st.waiting]);
  if (live && st.etaSeconds != null) details.push(st.etaSeconds < 60 ? t.analysis.almostDone : t.analysis.eta(duration(st.etaSeconds)));
  if (threads > 0) details.push(t.analysis.threads(threads));
  const failed = Math.max(st.signal.failed, st.model.failed);
  return (
    <div className={live ? 'card progress live an-prog' : 'card progress an-prog'} aria-live="polite">
      <div className="top">
        <Bars live={live} />
        <div className="what">
          <b>{st.tracks === 0 ? t.analysis.noTracks : t.analysis.states[st.state]}</b>
          <div className="m mt">{details.join(' · ')}</div>
        </div>
        {st.tracks > 0 && <div className="pct">{pct}%</div>}
      </div>
      {st.tracks > 0 && (
        <div className="bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct}>
          <i style={{ width: `${pct}%` }} />
        </div>
      )}
      {st.state === 'no_worker' && st.tracks > 0 && <Alert>{t.analysis.noWorkerText}</Alert>}
      {st.tracks > 0 && (
        <div className="an-sub m mt">
          <span>{t.analysis.stages(percent(st.signal.done + st.signal.failed, st.tracks), percent(st.model.done + st.model.failed, st.tracks))}</span>
          {failed > 0 && <span className="an-bad">{t.analysis.failed(num(failed))}</span>}
        </div>
      )}
      <div className="an-feats">
        {FEATURES.map((f) => {
          const p = percent(st.features[f], st.tracks);
          const [name, help] = t.analysis.features[f];
          return (
            <div className="an-feat" key={f}>
              <div className="an-fh">
                <b>{name}</b>
                <span className={p >= 100 ? 'm an-full' : 'm an-part'}>{p}%</span>
              </div>
              <div className="an-fs">{help}</div>
            </div>
          );
        })}
      </div>
      {st.workers.length > 0 && (
        <div className="an-workers">
          {st.workers.map((w) => (
            <div className="m mt" key={w.name}>
              <span className="dot" style={{ background: w.waiting ? 'var(--warn)' : 'var(--ok)' }} />
              {t.analysis.worker(w.name, w.threads, w.version)} · {t.analysis.seen(when(w.lastSeenAt))}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

const W = 420;
const H = 230;
const PAD = 6;

function LibraryMapCard({ live }: { live: boolean }) {
  const map = useLibraryMap(live);
  const colors = useMemo(() => {
    const c = new Map<string, string>();
    map.data?.genres.slice(0, GENRE_COLORS.length).forEach((g, i) => c.set(g.genre, GENRE_COLORS[i] ?? OTHER_COLOR));
    return c;
  }, [map.data]);
  const other = !!map.data && map.data.genres.length > GENRE_COLORS.length;
  return (
    <div className="card stack">
      <div className="ch">
        <h2>{t.analysis.map}</h2>
        <span className="k">{t.analysis.mapAxes}</span>
      </div>
      {map.isError && <LoadError error={map.error} onRetry={() => void map.refetch()} />}
      {map.isPending && (
        <Pending>
          <SkelCard rows={4} />
        </Pending>
      )}
      {map.data && map.data.points.length === 0 && <p className="mt" style={{ margin: 0, fontSize: 13 }}>{t.analysis.mapEmpty}</p>}
      {map.data && map.data.points.length > 0 && <MapPlot data={map.data} colors={colors} />}
      {map.data && map.data.points.length > 0 && (
        <div className="an-legend">
          {map.data.genres.slice(0, GENRE_COLORS.length).map((g) => (
            <span key={g.genre}>
              <i style={{ background: colors.get(g.genre) }} />
              {genreName(g.genre)}
            </span>
          ))}
          {other && (
            <span>
              <i style={{ background: OTHER_COLOR }} />
              {t.analysis.other}
            </span>
          )}
          <span className="m mt an-count">{t.analysis.mapSample(num(map.data.points.length), num(map.data.total))}</span>
        </div>
      )}
    </div>
  );
}

function MapPlot({ data, colors }: { data: LibraryMap; colors: Map<string, string> }) {
  const x = (e: number) => PAD + Math.min(1, Math.max(0, e)) * (W - 2 * PAD);
  const y = (v: number) => H - PAD - Math.min(1, Math.max(0, v)) * (H - 2 * PAD);
  const r = data.points.length > 800 ? 1.8 : data.points.length > 300 ? 2.4 : 3.2;
  return (
    <svg className="an-map" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={t.analysis.mapLabel}>
      <rect x="0.5" y="0.5" width={W - 1} height={H - 1} rx="10" className="an-frame" />
      <path d={`M${W / 2} 8V${H - 8}M8 ${H / 2}H${W - 8}`} className="an-cross" />
      <text x={12} y={H / 2 - 6} className="an-ax">{t.analysis.calm}</text>
      <text x={W - 12} y={H / 2 - 6} className="an-ax" textAnchor="end">{t.analysis.energetic}</text>
      <text x={W / 2 + 6} y={18} className="an-ax">{t.analysis.happy}</text>
      <text x={W / 2 + 6} y={H - 10} className="an-ax">{t.analysis.sad}</text>
      <g>
        {data.points.map((p) => (
          <circle
            key={p.trackId}
            cx={x(p.energy).toFixed(1)}
            cy={y(p.valence).toFixed(1)}
            r={r}
            fill={(p.genre && colors.get(p.genre)) || OTHER_COLOR}
            fillOpacity={0.85}
          />
        ))}
      </g>
    </svg>
  );
}

function Resources({ settings }: { settings: Settings }) {
  const update = useUpdateSettings();
  const toast = useToast();
  const errorToast = useErrorToast();
  const set = (patch: SettingsPatch, text: string) =>
    update.mutate(patch, { onSuccess: () => toast({ text }), onError: (e) => errorToast.show(errorText(e)) });
  return (
    <div className="card" style={{ padding: '20px 20px 8px' }}>
      <div className="ch">
        <h2>{t.analysis.resources}</h2>
      </div>
      <p className="mt" style={{ margin: '0 0 6px', fontSize: 13 }}>
        {t.analysis.resourcesInfo}
      </p>
      <div className="row">
        <div className="grow">
          <div>{t.analysis.nightOnly}</div>
          <div className="m mt" style={{ marginTop: 2, whiteSpace: 'normal' }}>
            {t.analysis.nightOnlyHelp}
          </div>
        </div>
        <span className="r">
          <Toggle
            on={settings.analysisNightOnly}
            disabled={update.isPending}
            label={t.analysis.nightOnly}
            onChange={(on) => set({ analysisNightOnly: on }, on ? t.analysis.nightOn : t.analysis.nightOff)}
          />
        </span>
      </div>
      <div className="row">
        <div className="grow">
          <div>{t.analysis.playback}</div>
          <div className="m mt" style={{ marginTop: 2, whiteSpace: 'normal' }}>
            {t.analysis.playbackHelp}
          </div>
        </div>
        <span className="r">
          <Toggle
            on={!settings.analysisDuringPlayback}
            disabled={update.isPending}
            label={t.analysis.playback}
            onChange={(on) => set({ analysisDuringPlayback: !on }, on ? t.analysis.playbackOn : t.analysis.playbackOff)}
          />
        </span>
      </div>
    </div>
  );
}

type AutomixKey = 'automixTempoMatch' | 'automixKeyMatch' | 'automixSkipAlbums';

/** Az admin „Automix alapértékek” kártyája: a szerver ezek szerint számolja az átmeneteket. */
function Automix({ settings }: { settings: Settings }) {
  const update = useUpdateSettings();
  const toast = useToast();
  const errorToast = useErrorToast();
  const rows: [AutomixKey, string, string][] = [
    ['automixTempoMatch', t.analysis.tempoMatch, t.analysis.tempoMatchHelp],
    ['automixKeyMatch', t.analysis.keyMatch, t.analysis.keyMatchHelp],
    ['automixSkipAlbums', t.analysis.skipAlbums, t.analysis.skipAlbumsHelp],
  ];
  return (
    <div className="card an-rec" style={{ padding: '20px 20px 8px', gap: 0 }}>
      <div className="ch">
        <svg width="24" height="24" viewBox="0 0 64 64" aria-hidden="true">
          <defs>
            <linearGradient id="an-automix" x1="0" y1="0" x2="1" y2="0">
              <stop offset="0" stopColor="var(--amber)" />
              <stop offset=".35" stopColor="var(--coral)" />
              <stop offset=".7" stopColor="var(--pink)" />
              <stop offset="1" stopColor="var(--violet)" />
            </linearGradient>
          </defs>
          <path d="M8 20 C26 20 38 44 56 44" fill="none" stroke="var(--t1)" strokeWidth="5" strokeLinecap="round" />
          <path d="M8 44 C26 44 38 20 56 20" fill="none" stroke="url(#an-automix)" strokeWidth="5" strokeLinecap="round" />
        </svg>
        <h2>{t.analysis.automix}</h2>
      </div>
      <p className="mt" style={{ margin: '12px 0 6px', fontSize: 13 }}>
        {t.analysis.automixInfo}
      </p>
      {rows.map(([key, label, help]) => (
        <div className="row" key={key}>
          <div className="grow">
            <div>{label}</div>
            <div className="m mt" style={{ marginTop: 2, whiteSpace: 'normal' }}>
              {help}
            </div>
          </div>
          <span className="r">
            <Toggle
              on={settings[key]}
              disabled={update.isPending}
              label={label}
              onChange={(on) =>
                update.mutate({ [key]: on } as SettingsPatch, {
                  onSuccess: () => toast({ text: t.analysis.automixSaved }),
                  onError: (e) => errorToast.show(errorText(e)),
                })
              }
            />
          </span>
        </div>
      ))}
    </div>
  );
}

type RecKey = 'recommendDiscovery' | 'recommendStrictness' | 'recommendArtistSpacing';

/** A szerver ugyanígy számolja: 1 + round(érték / 100 · 5). */
const spacingWindow = (v: number) => 1 + Math.round((v / 100) * 5);

function Slider({ id, label, lo, hi, value, valueText, onChange }: {
  id: string;
  label: string;
  lo: string;
  hi: string;
  value: number;
  valueText: string;
  onChange: (v: number) => void;
}) {
  return (
    <div className="an-slider">
      <label htmlFor={id}>{label}</label>
      <input
        id={id}
        className="an-range"
        type="range"
        min={0}
        max={100}
        step={5}
        value={value}
        aria-valuetext={valueText}
        style={{ ['--v' as string]: `${value}%` }}
        onChange={(e) => onChange(Number(e.target.value))}
      />
      <div className="an-ends" aria-hidden="true">
        <span>{lo}</span>
        <span>{hi}</span>
      </div>
    </div>
  );
}

function Recommender({ settings }: { settings: Settings }) {
  const update = useUpdateSettings();
  const toast = useToast();
  const errorToast = useErrorToast();
  const saved: Record<RecKey, number> = {
    recommendDiscovery: settings.recommendDiscovery,
    recommendStrictness: settings.recommendStrictness,
    recommendArtistSpacing: settings.recommendArtistSpacing,
  };
  const [draft, setDraft] = useState<Partial<Record<RecKey, number>>>({});
  const timer = useRef<number>(undefined);
  const value = (k: RecKey) => draft[k] ?? saved[k];

  // Húzás közben nem ment; fél másodperccel az utolsó mozdulat után egyben.
  useEffect(() => {
    const patch = Object.fromEntries(Object.entries(draft).filter(([k, v]) => saved[k as RecKey] !== v)) as SettingsPatch;
    if (Object.keys(patch).length === 0) return;
    window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      update.mutate(patch, {
        onSuccess: () => {
          setDraft({});
          toast({ text: t.analysis.recommenderSaved });
        },
        onError: (e) => {
          setDraft({});
          errorToast.show(errorText(e));
        },
      });
    }, 500);
    return () => window.clearTimeout(timer.current);
  }, [draft]);

  const set = (k: RecKey) => (v: number) => setDraft((d) => ({ ...d, [k]: v }));
  const discovery = value('recommendDiscovery');
  const strictness = value('recommendStrictness');
  const spacing = value('recommendArtistSpacing');
  return (
    <div className="card an-rec">
      <div className="ch">
        <svg width="24" height="24" viewBox="0 0 64 64" aria-hidden="true">
          <path d="M10 18 L27 32 L10 46 Z" fill="var(--t1)" stroke="var(--t1)" strokeWidth="3" strokeLinejoin="round" />
          <rect x="33" y="20" width="4.5" height="24" rx="2.25" fill="var(--amber)" />
          <rect x="40.5" y="23" width="4.5" height="18" rx="2.25" fill="var(--coral)" opacity=".85" />
          <rect x="48" y="26" width="4.5" height="12" rx="2.25" fill="var(--pink)" opacity=".7" />
          <rect x="55.5" y="29" width="4.5" height="6" rx="2.25" fill="var(--violet)" opacity=".55" />
        </svg>
        <h2>{t.analysis.recommender}</h2>
      </div>
      <p className="mt" style={{ margin: '-8px 0 0', fontSize: 13 }}>
        {t.analysis.recommenderInfo}
      </p>
      <Slider
        id="rec-discovery"
        label={t.analysis.discovery}
        lo={t.analysis.discoveryLo}
        hi={t.analysis.discoveryHi}
        value={discovery}
        valueText={`${discovery}% · ${discovery < 50 ? t.analysis.discoveryLo : t.analysis.discoveryHi}`}
        onChange={set('recommendDiscovery')}
      />
      <Slider
        id="rec-strictness"
        label={t.analysis.strictness}
        lo={t.analysis.strictnessLo}
        hi={t.analysis.strictnessHi}
        value={strictness}
        valueText={`${strictness}% · ${strictness < 50 ? t.analysis.strictnessLo : t.analysis.strictnessHi}`}
        onChange={set('recommendStrictness')}
      />
      <Slider
        id="rec-spacing"
        label={t.analysis.spacing}
        lo={t.analysis.spacingLo}
        hi={t.analysis.spacingHi}
        value={spacing}
        valueText={t.analysis.spacingValue(spacingWindow(spacing))}
        onChange={set('recommendArtistSpacing')}
      />
    </div>
  );
}

function ReanalyzeDialog({ tracks, onClose }: { tracks: number; onClose: () => void }) {
  const reanalyze = useReanalyze();
  const toast = useToast();
  return (
    <Dialog title={t.analysis.reanalyzeTitle} lead={t.analysis.reanalyzeText(num(tracks))} onClose={onClose} busy={reanalyze.isPending}>
      {reanalyze.error && <Alert tone="e">{errorText(reanalyze.error)}</Alert>}
      <div className="ft">
        <button type="button" className="btn" onClick={onClose} disabled={reanalyze.isPending} autoFocus>
          {t.common.cancel}
        </button>
        <Button
          className="btn pri"
          busy={reanalyze.isPending}
          busyText={t.analysis.reanalyzeBusy}
          onClick={() =>
            reanalyze.mutate(undefined, {
              onSuccess: () => {
                toast({ text: t.analysis.reanalyzed });
                onClose();
              },
            })
          }
        >
          {t.analysis.reanalyzeOk}
        </Button>
      </div>
    </Dialog>
  );
}

export function Analysis() {
  const status = useAnalysis();
  const settings = useSettings();
  const update = useUpdateSettings();
  const toast = useToast();
  const errorToast = useErrorToast();
  const [confirm, setConfirm] = useState(false);
  const paused = !!settings.data?.analysisPaused;
  const st = status.data;
  const actions = (
    <>
      <Button
        icon={paused ? 'scan' : 'stop'}
        disabled={!settings.data}
        busy={update.isPending}
        onClick={() =>
          update.mutate(
            { analysisPaused: !paused },
            { onSuccess: (s) => toast({ text: s.analysisPaused ? t.analysis.paused : t.analysis.resumed }), onError: (e) => errorToast.show(errorText(e)) },
          )
        }
      >
        {paused ? t.analysis.resume : t.analysis.pause}
      </Button>
      <Button icon="undo" disabled={!st || st.tracks === 0} onClick={() => setConfirm(true)}>
        {t.analysis.reanalyze}
      </Button>
    </>
  );
  return (
    <>
      <PageHead title={t.analysis.title} sub={t.analysis.sub} actions={actions} />
      {status.isError && <LoadError error={status.error} onRetry={() => void status.refetch()} />}
      {status.isPending && (
        <Pending>
          <SkelCard rows={4} />
        </Pending>
      )}
      {st && <Progress st={st} />}
      <div className="g2 wl" style={{ alignItems: 'start' }}>
        <LibraryMapCard live={st?.state === 'running'} />
        {settings.isError && <LoadError error={settings.error} onRetry={() => void settings.refetch()} />}
        {settings.data && (
          <div className="an-side">
            <Recommender settings={settings.data} />
            <Automix settings={settings.data} />
            <Resources settings={settings.data} />
          </div>
        )}
      </div>
      {confirm && st && <ReanalyzeDialog tracks={st.tracks} onClose={() => setConfirm(false)} />}
    </>
  );
}
