// Az oldalak közös elemei.

import { cloneElement, useEffect, useId, useLayoutEffect, useRef, useState, type ReactElement, type ReactNode, type RefObject } from 'react';
import { createPortal } from 'react-dom';

import { errorText } from '../api/client';
import { t } from '../i18n';
import { EASE, EASE_IN, motionOk, ms } from '../lib/motion';
import { Icon, type IconName } from './Icon';

export type Tone = 'ok' | 'warn' | 'bad' | 'mute' | 'hr' | 'dsdq' | 'cdq';

export const Tag = ({ tone, children }: { tone: Tone; children: ReactNode }) => <span className={`q ${tone}`}>{children}</span>;

const QUALITY_TONE: Record<string, Tone> = { hires: 'hr', dsd: 'dsdq', cd: 'cdq' };

/** Minőségcímke, pl. „FLAC 24/96”. */
export const QualityTag = ({ quality, format }: { quality: string; format: string }) => <Tag tone={QUALITY_TONE[quality] ?? 'cdq'}>{format}</Tag>;

/** A böngészőlap címe. */
export function useTitle(title: string | null) {
  useEffect(() => {
    document.title = title ? `${title} · ${t.app}` : t.app;
  }, [title]);
}

export function PageHead({ title, sub, actions }: { title: string; sub: string; actions?: ReactNode }) {
  useTitle(title);
  return (
    <div className="ph">
      <div>
        <h1>{title}</h1>
        <p>{sub}</p>
      </div>
      {actions && <div className="acts">{actions}</div>}
    </div>
  );
}

type AlertTone = 'i' | 'w' | 'e' | 's';
const ALERT_ICON: Record<AlertTone, IconName> = { i: 'info', w: 'alert', e: 'alert', s: 'check' };

export function Alert({ tone = 'i', icon, small, children }: { tone?: AlertTone; icon?: IconName; small?: boolean; children: ReactNode }) {
  return (
    <div className={`al ${tone}${small ? ' small' : ''}`} role={tone === 'e' ? 'alert' : undefined}>
      <Icon name={icon ?? ALERT_ICON[tone]} size={16} />
      <div>{children}</div>
    </div>
  );
}

/** Hibaüzenet egy betöltés helyén, újrapróbálással. */
export function LoadError({ error, onRetry }: { error: unknown; onRetry?: () => void }) {
  return (
    <Alert tone="e">
      {t.common.loadFailed} {errorText(error)}{' '}
      {onRetry && (
        <button type="button" className="lnk" onClick={onRetry}>
          {t.common.retry}
        </button>
      )}
    </Alert>
  );
}

const AVATAR_GRADIENTS = [
  'linear-gradient(135deg,#F5906B,#EC6F9B)',
  'linear-gradient(135deg,#60A5FA,#A78BFA)',
  'linear-gradient(135deg,#C4B5FD,#7C3AED)',
  'linear-gradient(135deg,#F0C46A,#F5906B)',
  'linear-gradient(135deg,#4ADE80,#0E7490)',
  'linear-gradient(135deg,#EC6F9B,#7C3AED)',
];

export const userName = (u: { displayName?: string | null; username: string }) => u.displayName?.trim() || u.username;

export function Avatar({ user, size = 32 }: { user: { id: number; displayName?: string | null; username: string; role?: string }; size?: number }) {
  const letter = userName(user).charAt(0).toLocaleUpperCase('hu');
  const background = user.role === 'admin' ? 'linear-gradient(135deg,#A1A1AA,#52525B)' : AVATAR_GRADIENTS[user.id % AVATAR_GRADIENTS.length];
  return (
    <div className="av" style={{ background, width: size, height: size, fontSize: Math.round(size * 0.4) }} aria-hidden="true">
      {letter}
    </div>
  );
}

/** Albumborító (kicsinyítve), vagy üres helye. */
export function Cover({ id, size = 44 }: { id?: string | null; size?: number }) {
  if (!id) {
    return (
      <div className="cv none" style={{ width: size, height: size }}>
        <Icon name="image" size={Math.round(size * 0.36)} />
      </div>
    );
  }
  return <img className="cv" src={`/api/covers/${encodeURIComponent(id)}?size=${size > 64 ? 256 : 128}`} alt="" width={size} height={size} loading="lazy" />;
}

