import { QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import { createQueryClient } from './api/queries';
import { App } from './App';
import { emptyServer, err, mockApi, session, user } from './test/api';

function renderApp() {
  return render(
    <QueryClientProvider client={createQueryClient()}>
      <App />
    </QueryClientProvider>,
  );
}

beforeEach(() => history.replaceState(null, '', '/'));
afterEach(() => vi.unstubAllGlobals());

describe('belépés', () => {
  it('hibás jelszónál üzenet és a jelszó-visszaállítás módja', async () => {
    mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': err(401, 'unauthorized'),
      'POST /api/auth/login': err(401, 'invalid_credentials'),
    });
    renderApp();
    await userEvent.type(await screen.findByLabelText('Felhasználónév'), 'peter');
    await userEvent.type(screen.getByLabelText('Jelszó'), 'rossz-jelszo');
    await userEvent.click(screen.getByRole('button', { name: 'Belépés' }));
    expect(await screen.findByText('Hibás felhasználónév vagy jelszó.')).toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('Hibás felhasználónév vagy jelszó.');
    expect(screen.getByText(/reset-password peter/)).toBeInTheDocument();
    expect(screen.getByLabelText('Jelszó')).toHaveValue('');
  });

  it('üres mezőknél saját hibaszöveg, a kurzor az első hibás mezőbe ugrik, kérés nem megy ki', async () => {
    const calls = mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': err(401, 'unauthorized'),
    });
    renderApp();
    const name = await screen.findByLabelText('Felhasználónév');
    await userEvent.click(screen.getByRole('button', { name: 'Belépés' }));
    expect(await screen.findByText('Add meg a felhasználóneved.')).toBeInTheDocument();
    expect(screen.getByText('Add meg a jelszavad.')).toBeInTheDocument();
    expect(name).toHaveAttribute('aria-invalid', 'true');
    expect(name).toHaveClass('err');
    await waitFor(() => expect(name).toHaveFocus());
    expect(calls.some((c) => c.path === '/api/auth/login')).toBe(false);
    await userEvent.type(name, 'peter');
    expect(screen.queryByText('Add meg a felhasználóneved.')).not.toBeInTheDocument();
  });

  it('a hallgató üzenetet kap, és a munkamenete rögtön megszűnik', async () => {
    const calls = mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': err(401, 'unauthorized'),
      'POST /api/auth/login': { user: user({ id: 2, username: 'anna', displayName: 'Anna', role: 'listener' }), session: session({ userId: 2 }) },
      'POST /api/auth/logout': { status: 204 },
    });
    renderApp();
    await userEvent.type(await screen.findByLabelText('Felhasználónév'), 'anna');
    await userEvent.type(screen.getByLabelText('Jelszó'), 'jo-jelszo-123');
    await userEvent.click(screen.getByRole('button', { name: 'Belépés' }));
    expect(await screen.findByText('Szia, Anna!')).toBeInTheDocument();
    expect(calls.some((c) => c.method === 'POST' && c.path === '/api/auth/logout')).toBe(true);
    expect(calls.find((c) => c.path === '/api/auth/login')?.body).toMatchObject({ kind: 'web' });
  });

  it('ideiglenes jelszónál előbb csere, a belépési jelszót nem kéri újra', async () => {
    let state: 'out' | 'temp' | 'ok' = 'out';
    const calls = mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': () => (state === 'out' ? err(401, 'unauthorized') : { user: user({ mustChangePassword: state === 'temp' }), session: session() }),
      'POST /api/auth/login': () => {
        state = 'temp';
        return { user: user({ mustChangePassword: true }), session: session() };
      },
      'POST /api/me/password': () => {
        state = 'ok';
        return { status: 204 };
      },
    });
    renderApp();
    await userEvent.type(await screen.findByLabelText('Felhasználónév'), 'peter');
    await userEvent.type(screen.getByLabelText('Jelszó'), 'k7mq-x3pa-9rtn');
    await userEvent.click(screen.getByRole('button', { name: 'Belépés' }));
    expect(await screen.findByText('Új jelszó kell')).toBeInTheDocument();
    expect(screen.queryByLabelText('Jelenlegi jelszó')).not.toBeInTheDocument();
    await userEvent.type(screen.getByLabelText('Új jelszó'), 'peter');
    await userEvent.type(screen.getByLabelText('Új jelszó még egyszer'), 'peter');
    await userEvent.click(screen.getByRole('button', { name: 'Jelszó mentése és tovább' }));
    expect(await screen.findByText('A jelszó legalább 8 karakter legyen.')).toBeInTheDocument();
    await userEvent.clear(screen.getByLabelText('Új jelszó'));
    await userEvent.clear(screen.getByLabelText('Új jelszó még egyszer'));
    await userEvent.type(screen.getByLabelText('Új jelszó'), 'hosszu titkos mondat');
    await userEvent.type(screen.getByLabelText('Új jelszó még egyszer'), 'hosszu titkos mondat');
    await userEvent.click(screen.getByRole('button', { name: 'Jelszó mentése és tovább' }));
    await waitFor(() => expect(calls.find((c) => c.path === '/api/me/password')?.body).toEqual({ currentPassword: 'k7mq-x3pa-9rtn', newPassword: 'hosszu titkos mondat' }));
    expect(await screen.findByRole('heading', { name: 'Üdv a Velában, Péter!' })).toBeInTheDocument();
  });
});

