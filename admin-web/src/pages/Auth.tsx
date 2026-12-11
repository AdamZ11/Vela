// Belépés, első beállítás, ideiglenes jelszó cseréje, és a hallgatónak szóló üzenet.

import { useEffect, useRef, useState, type FormEvent, type ReactNode } from 'react';

import { ApiError, api, errorText } from '../api/client';
import { useHealth } from '../api/queries';
import type { LoginResult, Me, User } from '../api/types';
import { Icon } from '../components/Icon';
import { Logo } from '../components/Logo';
import { useErrorToast, useToast } from '../components/toast';
import { Alert, Avatar, Button, Field, useTitle, userName } from '../components/ui';
import { t } from '../i18n';
import { focusFirstInvalid, passwordProblem, repeatProblem } from '../lib/validate';

/** `shake`: a szerver minden elutasító válaszánál nő, ilyenkor a kártya egyet rázkódik. */
function AuthCard({ wide, center, shake = 0, children }: { wide?: boolean; center?: boolean; shake?: number; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!shake || !el) return;
    el.classList.remove('shake');
    void el.offsetWidth;
    el.classList.add('shake');
  }, [shake]);
  return (
    <main className="auth">
      <div ref={ref} className={`ac${wide ? ' wide' : ''}${center ? ' center' : ''}`}>
        <div className="lg">
          <Logo width={200} />
        </div>
        {children}
      </div>
    </main>
  );
}

const Code = ({ children }: { children: ReactNode }) => <div className="code small">{children}</div>;

export function LoginPage({
  expired,
  onLoggedIn,
  onListener,
}: {
  expired: boolean;
  onLoggedIn: (res: LoginResult, password: string) => void;
  onListener: (user: User) => void;
}) {
  const [username, setUsername] = useState('');
  const [password, setPassword] = useState('');
  const [busy, setBusy] = useState(false);
  const [wrong, setWrong] = useState(false);
  const [forgot, setForgot] = useState(false);
  const errorToast = useErrorToast();
  const toast = useToast();
  const [touched, setTouched] = useState(false);
  const [shake, setShake] = useState(0);
  const passwordRef = useRef<HTMLInputElement>(null);
  const serverName = useHealth().data?.name;
  const usernameError = touched && !username.trim() ? t.validation.username : null;
  const passwordError = touched && !password ? t.validation.password : null;

  // Lejárt munkamenet: figyelmeztetés a szigetben; belépéskor bezárul.
  useEffect(() => (expired ? toast({ text: t.login.expired, tone: 'warn' }) : undefined), [expired, toast]);

  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (!username.trim() || !password) {
      setTouched(true);
      focusFirstInvalid(e.currentTarget);
      return;
    }
    setTouched(false);
    setBusy(true);
    errorToast.clear();
    try {
      const res = await api<LoginResult>('POST', '/api/auth/login', { username: username.trim(), password, kind: 'web' }, { allow401: true });
      if (res.user.role !== 'admin') {
        // A hallgató munkamenete rögtön megszűnik; csak az üzenetet látja.
        await api('POST', '/api/auth/logout', undefined, { allow401: true }).catch(() => undefined);
        onListener(res.user);
        return;
      }
      onLoggedIn(res, password);
    } catch (err) {
      const wrong = err instanceof ApiError && err.code === 'invalid_credentials';
      errorToast.show(wrong ? t.login.wrong : errorText(err));
      setWrong(wrong);
      setShake((n) => n + 1);
      if (wrong) {
        setPassword('');
        setForgot(true);
        passwordRef.current?.focus();
      }
    } finally {
      setBusy(false);
    }
  };

  useTitle(null);
  return (
    <AuthCard shake={shake}>
      <h1>{t.login.title}</h1>
      <div className="sub">{serverName ? `${serverName} · ${location.host}` : location.host}</div>
      <form onSubmit={submit} noValidate>
        <Field label={t.common.username} error={usernameError}>
          <input className="in" autoComplete="username" autoCapitalize="none" spellCheck={false} value={username} onChange={(e) => setUsername(e.target.value)} autoFocus required />
        </Field>
        <Field label={t.common.password} error={passwordError}>
          <input
            ref={passwordRef}
            className={wrong && !password ? 'in err' : 'in'}
            type="password"
            autoComplete="current-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            required
          />
        </Field>
        <Button type="submit" className="btn pri wide" busy={busy} busyText={t.login.busy}>
          {t.login.submit}
        </Button>
      </form>
      {forgot ? (
        <Alert icon="key" small>
          <b>{t.login.forgotTitle}</b> {t.login.forgotText}
          <Code>{t.login.resetCommand(username.trim())}</Code>
        </Alert>
      ) : (
        <div style={{ textAlign: 'center' }}>
          <button type="button" className="lnk quiet" onClick={() => setForgot(true)}>
            {t.login.forgot}
          </button>
        </div>
      )}
      <div className="foot">
        {t.login.foot1}
        <br />
        {t.login.foot2}
      </div>
    </AuthCard>
  );
}

