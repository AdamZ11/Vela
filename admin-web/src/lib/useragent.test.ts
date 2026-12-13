import { describeClient } from './useragent';

describe('böngészőnév', () => {
  it('a gyakori böngészők', () => {
    expect(describeClient('Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:146.0) Gecko/20100101 Firefox/146.0')).toBe('Firefox 146 · Windows');
    expect(describeClient('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36')).toBe(
      'Chrome 143 · Windows',
    );
    expect(
      describeClient('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36 Edg/143.0.0.0'),
    ).toBe('Edge 143 · Windows');
    expect(describeClient('Mozilla/5.0 (Linux; Android 15; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Mobile Safari/537.36')).toBe(
      'Chrome 143 · Android',
    );
    expect(
      describeClient('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Safari/605.1.15'),
    ).toBe('Safari 18 · macOS');
  });

  it('az appok saját azonosítója marad', () => {
    expect(describeClient('Vela Windows 0.1')).toBe('Vela Windows 0.1');
    expect(describeClient(null)).toBe('–');
  });
});
