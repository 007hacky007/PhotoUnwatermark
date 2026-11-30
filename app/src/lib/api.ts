// One typed function per Rust command. The only module that talks to Tauri directly, so
// screen tests can replace it with `vi.mock('../lib/api')`. Failed commands reject with a
// `UserError`.

import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { open } from '@tauri-apps/plugin-dialog';
import { openUrl, revealItemInDir as reveal } from '@tauri-apps/plugin-opener';
import { firstTicket, tag } from './tickets';
import type {
  AddResult,
  AppStatus,
  DeviceFix,
  DeviceStatus,
  DownloadProgress,
  BoardState,
  EditSize,
  FindReport,
  ImageRoute,
  MoveTo,
  OutputCheck,
  PhotoId,
  PhotoInfo,
  ProgressEvent,
  RemoveReport,
  SavedInfo,
  Settings,
  Spot,
} from './types';

function channel<T>(onEvent: (event: T) => void): Channel<T> {
  const ch = new Channel<T>();
  ch.onmessage = onEvent;
  return ch;
}

/** URL of a picture from the `puw` protocol. Pass `version` to load a changed picture again. */
export function imageUrl(route: ImageRoute, id: PhotoId | string, version?: number): string {
  const url = convertFileSrc(`${route}/${id}`, 'puw');
  return version === undefined ? url : `${url}?v=${version}`;
}

// Long jobs. Each call gets its own ticket (`ticketOf(call)` in tickets.ts), and a stop names
// a ticket, so it reaches the job it was meant for and never another one. The app runs one long
// job at a time, and a job started while a stopped one is still finishing waits for it. Screens
// stop a job with `stopJob` (jobs.svelte.ts).

let tickets = firstTicket();

/** Runs `call` under a new ticket and notes the ticket on its promise. */
function job<T>(call: (ticket: number) => Promise<T>): Promise<T> {
  const ticket = ++tickets;
  return tag(call(ticket), ticket);
}

/**
 * Asks the job with ticket `job` (or the download with it) to stop; that job's own call then
 * rejects. Resolves once the app has taken the stop.
 */
export const cancelJob = (job: number | undefined) => invoke<void>('cancel_job', { job });

// Start and download

export const appStatus = () => invoke<AppStatus>('app_status');

export const downloadModels = (onEvent: (p: DownloadProgress) => void) =>
  job((t) => invoke<void>('download_models', { onEvent: channel(onEvent), job: t }));

/** The whole first-launch download in megabytes, rounded to 10 MB ("about 690 MB"). */
export const downloadSize = () => invoke<number>('download_size');

/** Downloads the graphics card helper (Windows); the models load again when next needed. */
export const downloadHelper = (onEvent: (p: DownloadProgress) => void) =>
  job((t) => invoke<void>('download_helper', { onEvent: channel(onEvent), job: t }));

export const removeDownloadedData = () => invoke<void>('remove_downloaded_data');

// Step 1: photos

/** What the window reports while files are dragged over it. `paths` is empty except on a drop. */
export interface DragDrop {
  kind: 'hover' | 'leave' | 'drop';
  paths: string[];
}

/** Calls `onEvent` for files dragged over the window. Resolves with the function that stops it. */
export async function onDragDrop(onEvent: (e: DragDrop) => void): Promise<() => void> {
  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === 'enter' || payload.type === 'over') onEvent({ kind: 'hover', paths: [] });
    else if (payload.type === 'leave') onEvent({ kind: 'leave', paths: [] });
    else onEvent({ kind: 'drop', paths: payload.paths });
  });
}

/** The kinds of photo the app reads (HEIC dropped directly is reported as skipped). */
const PHOTO_EXTENSIONS = ['jpg', 'jpeg', 'png', 'tif', 'tiff', 'webp'];

/** Asks for photos; an empty list when the person cancels. */
export async function choosePhotos(): Promise<string[]> {
  const picked = await open({
    multiple: true,
    directory: false,
    filters: [{ name: 'Photos', extensions: PHOTO_EXTENSIONS }],
  });
  return picked ?? [];
}

/** Asks for a folder; `null` when the person cancels. */
export async function chooseFolder(): Promise<string | null> {
  return open({ multiple: false, directory: true });
}

export const addPaths = (paths: string[]) => job((t) => invoke<AddResult>('add_paths', { paths, job: t }));

export const removePhoto = (id: PhotoId) => job((t) => invoke<void>('remove_photo', { id, job: t }));

export const clearPhotos = () => invoke<void>('clear_photos');

export const listPhotos = () => invoke<PhotoInfo[]>('list_photos');

// Drafts and previews

export const editSize = (id: PhotoId) => invoke<EditSize>('edit_size', { id });

/** Hands the area the editor shows to the app (edit size; non-zero bytes are the area). */
export const putDraft = (id: PhotoId, width: number, height: number, area: Uint8Array) =>
  invoke<void>('put_draft', area, {
    headers: { 'x-photo-id': String(id), 'x-width': String(width), 'x-height': String(height) },
  });

/** Forgets the area sent for a photo whose editor was left without saving. */
export const dropDraft = (id: PhotoId) => invoke<void>('drop_draft', { id });