export function ListenerPage({ user, onBack }: { user: User; onBack: () => void }) {
  return (
    <AuthCard center>
      <div style={{ display: 'flex', justifyContent: 'center', marginTop: 8 }}>
        <Avatar user={user} size={56} />
      </div>
      <h1 style={{ marginTop: 0 }}>{t.listener.hello(userName(user))}</h1>
      <div className="sub" style={{ marginTop: -6, fontSize: 14 }}>
        {t.listener.text}
      </div>
      <div style={{ textAlign: 'left' }}>
        <Alert>{t.listener.info}</Alert>
      </div>
      <button type="button" className="btn wide" onClick={onBack} autoFocus>
        {t.listener.back}
      </button>
    </AuthCard>
  );
}

export function SetupPage({ onDone, onAlreadySetUp }: { onDone: (res: LoginResult) => void; onAlreadySetUp: () => void }) {
  const [code, setCode] = useState('');
  const [username, setUsername] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [busy, setBusy] = useState(false);
  const errorToast = useErrorToast();
  const [touched, setTouched] = useState(false);
  const [shake, setShake] = useState(0);

  const pwProblem = passwordProblem(password, username);
  const againProblem = touched && !again ? t.validation.repeat : repeatProblem(password, again);

  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setTouched(true);
    if (!code.trim() || !username.trim() || pwProblem || password !== again) {
      focusFirstInvalid(e.currentTarget);
      return;
    }
    setBusy(true);
    errorToast.clear();
    try {
      const res = await api<LoginResult>(
        'POST',
        '/api/setup',
        { code: code.trim(), username: username.trim(), displayName: displayName.trim() || null, password, kind: 'web' },
        { allow401: true },
      );
      onDone(res);
    } catch (err) {
      if (err instanceof ApiError && err.status === 409) {
        onAlreadySetUp();
        return;
      }
      errorToast.show(err instanceof ApiError && err.code === 'invalid_setup_code' ? t.setup.wrongCode : errorText(err));
      setShake((n) => n + 1);
    } finally {
      setBusy(false);
    }
  };

  useTitle(t.setup.title);
  return (
    <AuthCard wide shake={shake}>
      <h1>{t.setup.title}</h1>
      <div className="sub">{t.setup.sub}</div>
      <form onSubmit={submit} noValidate>
        <Field label={t.setup.code} error={touched && !code.trim() ? t.validation.code : null}>
          <input className="in code" autoComplete="one-time-code" spellCheck={false} value={code} onChange={(e) => setCode(e.target.value)} autoFocus required />
        </Field>
        <Alert small>
          {t.setup.codeHelp}
          <Code>{t.setup.codeCommand}</Code>
        </Alert>
        <div className="g2" style={{ gap: 12 }}>
          <Field label={t.common.username} error={touched && !username.trim() ? t.validation.username : null}>
            <input className="in" autoComplete="username" autoCapitalize="none" spellCheck={false} value={username} onChange={(e) => setUsername(e.target.value)} required />
          </Field>
          <Field
            label={
              <>
                {t.common.displayName} <span className="mt">{t.common.optional}</span>
              </>
            }
          >
            <input className="in" autoComplete="name" value={displayName} onChange={(e) => setDisplayName(e.target.value)} />
          </Field>
        </div>
        <Field label={t.common.password} help={t.common.passwordHelp} error={touched || password.length >= 8 ? pwProblem : null}>
          <input className="in" type="password" autoComplete="new-password" value={password} onChange={(e) => setPassword(e.target.value)} required />
        </Field>
        <Field label={t.common.passwordAgain} error={againProblem}>
          <input className="in" type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} required />
        </Field>
        <Button type="submit" className="btn pri wide" busy={busy} busyText={t.setup.busy}>
          {t.setup.submit}
        </Button>
      </form>
      <div className="foot">{t.setup.foot}</div>
    </AuthCard>
  );
}

