import { QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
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
});