/** A gomb, ami futó művelet közben más feliratot mutat és nem nyomható. */
export function Button({
  busy,
  busyText,
  icon,
  className = 'btn',
  children,
  type = 'button',
  disabled,
  onClick,
  title,
}: {
  busy?: boolean;
  busyText?: string;
  icon?: IconName;
  className?: string;
  children: ReactNode;
  type?: 'button' | 'submit';
  disabled?: boolean;
  onClick?: () => void;
  title?: string;
}) {
  const small = className.includes(' sm');
  // Futás közben a felirat felfelé elhalványul, a helyén négy sáv mozog; a gomb szélessége nem változik.
  return (
    <button type={type} className={busy ? `${className} busy` : className} disabled={disabled || busy} onClick={onClick} title={title} aria-busy={busy || undefined}>
      <span className="bl" aria-hidden={(busy && !!busyText) || undefined}>
        {icon && <Icon name={icon} size={small ? 14 : 16} />}
        {children}
      </span>
      <span className="bb" aria-hidden="true">
        <i />
        <i />
        <i />
        <i />
      </span>
      {busy && busyText && <span className="sr">{busyText}</span>}
    </button>
  );
}

// Az utolsó elem, amire kattintottak: ha a böngésző kattintásra nem fókuszál (Safari), ebből tudjuk, mi nyitotta az ablakot.
let lastPressed: Element | null = null;
if (typeof document !== 'undefined')
  document.addEventListener('pointerdown', (e) => (lastPressed = e.target instanceof Element ? (e.target.closest('button, a') ?? e.target) : null), true);

/** Ami az ablakot megnyitotta. Még a megjelenítés előtt kell elkapni, mert az ablak mezője rögtön magára veszi a fókuszt. */
function opener(): HTMLElement | null {
  const active = document.activeElement;
  const el = active && active !== document.body ? active : lastPressed;
  return el instanceof HTMLElement && el.isConnected ? el : null;
}

function useOverlay(onClose: () => void, closable: boolean) {
  const ref = useRef<HTMLDivElement>(null);
  const [from] = useState(opener);
  const close = useRef(onClose);
  close.current = onClose;
  const canClose = useRef(closable);
  canClose.current = closable;
  // Megnyitáskor az ablakba kerül a fókusz, bezáráskor vissza a megnyitóra.
  useEffect(() => {
    const root = ref.current;
    const first = root?.querySelector<HTMLElement>('input:not([readonly]):not([disabled]), textarea, select');
    if (!root?.contains(document.activeElement)) (first ?? root)?.focus();
    const overflow = document.body.style.overflow;
    document.body.style.overflow = 'hidden';
    return () => {
      document.body.style.overflow = overflow;
      if (from?.isConnected) from.focus();
    };
  }, [from]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const root = ref.current;
      if (e.key === 'Escape' && canClose.current) close.current();
      if (e.key !== 'Tab' || !root) return;
      // A fókusz az ablakon belül marad.
      const items = [...root.querySelectorAll<HTMLElement>('button:not([disabled]), input:not([disabled]), a[href], select, textarea, [tabindex="0"]')];
      if (items.length === 0) return;
      const [firstItem, lastItem] = [items[0]!, items[items.length - 1]!];
      if (e.shiftKey && document.activeElement === firstItem) {
        e.preventDefault();
        lastItem.focus();
      } else if (!e.shiftKey && document.activeElement === lastItem) {
        e.preventDefault();
        firstItem.focus();
      }
    };
    document.addEventListener('keydown', onKey);
    return () => document.removeEventListener('keydown', onKey);
  }, []);
  return { ref, from };
}

/** Hová mutat egy elem közepe egy másikéhoz képest (a megnyitó gomb, ha még látszik). */
function centerDelta(from: Element | null, el: HTMLElement): [number, number] | null {
  if (!from || from === document.body || !from.isConnected) return null;
  const a = from.getBoundingClientRect();
  if (a.width === 0 && a.height === 0) return null;
  const b = el.getBoundingClientRect();
  return [a.left + a.width / 2 - (b.left + b.width / 2), a.top + a.height / 2 - (b.top + b.height / 2)];
}

/** Az ablak a megnyitó gombból nő ki, a fiók oldalról csúszik be. Bezáráskor egy másolat játssza le
 *  visszafelé (a gomb felé zsugorodik, illetve kicsúszik), mert az eredeti ekkor már eltűnik. */
