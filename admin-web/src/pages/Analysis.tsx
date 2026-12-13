// Zeneelemzés: hol tart az elemző, mit tud már a szerver a számokról, a zenetár térképe és az
// erőforrások (szüneteltetés, csak éjszaka, lejátszás közben).

import { useMemo, useState } from 'react';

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
  if (st.state === 'waiting' && st.waiting) details.push(t.analysis.waits[st.waiting]);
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
        {settings.data && <Resources settings={settings.data} />}
      </div>
      {confirm && st && <ReanalyzeDialog tracks={st.tracks} onClose={() => setConfirm(false)} />}
    </>
  );
}
