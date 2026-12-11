import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';

import { Dialog } from './ui';

function Demo() {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Megnyitás
      </button>
      {open && (
        <Dialog title="Próba" onClose={() => setOpen(false)}>
          <input aria-label="Név" autoFocus />
        </Dialog>
      )}
    </>
  );
}

describe('párbeszédablak', () => {
  it('a mezőjébe kerül a fókusz, bezárva vissza a megnyitó gombra', async () => {
    const user = userEvent.setup();
    render(<Demo />);
    await user.click(screen.getByRole('button', { name: 'Megnyitás' }));
    expect(screen.getByRole('textbox', { name: 'Név' })).toHaveFocus();
    await user.keyboard('{Escape}');
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Megnyitás' })).toHaveFocus();
  });
});
