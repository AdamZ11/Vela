// Beállítások: ami minden felhasználóra érvényes: az online források (dalszövegek, metaadatok,
// előadói adatok) és a
// Vela Connect (az appok vezérlik egymást), a most csatlakozott eszközökkel.

import { errorText } from '../api/client';
import { useConnectCommand, useConnectSessions, useSettings, useUpdateSettings } from '../api/queries';
import type { ActiveDevice } from '../api/types';
import { Icon } from '../components/Icon';
import { Pending, SkelRows } from '../components/motion';
import { useErrorToast, useToast } from '../components/toast';
import { Button, Cover, LoadError, PageHead, Toggle } from '../components/ui';
import { t } from '../i18n';

function OnlineSources() {
  const settings = useSettings();
  const update = useUpdateSettings();
  const toast = useToast();
  const errorToast = useErrorToast();
  const setLyrics = (on: boolean) =>
    update.mutate(
      { onlineLyrics: on },
      {
        onSuccess: (s) => toast({ text: s.onlineLyrics ? t.settings.lyricsOn : t.settings.lyricsOff }),
        onError: (e) => errorToast.show(errorText(e)),
      },
    );
  const setMetadata = (on: boolean) =>
    update.mutate(
      { onlineMetadata: on },
      {
        onSuccess: (s) => toast({ text: s.onlineMetadata ? t.settings.metadataOn : t.settings.metadataOff }),
        onError: (e) => errorToast.show(errorText(e)),
      },
    );
  const setArtistInfo = (on: boolean) =>
    update.mutate(
      { onlineArtistInfo: on },
      {
        onSuccess: (s) => toast({ text: s.onlineArtistInfo ? t.settings.artistInfoOn : t.settings.artistInfoOff }),
        onError: (e) => errorToast.show(errorText(e)),
      },
    );
  return (
    <div className="card" style={{ padding: '20px 20px 8px' }}>
      <div className="ch">
        <h2>{t.settings.online}</h2>
      </div>
      <p className="mt" style={{ margin: '0 0 6px', fontSize: 13 }}>
        {t.settings.onlineInfo}
      </p>
      {settings.isError && <LoadError error={settings.error} onRetry={() => void settings.refetch()} />}
      {settings.isPending && (
        <Pending>
          <SkelRows rows={1} />
        </Pending>
      )}
      {settings.data && (
        <div className="row">
          <div className="grow">
            <div>{t.settings.lyrics}</div>
            <div className="m mt" style={{ marginTop: 2, whiteSpace: 'normal' }}>
              {t.settings.lyricsHelp}
            </div>
          </div>
          <span className="r">
            <Toggle on={settings.data.onlineLyrics} disabled={update.isPending} label={t.settings.lyrics} onChange={setLyrics} />
          </span>
        </div>
      )}
      {settings.data && (
        <div className="row">
          <div className="grow">
            <div>{t.settings.metadata}</div>
            <div className="m mt" style={{ marginTop: 2, whiteSpace: 'normal' }}>
              {t.settings.metadataHelp}
            </div>
          </div>
          <span className="r">
            <Toggle on={settings.data.onlineMetadata} disabled={update.isPending} label={t.settings.metadata} onChange={setMetadata} />
          </span>
        </div>
      )}
      {settings.data && (
        <div className="row">
          <div className="grow">
            <div>{t.settings.artistInfo}</div>
            <div className="m mt" style={{ marginTop: 2, whiteSpace: 'normal' }}>
              {t.settings.artistInfoHelp}
            </div>
          </div>
          <span className="r">
            <Toggle on={settings.data.onlineArtistInfo} disabled={update.isPending} label={t.settings.artistInfo} onChange={setArtistInfo} />
          </span>
        </div>
      )}
    </div>
  );
}

