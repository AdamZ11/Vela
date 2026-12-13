// Az oldalak adatai (TanStack Query): gyorsítótár, frissítés, és a módosítások után a
// kapcsolódó adatok újratöltése.

import { QueryClient, keepPreviousData, queryOptions, useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useCallback } from 'react';

import { ApiError, api } from './client';
import type {
  ActiveDevice,
  AlbumDetail,
  AlbumMetadata,
  AlbumMetadataUpdate,
  AnalysisStatus,
  ConnectCommand,
  CreatedUser,
  Folder,
  Health,
  LibraryIssues,
  LibraryMap,
  Me,
  MetadataAlbumPage,
  MetadataFilter,
  MetadataReset,
  NewUser,
  ReleaseCandidate,
  ReleaseDetails,
  ScanStatus,
  ServerInfo,
  Session,
  Settings,
  SettingsPatch,
  SetupStatus,
  TemporaryPassword,
  UpdateInfo,
  UploadedCover,
  User,
  UserUpdate,
} from './types';

export const keys = {
  setup: ['setup'] as const,
  me: ['me'] as const,
  mySessions: ['me', 'sessions'] as const,
  server: ['server'] as const,
  scan: ['scan'] as const,
  folders: ['folders'] as const,
  issues: ['issues'] as const,
  users: ['users'] as const,
  sessions: ['sessions'] as const,
  settings: ['settings'] as const,
  metadata: ['metadata'] as const,
  analysis: ['analysis'] as const,
  connect: ['connect'] as const,
  update: ['update'] as const,
};

export function createQueryClient(): QueryClient {
  return new QueryClient({
    defaultOptions: {
      queries: {
        staleTime: 5_000,
        // Csak a hálózati hibát próbálja újra; a 4xx válasz nem javul magától.
        retry: (count, e) => e instanceof ApiError && e.status === 0 && count < 2,
      },
      mutations: { retry: false },
    },
  });
}

const get = <T>(path: string) => () => api<T>('GET', path);

/** A bejelentkezett felhasználó; `null`, ha nincs érvényes munkamenet. */
export const meQuery = queryOptions({
  queryKey: keys.me,
  queryFn: async (): Promise<Me | null> => {
    try {
      return await api<Me>('GET', '/api/me', undefined, { allow401: true });
    } catch (e) {
      if (e instanceof ApiError && e.status === 401) return null;
      throw e;
    }
  },
  staleTime: 60_000,
});
export const setupQuery = queryOptions({
  queryKey: keys.setup,
  queryFn: () => api<SetupStatus>('GET', '/api/setup', undefined, { allow401: true }),
  staleTime: Infinity,
});

export const useMe = () => useQuery(meQuery);
/** A szerver neve és verziója (belépés nélkül is). */
export const useHealth = () =>
  useQuery({ queryKey: ['health'], queryFn: () => api<Health>('GET', '/api/health', undefined, { allow401: true }), staleTime: Infinity });
export const useServer = () => useQuery({ queryKey: keys.server, queryFn: get<ServerInfo>('/api/server'), refetchInterval: 60_000 });
export const useScan = () =>
  useQuery({
    queryKey: keys.scan,
    queryFn: get<ScanStatus>('/api/scan'),
    // Amíg fut, sűrűn; különben ritkán (a napi szkennelés is elindulhat).
    refetchInterval: (q) => (q.state.data?.running ? 1_500 : 30_000),
  });
export const useFolders = () => useQuery({ queryKey: keys.folders, queryFn: get<Folder[]>('/api/folders') });
export const useIssues = () => useQuery({ queryKey: keys.issues, queryFn: get<LibraryIssues>('/api/library/issues'), refetchInterval: 120_000 });
export const useUsers = () => useQuery({ queryKey: keys.users, queryFn: get<User[]>('/api/users') });
export const useSessions = () => useQuery({ queryKey: keys.sessions, queryFn: get<Session[]>('/api/sessions'), refetchInterval: 60_000 });
export const useMySessions = () => useQuery({ queryKey: keys.mySessions, queryFn: get<Session[]>('/api/me/sessions') });
export const useSettings = () => useQuery({ queryKey: keys.settings, queryFn: get<Settings>('/api/settings') });

