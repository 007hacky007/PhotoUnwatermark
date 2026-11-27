// Which thumbnails are selected on the board, and how a click changes it.

import type { PhotoId } from '../types';

export interface Selection {
  ids: PhotoId[];
  /** The photo a range starts from: the last one clicked without Shift. */
  anchor: PhotoId | null;
}

export const NOTHING_SELECTED: Selection = { ids: [], anchor: null };

/**
 * The selection after a click on `id`. `order` is every thumbnail of every row in screen order.
 * A plain click selects only `id`; `toggle` (Cmd or Ctrl) adds or removes it; `range` (Shift)
 * selects from the anchor to `id`, and only `id` when there is no anchor.
 */
export function select(
  sel: Selection,
  id: PhotoId,
  order: PhotoId[],
  mods: { toggle: boolean; range: boolean },
): Selection {
  if (mods.range && sel.anchor !== null) {
    const from = order.indexOf(sel.anchor);
    const to = order.indexOf(id);
    if (from >= 0 && to >= 0) {
      const [a, b] = from <= to ? [from, to] : [to, from];
      return { ids: order.slice(a, b + 1), anchor: sel.anchor };
    }
  }
  if (mods.toggle) {
    const ids = sel.ids.includes(id) ? sel.ids.filter((x) => x !== id) : [...sel.ids, id];
    return { ids, anchor: id };
  }
  return { ids: [id], anchor: id };
}
