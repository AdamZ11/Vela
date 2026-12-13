// Felhasználók és eszközök: fiókok létrehozása, szerkesztése, ideiglenes jelszó, kiléptetés.

import { useState, type FormEvent } from 'react';

import { errorText } from '../api/client';
import {
  useCreateUser,
  useDeleteUser,
  useResetPassword,
  useRevokeSession,
  useSessions,
  useUpdateUser,
  useUsers,
} from '../api/queries';
import type { Me, Role, Session, User } from '../api/types';
import { Icon } from '../components/Icon';
import { Collapse, Pending, SkelCard } from '../components/motion';
import { useToast } from '../components/toast';
import { Alert, Avatar, Button, Choice, Dialog, Drawer, Field, LoadError, PageHead, Tag, Toggle, userName } from '../components/ui';
import { t } from '../i18n';
import { copyText } from '../lib/clipboard';
import { byLastSeen, clientText, deviceIcon, isActiveNow } from '../lib/devices';
import { date, when } from '../lib/format';
import { usePresence } from '../lib/motion';
import { Link } from '../lib/router';
import { focusFirstInvalid, passwordProblem } from '../lib/validate';

const roleOptions = (short: boolean, selfLock = false) => [
  { value: 'listener' as Role, title: t.common.roles.listener, text: short ? t.users.listenerShort : t.users.listenerText, disabled: selfLock },
  { value: 'admin' as Role, title: t.common.roles.admin, text: short ? t.users.adminShort : t.users.adminText },
];

function UserState({ user }: { user: User }) {
  if (user.disabled) return <Tag tone="bad">{t.users.disabled}</Tag>;
  if (user.mustChangePassword) return <Tag tone="warn">{t.users.temp}</Tag>;
  return <Tag tone="ok">{t.users.active}</Tag>;
}

/** A jelszó megmutatása egyszer, másolással. */
function SecretDialog({ title, lead, username, password, onClose }: { title: string; lead: string; username: string; password: string | null; onClose: () => void }) {
  const [copied, setCopied] = useState<boolean | null>(null);
  return (
    <Dialog
      title={title}
      width={580}
      onClose={onClose}
      head={
        <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
          <div
            style={{ width: 32, height: 32, borderRadius: '50%', background: 'rgba(74,222,128,.14)', color: 'var(--okt)', display: 'flex', alignItems: 'center', justifyContent: 'center' }}
          >
            <Icon name="check" size={16} />
          </div>
          <h3 aria-hidden="true">{title}</h3>
        </div>
      }
    >
      <p className="lead" style={{ margin: 0 }}>
        {lead}
      </p>
      <div className="g2" style={{ gridTemplateColumns: '1fr 1.4fr', gap: 12 }}>
        <div className="fl">
          <span>{t.common.username}</span>
          <div className="code">{username}</div>
        </div>
        <div className="fl">
          <span>{t.users.tempPasswordLabel}</span>
          {password ? (
            <div className="code secret">
              <span style={{ userSelect: 'all' }}>{password}</span>
              <button type="button" className="btn sm" onClick={() => void copyText(password).then(setCopied)}>
                <Icon name={copied ? 'check' : 'copy'} size={14} />
                {copied ? t.common.copied : t.common.copy}
              </button>
            </div>
          ) : (
            <div className="code t2">{t.users.ownPasswordGiven}</div>
          )}
          {copied === false && <span className="help e">{t.common.copyFailed}</span>}
        </div>
      </div>
      {password && (
        <Alert tone="w" icon="lock">
          {t.users.onlyNow}
        </Alert>
      )}
      <div className="ft">
        <button type="button" className="btn pri" onClick={onClose} autoFocus>
          {t.common.done}
        </button>
      </div>
    </Dialog>
  );
}

