// A belépés állapota dönti el, mi látszik: első beállítás, belépés, jelszócsere vagy az admin felület.

import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback, useEffect, useRef, useState } from 'react';

import { api, setAuthHandlers } from './api/client';
import { keys, meQuery, setupQuery } from './api/queries';
import type { LoginResult, Me, User } from './api/types';
import { Shell } from './components/Shell';
import { ToastProvider } from './components/toast';
import { motionOk, ms } from './lib/motion';
import { navigate, usePath } from './lib/router';
import { Account } from './pages/Account';
import { Analysis } from './pages/Analysis';
import { ChangeTempPasswordPage, ListenerPage, Loading, LoginPage, ServerDownPage, SetupPage } from './pages/Auth';
import { Issues } from './pages/Issues';
import { Library } from './pages/Library';
import { Metadata } from './pages/Metadata';
import { NotFound } from './pages/NotFound';
import { Overview } from './pages/Overview';
import { Settings } from './pages/Settings';
import { Update } from './pages/Update';
import { Users } from './pages/Users';

const sectionOf = (path: string) => path.split('/')[1] ?? '';

function Page({ path, me, firstRun, onLogout }: { path: string; me: Me; firstRun: boolean; onLogout: () => void }) {
  const [, section, sub] = path.split('/');
  switch (section) {
    case '':
      return <Overview me={me} firstRun={firstRun} />;
    case 'zenetar':
      return <Library />;
    case 'metaadatok':
      return <Metadata id={sub} />;
    case 'elemzes':
      return <Analysis />;
    case 'javitas':
      return <Issues tab={sub} />;
    case 'felhasznalok':
      return <Users me={me} />;
    case 'beallitasok':
      return <Settings />;
    case 'frissites':
      return <Update />;
    case 'fiok':
      return <Account me={me} onLogout={onLogout} />;
    default:
      return <NotFound />;
  }
}

/** A felugró üzenetek a belépő oldalakon is látszanak, ezért a szolgáltató mindent körülvesz. */
/** Oldalváltáskor a régi tartalom egy pillanat alatt elhalványul, az új alulról beúszik
 *  (és a kártyái egymás után érkeznek, lásd `.pg` a stíluslapon). */
function Pages(props: { me: Me; firstRun: boolean; onLogout: () => void }) {
  const path = usePath();
  const [shown, setShown] = useState(path);
  const leaving = sectionOf(shown) !== sectionOf(path) && motionOk();
  useEffect(() => {
    if (!leaving) {
      if (shown !== path) setShown(path);
      return;
    }
    const id = setTimeout(() => setShown(path), ms(150));
    return () => clearTimeout(id);
  }, [leaving, path, shown]);
  const current = leaving ? shown : path;
  return (
    <div className={leaving ? 'pg leave' : 'pg'} key={sectionOf(current)}>
      <Page path={current} {...props} />
    </div>
  );
}

export function App() {
  return (
    <ToastProvider>
      <Gate />
    </ToastProvider>
  );
}

function Gate() {
  const qc = useQueryClient();
  const setup = useQuery(setupQuery);
  const me = useQuery({ ...meQuery, enabled: setup.data?.needed === false });
  const [expired, setExpired] = useState(false);
  const [listener, setListener] = useState<User | null>(null);
  const [firstRun, setFirstRun] = useState(false);
  // A belépéskor megadott jelszó, csak az ideiglenes jelszó cseréjéig (hogy ne kelljen újra beírni).
  const loginPassword = useRef<string | null>(null);

  useEffect(() => {
    setAuthHandlers({
      unauthorized: () => {
        setExpired(true);
        qc.setQueryData(keys.me, null);
      },
      forbidden: () => void qc.invalidateQueries({ queryKey: keys.me, exact: true }),
    });
    return () => setAuthHandlers(null);
  }, [qc]);

  const signedIn = useCallback(
    (res: LoginResult, password: string | null) => {
      // Egy másik felhasználó adatai ne maradjanak a gyorsítótárban.
      qc.removeQueries({ predicate: (q) => q.queryKey[0] !== 'me' && q.queryKey[0] !== 'setup' });
      qc.removeQueries({ queryKey: keys.mySessions });
      qc.setQueryData(keys.me, { user: res.user, session: res.session });
      loginPassword.current = res.user.mustChangePassword ? password : null;
      setExpired(false);
    },
    [qc],
  );

  const logout = useCallback(async () => {
    await api('POST', '/api/auth/logout', undefined, { allow401: true }).catch(() => undefined);
    loginPassword.current = null;
    setExpired(false);
    setFirstRun(false);
    qc.setQueryData(keys.me, null);
    qc.removeQueries({ predicate: (q) => q.queryKey[0] !== 'me' && q.queryKey[0] !== 'setup' });
    navigate('/', { replace: true });
  }, [qc]);

  // Egy már bejelentkezett felhasználót közben lefokoztak: ő is csak az üzenetet látja.
  const user = me.data?.user;
  useEffect(() => {
    if (user && user.role !== 'admin') {
      setListener(user);
      void api('POST', '/api/auth/logout', undefined, { allow401: true }).catch(() => undefined);
      qc.setQueryData(keys.me, null);
    }
  }, [user, qc]);

  if (setup.isPending) return <Loading />;
  if (setup.isError) return <ServerDownPage error={setup.error} onRetry={() => void setup.refetch()} />;
  if (setup.data.needed)
    return (
      <SetupPage
        onDone={(res) => {
          qc.setQueryData(keys.setup, { needed: false });
          signedIn(res, null);
          setFirstRun(true);
          navigate('/', { replace: true });
        }}
        onAlreadySetUp={() => qc.setQueryData(keys.setup, { needed: false })}
      />
    );
  if (listener) return <ListenerPage user={listener} onBack={() => setListener(null)} />;
  if (me.isPending) return <Loading />;
  if (me.isError) return <ServerDownPage error={me.error} onRetry={() => void me.refetch()} />;
  if (!me.data)
    return <LoginPage expired={expired} onLoggedIn={signedIn} onListener={setListener} />;
  if (me.data.user.role !== 'admin') return <Loading />;
  if (me.data.user.mustChangePassword)
    return (
      <ChangeTempPasswordPage
        me={me.data}
        knownPassword={loginPassword.current}
        onDone={() => {
          loginPassword.current = null;
          qc.setQueryData(keys.me, { ...me.data!, user: { ...me.data!.user, mustChangePassword: false } });
          void qc.invalidateQueries({ queryKey: keys.me });
        }}
        onLogout={() => void logout()}
      />
    );
  return (
    <Shell me={me.data} onLogout={() => void logout()}>
      <Pages me={me.data} firstRun={firstRun} onLogout={() => void logout()} />
    </Shell>
  );
}