function usePanelMotion(kind: 'dialog' | 'drawer', backdrop: RefObject<HTMLDivElement | null>, panel: RefObject<HTMLDivElement | null>, trigger: HTMLElement | null) {
  useLayoutEffect(() => {
    const bd = backdrop.current;
    const p = panel.current;
    if (!bd || !p || !motionOk()) return;
    if (kind === 'drawer') {
      p.animate([{ transform: 'translateX(100%)' }, { transform: 'none' }], { duration: ms(560), easing: EASE });
    } else {
      const d = centerDelta(trigger, p);
      p.animate(
        d
          ? [{ transform: `translate(${d[0]}px,${d[1]}px) scale(.12)`, opacity: 0 }, { opacity: 1, offset: 0.3 }, { transform: 'none', opacity: 1 }]
          : [{ transform: 'translateY(12px) scale(.96)', opacity: 0 }, { transform: 'none', opacity: 1 }],
        { duration: ms(d ? 560 : 360), easing: EASE },
      );
    }
    return () => {
      // Még a helyén van: most kell lemásolni és lemérni.
      const back = kind === 'dialog' ? centerDelta(trigger, p) : null;
      const shade = getComputedStyle(bd).backgroundColor;
      const nodes = (kind === 'dialog' ? [bd] : [bd, p]).map((n) => n.cloneNode(true) as HTMLElement);
      queueMicrotask(() => {
        if (bd.isConnected) return; // StrictMode próbája, nem valódi bezárás
        for (const n of nodes) {
          n.classList.add('ghost');
          n.setAttribute('aria-hidden', 'true');
          n.inert = true;
          document.body.append(n);
        }
        const [gb, gp] = kind === 'dialog' ? [nodes[0]!, nodes[0]!.querySelector<HTMLElement>('.dlg')] : [nodes[0]!, nodes[1]!];
        // Ha közben egy másik ablak nyílt (pl. a következő lépés), ez csak elhalványul.
        const swap = !!document.querySelector('.ovl:not(.ghost)');
        gb.animate([{ backgroundColor: shade, backdropFilter: 'blur(5px)' }, { backgroundColor: 'rgba(5, 5, 7, 0)', backdropFilter: 'blur(0px)' }], {
          duration: ms(220),
          fill: 'forwards',
        });
        const frames =
          kind === 'drawer'
            ? [{ transform: 'none' }, { transform: 'translateX(105%)' }]
            : back && !swap
              ? [{ transform: 'none', opacity: 1 }, { transform: `translate(${back[0]}px,${back[1]}px) scale(.12)`, opacity: 0 }]
              : [{ transform: 'none', opacity: 1 }, { transform: 'translateY(8px) scale(.97)', opacity: 0 }];
        const done = () => nodes.forEach((n) => n.remove());
        if (!gp) return done();
        gp.animate(frames, { duration: ms(kind === 'drawer' ? 300 : 260), easing: EASE_IN, fill: 'forwards' }).finished.then(done, done);
      });
    };
  }, [kind, backdrop, panel, trigger]);
}

/** Párbeszédablak. Escape-re és a háttérre kattintva bezárul (futó művelet közben nem). */
export function Dialog({
  title,
  lead,
  width = 540,
  onClose,
  busy = false,
  children,
  head,
}: {
  title: ReactNode;
  lead?: ReactNode;
  width?: number;
  onClose: () => void;
  busy?: boolean;
  children: ReactNode;
  head?: ReactNode;
}) {
  const { ref, from } = useOverlay(onClose, !busy);
  const backdrop = useRef<HTMLDivElement>(null);
  usePanelMotion('dialog', backdrop, ref, from);
  const id = useId();
  return createPortal(
    <div className="ovl" ref={backdrop} onMouseDown={(e) => e.target === e.currentTarget && !busy && onClose()}>
      <div className="dlg" style={{ width }} role="dialog" aria-modal="true" aria-labelledby={id} ref={ref} tabIndex={-1}>
        {head ?? <h3 id={id}>{title}</h3>}
        {head && (
          <h3 id={id} className="sr">
            {title}
          </h3>
        )}
        {lead && <p className="lead">{lead}</p>}
        {children}
      </div>
    </div>,
    document.body,
  );
}