/** Új felhasználó: űrlap, majd a jelszó megmutatása. Az Áttekintésről is nyitható. */
export function NewUserFlow({ onClose }: { onClose: () => void }) {
  const create = useCreateUser();
  const [username, setUsername] = useState('');
  const [displayName, setDisplayName] = useState('');
  const [role, setRole] = useState<Role>('listener');
  const [mode, setMode] = useState<'generate' | 'own'>('generate');
  const [password, setPassword] = useState('');
  const [touched, setTouched] = useState(false);
  const [result, setResult] = useState<{ user: User; password: string | null } | null>(null);

  if (result) {
    return (
      <SecretDialog
        title={t.users.created(userName(result.user))}
        lead={t.users.createdLead}
        username={result.user.username}
        password={result.password}
        onClose={onClose}
      />
    );
  }

  const pwProblem = mode === 'own' ? passwordProblem(password, username) : null;
  const submit = (e: FormEvent<HTMLFormElement>) => {
    e.preventDefault();
    setTouched(true);
    if (!username.trim() || pwProblem) {
      focusFirstInvalid(e.currentTarget);
      return;
    }
    create.mutate(
      { username: username.trim(), displayName: displayName.trim() || null, role, password: mode === 'own' ? password : null },
      { onSuccess: (res) => setResult({ user: res.user, password: res.temporaryPassword ?? null }) },
    );
  };
  return (
    <Dialog title={t.users.newUser} width={620} onClose={onClose} busy={create.isPending}>
      <form onSubmit={submit} style={{ display: 'contents' }} noValidate>
        <div className="g2" style={{ gap: 14 }}>
          <Field label={t.common.username} help={t.common.usernameHelp} error={touched && !username.trim() ? t.validation.newUsername : null}>
            <input className="in mono" value={username} onChange={(e) => setUsername(e.target.value)} autoCapitalize="none" spellCheck={false} autoComplete="off" autoFocus />
          </Field>
          <Field
            label={
              <>
                {t.common.displayName} <span className="mt">{t.common.optional}</span>
              </>
            }
          >
            <input className="in" value={displayName} onChange={(e) => setDisplayName(e.target.value)} autoComplete="off" />
          </Field>
        </div>
        <Choice label={t.users.role} value={role} onChange={setRole} options={roleOptions(false)} />
        <Choice
          label={t.users.passwordChoice}
          value={mode}
          onChange={setMode}
          options={[
            { value: 'generate', title: t.users.generate, text: t.users.generateText },
            { value: 'own', title: t.users.own, text: t.users.ownText },
          ]}
        />
        {mode === 'own' && (
          <Field label={t.users.tempPasswordLabel} help={t.common.passwordHelp} error={touched || password.length >= 8 ? pwProblem : null}>
            <input className="in" type="text" value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="off" spellCheck={false} />
          </Field>
        )}
        {create.isError && <Alert tone="e">{errorText(create.error)}</Alert>}
        <div className="ft">
          <button type="button" className="btn" onClick={onClose} disabled={create.isPending}>
            {t.common.cancel}
          </button>
          <Button type="submit" className="btn pri" busy={create.isPending} busyText={t.users.creating}>
            {t.users.create}
          </Button>
        </div>
      </form>
    </Dialog>
  );
}

function DeleteDialog({ user, devices, onClose, onDone }: { user: User; devices: number; onClose: () => void; onDone: () => void }) {
  const del = useDeleteUser();
  const update = useUpdateUser();
  const toast = useToast();
  const busy = del.isPending || update.isPending;
  const error = del.error ?? update.error;
  return (
    <Dialog title={t.users.deleteTitle(userName(user))} lead={t.users.deleteLead(devices)} onClose={onClose} busy={busy}>
      {error && <Alert tone="e">{errorText(error)}</Alert>}
      <div className="ft">
        <button type="button" className="btn" onClick={onClose} disabled={busy} autoFocus>
          {t.common.cancel}
        </button>
        {!user.disabled && (
          <Button
            busy={update.isPending}
            disabled={busy}
            onClick={() =>
              update.mutate(
                { id: user.id, disabled: true },
                {
                  onSuccess: () => {
                    toast({ text: t.users.disabledToast(userName(user)) });
                    onDone();
                  },
                },
              )
            }
          >
            {t.users.disableInstead}
          </Button>
        )}
        <Button
          className="btn dngp"
          busy={del.isPending}
          busyText={t.users.deleting}
          disabled={busy}
          // A frissülő listából a törölt felhasználó kikerül, ezzel ez az ablak is eltűnik, mielőtt a mutate
          // visszajelzései lefutnának: ezért az ígéretre várunk. A hibát a fenti sáv mutatja.
          onClick={() =>
            void del.mutateAsync(user.id).then(() => {
              toast({ text: t.users.deletedToast(userName(user)) });
              onDone();
            }, () => undefined)
          }
        >
          {t.users.deleteForever}
        </Button>
      </div>
    </Dialog>
  );
}

