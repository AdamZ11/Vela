import { act, render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';

import { ToastProvider, toastDuration, useToast, type ToastInput } from './toast';

describe('felugró üzenet időzítése', () => {
  it('fajtánként: a hiba marad, a visszavonható tovább látszik', () => {
    expect(toastDuration({ text: 'x' })).toBe(5000);
    expect(toastDuration({ text: 'x', tone: 'info' })).toBe(6000);
    expect(toastDuration({ text: 'x', tone: 'warn' })).toBe(8000);
    expect(toastDuration({ text: 'x', tone: 'error' })).toBeNull();
    expect(toastDuration({ text: 'x', action: { label: 'Visszavonás', run: () => {} } })).toBe(10_000);
    expect(toastDuration({ text: 'x', tone: 'error', action: { label: 'Újra', run: () => {} } })).toBeNull();
    expect(toastDuration({ text: 'x', ms: 2000 })).toBe(2000);
  });
});

describe('felugró üzenet', () => {
  let show: (t: ToastInput) => void = () => {};
  function Grab() {
    show = useToast();
    return null;
  }

  it('egyszerre egy látszik; a hibát felolvassa és be lehet zárni', async () => {
    render(
      <ToastProvider>
        <Grab />
      </ToastProvider>,
    );
    act(() => show({ text: 'Elmentve' }));
    expect(screen.getByText('Elmentve')).toBeInTheDocument();
    act(() => show({ text: 'Nem sikerült', tone: 'error' }));
    expect(screen.queryByText('Elmentve')).not.toBeInTheDocument();
    expect(screen.getByRole('alert')).toHaveTextContent('Nem sikerült');
    await userEvent.click(screen.getByRole('button', { name: 'Bezárás' }));
    expect(screen.queryByText('Nem sikerült')).not.toBeInTheDocument();
  });

  it('a gombja lefut, és az üzenet eltűnik', async () => {
    const run = vi.fn();
    render(
      <ToastProvider>
        <Grab />
      </ToastProvider>,
    );
    act(() => show({ text: 'Összevonva: Porvihar', detail: '2 verzió', action: { label: 'Visszavonás', run } }));
    expect(screen.getByText('· 2 verzió', { exact: false })).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Visszavonás' }));
    expect(run).toHaveBeenCalledOnce();
    expect(screen.queryByText('Összevonva: Porvihar')).not.toBeInTheDocument();
  });
});
