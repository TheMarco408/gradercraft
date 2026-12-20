import { client, readData, serverClient } from './client';
import type { components } from './schema';

export type FolderContents = components['schemas']['FolderContentsModel'];
export type FolderFile = components['schemas']['FolderFileModel'];
export type FolderKind = FolderFile['kind'];

/** Show the system folder window on the server's computer; null when closed. */
export async function browseFolder(
  start?: string,
  purpose: 'assignment' | 'course' | 'courses' = 'assignment'
) {
  const data = readData(
    await serverClient.POST('/api/folder-intake/browse', {
      body: { path: start ?? '', purpose },
    })
  );
  return data.path ?? null;
}

/** What the folder holds, with a guess for each file. */
export async function scanFolder(path: string) {
  return readData(
    await serverClient.POST('/api/folder-intake/scan', { body: { path } })
  );
}

/** One file from the folder, as a File the upload routes take. */
export async function folderFile(path: string, name: string, type: string) {
  const blob = readData(
    await serverClient.POST('/api/folder-intake/file', {
      body: { path, name },
      parseAs: 'blob',
    })
  );
  const base = name.split('/').pop() ?? name;
  return new File([blob], base, { type });
}

/** Make an assignment from the folder's answer key, keeping the pictures it
 * names in the course; `picture_problems` says which could not be kept. */
export async function createFromFolderKey(path: string, name: string) {
  return readData(
    await client.POST('/api/assignments/from-folder-key', {
      body: { path, name },
    })
  );
}