/** A Connect jele: vitorla, mellette a kisugárzó ívek (mint az appokban). */
function ConnectGlyph() {
  return (
    <svg width="24" height="24" viewBox="0 0 64 64" aria-hidden="true" fill="none" strokeLinecap="round">
      <path d="M14 50 L30 12 L30 50 Z" fill="var(--amber)" stroke="var(--amber)" strokeWidth="3" strokeLinejoin="round" />
      <path d="M38 28 a10 10 0 0 1 0 14" stroke="var(--t1)" strokeWidth="4" />
      <path d="M44 22 a18 18 0 0 1 0 26" stroke="var(--t1)" strokeWidth="4" opacity=".7" />
      <path d="M50 16 a26 26 0 0 1 0 38" stroke="var(--t1)" strokeWidth="4" opacity=".4" />
    </svg>
  );
}

function DeviceRow({ device }: { device: ActiveDevice }) {
  const command = useConnectCommand();
  const toast = useToast();
  const errorToast = useErrorToast();
  const st = device.state;
  const track = device.track;
  const state = !st || !track ? t.settings.connectIdle : st.playing ? `${track.title} · ${track.artist ?? ''}` : `${t.settings.connectPausedState} · ${track.title}`;
  return (
    <div className="row">
      {track ? <Cover id={track.cover} size={36} /> : <Icon name={device.platform === 'android' ? 'phone' : 'monitor'} />}
      <div className="grow">
        <div className="ell">
          {device.name} <span className="mt">· {device.username}</span>
        </div>
        <div className="m mt ell" style={{ marginTop: 2 }}>
          {[state, device.output, st?.format].filter(Boolean).join(' · ')}
        </div>
      </div>
      {st?.playing && (
        <span className="r">
          <Button
            className="btn sm"
            icon="stop"
            busy={command.isPending}
            onClick={() =>
              command.mutate(
                { device: device.id, command: { action: 'pause' } },
                { onSuccess: () => toast({ text: t.settings.connectPaused(device.name) }), onError: (e) => errorToast.show(errorText(e)) },
              )
            }
          >
            {t.settings.connectPause}
          </Button>
        </span>
      )}
    </div>
  );
}

function Connect() {
  const settings = useSettings();
  const update = useUpdateSettings();
  const on = settings.data?.connectEnabled ?? false;
  const devices = useConnectSessions(on);
  const toast = useToast();
  const errorToast = useErrorToast();
  const setOn = (v: boolean) =>
    update.mutate(
      { connectEnabled: v },
      {
        onSuccess: (s) => {
          toast({ text: s.connectEnabled ? t.settings.connectOn : t.settings.connectOff });
          void devices.refetch();
        },
        onError: (e) => errorToast.show(errorText(e)),
      },
    );
  return (
    <div className="card" style={{ padding: '20px 20px 8px' }}>
      <div className="ch" style={{ justifyContent: 'flex-start', gap: 10 }}>
        <ConnectGlyph />
        <h2>{t.settings.connect}</h2>
      </div>
      <p className="mt" style={{ margin: '12px 0 6px', fontSize: 13 }}>
        {t.settings.connectInfo}
      </p>
      {settings.data && (
        <div className="row">
          <div className="grow">
            <div>{t.settings.connectToggle}</div>
            <div className="m mt" style={{ marginTop: 2, whiteSpace: 'normal' }}>
              {t.settings.connectHelp}
            </div>
          </div>
          <span className="r">
            <Toggle on={on} disabled={update.isPending} label={t.settings.connectToggle} onChange={setOn} />
          </span>
        </div>
      )}
      {on && (
        <>
          <div className="row" style={{ paddingBottom: 4, fontSize: 11, letterSpacing: 1.5, textTransform: 'uppercase', color: 'var(--t3)' }}>
            {t.settings.connectDevices}
          </div>
          {devices.isError && <LoadError error={devices.error} onRetry={() => void devices.refetch()} />}
          {devices.data?.length === 0 && (
            <p className="mt" style={{ margin: '4px 0 12px', fontSize: 13 }}>
              {t.settings.connectNone}
            </p>
          )}
          {devices.data?.map((d) => <DeviceRow key={d.id} device={d} />)}
        </>
      )}
    </div>
  );
}

export function Settings() {
  return (
    <>
      <PageHead title={t.settings.title} sub={t.settings.sub} />
      <div className="g2" style={{ alignItems: 'start' }}>
        <OnlineSources />
        <Connect />
      </div>
    </>
  );
}