/** Oldalról becsúszó panel (felhasználó szerkesztése). */
export function Drawer({ title, onClose, busy = false, children }: { title: string; onClose: () => void; busy?: boolean; children: ReactNode }) {
  const { ref, from } = useOverlay(onClose, !busy);
  const backdrop = useRef<HTMLDivElement>(null);
  usePanelMotion('drawer', backdrop, ref, from);
  return createPortal(
    <>
      <div className="ovl light" ref={backdrop} onMouseDown={() => !busy && onClose()} />
      <div className="drw" role="dialog" aria-modal="true" aria-label={title} ref={ref} tabIndex={-1}>
        {children}
      </div>
    </>,
    document.body,
  );
}

type InputProps = { id?: string; className?: string; 'aria-describedby'?: string; 'aria-invalid'?: boolean };

/** Űrlapmező felirattal, súgóval és hibaüzenettel (a súgót és a hibát a képernyőolvasó is felolvassa).
 *  Hibánál a mező piros keretet kap, alatta megjelenik a hiba. */
export function Field({ label, help, error, children }: { label: ReactNode; help?: ReactNode; error?: string | null; children: ReactElement<InputProps> }) {
  const id = useId();
  const note = error || help;
  const cls = children.props.className;
  return (
    <div className="fl">
      <label htmlFor={id}>{label}</label>
      {cloneElement(children, {
        id,
        className: error && cls && !cls.split(' ').includes('err') ? `${cls} err` : cls,
        'aria-describedby': note ? `${id}-help` : undefined,
        'aria-invalid': error ? true : undefined,
      })}
      {error ? (
        <FieldError key={error} id={`${id}-help`} text={error} />
      ) : help ? (
        <span className="help" id={`${id}-help`}>
          {help}
        </span>
      ) : null}
    </div>
  );
}

const WAVE = 'M1 8 L5 8 L8 3 L11 13 L14 5 L17 11 L20 2 L23 14 L26 6 L29 10 L32 4 L35 12 L38 7 L41 9 L44 8 L53 8';

/** A mező hibája: egy kis hangsáv a Vela színeiben elnémul (piros vonallá lapul), mellette a szöveg.
 *  Új szövegnél (más `key`) újra lejátszódik. */
function FieldError({ id, text }: { id: string; text: string }) {
  const grad = `fe${useId().replace(/[^\w-]/g, '')}`;
  return (
    <span className="help e fe" id={id}>
      <span className="fe-in">
        <svg className="fe-w" width={54} height={16} viewBox="0 0 54 16" aria-hidden="true">
          <defs>
            <linearGradient id={grad} x1="0" x2="1">
              <stop offset="0" style={{ stopColor: 'var(--amber)' }} />
              <stop offset=".35" style={{ stopColor: 'var(--coral)' }} />
              <stop offset=".7" style={{ stopColor: 'var(--pink)' }} />
              <stop offset="1" style={{ stopColor: 'var(--violet)' }} />
            </linearGradient>
          </defs>
          <path className="w1" stroke={`url(#${grad})`} d={WAVE} />
          <path className="w2" d="M1 8H53" />
        </svg>
        <span className="fe-t">{text}</span>
      </span>
    </span>
  );
}

/** Választógombok kártyaként (szerep, jelszó módja). */
export function Choice<T extends string>({
  value,
  onChange,
  options,
  label,
}: {
  value: T;
  onChange: (v: T) => void;
  label: string;
  options: { value: T; title: string; text: string; disabled?: boolean }[];
}) {
  return (
    <div className="fl" role="radiogroup" aria-label={label}>
      <span>{label}</span>
      <div className="opts">
        {options.map((o) => (
          <button
            key={o.value}
            type="button"
            role="radio"
            aria-checked={value === o.value}
            className={value === o.value ? 'opt on' : 'opt'}
            disabled={o.disabled}
            onClick={() => onChange(o.value)}
          >
            <span className="rd" />
            <div>
              <b>{o.title}</b>
              <span>{o.text}</span>
            </div>
          </button>
        ))}
      </div>
    </div>
  );
}

export function Toggle({ on, onChange, disabled, label }: { on: boolean; onChange: (v: boolean) => void; disabled?: boolean; label: string }) {
  return (
    <button type="button" role="switch" aria-checked={on} aria-label={label} className={on ? 'tg on' : 'tg'} disabled={disabled} onClick={() => onChange(!on)}>
      <span />
    </button>
  );
}

/** Üres lista helyén. */
export const Empty = ({ children }: { children: ReactNode }) => (
  <div className="empty">
    <Icon name="check" size={18} style={{ color: 'var(--okt)', verticalAlign: '-4px', marginRight: 8 }} />
    {children}
  </div>
);
