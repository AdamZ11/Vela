// Az API típusai. A schema.ts az api/openapi.json-ból készül: npm run gen:api.

import type { components } from './schema';

type S = components['schemas'];

export type AlbumDetail = S['AlbumDetail'];
export type CreatedUser = S['CreatedUser'];
export type DuplicateGroup = S['DuplicateGroup'];
export type Folder = S['Folder'];
export type Health = S['Health'];
export type IssueAlbum = S['IssueAlbum'];
export type LibraryIssues = S['LibraryIssues'];
export type LoginResult = S['LoginResult'];
export type Me = S['Me'];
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
export type User = S['User'];
export type UserUpdate = S['UserUpdate'];
export type NewUser = S['NewUser'];
