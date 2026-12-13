import { render } from '@testing-library/react';
import { describe, expect, it } from 'vitest';

import { Markdown, safeUrl } from './markdown';

describe('Markdown', () => {
  it('címsorokat, listákat, kiemelést és hivatkozást jelenít meg', () => {
    const { container } = render(
      <Markdown
        text={'## Vela szerver 0.1.1\n\nAz **első** javítás, `kód` és [leírás](https://github.com/AdamZ11/Vela).\n\n- egy\n- kettő\n\n1. első\n2. második'}
      />,
    );
    expect(container.querySelector('h4')?.textContent).toBe('Vela szerver 0.1.1');
    expect(container.querySelector('b')?.textContent).toBe('első');
    expect(container.querySelector('code')?.textContent).toBe('kód');
    const a = container.querySelector('a');
    expect(a?.getAttribute('href')).toBe('https://github.com/AdamZ11/Vela');
    expect(a?.getAttribute('rel')).toContain('noopener');
    expect([...container.querySelectorAll('ul li')].map((li) => li.textContent)).toEqual(['egy', 'kettő']);
    expect([...container.querySelectorAll('ol li')].map((li) => li.textContent)).toEqual(['első', 'második']);
  });

  it('nyers HTML-t és veszélyes hivatkozást nem illeszt be', () => {
    const { container } = render(<Markdown text={'<img src=x onerror="alert(1)"> [katt](javascript:alert(1))'} />);
    expect(container.querySelector('img')).toBeNull();
    expect(container.querySelector('a')).toBeNull();
    expect(container.textContent).toContain('<img src=x');
    expect(safeUrl('javascript:alert(1)')).toBeNull();
    expect(safeUrl('https://example.com/a')).toBe('https://example.com/a');
  });

  it('a kódblokkot változatlanul hagyja', () => {
    const { container } = render(<Markdown text={'```sh\ndocker compose pull server && docker compose up -d\n```'} />);
    expect(container.querySelector('pre code')?.textContent).toBe('docker compose pull server && docker compose up -d');
  });
});
