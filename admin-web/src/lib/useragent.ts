// A böngésző azonosítójából (User-Agent) rövid, olvasható név: „Firefox 146 · Windows”.
// Az appok saját azonosítót küldenek; azt változatlanul (rövidítve) mutatjuk.

const BROWSERS: [RegExp, string][] = [
  [/Edg(?:e|A|iOS)?\/(\d+)/, 'Edge'],
  [/OPR\/(\d+)/, 'Opera'],
  [/SamsungBrowser\/(\d+)/, 'Samsung Internet'],
  [/Firefox\/(\d+)/, 'Firefox'],
  [/FxiOS\/(\d+)/, 'Firefox'],
  [/CriOS\/(\d+)/, 'Chrome'],
  [/Chrome\/(\d+)/, 'Chrome'],
  [/Version\/(\d+)[.\d]* (?:Mobile\/\S+ )?Safari\//, 'Safari'],
];

const SYSTEMS: [RegExp, string][] = [
  [/Windows/, 'Windows'],
  [/Android/, 'Android'],
  [/iPhone|iPad|iPod/, 'iOS'],
  [/Mac OS X|Macintosh/, 'macOS'],
  [/CrOS/, 'ChromeOS'],
  [/Linux/, 'Linux'],
];

export function describeClient(ua: string | null | undefined): string {
  if (!ua) return '–';
  const os = SYSTEMS.find(([re]) => re.test(ua))?.[1];
  for (const [re, name] of BROWSERS) {
    const m = re.exec(ua);
    if (m) return os ? `${name} ${m[1]} · ${os}` : `${name} ${m[1]}`;
  }
  return ua.length > 40 ? `${ua.slice(0, 39)}…` : ua;
}

/** Böngészőből jött-e a kérés (a webes munkamenetekhez). */
export const isBrowser = (ua: string | null | undefined): boolean => !!ua && BROWSERS.some(([re]) => re.test(ua));
