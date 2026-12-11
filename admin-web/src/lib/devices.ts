// Az eszközök (munkamenetek) megjelenítése.

import type { Session } from '../api/types';
import type { IconName } from '../components/Icon';
import { describeClient } from './useragent';

export function deviceIcon(s: Session): IconName {
  if (s.kind === 'web') return 'browser';
  return /android|ios|iphone|phone|telefon/i.test(`${s.client ?? ''} ${s.deviceName}`) ? 'phone' : 'monitor';
}

/** A kliens röviden: böngészőnél „Firefox 146 · Windows”, appnál a saját azonosítója. */
export const clientText = (s: Session): string => describeClient(s.client);

/** Legutóbb aktív elöl. */
export const byLastSeen = (a: Session, b: Session) => Date.parse(b.lastSeenAt) - Date.parse(a.lastSeenAt);

/** „most”: az utolsó percben aktív. */
export const isActiveNow = (s: Session, now = Date.now()) => now - Date.parse(s.lastSeenAt) < 60_000;