export const preview = (id: PhotoId, onEvent: (e: ProgressEvent) => void) =>
  job((t) => invoke<void>('preview', { id, onEvent: channel(onEvent), job: t }));

// Cleaning and the results

export const checkOutput = () => invoke<OutputCheck>('check_output');

/** A folder for this set's results instead of the usual one; `null` goes back to the usual one. */
export const setOutputOverride = (path: string | null) =>
  invoke<void>('set_output_override', { path });

/** Shows the file in the system's file manager (Finder, Explorer), in its folder. */
export const revealItemInDir = (path: string) => reveal(path);

// The window

/**
 * Calls `hold` when the person closes the window: the window stays open only when it returns
 * true (and closes when it throws). Resolves with the function that stops it.
 */
export async function onCloseRequested(hold: () => boolean): Promise<() => void> {
  return getCurrentWindow().onCloseRequested((event) => {
    let held = false;
    try {
      held = hold();
    } catch {
      // The window must stay closable.
    }
    if (held) event.preventDefault();
  });
}

/**
 * Calls `onQuit` when the app was asked to quit (Cmd+Q) during a removal; the app has stayed
 * open and quits with `closeWindow`. Resolves with the function that stops it.
 */
export async function onQuitRequested(onQuit: () => void): Promise<() => void> {
  return listen('quit-requested', () => onQuit());
}

/** Closes the window (and so the app) without asking. */
export const closeWindow = () => getCurrentWindow().destroy();

// The groups board

/** Finds the groups in the background; its events keep coming after the screen is gone. */
export const findGroups = (onEvent: (e: ProgressEvent) => void) =>
  job((t) => invoke<FindReport>('find_groups', { onEvent: channel(onEvent), job: t }));

/** Looks for group `group`'s watermark in the photos in no group; resolves with how many it added. */
export const lookForMore = (group: number, onEvent: (e: ProgressEvent) => void) =>
  job((t) => invoke<number>('look_for_more', { group, onEvent: channel(onEvent), job: t }));

export const clearBoard = () => job((t) => invoke<void>('clear_board', { job: t }));

/** Cleans the picked photos of every group. */
export const clean = (onEvent: (e: ProgressEvent) => void) =>
  job((t) => invoke<RemoveReport>('clean', { onEvent: channel(onEvent), job: t }));

export const boardState = () => invoke<BoardState>('board');

export const setCurrent = (group: number | null) => invoke<void>('set_current', { group });

/** The person looked at photo `id` in the editor. */
export const showPhoto = (id: PhotoId) => invoke<void>('show_photo', { id });

/** Moves photos by hand; resolves with the new group's number for a move to a new group. */
export const movePhotos = (ids: PhotoId[], to: MoveTo) => invoke<number | null>('move_photos', { ids, to });

/** Takes back the last move; false when there is none. */
export const undoMove = () => invoke<boolean>('undo_move');

/** Group `group`'s drawing at its frame's edit size: one byte per pixel (0 or 255). */
export async function getShape(group: number): Promise<Uint8Array> {
  return new Uint8Array(await invoke<ArrayBuffer>('group_shape', { group }));
}

/** Hands the drawing the editor shows to the app (the frame's edit size; non-zero bytes are set). */
export const putShape = (group: number, width: number, height: number, area: Uint8Array) =>
  invoke<void>('put_shape', area, {
    headers: { 'x-group': String(group), 'x-width': String(width), 'x-height': String(height) },
  });

export const setSpot = (group: number, id: PhotoId, spot: Spot) => invoke<void>('set_spot', { group, id, spot });

export const moveAll = (group: number, delta: Spot) => invoke<void>('move_all', { group, delta });

export const resetSpot = (group: number, id: PhotoId) => invoke<void>('reset_spot', { group, id });

export const setPicked = (ids: PhotoId[], picked: boolean) => invoke<void>('set_picked', { ids, picked });

/** Saves group `group`'s watermark under `name` and returns its id. */
export const saveGroup = (group: number, name: string) =>
  job((t) => invoke<string>('save_group', { group, name, job: t }));

/** A saved watermark's drawing at its edit size (`width` x `height` of its `SavedInfo`). */
export const getSavedShape = (id: string) =>
  job(async (t) => new Uint8Array(await invoke<ArrayBuffer>('saved_shape', { id, job: t })));

// Saved watermarks

export const defaultWatermarkName = () => invoke<string>('default_watermark_name');

export const listSaved = () => invoke<SavedInfo[]>('list_saved');

export const renameSaved = (id: string, name: string) => invoke<void>('rename_saved', { id, name });

export const deleteSaved = (id: string) => invoke<void>('delete_saved', { id });

// Settings

export const getSettings = () => invoke<Settings>('get_settings');

export const setSettings = (settings: Settings) => invoke<void>('set_settings', { settings });

// Processing device

export const deviceStatus = () => invoke<DeviceStatus>('device_status');

/** Applies a fix from the "why?" dialog; the models load again when next needed. */
export const deviceFix = (fix: DeviceFix) => invoke<void>('device_fix', { fix });

// Links

/** Where new versions are published (the opener only allows pages of the app's repository). */
export const RELEASES_URL = 'https://github.com/007hacky007/PhotoUnwatermark/releases';

/** Opens the releases page in the browser. */
export const openReleasesPage = () => openUrl(RELEASES_URL);