describe('első beállítás', () => {
  it('a beállítókóddal létrejön az admin, és az első lépések nyílnak meg', async () => {
    const calls = mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: true },
      'POST /api/setup': (body: unknown) =>
        (body as { code: string }).code === 'h4tw-q8nc-3fza' ? { status: 201, body: { user: user(), session: session() } } : err(403, 'invalid_setup_code'),
    });
    renderApp();
    await userEvent.type(await screen.findByLabelText('Beállítókód'), 'rossz-kod');
    await userEvent.type(screen.getByLabelText('Felhasználónév'), 'peter');
    await userEvent.type(screen.getByLabelText('Jelszó'), 'hosszu titkos mondat');
    await userEvent.type(screen.getByLabelText('Jelszó még egyszer'), 'hosszu titkos mondat');
    await userEvent.click(screen.getByRole('button', { name: 'Admin létrehozása és belépés' }));
    expect(await screen.findByText(/Hibás beállítókód/)).toBeInTheDocument();
    await userEvent.clear(screen.getByLabelText('Beállítókód'));
    await userEvent.type(screen.getByLabelText('Beállítókód'), 'h4tw-q8nc-3fza');
    await userEvent.click(screen.getByRole('button', { name: 'Admin létrehozása és belépés' }));
    expect(await screen.findByText('Első lépések')).toBeInTheDocument();
    expect(calls.filter((c) => c.path === '/api/setup' && c.method === 'POST').at(-1)?.body).toMatchObject({ kind: 'web', username: 'peter' });
  });
});

describe('lejárt munkamenet', () => {
  it('egy 401-es válasz után a belépés jön, üzenettel', async () => {
    let expired = false;
    mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': () => (expired ? err(401, 'unauthorized') : { user: user(), session: session() }),
      'GET /api/me/sessions': () => (expired ? err(401, 'unauthorized') : [session()]),
    });
    history.replaceState(null, '', '/felhasznalok');
    renderApp();
    expect(await screen.findByRole('heading', { name: 'Felhasználók és eszközök' })).toBeInTheDocument();
    expired = true;
    await userEvent.click(screen.getByRole('link', { name: /saját fiók/ }));
    expect(await screen.findByText(/A munkamenet lejárt/)).toBeInTheDocument();
  });
});

