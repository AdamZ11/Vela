// Mozgó elemek: összecsukódó kártya és sor, pörgő számláló, csillogó vázlat betöltéskor.

import { createElement, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';

import { t } from '../i18n';
import { num } from '../lib/format';
import { EASE, motionOk, ms, type PresenceState } from '../lib/motion';

const gapOf = (el: HTMLElement) => parseFloat(getComputedStyle(el.parentElement ?? el).rowGap) || 0;

/** Félrecsúszik és elhalványul, aztán (ha nem táblasor) a helye is összecsukódik. */
async function collapse(el: HTMLElement, row: boolean): Promise<void> {
  const cs = getComputedStyle(el);
  const box = {
    height: `${el.offsetHeight}px`,
    paddingTop: cs.paddingTop,
    paddingBottom: cs.paddingBottom,
    borderTopWidth: cs.borderTopWidth,
    borderBottomWidth: cs.borderBottomWidth,
    marginBottom: '0px',
  };
  const gap = gapOf(el);
  await el.animate([{ opacity: 1, transform: 'none' }, { opacity: 0, transform: 'translateX(-28px) scale(.98)' }], {
    duration: ms(240),
    easing: 'ease-in',
    fill: 'forwards',
  }).finished;
  if (row) return;
  el.style.overflow = 'hidden';
  await el.animate(
    [box, { height: '0px', paddingTop: '0px', paddingBottom: '0px', borderTopWidth: '0px', borderBottomWidth: '0px', marginBottom: `${-gap}px` }],
    { duration: ms(300), easing: 'cubic-bezier(.4,0,.2,1)', fill: 'forwards' },
  ).finished;
}

/** Visszaérkezéskor (pl. visszavonás után) kinyílik a helye, aztán előtűnik. */
function expand(el: HTMLElement, row: boolean) {
  if (row) {
    el.animate([{ opacity: 0, transform: 'translateX(-12px)' }, { opacity: 1, transform: 'none' }], { duration: ms(360), easing: EASE });
    return;
  }
  const cs = getComputedStyle(el);
  const open = {
    height: `${el.offsetHeight}px`,
    paddingTop: cs.paddingTop,
    paddingBottom: cs.paddingBottom,
    borderTopWidth: cs.borderTopWidth,
    borderBottomWidth: cs.borderBottomWidth,
    marginBottom: '0px',
    overflow: 'hidden',
  };
  const shut = { height: '0px', paddingTop: '0px', paddingBottom: '0px', borderTopWidth: '0px', borderBottomWidth: '0px', marginBottom: `${-gapOf(el)}px`, overflow: 'hidden' };
  el.animate([{ ...shut, opacity: 0 }, { ...open, opacity: 0, offset: 0.6 }, { ...open, opacity: 1 }], { duration: ms(520), easing: EASE });
}

/** Egy lista eleme (kártya vagy táblasor), ami animálva tűnik el és jelenik meg újra (`usePresence`). */
export function Collapse({
  state,
  onGone,
  as = 'div',
  className,
  style,
  children,
}: {
  state: PresenceState;
  onGone: () => void;
  as?: 'div' | 'tr';
  className?: string;
  style?: CSSProperties;
  children: ReactNode;
}) {
  const ref = useRef<HTMLElement>(null);
  const gone = useRef(onGone);
  gone.current = onGone;
  const before = useRef<PresenceState | null>(null);
  useLayoutEffect(() => {
    const el = ref.current;
    const prev = before.current;
    before.current = state;
    const row = as === 'tr';
    if (state === 'leave') {
      if (!el || !motionOk()) {
        gone.current();
        return;
      }
      let live = true;
      collapse(el, row).then(
        () => live && gone.current(),
        () => undefined,
      );
      return () => {
        live = false;
        el.getAnimations().forEach((a) => a.cancel());
        el.style.overflow = '';
      };
    }
    if (state === 'enter' && (prev === null || prev === 'leave') && el && motionOk()) expand(el, row);
  }, [state, as]);
  const leaving = state === 'leave';
  return createElement(as, { ref, className, style, 'aria-hidden': leaving || undefined, inert: leaving || undefined }, children);
}

/** Pörgő számláló: változáskor a régi szám kigördül, az új begördül (növekedéskor felülről). */
export function Odometer({ value }: { value: number }) {
  const [s, setS] = useState({ value, prev: null as number | null, n: 0 });
  if (s.value !== value) setS({ value, prev: motionOk() ? s.value : null, n: s.n + 1 });
  if (s.prev === null || s.value !== value) return <>{num(value)}</>;
  const n = s.n;
  return (
    <span
      key={n}
      className={value > s.prev ? 'odo up' : 'odo'}
      onAnimationEnd={(e) => e.animationName.startsWith('o-in') && setS((x) => (x.n === n ? { ...x, prev: null } : x))}
    >
      <span className="o-old" aria-hidden="true">
        {num(s.prev)}
      </span>
      <span className="o-new">{num(value)}</span>
    </span>
  );
}

/** Egy csillogó vázlatcsík. */
export function Skel({ w, h, style }: { w: string | number; h: number; style?: CSSProperties }) {
  return <div className="sk" style={{ width: w, height: h, ...style }} />;
}

/** Vázlat a még betöltődő tartalom helyén. Csak kis késéssel jelenik meg, hogy gyors válasznál ne villanjon. */
export function Pending({ children }: { children: ReactNode }) {
  const [show, setShow] = useState(false);
  useEffect(() => {
    const id = setTimeout(() => setShow(true), 150);
    return () => clearTimeout(id);
  }, []);
  if (!show) return null;
  return (
    <>
      <span className="sr" role="status">
        {t.common.loading}
      </span>
      {children}
    </>
  );
}

/** A négy számkártya vázlata (Áttekintés). */
export function SkelStats() {
  return (
    <div className="g4" aria-hidden="true">
      {[0, 1, 2, 3].map((i) => (
        <div className="card" key={i}>
          <Skel w="55%" h={12} />
          <Skel w="70%" h={28} style={{ marginTop: 12 }} />
          <Skel w="40%" h={10} style={{ marginTop: 14 }} />
        </div>
      ))}
    </div>
  );
}

/** Egy kártya vázlata: cím és néhány sor. */
export function SkelCard({ rows = 3 }: { rows?: number }) {
  return (
    <div className="card" aria-hidden="true">
      <Skel w="30%" h={14} />
      <SkelRows rows={rows} />
    </div>
  );
}

/** Sorok vázlata egy már látszó kártyán belül. */
export function SkelRows({ rows = 3 }: { rows?: number }) {
  return (
    <div aria-hidden="true">
      {Array.from({ length: rows }, (_, i) => (
        <Skel key={i} w={i === rows - 1 && rows > 1 ? '70%' : '100%'} h={12} style={{ marginTop: 16 }} />
      ))}
    </div>
  );
}
