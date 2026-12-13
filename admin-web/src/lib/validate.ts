import { t } from '../i18n';

/** Az új jelszó ellenőrzése a szerver szabályai szerint (a szerver is ellenőrzi). */
export function passwordProblem(password: string, username: string): string | null {
  if ([...password].length < 8) return t.validation.tooShort;
  if (username && password.trim().toLocaleLowerCase('hu') === username.trim().toLocaleLowerCase('hu')) return t.validation.sameAsUser;
  return null;
}

export function repeatProblem(password: string, again: string): string | null {
  return again && password !== again ? t.validation.mismatch : null;
}

/** Beküldés után az első hibás mezőbe viszi a kurzort (a hibák a következő rajzoláskor jelennek meg). */
export function focusFirstInvalid(form: HTMLFormElement) {
  requestAnimationFrame(() => form.querySelector<HTMLElement>('[aria-invalid="true"]')?.focus());
}
