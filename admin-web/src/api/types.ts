// Az API típusai. A schema.ts az api/openapi.json-ból készül: npm run gen:api.

import type { components } from './schema';

type S = components['schemas'];

export type ActiveDevice = S['ActiveDevice'];
export type AlbumDetail = S['AlbumDetail'];
export type AnalysisStatus = S['AnalysisStatus'];
export type AlbumMetadata = S['AlbumMetadata'];
export type AlbumMetadataUpdate = S['AlbumMetadataUpdate'];
export type ConnectCommand = S['Command'];
export type CreatedUser = S['CreatedUser'];
export type DuplicateGroup = S['DuplicateGroup'];
export type Folder = S['Folder'];
export type Health = S['Health'];
export type IssueAlbum = S['IssueAlbum'];
export type LibraryIssues = S['LibraryIssues'];
export type LibraryMap = S['LibraryMap'];
export type LoginResult = S['LoginResult'];
export type Me = S['Me'];
export type MetadataAlbum = S['MetadataAlbum'];
export type MetadataAlbumPage = S['MetadataAlbumPage'];
/** A metaadat-lista szűrője (a leírásban a lekérdezés paramétere). */
export type MetadataFilter = 'incomplete' | 'all' | 'edited';
export type MetadataReset = S['MetadataReset'];
export type MetadataTrack = S['MetadataTrack'];
export type MissingField = S['MissingField'];
export type ReleaseCandidate = S['ReleaseCandidate'];
export type ReleaseDetails = S['ReleaseDetails'];
export type Role = S['Role'];
export type ScanProgress = S['ScanProgress'];
export type ScanStatus = S['ScanStatus'];
export type ScanSummary = S['ScanSummary'];
export type ServerInfo = S['ServerInfo'];
export type Session = S['Session'];
export type Settings = S['Settings'];
export type SettingsPatch = S['SettingsPatch'];
export type SetupRequest = S['SetupRequest'];
export type SetupStatus = S['SetupStatus'];
export type TemporaryPassword = S['TemporaryPassword'];
export type Track = S['Track'];
export type UnreadableFile = S['UnreadableFile'];
export type UpdateInfo = S['UpdateInfo'];
export type UpdateMode = S['Mode'];
export type UpdatePhase = S['Phase'];
export type UploadedCover = S['UploadedCover'];
export type User = S['User'];
export type UserUpdate = S['UserUpdate'];
export type NewUser = S['NewUser'];
