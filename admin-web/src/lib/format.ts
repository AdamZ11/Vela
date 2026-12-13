// Számok, méretek, idők magyar formában.

const nf = new Intl.NumberFormat('hu-HU');
const nf1 = new Intl.NumberFormat('hu-HU', { maximumFractionDigits: 1 });
const dayMonth = new Intl.DateTimeFormat('hu-HU', { month: 'short', day: 'numeric' });
const fullDate = new Intl.DateTimeFormat('hu-HU', { year: 'numeric', month: 'short', day: 'numeric' });
const clock = new Intl.DateTimeFormat('hu-HU', { hour: '2-digit', minute: '2-digit' });

/** Egész szám ezres tagolással (`16 902`). */
export const num = (n: number): string => nf.format(n);

/** Bájtok olvasható méretként: `[érték, mértékegység]`, pl. `['3,7', 'TB']`. */
export function bytesParts(n: number): [string, string] {
  const b = bytesScaled(n);
  return [b.format(b.value), b.unit];
}

/** Bájtok a kiírt mértékegységben, a kiíró függvénnyel együtt (a felfutó számhoz). */
export function bytesScaled(n: number): { value: number; unit: string; format: (v: number) => string } {
  const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
  let v = Math.max(0, n);
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  const format = (x: number) => (i === 0 || x >= 10 ? nf.format(Math.round(x)) : nf1.format(Math.round(x * 10) / 10));
  return { value: v, unit: units[i]!, format };
}

export const bytes = (n: number): string => bytesParts(n).join(' ');

/** Egész órák száma ezredmásodpercből. */
export const hours = (ms: number): number => Math.round(ms / 3_600_000);

/** Időtartam két időpont között: `18 mp`, `3 perc 12 mp`, `1 óra 5 perc`. */
export function elapsed(from: string, to: string): string {
  const s = Math.max(0, Math.round((Date.parse(to) - Date.parse(from)) / 1000));
  if (s < 60) return `${s} mp`;
  const m = Math.floor(s / 60);
  if (m < 60) return s % 60 ? `${m} perc ${s % 60} mp` : `${m} perc`;
  const h = Math.floor(m / 60);
  return m % 60 ? `${h} óra ${m % 60} perc` : `${h} óra`;
}

const startOfDay = (d: Date): number => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
const DAY = 86_400_000;

/** Óra:perc (`04:00`). */
export const hm = (iso: string): string => clock.format(new Date(iso));

/**
 * Egy múltbeli vagy jövőbeli időpont röviden: `most`, `3 perce`, `ma 08:12`, `tegnap 22:41`,
 * `holnap 04:00`, `dec. 8.`, `2025. dec. 8.`.
 */
export function when(iso: string, now: Date = new Date()): string {
  const t = new Date(iso);
  const diff = now.getTime() - t.getTime();
  if (diff >= 0 && diff < 60_000) return 'most';
  if (diff >= 60_000 && diff < 3_600_000) return `${Math.floor(diff / 60_000)} perce`;
  const days = Math.round((startOfDay(t) - startOfDay(now)) / DAY);
  if (days === 0) return `ma ${clock.format(t)}`;
  if (days === -1) return `tegnap ${clock.format(t)}`;
  if (days === 1) return `holnap ${clock.format(t)}`;
  return t.getFullYear() === now.getFullYear() ? dayMonth.format(t) : fullDate.format(t);
}

/** Dátum (`dec. 8.`, más évben `2025. dec. 8.`). */
export function date(iso: string, now: Date = new Date()): string {
  const t = new Date(iso);
  return t.getFullYear() === now.getFullYear() ? dayMonth.format(t) : fullDate.format(t);
}

/** Üzemidő: `23 napja`, `5 órája`, `12 perce`. */
export function uptime(secs: number): string {
  if (secs >= 86_400) return `${Math.floor(secs / 86_400)} napja`;
  if (secs >= 3600) return `${Math.floor(secs / 3600)} órája`;
  return `${Math.max(1, Math.floor(secs / 60))} perce`;
}

/** Időtartam röviden: `kevesebb mint egy perc`, `12 perc`, `3 óra 20 perc`, `2 nap 5 óra`. */
export function duration(secs: number): string {
  if (secs < 60) return 'kevesebb mint egy perc';
  const mins = Math.round(secs / 60);
  if (mins < 60) return `${mins} perc`;
  const h = Math.floor(mins / 60);
  if (h < 48) return mins % 60 ? `${h} óra ${mins % 60} perc` : `${h} óra`;
  const d = Math.floor(h / 24);
  return h % 24 ? `${d} nap ${h % 24} óra` : `${d} nap`;
}

/** Százalék egészre kerekítve, 0–100 között. */
export const percent = (part: number, total: number): number => (total > 0 ? Math.min(100, Math.max(0, Math.round((part / total) * 100))) : 0);
