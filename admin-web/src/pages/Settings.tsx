// Beállítások: ami minden felhasználóra érvényes. Egyelőre az online források (dalszövegek, metaadatok).

import { errorText } from '../api/client';
import { useSettings, useUpdateSettings } from '../api/queries';
import { Pending, SkelRows } from '../components/motion';
import { useErrorToast, useToast } from '../components/toast';
import { LoadError, PageHead, Toggle } from '../components/ui';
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
    </div>
  );
}

export function Settings() {
  return (
    <>
      <PageHead title={t.settings.title} sub={t.settings.sub} />
      <div className="g2" style={{ alignItems: 'start' }}>
        <OnlineSources />
      </div>
    </>
  );
}