describe('beállítások', () => {
  it('az online dalszövegek kapcsolója elmenti a beállítást', async () => {
    let onlineLyrics = false;
    const calls = mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': { user: user(), session: session() },
      'GET /api/settings': () => ({ onlineLyrics }),
      'PATCH /api/settings': (body: { onlineLyrics?: boolean }) => {
        onlineLyrics = body.onlineLyrics ?? onlineLyrics;
        return { onlineLyrics };
      },
    });
    history.replaceState(null, '', '/beallitasok');
    renderApp();
    const toggle = await screen.findByRole('switch', { name: 'Dalszövegek az LRCLIB-ről' });
    expect(toggle).toHaveAttribute('aria-checked', 'false');
    await userEvent.click(toggle);
    expect(await screen.findByText('Az online dalszövegek bekapcsolva.')).toBeInTheDocument();
    expect(calls.find((c) => c.method === 'PATCH')?.body).toEqual({ onlineLyrics: true });
    await waitFor(() => expect(toggle).toHaveAttribute('aria-checked', 'true'));
  });

  it('Vela Connect: a csatlakozott eszközök, szünet egy kattintással, kikapcsolás', async () => {
    let connectEnabled = true;
    const track = { id: 11, title: 'Partvonal', artist: 'Lidia Mare', album: 'Fekete tenger', durationSecs: 241, quality: 'hires', format: 'FLAC 24/96', cover: null };
    const calls = mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': { user: user(), session: session() },
      'GET /api/settings': () => ({ onlineLyrics: false, onlineMetadata: false, connectEnabled }),
      'PATCH /api/settings': (body: { connectEnabled?: boolean }) => {
        connectEnabled = body.connectEnabled ?? connectEnabled;
        return { onlineLyrics: false, onlineMetadata: false, connectEnabled };
      },
      'GET /api/connect/sessions': () =>
        connectEnabled
          ? [
              {
                id: 9,
                name: 'Nappali PC',
                platform: 'windows',
                output: 'Topping G5 · USB',
                userId: 1,
                username: 'adam',
                track,
                state: { revision: 1, index: 0, positionMs: 3000, playing: true, format: 'FLAC 24/96 · Bit-perfect' },
              },
            ]
          : [],
      'POST /api/connect/devices/9/command': null,
    });
    history.replaceState(null, '', '/beallitasok');
    renderApp();
    expect(await screen.findByText('Nappali PC')).toBeInTheDocument();
    expect(screen.getByText('Partvonal · Lidia Mare · Topping G5 · USB · FLAC 24/96 · Bit-perfect')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Szünet' }));
    expect(await screen.findByText('Szünet: Nappali PC.')).toBeInTheDocument();
    expect(calls.find((c) => c.path === '/api/connect/devices/9/command')?.body).toEqual({ action: 'pause' });

    await userEvent.click(screen.getByRole('switch', { name: 'Eszközök közti vezérlés és átadás' }));
    expect(await screen.findByText('A Vela Connect kikapcsolva. Az appok kapcsolatai bezárultak.')).toBeInTheDocument();
    expect(calls.find((c) => c.method === 'PATCH')?.body).toEqual({ connectEnabled: false });
    await waitFor(() => expect(screen.queryByText('Nappali PC')).not.toBeInTheDocument());
  });
});

