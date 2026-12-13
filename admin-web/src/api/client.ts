// Hívások a Vela API-hoz. A webes munkamenet HttpOnly sütiben van, így a kérésekhez nem kell
// tokent kezelni; a felület és az API ugyanarról a címről jön.

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
    this.name = 'ApiError';
  }
}

export const NETWORK_ERROR = 'A szerver nem érhető el. Fut a Vela szerver?';

type Handlers = {
  /** Lejárt vagy visszavont munkamenet: a felület a belépéshez ugrik. */
  unauthorized: () => void;
  /** Megváltozott a jogosultság (pl. egy másik admin lefokozta): a felület újra lekéri a fiókot. */
  forbidden: () => void;
};

let handlers: Handlers | null = null;

export function setAuthHandlers(h: Handlers | null): void {
  handlers = h;
}

type Options = {
  /** A 401-es válasz nem jelent lejárt munkamenetet (pl. belépés, első betöltés). */
  allow401?: boolean;
};

export async function api<T>(method: string, path: string, body?: unknown, opts: Options = {}): Promise<T> {
  let res: Response;
  // Egy fájl (pl. feltöltött borító) nyersen megy, minden más JSON-ként.
  const raw = body instanceof Blob;
  const type = raw ? body.type || 'application/octet-stream' : 'application/json';
  try {
    res = await fetch(path, {
      method,
      credentials: 'same-origin',
      headers: body === undefined ? { accept: 'application/json' } : { accept: 'application/json', 'content-type': type },
      body: body === undefined ? undefined : raw ? body : JSON.stringify(body),
    });
  } catch {
    throw new ApiError(0, 'network', NETWORK_ERROR);
  }
  const text = res.status === 204 ? '' : await res.text();
  let data: unknown;
  try {
    data = text ? JSON.parse(text) : undefined;
  } catch {
    data = undefined;
  }
  if (!res.ok) {
    const err = (data as { error?: { code?: string; message?: string } } | undefined)?.error;
    if (res.status === 401 && !opts.allow401) handlers?.unauthorized();
    if (res.status === 403 && (err?.code === 'forbidden' || err?.code === 'password_change_required')) handlers?.forbidden();
    throw new ApiError(res.status, err?.code ?? 'error', err?.message ?? `Váratlan válasz a szervertől (HTTP ${res.status}).`);
  }
  return data as T;
}

/** A hiba szövege a felhasználónak. */
export function errorText(e: unknown): string {
  if (e instanceof ApiError) return e.message;
  return e instanceof Error ? e.message : String(e);
}