function DeviceRows({ sessions, empty }: { sessions: Session[]; empty: string }) {
  const revoke = useRevokeSession();
  const toast = useToast();
  const [rows, gone] = usePresence(sessions, (s) => String(s.id));
  if (rows.length === 0) return <div className="help">{empty}</div>;
  return (
    <div>
      {rows.map(({ key, item: s, state }, i) => (
        <Collapse className={i === 0 ? 'row first' : 'row'} key={key} state={state} onGone={() => gone(key)}>
          <Icon name={deviceIcon(s)} size={16} style={{ color: 'var(--t2)' }} />
          <span className="ell">{s.deviceName}</span>
          <span className="m mt" style={{ whiteSpace: 'nowrap' }}>
            {when(s.lastSeenAt)}
          </span>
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

function EditDrawer({ user, me, sessions, onClose }: { user: User; me: Me; sessions: Session[]; onClose: () => void }) {
  const self = user.id === me.user.id;
  const update = useUpdateUser();
  const reset = useResetPassword();
  const toast = useToast();
  const [displayName, setDisplayName] = useState(user.displayName ?? '');
  const [role, setRole] = useState<Role>(user.role);
  const [disabled, setDisabled] = useState(user.disabled);
  const [deleting, setDeleting] = useState(false);
  const [secret, setSecret] = useState<string | null>(null);
  const mine = sessions.filter((s) => s.userId === user.id).sort(byLastSeen);

  const changes: { displayName?: string | null; role?: Role; disabled?: boolean } = {};
  if (displayName.trim() !== (user.displayName ?? '')) changes.displayName = displayName.trim() || null;
  if (role !== user.role) changes.role = role;
  if (disabled !== user.disabled) changes.disabled = disabled;
  const dirty = Object.keys(changes).length > 0;

  const save = (e: FormEvent) => {
    e.preventDefault();
    if (!dirty) return onClose();
    update.mutate(
      { id: user.id, ...changes },
      {
        onSuccess: (saved) => {
          toast({ text: t.users.savedToast(userName(saved)) });
          onClose();
        },
      },
    );
  };

  if (secret !== null)
    return <SecretDialog title={t.users.resetDone(userName(user))} lead={t.users.resetLead} username={user.username} password={secret} onClose={onClose} />;
  if (deleting) return <DeleteDialog user={user} devices={mine.length} onClose={() => setDeleting(false)} onDone={onClose} />;

  const busy = update.isPending || reset.isPending;
  const error = update.error ?? reset.error;
  return (
    <Drawer title={userName(user)} onClose={onClose} busy={busy}>
      <form onSubmit={save} style={{ display: 'contents' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
          <Avatar user={user} size={44} />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ fontSize: 20, fontWeight: 700, letterSpacing: '-.4px' }} className="ell">
              {userName(user)}
              {self && (
                <span className="mt" style={{ fontSize: 14, fontWeight: 400 }}>
                  {' '}
                  {t.common.you}
                </span>
              )}
            </div>
            <div className="m mt" style={{ marginTop: 3 }}>
              {t.users.createdAt(user.username, date(user.createdAt))}
            </div>
          </div>
          <button type="button" className="ib" onClick={onClose} aria-label={t.common.close} disabled={busy}>
            <Icon name="x" />
          </button>
        </div>
        {self && (
          <Alert icon="shield">
            {t.users.selfInfo1}
            <Link to="/fiok" className="lnk" onClick={onClose}>
              {t.nav.account}
            </Link>
            {t.users.selfInfo2}
          </Alert>
        )}
        <Field label={t.common.displayName}>
          <input className="in" value={displayName} onChange={(e) => setDisplayName(e.target.value)} placeholder={user.username} autoComplete="off" />
        </Field>
        <Choice label={t.users.role} value={role} onChange={setRole} options={roleOptions(true, self)} />
        <div className="sec">
          <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
            <div style={{ flex: 1 }}>
              <h4>{t.users.disable}</h4>
              <div className="help" style={{ marginTop: 3 }}>
                {t.users.disableText}
              </div>
            </div>
            <Toggle on={disabled} onChange={setDisabled} disabled={self} label={t.users.disable} />
          </div>
        </div>
        {!self && (
          <div className="sec">
            <h4>{t.users.passwordSection}</h4>
            <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}>
              <Button
                className="btn sm"
                icon="key"
                busy={reset.isPending}
                busyText={t.users.resetting}
                disabled={busy}
                onClick={() => reset.mutate(user.id, { onSuccess: (r) => setSecret(r.temporaryPassword ?? '') })}
              >
                {t.users.reset}
              </Button>
              <span className="help">{t.users.resetText}</span>
            </div>
          </div>
        )}
        <div className="sec">
          <h4>{t.users.hisDevices}</h4>
          <DeviceRows sessions={mine} empty={t.users.noHisDevices} />
        </div>
        {error && <Alert tone="e">{errorText(error)}</Alert>}
        <div className="foot">
          <button type="button" className="btn dng" disabled={self || busy} onClick={() => setDeleting(true)}>
            <Icon name="trash" size={15} />
            {t.users.delete}
          </button>
          <span style={{ flex: 1 }} />
          <button type="button" className="btn" onClick={onClose} disabled={busy}>
            {t.common.cancel}
          </button>
          <Button type="submit" className="btn pri" busy={update.isPending} disabled={busy && !update.isPending}>
            {t.common.save}
          </Button>
        </div>
      </form>
    </Drawer>
  );
}

export function Users({ me }: { me: Me }) {
  const users = useUsers();
  const sessions = useSessions();
  const revoke = useRevokeSession();
  const toast = useToast();
  const [creating, setCreating] = useState(false);
  const [editing, setEditing] = useState<number | null>(null);
  const list = users.data ?? [];
  const devices = [...(sessions.data ?? [])].sort(byLastSeen);
  const names = new Map(list.map((u) => [u.id, userName(u)]));
  const deviceCount = (id: number) => devices.filter((s) => s.userId === id).length;
  const edited = list.find((u) => u.id === editing);
  const [rows, gone] = usePresence(list, (u) => String(u.id));

  return (
    <>
      <PageHead
        title={t.users.title}
        sub={t.users.sub}
        actions={
          <button type="button" className="btn pri" onClick={() => setCreating(true)}>
            <Icon name="plus" size={16} />
            {t.users.newUser}
          </button>
        }
      />
      {users.isError && <LoadError error={users.error} onRetry={() => void users.refetch()} />}
      {users.isPending && (
        <Pending>
          <SkelCard rows={3} />
        </Pending>
      )}
      {users.data && (
        <div className="card tight">
          <div className="ch">
            <h2>{t.users.list}</h2>
            <span className="r">{t.users.accounts(list.length)}</span>
          </div>
          <div className="tbl-wrap">
            <table className="tbl">
              <thead>
                <tr>
                  <th>{t.users.cols.name}</th>
                  <th>{t.users.cols.role}</th>
                  <th>{t.users.cols.devices}</th>
                  <th>{t.users.cols.lastLogin}</th>
                  <th>{t.users.cols.state}</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {rows.map(({ key, item: u, state }) => (
                  <Collapse as="tr" key={key} state={state} onGone={() => gone(key)}>
                    <td>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 12 }}>
                        <Avatar user={u} />
                        <div style={{ minWidth: 0 }}>
                          <div style={{ fontWeight: 600 }}>
                            {userName(u)}
                            {u.id === me.user.id && (
                              <span className="mt" style={{ fontWeight: 400, fontSize: 12 }}>
                                {' '}
                                {t.common.you}
                              </span>
                            )}
                          </div>
                          <div className="m mt" style={{ marginTop: 2 }}>
                            {u.username}
                          </div>
                        </div>
                      </div>
                    </td>
                    <td>{u.role === 'admin' ? <Tag tone="hr">{t.common.roles.admin}</Tag> : <Tag tone="mute">{t.common.roles.listener}</Tag>}</td>
                    <td className="m">{sessions.data ? deviceCount(u.id) : '–'}</td>
                    <td className="m">{u.lastLoginAt ? when(u.lastLoginAt) : t.common.none}</td>
                    <td>
                      <UserState user={u} />
                    </td>
                    <td className="end">
                      <button type="button" className="lnk" onClick={() => setEditing(u.id)} aria-label={`${t.users.edit}: ${userName(u)}`}>
                        {t.users.edit}
                      </button>
                    </td>
                  </Collapse>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
      {sessions.isError && <LoadError error={sessions.error} onRetry={() => void sessions.refetch()} />}
      {sessions.data && (
        <div className="card tight">
          <div className="ch">
            <h2>{t.users.devices}</h2>
            <span className="r">{t.users.deviceCount(devices.length)}</span>
          </div>
          {devices.length === 0 ? (
            <div className="empty">{t.users.noDevices}</div>
          ) : (
            <div className="tbl-wrap">
              <table className="tbl">
                <thead>
                  <tr>
                    <th>{t.users.devCols.device}</th>
                    <th>{t.users.devCols.user}</th>
                    <th>{t.users.devCols.kind}</th>
                    <th>{t.users.devCols.client}</th>
                    <th>{t.users.devCols.last}</th>
                    <th>{t.users.devCols.ip}</th>
                    <th />
                  </tr>
                </thead>
                <tbody>
                  {devices.map((s) => (
                    <tr key={s.id}>
                      <td>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                          <Icon name={deviceIcon(s)} size={17} style={{ color: 'var(--t2)' }} />
                          <span>{s.deviceName}</span>
                        </div>
                      </td>
                      <td>{names.get(s.userId) ?? s.username}</td>
                      <td>{t.common.kinds[s.kind]}</td>
                      <td className="m t2">{clientText(s)}</td>
                      <td className="m" style={isActiveNow(s) ? { color: 'var(--okt)' } : undefined}>
                        {when(s.lastSeenAt)}
                      </td>
                      <td className="m mt">{s.lastIp ?? t.common.none}</td>
                      <td className="end">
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
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}
      <Alert>
        <b>{t.users.helpNew}</b>
        {t.users.helpNewText}
        <b>{t.users.helpForgot}</b>
        {t.users.helpForgotText}
      </Alert>
      {creating && <NewUserFlow onClose={() => setCreating(false)} />}
      {edited && <EditDrawer key={edited.id} user={edited} me={me} sessions={devices} onClose={() => setEditing(null)} />}
    </>
  );
}