// Frissítés
const UPDATE_BUSY = ['checking', 'downloading', 'verifying', 'installing', 'restarting'];
/** A futó és a legújabb szerververzió (a szerver óránként legfeljebb egyszer kérdezi a GitHubot).
 *  `fast`: frissítés közben sűrűn kérdez (és a hibát, amíg a szerver újraindul, nem próbálja újra). */
export const useUpdate = (fast = false) =>
  useQuery({
    queryKey: keys.update,
    queryFn: get<UpdateInfo>('/api/update'),
    staleTime: 30_000,
    ...(fast ? { retry: false } : {}),
    refetchInterval: (q) => (fast || UPDATE_BUSY.includes(q.state.data?.status.phase ?? '') ? 1_500 : 15 * 60_000),
  });
export function useCheckUpdate() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => api<UpdateInfo>('POST', '/api/update/check'),
    onSuccess: (data) => qc.setQueryData(keys.update, data),
  });
}
export function useStartUpdate() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => api<UpdateInfo>('POST', '/api/update'),
    onSuccess: (data) => qc.setQueryData(keys.update, data),
  });
}

// Connect
export const useConnectSessions = (live: boolean) =>
  useQuery({ queryKey: keys.connect, queryFn: get<ActiveDevice[]>('/api/connect/sessions'), refetchInterval: live ? 5_000 : false });
export function useConnectCommand() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ device, command }: { device: number; command: ConnectCommand }) => api<void>('POST', `/api/connect/devices/${device}/command`, command),
    onSuccess: () => setTimeout(() => void qc.invalidateQueries({ queryKey: keys.connect }), 400),
  });
}

// Metaadatok
export const useMetadataAlbums = (filter: MetadataFilter, q: string, limit: number) => {
  const params = new URLSearchParams({ filter, limit: String(limit) });
  if (q.trim()) params.set('q', q.trim());
  return useQuery({
    queryKey: [...keys.metadata, 'albums', filter, q.trim(), limit],
    queryFn: get<MetadataAlbumPage>(`/api/metadata/albums?${params}`),
    placeholderData: keepPreviousData,
  });
};
export const useAlbumMetadata = (id: number | null) =>
  useQuery({ queryKey: [...keys.metadata, 'album', id], queryFn: get<AlbumMetadata>(`/api/metadata/albums/${id}`), enabled: id !== null });
/** A MusicBrainz találatai (csak ha kérik: a szerver ilyenkor kérdez az internetről). */
export const useMatches = (id: number, search: { title: string; artist: string } | null) =>
  useQuery({
    queryKey: [...keys.metadata, 'matches', id, search?.title, search?.artist],
    queryFn: get<ReleaseCandidate[]>(`/api/metadata/albums/${id}/matches?${new URLSearchParams(search ?? {})}`),
    enabled: search !== null,
    staleTime: 10 * 60_000,
    retry: false,
  });
export const fetchRelease = (mbid: string) => api<ReleaseDetails>('GET', `/api/metadata/releases/${encodeURIComponent(mbid)}`);

// Zeneelemzés
export const useAnalysis = () =>
  useQuery({
    queryKey: keys.analysis,
    queryFn: get<AnalysisStatus>('/api/analysis'),
    // Amíg fut, gyakran; különben ritkábban (az elemző bármikor jelentkezhet).
    refetchInterval: (q) => (q.state.data?.state === 'running' ? 4_000 : 15_000),
  });
export const useLibraryMap = (live: boolean) =>
  useQuery({
    queryKey: [...keys.analysis, 'map'],
    queryFn: get<LibraryMap>('/api/analysis/map?limit=1500'),
    refetchInterval: live ? 30_000 : false,
    placeholderData: keepPreviousData,
  });
export function useReanalyze() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: () => api<AnalysisStatus>('POST', '/api/analysis/reanalyze'),
    onSuccess: (st) => qc.setQueryData(keys.analysis, st),
  });
}

/** A javítandó tételek száma (a menüben is látszik). */
export function issueCount(i: LibraryIssues | undefined): number {
  if (!i) return 0;
  return i.duplicates.length + i.missingCover.count + i.untagged.count + i.missingInfo.count + i.unreadable.count;
}

