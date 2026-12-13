import { bytes, bytesParts, duration, elapsed, hours, num, percent, uptime, when } from './format';

const nbsp = (s: string) => s.replace(/\u00a0/g, ' ');

describe('formázás', () => {
  it('ezres tagolás és méretek', () => {
    expect(nbsp(num(16902))).toBe('16 902');
    expect(num(1284)).toBe('1284');
    expect(bytesParts(3.7 * 1024 ** 4)).toEqual(['3,7', 'TB']);
    expect(bytes(412 * 1024 ** 3)).toBe('412 GB');
    expect(bytes(0)).toBe('0 B');
    expect(hours(4_723_200_000)).toBe(1312);
  });

  it('időtartam és üzemidő', () => {
    expect(elapsed('2026-12-11T04:00:00Z', '2026-12-11T04:00:18Z')).toBe('18 mp');
    expect(elapsed('2026-12-11T04:00:00Z', '2026-12-11T04:03:12Z')).toBe('3 perc 12 mp');
    expect(elapsed('2026-12-11T04:00:00Z', '2026-12-11T05:05:00Z')).toBe('1 óra 5 perc');
    expect(uptime(23 * 86_400 + 5)).toBe('23 napja');
    expect(uptime(30)).toBe('1 perce');
    expect(duration(40)).toBe('kevesebb mint egy perc');
    expect(duration(12 * 60 + 10)).toBe('12 perc');
    expect(duration(3 * 3600 + 20 * 60)).toBe('3 óra 20 perc');
    expect(duration(2 * 3600)).toBe('2 óra');
    expect(duration(53 * 3600)).toBe('2 nap 5 óra');
    expect(percent(61, 100)).toBe(61);
    expect(percent(1, 0)).toBe(0);
  });

  it('időpont röviden', () => {
    const now = new Date(2026, 11, 11, 12, 0, 0);
    const at = (d: number, h: number, m = 0) => new Date(2026, 11, d, h, m).toISOString();
    expect(when(new Date(now.getTime() - 20_000).toISOString(), now)).toBe('most');
    expect(when(new Date(now.getTime() - 3 * 60_000).toISOString(), now)).toBe('3 perce');
    expect(when(at(11, 8, 12), now)).toBe('ma 08:12');
    expect(when(at(10, 22, 41), now)).toBe('tegnap 22:41');
    expect(when(at(12, 4), now)).toBe('holnap 04:00');
    expect(when(at(8, 10), now)).toBe('dec. 8.');
    expect(when(new Date(2025, 10, 2).toISOString(), now)).toBe('2025. nov. 2.');
  });
});
