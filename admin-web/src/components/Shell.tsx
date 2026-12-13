// A keret: oldalsáv a menüvel, a saját fiókkal és a szerver állapotával.

import { useEffect, useLayoutEffect, useRef, type ReactNode } from 'react';

import { issueCount, useInvalidateLibrary, useIssues, useScan, useServer, useUpdate } from '../api/queries';
import type { Me } from '../api/types';
import { t } from '../i18n';
import { uptime } from '../lib/format';
import { Link, usePath } from '../lib/router';
import { Icon, type IconName } from './Icon';
import { Logo, Mark } from './Logo';
import { Odometer } from './motion';
import { Avatar, userName } from './ui';

function NavItem({
  to,
  icon,
  label,
  badge,
  dot,
  active,
}: {
  to: string;
  icon: IconName;
  label: string;
  badge?: number;
  /** Kis pont a menüpont mellett (pl. új verzió érhető el), a felirata a súgó. */
  dot?: string;
  active: boolean;
}) {
  return (
    <Link to={to} className={active ? 'nv on' : 'nv'} aria-current={active ? 'page' : undefined} title={dot ? `${label} · ${dot}` : label}>
      <Icon name={icon} />
      <span className="label">{label}</span>
      {dot && <span className="ndot" role="status" aria-label={dot} />}
      {badge ? (
        <span className="nb">
          <Odometer value={badge} />
        </span>
      ) : null}
    </Link>
  );
}

/** A menü kiemelése: átcsúszik az aktív menüpontra (az ablak méretének változásakor ugrás nélkül igazodik). */
function useNavIndicator(section: string) {
  const nav = useRef<HTMLElement>(null);
  const ind = useRef<HTMLSpanElement>(null);
  const shown = useRef(false);
  useLayoutEffect(() => {
    const root = nav.current;
    const mark = ind.current;
    if (!root || !mark) return;
    const place = (slide: boolean) => {
      const on = root.querySelector<HTMLElement>('.nv.on');
      if (!on) {
        mark.style.opacity = '0';
        shown.current = false;
        return;
      }
      const transform = `translate(${on.offsetLeft}px, ${on.offsetTop}px)`;
      const [width, height] = [`${on.offsetWidth}px`, `${on.offsetHeight}px`];
      // Változatlan helyen nem nyúl hozzá (különben megszakítaná a még futó csúszást).
      if (shown.current && mark.style.transform === transform && mark.style.width === width && mark.style.height === height) return;
      if (!slide || !shown.current) mark.style.transition = 'none';
      mark.style.opacity = '1';
      mark.style.transform = transform;
      mark.style.width = width;
      mark.style.height = height;
      if (mark.style.transition) {
        void mark.offsetWidth;
        mark.style.transition = '';
      }
      shown.current = true;
    };
    place(true);
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => place(false));
    ro.observe(root);
    return () => ro.disconnect();
  }, [section]);
  return { nav, ind };
}

/** A kártyák fénye a mutató alatt követi az egeret. */
function useCardSpotlight() {
  useEffect(() => {
    const move = (e: PointerEvent) => {
      const card = e.target instanceof Element ? e.target.closest<HTMLElement>('.main .card') : null;
      if (!card) return;
      const r = card.getBoundingClientRect();
      card.style.setProperty('--mx', `${e.clientX - r.left}px`);
      card.style.setProperty('--my', `${e.clientY - r.top}px`);
    };
    document.addEventListener('pointermove', move, { passive: true });
    return () => document.removeEventListener('pointermove', move);
  }, []);
}

export function Shell({ me, onLogout, children }: { me: Me; onLogout: () => void; children: ReactNode }) {
  const path = usePath();
  const server = useServer();
  const issues = useIssues();
  const scan = useScan();
  const update = useUpdate();
  const pending = issueCount(issues.data);
  const section = '/' + (path.split('/')[1] ?? '');
  const { nav, ind } = useNavIndicator(section);
  const live = !!scan.data?.running;
  useCardSpotlight();
  // A szkennelés végén frissül minden, ami a zenetárról szól (számok, mappák, javítandók).
  const invalidate = useInvalidateLibrary();
  const wasLive = useRef(live);
  useEffect(() => {
    if (wasLive.current && !live) void invalidate();
    wasLive.current = live;
  }, [live, invalidate]);
  return (
    <div className="app">
      <aside className="side">
        <Link to="/" className="logo" aria-label={t.app}>
          <span className="full">
            <Logo live={live} />
          </span>
          <span className="small">
            <Mark live={live} />
          </span>
        </Link>
        <nav aria-label="Menü" ref={nav}>
          <span className="nv-ind" ref={ind} aria-hidden="true" />
          <NavItem to="/" icon="grid" label={t.nav.overview} active={section === '/'} />
          <div className="sh">{t.nav.content}</div>
          <NavItem to="/zenetar" icon="folder" label={t.nav.library} active={section === '/zenetar'} />
          <NavItem to="/metaadatok" icon="pencil" label={t.nav.metadata} active={section === '/metaadatok'} />
          <NavItem to="/elemzes" icon="wave" label={t.nav.analysis} active={section === '/elemzes'} />
          <NavItem to="/javitas" icon="alert" label={t.nav.issues} badge={pending} active={section === '/javitas'} />
          <div className="sh">{t.nav.system}</div>
          <NavItem to="/felhasznalok" icon="users" label={t.nav.users} active={section === '/felhasznalok'} />
          <NavItem to="/beallitasok" icon="settings" label={t.nav.settings} active={section === '/beallitasok'} />
          <NavItem
            to="/frissites"
            icon="download"
            label={t.nav.update}
            dot={update.data?.updateAvailable ? t.nav.updateAvailable : undefined}
            active={section === '/frissites'}
          />
        </nav>
        <div className="acct-row">
          <Link to="/fiok" className={section === '/fiok' ? 'acct on' : 'acct'} title={t.nav.account} aria-current={section === '/fiok' ? 'page' : undefined}>
            <Avatar user={me.user} />
            <div className="who">
              <b>{userName(me.user)}</b>
              <span>{t.nav.accountRole(me.user.role)}</span>
            </div>
          </Link>
          <button type="button" className="out" title={t.common.logout} aria-label={t.common.logout} onClick={onLogout}>
            <Icon name="out" />
          </button>
        </div>
        <div className="srv">
          {server.data ? (
            <>
              <div className="line">
                <span className="dot" style={{ background: 'var(--ok)' }} />
                <span>
                  {server.data.name} · {t.nav.online}
                </span>
              </div>
              <div className="m">{t.nav.running(server.data.version, uptime(server.data.uptimeSecs))}</div>
            </>
          ) : (
            server.isError && (
              <div className="line">
                <span className="dot" style={{ background: 'var(--bad)' }} />
                <span>{t.nav.offline}</span>
              </div>
            )
          )}
        </div>
      </aside>
      <main className="main">{children}</main>
    </div>
  );
}