describe('metaadatok', () => {
  const RELEASE = '11111111-1111-4111-8111-111111111111';
  const GROUP = '33333333-3333-4333-8333-333333333333';
  const summary = {
    id: 5,
    title: 'Fekete tenger',
    artist: { id: 2, name: 'Lidia Mare' },
    year: null,
    genre: null,
    format: 'FLAC 24/96',
    quality: 'hires',
    sampleRate: 96000,
    bits: 24,
    dsd: false,
    channels: 2,
    trackCount: 2,
    durationMs: 539000,
    versionCount: 1,
    cover: null,
    addedAt: '2026-12-01T10:00:00Z',
    missing: ['cover', 'year', 'genre'],
    edited: false,
  };
  const track = (id: number, no: number, title: string) => ({
    id,
    discNo: 1,
    trackNo: no,
    title,
    artist: 'Lidia Mare',
    format: 'FLAC 24/96',
    quality: 'hires',
    durationMs: 298000,
    fileName: `0${no}.flac`,
    edited: false,
  });
  const album = {
    id: 5,
    title: 'Fekete tenger',
    artist: 'Lidia Mare',
    year: null,
    genre: null,
    label: null,
    catalogNumber: null,
    musicbrainzReleaseId: null,
    releaseType: 'album',
    cover: null,
    coverWidth: null,
    coverHeight: null,
    coverSource: null,
    coverFile: null,
    dir: 'E:\\Zenetár\\Lidia Mare\\2021 - Fekete tenger',
    fileCount: 2,
    totalBytes: 220_000_000,
    versionCount: 1,
    missing: ['cover', 'year', 'genre'],
    editedFields: [],
    editedAt: null,
    tracks: [track(51, 1, 'Partvonal'), track(52, 2, 'So es szel')],
  };
  const routes = (onlineMetadata: boolean) => ({
    ...emptyServer,
    'GET /api/setup': { needed: false },
    'GET /api/me': { user: user(), session: session() },
    'GET /api/settings': { onlineLyrics: false, onlineMetadata },
    'GET /api/metadata/albums?filter=incomplete&limit=100': { items: [summary], total: 1, all: 3, incomplete: 1, edited: 0 },
    'GET /api/metadata/albums/5': album,
    'PUT /api/metadata/albums/5': (body: Record<string, unknown>) => ({ ...album, ...body, missing: [], editedFields: ['year', 'genre'], editedAt: new Date().toISOString() }),
  });

  it('a hiányos album adatai javíthatók; a hibás évszám nem megy ki', async () => {
    const calls = mockApi(routes(false));
    history.replaceState(null, '', '/metaadatok/5');
    renderApp();
    expect(await screen.findByRole('heading', { name: 'Fekete tenger', level: 2 })).toBeInTheDocument();
    expect(screen.getByText(/Hiányzik a borító, az év és a műfaj\./)).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Hiányos/ })).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByRole('link', { name: /Fekete tenger/ })).toHaveAttribute('aria-current', 'page');
    expect(screen.getByLabelText('Műfaj')).toHaveClass('warn');

    await userEvent.type(screen.getByLabelText('Év'), '21');
    await userEvent.click(screen.getByRole('button', { name: 'Mentés' }));
    expect(await screen.findByText('Négyjegyű évszám legyen (1000–2100).')).toBeInTheDocument();
    expect(calls.some((c) => c.method === 'PUT')).toBe(false);

    await userEvent.clear(screen.getByLabelText('Év'));
    await userEvent.type(screen.getByLabelText('Év'), '2021');
    await userEvent.type(screen.getByLabelText('Műfaj'), 'Jazz');
    expect(screen.getByRole('radio', { name: 'Album' })).toHaveAttribute('aria-checked', 'true');
    await userEvent.click(screen.getByRole('radio', { name: 'Koncertalbum' }));
    await userEvent.click(screen.getByRole('button', { name: 'Mentés' }));
    expect(await screen.findByText('Elmentve.')).toBeInTheDocument();
    expect(calls.find((c) => c.method === 'PUT')?.body).toEqual({
      title: 'Fekete tenger',
      artist: 'Lidia Mare',
      year: 2021,
      genre: 'Jazz',
      label: null,
      catalogNumber: null,
      musicbrainzReleaseId: null,
      releaseType: 'live',
      coverUpload: null,
      coverMusicbrainz: null,
      tracks: [],
    });
  });

  it('online egyeztetés: a kiválasztott kiadás kitölti az adatokat, a számokat és a borítót', async () => {
    const calls = mockApi({
      ...routes(true),
      'GET /api/metadata/albums/5/matches?title=Fekete+tenger&artist=Lidia+Mare': [
        { id: RELEASE, title: 'Fekete tenger', artist: 'Lidia Mare', date: '2021-03-05', year: 2021, country: 'HU', label: 'Mélytenger Records', catalogNumber: 'MT-021', format: 'CD', trackCount: 2, score: 100, releaseType: 'ep' },
      ],
      [`GET /api/metadata/releases/${RELEASE}`]: {
        id: RELEASE,
        releaseGroupId: GROUP,
        title: 'Fekete tenger',
        artist: 'Lidia Mare',
        year: 2021,
        genre: 'Jazz, Ambient',
        label: 'Mélytenger Records',
        catalogNumber: 'MT-021',
        releaseType: 'ep',
        tracks: [
          { disc: 1, number: 1, title: 'Partvonal', artist: 'Lidia Mare', lengthMs: 298000 },
          { disc: 1, number: 2, title: 'Só és szél', artist: 'Lidia Mare', lengthMs: 241000 },
        ],
      },
    });
    history.replaceState(null, '', '/metaadatok/5');
    renderApp();
    await userEvent.click(await screen.findByRole('button', { name: 'Online egyeztetés' }));
    expect(await screen.findByText(/EP · 2021-03-05 · HU · CD · Mélytenger Records/)).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Kiválasztás' }));
    expect(await screen.findByText('Kitöltve a MusicBrainz alapján.')).toBeInTheDocument();
    expect(screen.getByLabelText('Műfaj')).toHaveValue('Jazz, Ambient');
    expect(screen.getByLabelText('Kiadó')).toHaveValue('Mélytenger Records');
    expect(screen.getByLabelText('2. szám címe')).toHaveValue('Só és szél');
    expect(screen.getByText('új · Cover Art Archive')).toBeInTheDocument();

    await userEvent.click(screen.getByRole('button', { name: 'Mentés' }));
    await waitFor(() => expect(calls.some((c) => c.method === 'PUT')).toBe(true));
    expect(calls.find((c) => c.method === 'PUT')?.body).toMatchObject({
      year: 2021,
      genre: 'Jazz, Ambient',
      label: 'Mélytenger Records',
      catalogNumber: 'MT-021',
      musicbrainzReleaseId: RELEASE,
      releaseType: 'ep',
      coverMusicbrainz: { releaseId: RELEASE, releaseGroupId: GROUP },
      tracks: [{ id: 52, title: 'Só és szél', artist: 'Lidia Mare' }],
    });
  });

  it('a visszaállítás után a fájlok adatai látszanak', async () => {
    let edited = true;
    const calls = mockApi({
      ...routes(false),
      'GET /api/metadata/albums/5': () =>
        edited ? { ...album, year: 2021, missing: ['cover', 'genre'], editedFields: ['year'], editedAt: new Date().toISOString() } : album,
      'DELETE /api/metadata/albums/5': () => {
        edited = false;
        return { albumId: 5, scanStarted: false };
      },
    });
    history.replaceState(null, '', '/metaadatok/5');
    renderApp();
    expect(await screen.findByLabelText('Év')).toHaveValue('2021');
    await userEvent.click(screen.getByRole('button', { name: 'Visszaállítás a fájlok szerint' }));
    await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Visszaállítás a fájlok szerint' }));
    expect(await screen.findByText(/újraolvasta a mappát/)).toBeInTheDocument();
    await waitFor(() => expect(screen.getByLabelText('Év')).toHaveValue(''));
    expect(calls.filter((c) => c.method === 'DELETE')).toHaveLength(1);
  });

  it('kikapcsolt online forrásnál a szerver nem kérdez, a beállításokhoz visz', async () => {
    const calls = mockApi(routes(false));
    history.replaceState(null, '', '/metaadatok/5');
    renderApp();
    await userEvent.click(await screen.findByRole('button', { name: 'Online egyeztetés' }));
    expect(await screen.findByText('Az online metaadatok ki vannak kapcsolva.')).toBeInTheDocument();
    expect(within(screen.getByRole('dialog')).getByRole('link', { name: 'Beállítások' })).toHaveAttribute('href', '/beallitasok');
    expect(calls.some((c) => c.path.includes('/matches'))).toBe(false);
  });
});

