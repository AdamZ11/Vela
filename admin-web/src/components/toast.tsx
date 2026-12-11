// Felugró üzenet a képernyő tetején, középen („sziget”): egyszerre egy látszik, az új lecseréli a régit.
// Terv: design/tervek/ertesitesek-otletek.html, B változat.

import { createContext, useCallback, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState, type AnimationEvent, type CSSProperties, type ReactNode } from 'react';

import { t } from '../i18n';
import { Icon, type IconName } from './Icon';

export type ToastTone = 'ok' | 'info' | 'warn' | 'error';

export type ToastInput = {
  text: ReactNode;
  /** Halványabb kiegészítés a szöveg után („· 2 verzió”). */
  detail?: ReactNode;
  tone?: ToastTone;
  action?: { label: string; icon?: IconName; run: () => void };
  /** Meddig marad (ms); null: amíg be nem zárják. Alapból a fajtától függ. */
  ms?: number | null;
};

type Item = ToastInput & { id: number; leaving: boolean };

/** A hiba marad, amíg be nem zárják: gyakran teendő van vele. */
const STAY: Record<ToastTone, number | null> = { ok: 5000, info: 6000, warn: 8000, error: null };
/** A visszavonható művelet tovább marad, hogy legyen idő meggondolni. */
const WITH_ACTION_MS = 10_000;

export function toastDuration(toast: ToastInput): number | null {
  if (toast.ms !== undefined) return toast.ms;
  const tone = toast.tone ?? 'ok';
  if (toast.action && tone !== 'error') return WITH_ACTION_MS;
  return STAY[tone];
}

/** Megjeleníti az üzenetet; a visszaadott függvény bezárja (ha még látszik). */
type Show = (toast: ToastInput) => () => void;

const ToastContext = createContext<Show>(() => () => {});

export const useToast = () => useContext(ToastContext);

/** Egy űrlap szerverhibája szigetben: az új hiba lecseréli a régit, és ha az űrlap eltűnik
 *  (pl. sikeres belépés után), a hiba is bezárul. */
export function useErrorToast() {
  const toast = useToast();
  const close = useRef<(() => void) | null>(null);
  useEffect(() => () => close.current?.(), []);
  return useMemo(
    () => ({
      show: (text: ReactNode) => {
        close.current?.();
        close.current = toast({ text, tone: 'error' });
      },
      clear: () => {
        close.current?.();
        close.current = null;
      },
    }),
    [toast],
  );
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<Item[]>([]);
  const seq = useRef(0);
  const leave = useCallback((id: number) => setItems((cur) => cur.map((i) => (i.id === id && !i.leaving ? { ...i, leaving: true } : i))), []);
  const show = useCallback<Show>(
    (toast) => {
      seq.current += 1;
      const id = seq.current;
      setItems((cur) => [...cur.map((i) => (i.leaving ? i : { ...i, leaving: true })), { ...toast, id, leaving: false }]);
      return () => leave(id);
    },
    [leave],
  );
  const gone = useCallback((id: number) => setItems((cur) => cur.filter((i) => i.id !== id)), []);
  return (
    <ToastContext.Provider value={show}>
      {children}
      <div className="isles" aria-live="polite">
        {items.map((i) => (
          <Island key={i.id} item={i} onClose={() => leave(i.id)} onGone={() => gone(i.id)} />
        ))}
      </div>
    </ToastContext.Provider>
  );
}

const GLYPH: Record<ToastTone, ReactNode> = {
  ok: (
    <svg className="i draw" width={16} height={16} viewBox="0 0 24 24" aria-hidden="true" style={{ strokeWidth: 2.2 }}>
      <path pathLength={1} d="m5 12 5 5L20 7" />
    </svg>
  ),
  info: (
    <svg className="i" width={16} height={16} viewBox="0 0 24 24" aria-hidden="true" style={{ strokeWidth: 2.4 }}>
      <path d="M12 11v6M12 7.2v.4" />
    </svg>
  ),
  warn: (
    <svg className="i" width={16} height={16} viewBox="0 0 24 24" aria-hidden="true" style={{ strokeWidth: 2.4 }}>
      <path d="M12 6.5v7M12 17.2v.4" />
    </svg>
  ),
  error: <Icon name="x" size={15} style={{ strokeWidth: 2.4 }} />,
};

const reducedMotion = () => typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

function Island({ item, onClose, onGone }: { item: Item; onClose: () => void; onGone: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const tone = item.tone ?? 'ok';
  const ms = toastDuration(item);
  const gone = useRef(onGone);
  gone.current = onGone;

  // Távozáskor ponttá húzódik össze, aztán felfelé elhalványul.
  useLayoutEffect(() => {
    if (!item.leaving) return;
    const el = ref.current;
    if (!el || typeof el.animate !== 'function') {
      gone.current();
      return;
    }
    const calm = reducedMotion();
    const width = el.offsetWidth;
    const anim = el.animate(
      calm
        ? [{ opacity: 1 }, { opacity: 0 }]
        : [
            { maxWidth: `${width}px`, opacity: 1, transform: 'none' },
            { maxWidth: '46px', opacity: 1, transform: 'none', offset: 0.55 },
            { maxWidth: '46px', opacity: 0, transform: 'translateY(-24px) scale(.5)' },
          ],
      { duration: calm ? 150 : 520, easing: 'cubic-bezier(.4,0,.2,1)', fill: 'forwards' },
    );
    anim.onfinish = () => gone.current();
    return () => anim.cancel();
  }, [item.leaving]);

  const onAnimationEnd = (e: AnimationEvent) => {
    if (e.animationName === 'isle-ring') onClose();
    else if (e.target === ref.current) setOpen(true);
  };

  return (
    <div
      ref={ref}
      className={`isle ${tone}${open ? ' open' : ''}${item.leaving ? ' out' : ''}`}
      role={tone === 'error' ? 'alert' : undefined}
      onAnimationEnd={onAnimationEnd}
    >
      <span className={ms ? 'ring run' : 'ring'} style={ms ? ({ '--ms': `${ms}ms` } as CSSProperties) : undefined}>
        {GLYPH[tone]}
      </span>
      <span className="tx">
        <b>{item.text}</b>
        {item.detail != null && <span className="s"> · {item.detail}</span>}
      </span>
      {item.action && (
        <button
          type="button"
          className="act"
          onClick={() => {
            onClose();
            item.action?.run();
          }}
        >
          {item.action.icon && <Icon name={item.action.icon} size={14} />}
          {item.action.label}
        </button>
      )}
      {!ms && (
        <button type="button" className="x" onClick={onClose} aria-label={t.common.close}>
          <Icon name="x" size={14} />
        </button>
      )}
    </div>
  );
}
