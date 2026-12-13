// Saját fiók: megjelenített név, eszközeim, jelszócsere.

import { useState, type FormEvent } from 'react';

import { errorText } from '../api/client';
import { useChangePassword, useMySessions, useRevokeMySession, useUpdateMe } from '../api/queries';
import type { Me } from '../api/types';
import { Icon } from '../components/Icon';
import { Collapse, Pending, SkelRows } from '../components/motion';
import { useErrorToast, useToast } from '../components/toast';
import { Alert, Button, Field, LoadError, PageHead, Tag } from '../components/ui';
import { t } from '../i18n';
import { byLastSeen, clientText, deviceIcon } from '../lib/devices';
import { when } from '../lib/format';
import { usePresence } from '../lib/motion';
import { focusFirstInvalid, passwordProblem, repeatProblem } from '../lib/validate';

function Profile({ me }: { me: Me }) {
  const [displayName, setDisplayName] = useState(me.user.displayName ?? '');
  const update = useUpdateMe();
  const toast = useToast();
  const dirty = displayName.trim() !== (me.user.displayName ?? '');
  const save = (e: FormEvent) => {
    e.preventDefault();
    update.mutate(displayName.trim() || null, { onSuccess: () => toast({ text: t.common.saved }) });
  };
  return (
    <form className="card stack" onSubmit={save}>
      <div className="ch">
        <h2>{t.account.profile}</h2>
        {me.user.role === 'admin' ? <Tag tone="hr">{t.common.roles.admin}</Tag> : <Tag tone="mute">{t.common.roles.listener}</Tag>}
      </div>
      <Field label={t.common.username} help={t.account.usernameFixed}>
        <input className="in mono" value={me.user.username} readOnly />
      </Field>
      <Field label={t.common.displayName} error={update.isError ? errorText(update.error) : null}>
        <input className="in" value={displayName} onChange={(e) => setDisplayName(e.target.value)} placeholder={me.user.username} autoComplete="name" />
      </Field>
      <div>
        <Button type="submit" busy={update.isPending} disabled={!dirty}>
          {t.common.save}
        </Button>
      </div>
    </form>
  );
}

function MyDevices() {
  const sessions = useMySessions();
  const revoke = useRevokeMySession();
  const toast = useToast();
  const list = [...(sessions.data ?? [])].sort((a, b) => Number(b.current) - Number(a.current) || byLastSeen(a, b));
  const [rows, gone] = usePresence(list, (s) => String(s.id));
  return (
    <div className="card" style={{ padding: '20px 20px 8px' }}>
      <div className="ch">
        <h2>{t.account.devices}</h2>
        {sessions.data && <span className="r">{t.users.deviceCount(list.length)}</span>}
      </div>
      {sessions.isError && <LoadError error={sessions.error} onRetry={() => void sessions.refetch()} />}
      {sessions.isPending && (
        <Pending>
          <SkelRows rows={2} />
        </Pending>
      )}
      {rows.map(({ key, item: s, state }) => (
        <Collapse className="row" key={key} state={state} onGone={() => gone(key)}>
          <Icon name={deviceIcon(s)} size={16} style={{ color: 'var(--t2)' }} />
          <div style={{ minWidth: 0 }}>
            <div>{s.deviceName}</div>
            <div className="m mt ell" style={{ marginTop: 2 }}>
              {[clientText(s), s.current ? s.lastIp : when(s.lastSeenAt)].filter(Boolean).join(' · ')}
            </div>
          </div>
          <span className="r">
            {s.current ? (
              <Tag tone="mute">{t.common.thisBrowser}</Tag>
            ) : (
              <button
                type="button"
                className="lnk"
                disabled={revoke.isPending && revoke.variables === s.id}
                onClick={() => revoke.mutate(s.id, { onError: (e) => toast({ text: errorText(e), tone: 'error' }) })}
              >
                {t.common.signOutDevice}
              </button>
            )}
          </span>
        </Collapse>
      ))}
    </div>
  );
}

function ChangePassword({ me }: { me: Me }) {
  const [current, setCurrent] = useState('');
  const [password, setPassword] = useState('');
  const [again, setAgain] = useState('');
  const [touched, setTouched] = useState(false);
  const change = useChangePassword();
  const toast = useToast();
  const errorToast = useErrorToast();
  const pwProblem = passwordProblem(password, me.user.username);
  const againProblem = touched && !again ? t.validation.repeat : repeatProblem(password, again);

  const submit = (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setTouched(true);
    errorToast.clear();
    if (!current || pwProblem || password !== again) {
      focusFirstInvalid(e.currentTarget);
      return;
    }
    change.mutate(
      { currentPassword: current, newPassword: password },
      {
        onSuccess: () => {
          setCurrent('');
          setPassword('');
          setAgain('');
          setTouched(false);
          toast({ text: t.account.changed });
        },
        onError: (err) => errorToast.show(errorText(err)),
      },
    );
  };
  return (
    <form className="card stack" onSubmit={submit} noValidate>
      <div className="ch">
        <h2>{t.account.passwordTitle}</h2>
      </div>
      <input type="text" autoComplete="username" value={me.user.username} readOnly hidden />
      <Field label={t.common.currentPassword} error={touched && !current ? t.validation.currentPassword : null}>
        <input className="in" type="password" autoComplete="current-password" value={current} onChange={(e) => setCurrent(e.target.value)} />
      </Field>
      <Field label={t.common.newPassword} help={t.common.passwordHelpLong} error={touched || password.length >= 8 ? pwProblem : null}>
        <input className="in" type="password" autoComplete="new-password" value={password} onChange={(e) => setPassword(e.target.value)} />
      </Field>
      <Field label={t.common.newPasswordAgain} error={againProblem}>
        <input className="in" type="password" autoComplete="new-password" value={again} onChange={(e) => setAgain(e.target.value)} />
      </Field>
      <Alert>{t.account.passwordInfo}</Alert>
      <div>
        <Button type="submit" className="btn pri" busy={change.isPending} busyText={t.account.changing}>
          {t.account.change}
        </Button>
      </div>
    </form>
  );
}

export function Account({ me, onLogout }: { me: Me; onLogout?: () => void }) {
  return (
    <>
      <PageHead
        title={t.account.title}
        sub={t.account.sub}
        actions={
          onLogout && (
            <button type="button" className="btn" onClick={onLogout}>
              <Icon name="out" size={16} />
              {t.common.logout}
            </button>
          )
        }
      />
      <div className="g2" style={{ alignItems: 'start' }}>
        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <Profile me={me} />
          <MyDevices />
        </div>
        <ChangePassword me={me} />
      </div>
    </>
  );
}
