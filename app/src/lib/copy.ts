// Every sentence, label and button text the app shows. Keep to plain words: no jargon
// (see src/test/plainText.ts), hyphen-minus only; the arrow → and "..." are fine.

import type { GroupCount } from './types';

/** The whole model download, in megabytes (1 MB = 1,000,000 bytes). Matches the welcome text. */
export const DOWNLOAD_MEGABYTES = 690;

const photos = (n: number) => `${n} ${n === 1 ? 'photo' : 'photos'}`;
/** "38 photos have no group yet." */
const noGroupYet = (n: number) => `${photos(n)} ${n === 1 ? 'has' : 'have'} no group yet.`;

/** "Group 1: 140 photos. Group 2: 52 photos. Still looking at 38 photos." (the last when left > 0) */
const groupSentences = (list: readonly GroupCount[], left: number): string[] => {
  const parts = list.map((g) => `Group ${g.number}: ${photos(g.photos)}.`);
  if (left > 0) parts.push(`Still looking at ${photos(left)}.`);
  return parts;
};

export const copy = {
  appName: 'PhotoUnwatermark',
  /** The progress line: "1 Add photos > 2 Check the watermark > ...". */
  steps: ['Add photos', 'Finding watermarks', 'Check the groups', 'Choose photos to clean', 'Remove', 'Done'],
  common: {
    /** When files the app downloaded are missing: back to the download. */
    downloadAgain: 'Download again',
    back: 'Back',
    cancel: 'Cancel',
    close: 'Close',
    settings: 'Settings',
    steps: 'Steps',
  },
  settings: {
    title: 'Settings',
    loadFailed: 'The settings could not be read.',
    saveFailed: 'The settings could not be saved.',
    output: 'Where to save the results',
    nextToOriginals: 'In a folder next to the original photos',
    folderName: 'Folder name',
    /** Also the app's default (crates/puw-app/src/settings.rs). */
    defaultFolderName: 'Without watermark',
    /** The same rule as the app's (crates/puw-app/src/settings.rs, `valid_folder_name`). */
    badFolderName:
      'A folder cannot have that name. Use a name without / \\ : * ? " < > | that does not end with a dot or a space.',
    alwaysFolder: 'Always save to...',
    chooseFolder: 'Choose a folder...',
    detail: 'Detail vs speed',
    best: 'Best detail',
    bestHelp: 'Best detail. More than twice as long as Faster.',
    balanced: 'Balanced',
    balancedHelp: 'A middle ground.',
    faster: 'Faster',
    fasterHelp: 'Quickest, with a little less detail in large photos.',
    device: 'Processor or graphics card',
    useGraphicsCard: 'Use the graphics card when it works (faster)',
    useProcessor: 'Use the processor only',
    /** Macs only, when the processor was chosen. */
    macProcessorChosen: 'The processor is used because you chose it.',
    useNeuralEngine: 'Use Neural Engine',
    savedWatermarks: 'Saved watermarks',
    about: 'About',
    advanced: 'Advanced',
    removeData: 'Remove downloaded data',
    removeDataTitle: 'Remove downloaded data?',
    removeDataIntro: 'This removes:',
    removeDataItems: [
      'The watermark remover the app downloaded (about 690 MB)',
      'Your saved watermarks',
    ],
    removeDataKeeps: 'Your settings stay. The app downloads the watermark remover again before its next use.',
    removeDataConfirm: 'Remove',
    removeDataFailed: 'The downloaded data could not be removed.',
  },
  saved: {
    title: 'Saved watermarks',
    empty: 'No saved watermarks yet. When a set is done, choose "Save this watermark for next time".',
    savedOn: (date: string) => `Saved ${date}`,
    rename: 'Rename',
    renameOne: (name: string) => `Rename ${name}`,
    newName: (name: string) => `New name for ${name}`,
    save: 'Save',
    emptyName: 'Type a name for the saved watermark.',
    delete: 'Delete',
    deleteOne: (name: string) => `Delete ${name}`,
    deleteTitle: (name: string) => `Delete "${name}"?`,
    deleteBody: 'The saved watermark cannot be brought back.',
    loadFailed: 'The saved watermarks could not be read.',
    renameFailed: 'The saved watermark could not be renamed.',
    deleteFailed: 'The saved watermark could not be deleted.',
    /** Starts the next group from a saved watermark. */
    useForThese: 'Use for these photos',
    useOne: (name: string) => `Use ${name} for these photos`,
    useFailed: 'The saved watermark could not be used.',
  },
  about: {
    title: 'About PhotoUnwatermark',
    version: (version: string) => `Version ${version}`,
    responsibleUse: 'Intended for photos you own or have permission to edit.',
    credits: 'Credits and licences',
    finder: 'Watermark finder: watermark-remover by DevynLabs (christophernavas/watermark-remover), Apache License 2.0.',
    remover:
      'Watermark remover: LaMa (big-lama) by Samsung Research (advimman/lama), Apache License 2.0, in the Carve export (huggingface.co/Carve) as published in ravetools/watermark-remover on Hugging Face.',
    removerWeights:
      'The LaMa weights have no licence of their own; their authors point to the Apache License 2.0. If they publish other terms for the weights, those terms apply.',
    faces: 'Face finder: YuNet by Shiqi Yu, from OpenCV Zoo, MIT License, Copyright (c) 2020 Shiqi Yu.',
    app: 'PhotoUnwatermark itself: MIT License.',
    newVersions: 'New versions are on the',
    releases: 'Releases page',
  },
  welcome: {
    intro: 'PhotoUnwatermark removes watermarks from a whole set of photos in a few clicks.',
    needsDownload:
      'The app needs to download its watermark remover once (about 690 MB). Your photos never leave this computer.',
    download: 'Download',
    pause: 'Pause',
    resume: 'Resume',
    pausedAt: (done: number) => `Paused at ${done} MB of ${DOWNLOAD_MEGABYTES} MB.`,
    tryAgain: 'Try again',
    downloading: 'Downloading the watermark remover...',
    progress: (done: number) => `${done} MB of ${DOWNLOAD_MEGABYTES} MB`,
    /** The size and, once the speed is known, the time left: "440 MB of 690 MB - about 2 minutes left". */
    progressLeft: (done: number, left: string | null) =>
      left === null ? `${done} MB of ${DOWNLOAD_MEGABYTES} MB` : `${done} MB of ${DOWNLOAD_MEGABYTES} MB - ${left}`,
    failed: 'The download did not finish.',
  },
  loading: {
    finder: 'Getting the watermark finder ready...',
    remover: 'Getting the watermark remover ready...',
  },
  addPhotos: {
    heading: 'Add every photo you have with this watermark',
    intro:
      'Also the ones you do not want cleaned. The app learns what the watermark looks like by comparing photos: the more photos with the same watermark, the better it finds it. You pick which photos to clean in step 4.',
    sizeNote: 'Photos are compared only with photos of the same size.',
    sizeLabel: (w: number, h: number, n: number) => `${w} x ${h}: ${photos(n)}`,
    verdict: {
      tooFew: (n: number) => `Too few to compare. Add ${n} more.`,
      start: (n: number) => `Enough to start. Add ${n} more for good results.`,
      good: 'Good',
      veryGood: 'Very good',
    },
    findWatermarks: 'Find watermarks',
    backToGroups: 'Back to the groups',
    savedWatermarks: 'Saved watermarks',
    drop: 'Drop photos or a folder here',
    dropActive: 'Let go to add them',
    choosePhotos: 'Choose photos...',
    chooseFolder: 'Choose a folder...',
    count: (n: number) => photos(n),
    remove: (name: string) => `Remove ${name}`,
    skipped: (n: number) => `${n === 1 ? '1 file was' : `${n} files were`} not added:`,
    skippedItem: (name: string, reason: string) => `${name} - ${reason}`,
    offer: (name: string) => `These look like ${name}. Use it?`,
    yes: 'Yes',
    no: 'No',
    find: 'Find the watermark →',
    removeFailed: 'The photo could not be removed from the list.',
    addFailed: 'The photos could not be added.',
    /** While the app checks the new photos against the saved watermarks; the buttons stay usable. */
    checkingSaved: 'Checking your saved watermarks...',
    /** While the app finishes the work that was stopped before it can go on. */
    waitingForStop: 'Finishing what was stopped first...',
  },
  /** A photo that turned out to be unreadable after it was added. */
  photoProblem: {
    gone: 'This photo is no longer there. It may have been moved or deleted.',
    damaged: 'This photo could not be opened.',
  },
  finding: {
    title: 'Finding watermarks',
    /** "Found 2 watermarks so far. Group 1: 140 photos. Group 2: 52 photos. Still looking at 38 photos." */
    line: (list: readonly GroupCount[], left: number) => {
      const n = list.length;
      const head = n === 0 ? 'No watermark found yet.' : `Found ${n} ${n === 1 ? 'watermark' : 'watermarks'} so far.`;
      return [head, ...groupSentences(list, left)].join(' ');
    },
    findFailed: 'The watermarks could not be found.',
    /** The strip on the board: "Finding watermarks: found 2 so far. Group 1: 140 photos. ..." */
    strip: (list: readonly GroupCount[], left: number) => {
      const n = list.length;
      const head = n === 0 ? 'Finding watermarks: none found yet.' : `Finding watermarks: found ${n} so far.`;
      return [head, ...groupSentences(list, left)].join(' ');
    },
    stopLooking: 'Stop looking',
    /** "Finding done: 3 groups, 12 photos not grouped." */
    done: (groups: number, notGrouped: number) =>
      `Finding done: ${groups} ${groups === 1 ? 'group' : 'groups'}${notGrouped > 0 ? `, ${photos(notGrouped)} not grouped` : ''}.`,
    waiting: 'Waiting for the search to finish',
    neutral: 'Looking for the watermark...',
    reading: 'Reading your photos...',
    looking: (photo: number, total: number) => `Looking for the watermark... photo ${photo} of ${total}`,
    failed: 'The watermark could not be found.',
  },
  board: {
    banner: (n: number, k: number) =>
      k === 1
        ? `Group ${n}: one drawing for the photo in this row.`
        : `Group ${n}: one drawing for all ${k} photos in this row. Painting on any of them changes it on every one of them.`,
    groupLabel: (n: number, saved?: string | null) => (saved ? `Group ${n}: ${saved}` : `Group ${n}`),
    hasDrawing: 'Has a drawing',
    noDrawing: 'No drawing yet',
    notGrouped: 'Not grouped',
    /** In the Not grouped row while finding runs. */
    stillLooking: (n: number) => `${photos(n)} ${n === 1 ? 'is' : 'are'} still being looked at.`,
    newGroupRow: 'Drop photos here to start a new group',
    unsure: '?',
    unsureLabel: 'Not sure the watermark is here. Click to look.',
    moved: 'moved by you',
    putBack: 'Put it back where it was found',
    likely: (n: number) => `${n} worth a glance`,
    likelyTip: 'Probably right. Worth a glance.',
    moveThis: 'Move drawing on this photo',
    moveAll: 'Move drawing on all photos',
    boxHint: 'Drag inside the box to move it, a corner to resize (hold Shift to stretch), the round handle to turn.',
    copyFrom: 'Copy drawing from...',
    copyAdd: "Add to this group's drawing",
    copyCancel: 'Cancel',
    readingSaved: 'Getting the saved watermark...',
    copySaved: (name: string) => `Saved: ${name}`,
    preview: 'Preview on this photo',
    stop: 'Stop',
    lookFor: (n: number) => `Look for this watermark in the ${n} not grouped ${n === 1 ? 'photo' : 'photos'}`,
    looking: (done: number, total: number) => `Looking in the not grouped photos... ${done} of ${total}`,
    lookFound: (k: number) => (k === 0 ? 'No more photos found.' : `${photos(k)} added to this group.`),
    moveTo: 'Move to group...',
    moveToNew: 'A new group',
    selected: (n: number) => `${photos(n)} selected`,
    undo: 'Undo move',
    addMore: 'Add more photos',
    next: 'Next: choose photos to clean',
    needLook: (n: number) =>
      n === 1
        ? '1 photo with a ? needs a look: click it or drag it out.'
        : `${n} photos with a ? need a look: click them or drag them out.`,
    needDrawing: (list: readonly number[]) =>
      list.length === 1
        ? `Group ${list[0]} has no drawing yet: paint the watermark on one of its photos.`
        : `Groups ${list.join(', ')} have no drawing yet: paint the watermark on one of their photos.`,
    capped: (rounds: number) =>
      `The search stopped after ${rounds} rounds. Photos it did not reach are in Not grouped.`,
    stopped: 'Finding was stopped. Photos it did not reach are in Not grouped.',
    notGroupedPhoto:
      'This photo is in no group. Drag it into a group, or onto the new group row, to paint its watermark.',
    emptyGroup: 'This group has no photos yet. Drag photos here.',
    loadFailed: 'The groups could not be shown.',
    moveFailed: 'The photos could not be moved.',
    shapeFailed: 'The drawing could not be kept.',
    lookFailed: 'The watermark could not be looked for.',
  },
  choose: {
    heading: 'Which photos should be cleaned?',
    intro: 'Photos you do not pick were still used to find the watermark; they are left as they are.',
    picked: (n: number, k: number) => `${n} of ${k} picked`,
    pickAll: 'Pick all',
    pickNone: 'Pick none',
    pickOne: (name: string) => `Pick ${name}`,
    notGrouped: (n: number) => `Not grouped: ${photos(n)}, not cleaned. Back to put them in a group.`,
    clean: (n: number) => `Clean ${photos(n)}`,
  },
  checkWatermark: {
    help: 'We found the watermark and painted it red. Use the Brush to paint over anything we missed and the Eraser to clean up anything that is not watermark.',
    preview: 'Preview on this photo',
    looksRight: 'Looks right →',
    /** Step 3 opens one photo in the same editor. */
    photoHelp: 'Fix the watermark area on this photo only.',
    savePhoto: 'Save this photo',
    emptyArea: 'Paint the watermark area first.',
    trying: 'Trying it on this photo...',
    backToEditing: 'Back to editing',
    strip: 'Photos from the set',
    stripPhoto: (n: number, total: number) => `Photo ${n} of ${total}`,
    photoFailed: 'The photo could not be shown.',
    areaFailed: 'The watermark area of this photo could not be read.',
    tryAgain: 'Try again',
    previewFailed: 'The preview did not work.',
    confirmFailed: 'The watermark area could not be used.',
    saveFailed: 'The photo could not be saved.',
    /** Notes over a strip photo the shared drawing was placed on. */
    notFoundHere: 'The watermark was not found on this photo.',
    unsureHere: 'Not sure the watermark is here on this photo.',
    placing: 'Finding the watermark on this photo...',
    /** Over the photo while it is being worked out. */
    placingWait: 'This can take a few seconds.',
    placeFailed: 'The watermark area could not be shown on this photo.',
  },
  /** Watermark groups: each group is one watermark and the photos it was found on. */
  groups: {
    checkHeading: (n: number) => `Group ${n}: check the watermark`,
    checkAllHeading: (n: number) => `Group ${n}: check all photos`,
    label: (n: number) => `Group ${n}`,
    noGroup: 'No group yet',
    notInGroup: 'Not in a group yet',
    /**
     * "Group 1: 140 photos. Group 2: 52 photos. 38 photos have no group yet. 2 photos could not
     * be opened." The last two sentences only when there are such photos.
     */
    line: (list: readonly { number: number; photos: number }[], leftovers: number, unreadable = 0) => {
      const parts = list.map((g) => `Group ${g.number}: ${photos(g.photos)}.`);
      if (leftovers > 0) parts.push(noGroupYet(leftovers));
      if (unreadable > 0) parts.push(`${photos(unreadable)} could not be opened.`);
      return parts.join(' ');
    },
    findNext: (n: number) => (n === 1 ? 'Find the next watermark in this photo' : `Find the next watermark in these ${n}`),
    useSaved: 'Use a saved watermark...',
    leaveOut: 'Leave them out',
    /** Before a removal that leaves photos with no group out. */
    confirmLeftovers: (left: number, grouped: number) =>
      `${noGroupYet(left)} Remove from the ${photos(grouped)} in groups and leave ${left === 1 ? 'it' : `the ${left}`} out?`,
    confirmRemove: 'Remove',
    nextFailed: 'The next watermark could not be looked for.',
  },
  tools: {
    hand: 'Hand',
    brush: 'Brush',
    eraser: 'Eraser',
    rectangle: 'Rectangle',
  },
  editor: {
    /** The painting surface, for screen readers. */
    photo: 'Photo with the watermark area in red',
    toolbar: 'Painting tools',
    tools: 'Tools',
    /** A tool or button name with its keyboard shortcut, shown on hover: "Brush (B)". */
    withKey: (name: string, key: string) => `${name} (${key})`,
    /** The keys shown in those hints; the undo keys depend on the system. */
    keys: {
      hand: 'H',
      brush: 'B',
      eraser: 'E',
      rectangle: 'R',
      size: '[ ]',
      undo: (mac: boolean) => (mac ? 'Cmd+Z' : 'Ctrl+Z'),
      redo: (mac: boolean) => (mac ? 'Shift+Cmd+Z' : 'Ctrl+Y'),
      zoomOut: '-',
      zoomIn: '+',
      actualSize: '1',
      fit: '0',
      magnifier: 'M',
    },
    size: 'Size',
    sizeValue: (px: number) => `${px} px`,
    undo: 'Undo',
    redo: 'Redo',
    zoomOut: 'Zoom out',
    zoomOutGlyph: '-',
    zoomIn: 'Zoom in',
    zoomInGlyph: '+',
    actualSize: '100%',
    actualSizeHint: 'Show the photo at its actual size',
    fit: 'Fit',
    fitHint: 'Show the whole photo',
    zoom: (percent: number) => `${percent}%`,
    magnifier: 'Magnifier',
    magnification: 'How much the magnifier enlarges',
    times: (n: number) => `${n}x`,
    /** Next to the toolbar: how to move around the photo, and the Space key. */
    moveHint: (mac: boolean) =>
      `Scroll to move around. Pinch or ${mac ? 'Cmd' : 'Ctrl'}+scroll to zoom. Hold Space to hide red.`,
  },
  beforeAfter: {
    before: 'Before',
    after: 'After',
    /** The handle that is dragged to compare. */
    divider: 'Before and after',
  },
  checkAll: {
    /** While the watermark is looked for in every photo. */
    finding: (done: number, total: number) => `Finding the watermark in all photos... ${done} of ${total}`,
    /** On a photo whose check has not run yet. */
    checking: 'Checking...',
    findingFailed: 'The watermark could not be looked for in all photos.',
    loadFailed: 'The photos could not be shown.',
    tickFailed: 'The change could not be kept.',
    list: 'Photos',
    /** Shown while a ticked photo still has a "?". */
    needLookHint: 'Open or untick the photos with a ?',
    loading: 'Loading the photos...',
    empty: 'There are no photos to check.',
    refreshFailed: 'The photos were checked, but the list could not be shown.',
    /** The tile button's name: the photo and what we know about it. */
    openPhoto: (name: string, status: 'unsure' | 'notFound' | 'edited' | null) =>
      status === null
        ? `Open ${name}`
        : `Open ${name}, ${status === 'unsure' ? 'not sure the watermark was found' : status === 'notFound' ? 'watermark not found' : 'checked'}`,
    include: (name: string) => `Include ${name}`,
    noAreaTip: 'Open this photo and paint the watermark area first.',
    badgeUnsure: '?',
    badgeUnsureLabel: 'Not sure the watermark was found',
    badgeNotFound: 'Not found',
    badgeEdited: 'Checked',
    removeFrom: (n: number) => `Remove watermark from ${photos(n)}`,
    /** "Found in X of Y photos. Z need a look." The second sentence only when Z > 0. */
    summary: (found: number, total: number, needLook: number) => {
      const first = `Found in ${found} of ${photos(total)}.`;
      if (needLook === 0) return first;
      return `${first} ${needLook} ${needLook === 1 ? 'needs' : 'need'} a look.`;
    },
  },
  remove: {
    /** Before the first progress report. */
    starting: 'Getting ready...',
    photo: (n: number, total: number) => `Photo ${n} of ${total}`,
    /** From the seconds the app expects the rest to take; null until the first photo is done. */
    timeLeft: (seconds: number | null) => {
      if (seconds === null) return 'Working out the time left...';
      if (seconds < 60) return 'Less than a minute left';
      const minutes = Math.ceil(seconds / 60);
      return `About ${minutes} ${minutes === 1 ? 'minute' : 'minutes'} left`;
    },
    currentPhoto: 'The photo being worked on',
    finishedPhoto: 'The photo without the watermark',
    checking: 'Checking where to save the results...',
    /** `folders` is the list of folders, joined. */
    cannotSave: (folders: string) =>
      `The app cannot save next to these photos: ${folders}. Choose a folder for the results.`,
    chooseFolder: 'Choose a folder...',
    checkFailed: 'The app could not check where to save the results.',
    folderFailed: 'That folder could not be used.',
    failed: 'The watermark could not be removed.',
    stop: 'Stop',
    stopTitle: 'Stop now? The photo being worked on is left unfinished.',
    keptNote: 'Finished photos are kept.',
    keepGoing: 'Keep going',
    stopping: 'Stopping...',
    /** After "Stop and quit", or a close after Stop. */
    quitting: 'Stopping... the app will close in a moment.',
    ok: 'OK',
    quitTitle: 'Removal is still running. Stop and quit?',
    stopAndQuit: 'Stop and quit',
    /** Shown for the rest of the run when the fast hardware stopped working. */
    fellBack: (mac: boolean) =>
      `The ${mac ? 'Neural Engine' : 'graphics card'} stopped working, so the app continues on the processor.`,
  },
  done: {
    openFolder: 'Open folder',
    saveWatermark: 'Save this watermark for next time',
    startNewSet: 'Start a new set',
    saved: (n: number, folder: string) => `${photos(n)} saved in '${folder}'`,
    nothingSaved: 'No photos were saved.',
    stopped: (n: number) => `Stopped. ${n === 1 ? '1 photo was' : `${n} photos were`} finished.`,
    failedTitle: (n: number) => `${photos(n)} could not be finished:`,
    failedItem: (name: string, reason: string) => `${name} - ${reason}`,
    results: 'Results',
    position: (n: number, total: number) => `Photo ${n} of ${total}`,
    previous: 'Previous photo',
    next: 'Next photo',
    previousGlyph: '←',
    nextGlyph: '→',
    name: 'Name for the saved watermark',
    leftOut: (n: number) => `Left out: ${photos(n)}`,
    groupName: (n: number) => `Name for the saved watermark of group ${n}`,
    groupDefault: (base: string, n: number) => `${base} (group ${n})`,
    editedName: (name: string) => `${name} (edited)`,
    savedWatermark: 'Saved',
    /** "Saved" when several groups were made: which one. */
    savedGroup: (n: number) => `Group ${n}: saved`,
    saveFailed: 'The watermark could not be saved.',
    groupsFailed: 'The watermarks to save could not be listed.',
    openFailed: 'The folder could not be opened.',
    newSetFailed: 'A new set could not be started.',
  },
  device: {
    /** Windows, with the graphics card. */
    gpu: 'Using graphics card (fast)',
    /** Apple silicon Macs. */
    neuralEngine: 'Using Neural Engine (fast)',
    cpu: 'Using processor (slower) - why?',
    /** Settings only; the steps show nothing before the models load. */
    notStarted: 'Not started yet',
    /** The mark on a chip that opens an explanation (hidden from screen readers). */
    infoGlyph: 'i',
    whyTitle: 'Where the work runs',
    showDetails: 'Show details',
    hideDetails: 'Hide details',
    fixFailed: 'That did not work. Please try again.',
    fixes: {
      downloadHelper: (megabytes: number) => `Download GPU helper (${megabytes} MB)`,
      tryAgain: 'Try again',
      useProcessor: 'Use processor anyway',
      useGraphicsCard: 'Use graphics card',
      useNeuralEngine: 'Use Neural Engine',
    },
  },
} as const;
