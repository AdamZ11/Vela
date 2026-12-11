import { act, render, renderHook, screen } from '@testing-library/react';

import { Collapse, Odometer } from '../components/motion';
import { Button } from '../components/ui';
import { usePresence } from './motion';

type Item = { id: number };
const keyOf = (x: Item) => String(x.id);
const a = { id: 1 };
const b = { id: 2 };
const c = { id: 3 };

describe('eltűnő és visszatérő listaelemek', () => {
  it('a kikerült elem a helyén marad, amíg el nem tűnik; visszatérve kinyílik', () => {
    const { result, rerender } = renderHook(({ items }) => usePresence(items, keyOf), { initialProps: { items: [a, b, c] } });
    expect(result.current[0].map((e) => e.state)).toEqual(['idle', 'idle', 'idle']);

    rerender({ items: [a, c] });
    expect(result.current[0].map((e) => `${e.key}:${e.state}`)).toEqual(['1:idle', '2:leave', '3:idle']);

    // Visszavonás, még eltűnés közben.
    rerender({ items: [a, b, c] });
    expect(result.current[0].map((e) => `${e.key}:${e.state}`)).toEqual(['1:idle', '2:enter', '3:idle']);

    rerender({ items: [a, c] });
    act(() => result.current[1]('2'));
    expect(result.current[0].map((e) => e.key)).toEqual(['1', '3']);
  });

  it('az első betöltés nem animál, csak a később érkező elem', () => {
    const { result, rerender } = renderHook(({ items }) => usePresence(items, keyOf), { initialProps: { items: [] as Item[] } });
    rerender({ items: [a, b] });
    expect(result.current[0].map((e) => e.state)).toEqual(['idle', 'idle']);
    rerender({ items: [a, b, c] });
    expect(result.current[0].map((e) => e.state)).toEqual(['idle', 'idle', 'enter']);
  });

  it('ugyanazokkal az elemekkel (új tömbben) nem változik semmi', () => {
    const { result, rerender } = renderHook(({ items }) => usePresence(items, keyOf), { initialProps: { items: [a, b] } });
    const before = result.current[0];
    rerender({ items: [a, b] });
    expect(result.current[0]).toBe(before);
  });

  it('animáció nélkül az eltűnő elem azonnal kikerül', () => {
    const gone = vi.fn();
    render(
      <Collapse state="leave" onGone={gone}>
        x
      </Collapse>,
    );
    expect(gone).toHaveBeenCalledTimes(1);
  });
});

describe('számláló és gomb', () => {
  it('animáció nélkül a számláló csak az új értéket mutatja', () => {
    const { rerender } = render(<Odometer value={1785} />);
    expect(screen.getByText('1785')).toBeInTheDocument();
    rerender(<Odometer value={1784} />);
    expect(screen.getByText('1784')).toBeInTheDocument();
    expect(screen.queryByText('1785')).not.toBeInTheDocument();
  });

  it('futás közben a gomb foglalt, a felolvasó a futó művelet nevét hallja', () => {
    render(
      <Button busy busyText="Összevonás…">
        Összevonás
      </Button>,
    );
    const btn = screen.getByRole('button');
    expect(btn).toBeDisabled();
    expect(btn).toHaveAttribute('aria-busy', 'true');
    expect(btn).toHaveClass('busy');
    expect(btn).toHaveAccessibleName('Összevonás…');
  });
});