describe('frissítés', () => {
  const info = (over: Partial<Record<string, unknown>> = {}) => ({
    current: '0.1.0',
    latest: '0.1.1',
    updateAvailable: true,
    notes: '## Vela szerver 0.1.1\n\n- **gyorsabb** szkennelés\n- javítások',
    publishedAt: '2026-12-13T12:00:00Z',
    releaseUrl: 'https://github.com/AdamZ11/Vela/releases/tag/server-v0.1.1',
    checkedAt: new Date().toISOString(),
    checkError: null,
    mode: 'binary',
    modeNote: null,
    status: { phase: 'available', percent: null, message: null },
    command: null,
    helper: null,
    ...over,
  });

  it('új verziónál jelez a menü, a jegyzet látszik, és a frissítés után az új verzióra vár', async () => {
    let started = false;
    const calls = mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': { user: user(), session: session() },
      // A válasz `status` mezője miatt a törzs külön kell (különben a hamis API válaszkódnak venné).
      'GET /api/update': () => ({ body: started ? info({ status: { phase: 'restarting', percent: null, message: 'A 0.1.1 telepítve; a szerver újraindul.' } }) : info() }),
      'POST /api/update': () => {
        started = true;
        return { status: 202, body: info({ status: { phase: 'downloading', percent: 0, message: null } }) };
      },
      'GET /api/health': () => ({ body: { status: 'ok', version: started ? '0.1.1' : '0.1.0', name: 'vela-01', transcoding: [] } }),
    });
    history.replaceState(null, '', '/frissites');
    renderApp();
    expect(await screen.findByRole('status', { name: 'Új verzió érhető el' })).toBeInTheDocument();
    expect(await screen.findByText('Vela szerver 0.1.1')).toBeInTheDocument();
    expect(screen.getByText('gyorsabb').tagName).toBe('B');
    await userEvent.click(screen.getByRole('button', { name: 'Frissítés 0.1.1-ra' }));
    const dialog = await screen.findByRole('dialog');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Frissítés' }));
    expect(calls.some((c) => c.method === 'POST' && c.path === '/api/update')).toBe(true);
    expect(await screen.findByText('Letöltés…')).toBeInTheDocument();
    expect(await screen.findByText('Várakozás a szerverre (0.1.1)…', {}, { timeout: 3_000 })).toBeInTheDocument();
    expect(await screen.findByText('A szerver a 0.1.1 verzióval fut.', {}, { timeout: 5_000 })).toBeInTheDocument();
    expect(calls.filter((c) => c.path === '/api/health').length).toBeGreaterThan(0);
  }, 15_000);

  it('Dockerben, segédtároló nélkül a kézi parancsot mutatja', async () => {
    mockApi({
      ...emptyServer,
      'GET /api/setup': { needed: false },
      'GET /api/me': { user: user(), session: session() },
      'GET /api/update': { body: info({ mode: 'docker-manual', modeNote: 'A frissítő segédtároló nincs beállítva.', command: 'docker compose pull server && docker compose up -d' }) },
    });
    history.replaceState(null, '', '/frissites');
    renderApp();
    expect(await screen.findByText('docker compose pull server && docker compose up -d')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Frissítés 0.1.1-ra' })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Másolás' })).toBeInTheDocument();
  });
});