/** Ami a zenetár változásakor elavul. */
export function useInvalidateLibrary() {
  const qc = useQueryClient();
  return useCallback(
    () => Promise.all([keys.folders, keys.server, keys.issues, keys.scan].map((queryKey) => qc.invalidateQueries({ queryKey }))),
    [qc],
  );
}

function useAction<A, R>(fn: (a: A) => Promise<R>, invalidate: readonly (readonly string[])[]) {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: fn,
    onSettled: () => Promise.all(invalidate.map((queryKey) => qc.invalidateQueries({ queryKey }))),
  });
}

// Beállítások
export const useUpdateSettings = () => useAction((patch: SettingsPatch) => api<Settings>('PATCH', '/api/settings', patch), [keys.settings, keys.analysis]);

// Zenetár és szkennelés
export const useStartScan = () => useAction((folderId?: number) => api('POST', '/api/scan', folderId ? { folderId } : {}), [keys.scan, keys.folders]);
export const useStopScan = () => useAction(() => api('POST', '/api/scan/stop'), [keys.scan]);
export const useAddFolder = () => useAction((path: string) => api<Folder>('POST', '/api/folders', { path }), [keys.folders, keys.scan]);
export const useRemoveFolder = () =>
  useAction((id: number) => api('DELETE', `/api/folders/${id}`), [keys.folders, keys.server, keys.issues, keys.scan]);

// Javítás
export const useMerge = () =>
  useAction(
    ({ target, others }: { target: number; others: number[] }) => api<AlbumDetail>('POST', `/api/albums/${target}/merge`, { albumIds: others }),
    [keys.issues, keys.server],
  );
export const useDetach = () =>
  useAction(async (versionIds: number[]) => {
    for (const id of versionIds) await api<AlbumDetail>('POST', `/api/versions/${id}/detach`);
  }, [keys.issues, keys.server]);

// Metaadatok
export function useSaveMetadata() {
  const qc = useQueryClient();
  return useMutation({
    mutationFn: ({ id, ...body }: AlbumMetadataUpdate & { id: number }) => api<AlbumMetadata>('PUT', `/api/metadata/albums/${id}`, body),
    onSuccess: (saved) => qc.setQueryData([...keys.metadata, 'album', saved.id], saved),
    onSettled: () => Promise.all([[...keys.metadata, 'albums'], keys.issues, keys.server].map((queryKey) => qc.invalidateQueries({ queryKey }))),
  });
}
export const useResetMetadata = () => useAction((id: number) => api<MetadataReset>('DELETE', `/api/metadata/albums/${id}`), [keys.metadata, keys.scan]);
export const useUploadCover = () => useMutation({ mutationFn: (file: Blob) => api<UploadedCover>('POST', '/api/metadata/covers', file) });

// Felhasználók és eszközök
export const useCreateUser = () => useAction((u: NewUser) => api<CreatedUser>('POST', '/api/users', u), [keys.users]);
export const useUpdateUser = () =>
  useAction(({ id, ...u }: UserUpdate & { id: number }) => api<User>('PATCH', `/api/users/${id}`, u), [keys.users, keys.sessions, keys.me]);
export const useResetPassword = () =>
  useAction((id: number) => api<TemporaryPassword>('POST', `/api/users/${id}/password`), [keys.users, keys.sessions]);
export const useDeleteUser = () => useAction((id: number) => api('DELETE', `/api/users/${id}`), [keys.users, keys.sessions]);
export const useRevokeSession = () => useAction((id: number) => api('DELETE', `/api/sessions/${id}`), [keys.sessions, keys.mySessions]);

// Saját fiók
export const useUpdateMe = () => useAction((displayName: string | null) => api<User>('PATCH', '/api/me', { displayName }), [keys.me, keys.users]);
export const useChangePassword = () =>
  useAction(
    (b: { currentPassword: string; newPassword: string }) => api('POST', '/api/me/password', b),
    [keys.me, keys.mySessions, keys.sessions],
  );
export const useRevokeMySession = () => useAction((id: number) => api('DELETE', `/api/me/sessions/${id}`), [keys.mySessions, keys.sessions]);
