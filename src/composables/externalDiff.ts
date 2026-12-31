import type { FileItem, Item } from '../api';
import { pathKey } from '../utils/pathKey';

export type ExternalChangeKind = 'missing' | 'modified' | 'relocated';

export interface OriginalFile {
  id: number;
  path: string;
  verified: boolean;
}

export interface ExternalChange {
  kind: ExternalChangeKind;
  path: string;
  name: string;
  itemType: 'file' | 'folder';
  message: string;
  originals?: OriginalFile[];
}

const parentPathKey = (path: string): string => {
  const normalized = path.replace(/[\\/]+$/, '').replace(/\\/g, '/');
  const index = normalized.lastIndexOf('/');
  return index > 0 ? pathKey(normalized.slice(0, index)) : '';
};

export function relocationLabel(original: string, target: string) {
  if (parentPathKey(original) === parentPathKey(target)) return '重新命名';
  const fileName = (path: string) => path.split(/[\\/]/).pop();
  return fileName(original) === fileName(target) ? '移動' : '移動並重新命名';
}

export function computeExternalChanges(
  sourcePath: string,
  fileItems: FileItem[],
  dbItems: Item[],
): ExternalChange[] {
  const fsByPath = new Map(fileItems.map(item => [pathKey(item.path), item]));
  const dbByPath = new Map(dbItems.map(item => [pathKey(item.path), item]));
  const changes: ExternalChange[] = [];

  for (const fileItem of fileItems) {
    const dbItem = dbByPath.get(pathKey(fileItem.path));
    if (!dbItem) continue;
    if (dbItem.originals?.length) {
      changes.push({
        kind: 'relocated', path: fileItem.path, name: fileItem.name,
        itemType: 'file', originals: dbItem.originals, message: '可能已移動或重新命名，請核對原紀錄',
      });
      continue;
    }
    if (!fileItem.isDir && dbItem.itemType === 'file') {
      const fsMtime = fileItem.modifiedTime ? Math.floor(new Date(fileItem.modifiedTime).getTime() / 1000) : null;
      const sizeChanged = dbItem.fileSize !== null && fileItem.fileSize !== null && dbItem.fileSize !== fileItem.fileSize;
      const mtimeChanged = dbItem.fileModifiedAt !== null && (fileItem.modifiedSeconds != null
        ? fileItem.modifiedSeconds !== dbItem.fileModifiedAt
        : fsMtime !== null && Math.abs(dbItem.fileModifiedAt - fsMtime) > 90);
      if (sizeChanged || mtimeChanged) {
        changes.push({
          kind: 'modified',
          path: fileItem.path,
          name: fileItem.name,
          itemType: 'file',
          message: '磁碟上的大小或修改時間和原有紀錄不同',
        });
      }
    }
  }

  const paired = new Set(changes.flatMap(change =>
    change.originals?.map(original => pathKey(original.path)) ?? []
  ));
  const currentKey = pathKey(sourcePath);
  for (const dbItem of dbItems) {
    if (parentPathKey(dbItem.path) !== currentKey) continue;
    if (!paired.has(pathKey(dbItem.path)) && !fsByPath.has(pathKey(dbItem.path))) {
      changes.push({
        kind: 'missing',
        path: dbItem.path,
        name: dbItem.name,
        itemType: dbItem.itemType,
        message: '有原始紀錄，但目前目錄中找不到項目',
      });
    }
  }

  return changes;
}
