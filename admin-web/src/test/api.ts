// Hamis Vela API a felület tesztjeihez: útvonal → válasz.

type Reply = { status?: number; body?: unknown };
type Handler = (body: unknown) => Reply | unknown;

export type Call = { method: string; path: string; body: unknown };

/** Útvonal → válasz: egy érték (200), `{ status, body }`, vagy egy függvény a kérés törzsével. */
export function mockApi(routes: Record<string, unknown>) {
  const calls: Call[] = [];
  const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
    const method = (init?.method ?? 'GET').toUpperCase();
    const path = String(input);
    const body = init?.body ? JSON.parse(String(init.body)) : undefined;
    calls.push({ method, path, body });
    const route = routes[`${method} ${path}`];
    if (route === undefined) return new Response(JSON.stringify({ error: { code: 'not_found', message: `nincs: ${method} ${path}` } }), { status: 404 });
    const out = typeof route === 'function' ? (route as Handler)(body) : route;
    const reply: Reply = out && typeof out === 'object' && ('status' in out || 'body' in out) ? (out as Reply) : { body: out };
    const status = reply.status ?? 200;
    return new Response(status === 204 || reply.body === undefined ? null : JSON.stringify(reply.body), { status });
  });
  vi.stubGlobal('fetch', fetchMock);
  return calls;
}

export const err = (status: number, code: string, message = code) => ({ status, body: { error: { code, message } } });

export const user = (over: Partial<Record<string, unknown>> = {}) => ({
  id: 1,
  username: 'peter',
  displayName: 'Péter',
  role: 'admin',
  mustChangePassword: false,
  disabled: false,
  createdAt: '2026-12-01T10:00:00Z',
  lastLoginAt: '2026-12-11T07:55:00Z',
  ...over,
});

export const session = (over: Partial<Record<string, unknown>> = {}) => ({
  id: 10,
  userId: 1,
  username: 'peter',
  kind: 'web',
  deviceName: 'Böngésző',
  client: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:146.0) Gecko/20100101 Firefox/146.0',
  createdAt: '2026-12-11T07:55:00Z',
  lastSeenAt: new Date().toISOString(),
  lastIp: '192.168.1.20',
  current: true,
  ...over,
});

/** Az admin oldalak adatai egy üres, frissen beállított szerverhez. */
export const emptyServer = {
  'GET /api/server': {
    name: 'vela-01',
    version: '0.1.0',
    uptimeSecs: 120,
    library: { artists: 0, albums: 0, versions: 0, tracks: 0, totalBytes: 0, durationMs: 0 },
    qualities: [],
  },
  'GET /api/scan': { running: null, last: null, dailyAt: '04:00', nextRunAt: null },
  'GET /api/folders': [],
  'GET /api/library/issues': {
    duplicates: [],
    missingCover: { count: 0, items: [] },
    untagged: { count: 0, items: [] },
    missingInfo: { count: 0, items: [] },
    unreadable: { count: 0, items: [] },
  },
  'GET /api/users': [user()],
  'GET /api/sessions': [session()],
  'GET /api/health': { status: 'ok', version: '0.1.0', name: 'vela-01' },
};