export function ChangeTempPasswordPage({
  me,
  knownPassword,
  onDone,
  onLogout,
}: {
  me: Me;
  knownPassword: string | null;
  onDone: () => void;
  onLogout: () => void;
}) {
  const [current, setCurrent] = useState('');
  const [askCurrent, setAskCurrent] = useState(!knownPassword);
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [busy, setBusy] = useState(false);
  const errorToast = useErrorToast();
  const [touched, setTouched] = useState(false);
  const [shake, setShake] = useState(0);
  const username = me.user.username;
  const pwProblem = passwordProblem(password, username);
  const againProblem = touched && !again ? t.validation.repeat : repeatProblem(password, again);

  const submit = async (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setTouched(true);
    if ((askCurrent && !current) || pwProblem || password !== again) {
      focusFirstInvalid(e.currentTarget);
      return;
    }
    setBusy(true);
    errorToast.clear();
    try {
      await api('POST', '/api/me/password', { currentPassword: askCurrent ? current : knownPassword, newPassword: password });
      onDone();
    } catch (err) {
      if (err instanceof ApiError && err.code === 'wrong_password') setAskCurrent(true);
      errorToast.show(errorText(err));
      setShake((n) => n + 1);
    } finally {
      setBusy(false);
    }
  };

  useTitle(t.tempPassword.title);
  return (
    <AuthCard shake={shake}>
      <h1>{t.tempPassword.title}</h1>
      <div className="sub">
        {t.tempPassword.sub(userName(me.user))}
        <br />
        {t.tempPassword.sub2}
      </div>
      <form onSubmit={submit} noValidate>
        <input type="text" autoComplete="username" value={username} readOnly hidden />
        {askCurrent && (
          <Field label={t.common.currentPassword} error={touched && !current ? t.validation.currentPassword : null}>
            <input className="in" type="password" autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.target.value)} required autoFocus />
          </Field>
        )}
        <Field label={t.common.newPassword} help={t.common.passwordHelpLong} error={touched || password.length >= 8 ? pwProblem : null}>
          <input
            className="in"
            type="password"
            autoComplete="new-password"
            value={password}
            onChange={(e) => setPassword(e.target.value)}
            autoFocus={!askCurrent}
            required
          />
        </Field>
        <Field label={t.common.newPasswordAgain} error={againProblem}>
          <input className="in" type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} required />
        </Field>
        <Button type="submit" className="btn pri wide" busy={busy} busyText={t.tempPassword.busy}>
          {t.tempPassword.submit}
        </Button>
      </form>
      <div style={{ textAlign: 'center' }}>
        <button type="button" className="lnk quiet" onClick={onLogout}>
          {t.common.logout}
        </button>
      </div>
    </AuthCard>
  );
}

/** A szerver nem válaszol (pl. újraindul). */
export function ServerDownPage({ error, onRetry }: { error: unknown; onRetry: () => void }) {
  return (
    <AuthCard>
      <Alert tone="e">{errorText(error)}</Alert>
      <button type="button" className="btn wide" onClick={onRetry}>
        <Icon name="scan" size={16} />
        {t.common.retry}
      </button>
    </AuthCard>
  );
}

export function Loading() {
  return (
    <div className="loading" aria-busy="true">
      <span className="sr">{t.common.loading}</span>
    </div>
  );
}
