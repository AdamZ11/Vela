// Az animációk közös beállításai. A tempó „visszafogott”: rövid mozgások, rugózás nélkül.
// Ahol a rendszer csökkentett mozgást kér (vagy nincs Web Animations, pl. a tesztekben), minden azonnal a helyére kerül.

import { useCallback, useEffect, useRef, useState } from 'react';

/** Időtartam-szorzó; a CSS-ben ugyanez a `--k`. */
export const K = 0.65;
export const EASE = 'cubic-bezier(.2,.8,.2,1)';
export const EASE_IN = 'cubic-bezier(.4,0,1,1)';
export const ms = (n: number): number => n * K;

/** Mehet-e animáció. */
export function motionOk(): boolean {
  if (typeof document === 'undefined' || typeof document.body?.animate !== 'function') return false;
  return !window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
}

/** Felfutó szám: az előző értéktől (először nulláról) lassulva fut fel az újig. */
export function useCountUp(target: number, duration = 1100): number {
  const [shown, setShown] = useState(() => (motionOk() ? 0 : target));
  const current = useRef(shown);
  useEffect(() => {
    const from = current.current;
    if (from === target) return;
    if (!motionOk()) {
      current.current = target;
      setShown(target);
      return;
    }
    const start = performance.now() + ms(120);
    let frame = 0;
    const step = (now: number) => {
      const p = Math.min(1, Math.max(0, (now - start) / ms(duration)));
      const v = p === 1 ? target : from + (target - from) * (1 - (1 - p) ** 3);
      current.current = v;
      setShown(v);
      if (p < 1) frame = requestAnimationFrame(step);
    };
    frame = requestAnimationFrame(step);
    return () => cancelAnimationFrame(frame);
  }, [target, duration]);
  return shown;
}

export type PresenceState = 'idle' | 'enter' | 'leave';
export type Presence<T> = { key: string; item: T; state: PresenceState };

const sameItems = <T,>(a: readonly T[], b: readonly T[]) => a.length === b.length && a.every((x, i) => x === b[i]);

function merge<T>(prev: Presence<T>[], items: readonly T[], keyOf: (item: T) => string): Presence<T>[] {
  const fresh = prev.every((e) => e.state === 'leave');
  const next: Presence<T>[] = items.map((item) => {
    const key = keyOf(item);
    const old = prev.find((e) => e.key === key);
    const state: PresenceState = !old ? (fresh ? 'idle' : 'enter') : old.state === 'leave' ? 'enter' : old.state;
    return { key, item, state };
  });
  // Ami kikerült, a helyén marad, amíg el nem tűnik.
  const keys = new Set(next.map((e) => e.key));
  let at = 0;
  for (const old of prev) {
    if (keys.has(old.key)) {
      at = next.findIndex((e) => e.key === old.key) + 1;
      continue;
    }
    next.splice(at, 0, { ...old, state: 'leave' });
    at += 1;
  }
  return next;
}

/** Lista, amelyből a kikerült elemek nem tűnnek el azonnal: `leave` állapotban maradnak, amíg
 *  az eltűnésük lefut (`gone`), az újonnan érkezők pedig `enter` állapotot kapnak. */
export function usePresence<T>(items: readonly T[], keyOf: (item: T) => string): [Presence<T>[], (key: string) => void] {
  const [state, setState] = useState(() => ({ items, list: items.map((item): Presence<T> => ({ key: keyOf(item), item, state: 'idle' })) }));
  let list = state.list;
  if (!sameItems(state.items, items)) {
    list = merge(state.list, items, keyOf);
    setState({ items, list });
  }
  const gone = useCallback(
    (key: string) => setState((s) => ({ ...s, list: s.list.filter((e) => !(e.key === key && e.state === 'leave')) })),
    [],
  );
  return [list, gone];
}
