//! [`AppCore`]: the app's session behind one `Send + Sync` handle, for the Tauri shell.
//!
//! # Locking
//!
//! `AppCore` has these locks, each held only for a few field reads or writes:
//! the job slot, `settings`, `engine`, `session`, `announced`, `find_profile`, the image caches
//! (`image_cache`) and the prepared photos (`match_cache`, held only to look a photo up or put
//! one in; photos are read and prepared without it). No lock is held while a photo is read, a
//! model loads or runs, a photo is matched, an image is encoded, or progress is reported. The
//! only nesting is `engine` -> `settings` (reading `prefer_gpu` while the engine is created);
//! nothing takes them the other way round, so the locks cannot deadlock.
//!
//! [`AppCore::look_for_more`] also has a counter lock of its own (and the finding a progress
//! lock), held while each `Finding` event is made and sent so that events go out one at a time.
//! A worker takes it only after it has released the session, and no `AppCore` lock is ever
//! held when it is taken (making a `Finding` event locks the session inside it, briefly, and
//! releases it before the event is sent), so a callback that calls back into `AppCore` (to
//! cancel, or to read the board) cannot deadlock either.
//!
//! The finding ([`AppCore::find_groups`]) is the one job that runs in the background, while the
//! person works on the board: it holds the job slot as a background job, so every other job
//! gets [`AppError::FindingRuns`] instead of [`AppError::Busy`], and the plain board calls
//! (which never touch the slot) answer alongside it. It locks the session only to copy a
//! pass's inputs, to store one result and to take the numbers of an event (see `core/find.rs`),
//! so a board call waits at most for one such store.
//!
//! A long call (model loading, adding, removing or clearing photos, looking for more, saving a
//! group's watermark, the preview, the cleaning run, removing the downloaded data) holds the job
//! slot from start to end, so only one runs at a time and another one gets [`AppError::Busy`].
//! It locks the session to copy its inputs, works without it, and locks it again to store the
//! results (the cleaning run stores each photo's result as soon as it is ready). Because the
//! photo list changes only inside the job slot, the photos a job read are still there when it
//! stores the results. Everything else (the photo list, the board, drafts, images, settings, the
//! saved-watermark list) answers while a job runs, and the cleaning run works with the photos and
//! areas it copied when it started.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use puw_core::{
    Engine, EngineOptions, Error, FindProfile, ModelKind, ModelPaths, Progress, SetLayers,
    build_set_layers,
};

use crate::device::{self, DeviceFix, DeviceStatus, Platform};
use crate::download::{self, DownloadProgress, helper_assets, model_assets};
use crate::image_cache::ImageCache;
use crate::images;
use crate::jobs::{Events, Job, JobSlot, LoadPurpose, ProgressEvent, with_ticker};
use crate::match_cache::MatchCache;
use crate::photos::{AddResult, PhotoId, PhotoInfo, Problem};
use crate::session::{Draft, Session};
use crate::{AppError, DataDirs, OutputRule, Result, Settings, load_fraction};

mod board;
mod find;
mod remove;
mod saved;

pub use find::{FindReport, GuessFn, ROUND_CAP};
pub use remove::{Done, Failed, OutputCheck, PREVIEW_LONG_SIDE, RemoveReport};
pub use saved::{SavedInfo, default_watermark_name};

/// Load speed assumed for a model that was never loaded on this computer.
const LOAD_BYTES_PER_SECOND: f32 = 20_000_000.0;
/// Photos a saved watermark is tried on before it is offered.
const SUGGEST_PHOTOS: usize = 5;

/// The app's session: settings, engine, photos, areas and cached images.
pub struct AppCore {
    dirs: DataDirs,
    jobs: JobSlot,
    settings: Mutex<Settings>,
    engine: Mutex<Option<Arc<Engine>>>,
    session: Mutex<Session>,
    images: ImageCache,
    /// Models of the current engine whose move to the processor was announced
    /// ([`ProgressEvent::FellBackToProcessor`]).
    announced: Mutex<HashSet<ModelKind>>,
    /// Photos prepared for matching, for every drawing and round of the finding.
    match_cache: Mutex<MatchCache>,
    /// The profile finding takes instead of the machine's (tests and timings).
    find_profile: Mutex<Option<FindProfile>>,
    /// The longest the finding held the session lock, in nanoseconds (tests).
    longest_hold: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn not_found(what: &str) -> AppError {
    Error::Io(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        what.to_string(),
    ))
    .into()
}

fn no_photo(id: PhotoId) -> AppError {
    not_found(&format!("no photo with id {id}"))
}

fn model_file(kind: ModelKind) -> &'static str {
    match kind {
        ModelKind::Segmenter => "segmenter.onnx",
        ModelKind::Lama => "lama.onnx",
        ModelKind::Face => "face.onnx",
    }
}

/// `cap` evenly spaced indexes into `0..n`, or all of them when `n <= cap`.
fn spread(n: usize, cap: usize) -> Vec<usize> {
    if n <= cap {
        return (0..n).collect();
    }
    (0..cap).map(|k| (2 * k + 1) * n / (2 * cap)).collect()
}

impl AppCore {
    /// Opens the data folders (creating missing ones) and reads the settings. Loads no model.
    pub fn new(dirs: DataDirs) -> Result<AppCore> {
        dirs.ensure()?;
        let settings = Settings::load(&dirs.settings);
        Ok(AppCore {
            dirs,
            jobs: JobSlot::default(),
            settings: Mutex::new(settings),
            engine: Mutex::new(None),
            session: Mutex::new(Session::default()),
            images: ImageCache::new(),
            announced: Mutex::new(HashSet::new()),
            match_cache: Mutex::new(MatchCache::default()),
            find_profile: Mutex::new(None),
            longest_hold: AtomicU64::new(0),
        })
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    /// Saves new settings. The measured load times stay as they are. A change of `prefer_gpu`
    /// drops the engine; the models load again when next needed (a running job keeps its own).
    pub fn set_settings(&self, new: Settings) -> Result<()> {
        if let OutputRule::NextToOriginals { folder_name } = &new.output
            && !crate::settings::valid_folder_name(folder_name)
        {
            return Err(AppError::BadFolderName);
        }
        let gpu_changed = {
            let mut current = lock(&self.settings);
            let new = Settings {
                load_seconds: current.load_seconds.clone(),
                ..new
            };
            new.save(&self.dirs.settings)?;
            let changed = new.prefer_gpu != current.prefer_gpu;
            *current = new;
            changed
        };
        if gpu_changed {
            self.drop_engine();
        }
        Ok(())
    }

    /// Drops the engine; the models load again when next needed (a running job keeps its own).
    fn drop_engine(&self) {
        *lock(&self.engine) = None;
        lock(&self.announced).clear();
    }

    /// Where the loaded models run, for the device chip. Creates no engine.
    pub fn device_status(&self) -> DeviceStatus {
        let report = lock(&self.engine).as_ref().map(|e| e.report());
        device::device_status(
            report.as_ref(),
            lock(&self.settings).prefer_gpu,
            Platform::current(),
            self.helper_present(),
        )
    }

    /// Whether the graphics card helper is downloaded (always true where none is needed).
    pub fn helper_present(&self) -> bool {
        download::missing(&self.dirs.gpu, &helper_assets()).is_empty()
    }

    /// Downloads the graphics card helper into the data folder, then drops the engine so the
    /// models load again with the graphics card when next needed. A job: refused with
    /// [`AppError::Busy`] while another one runs.
    pub fn download_helper(
        &self,
        on: impl Fn(DownloadProgress) + Sync,
        cancel: &AtomicBool,
    ) -> Result<()> {
        let _job = self.jobs.start()?;
        download::download(&self.dirs.gpu, &helper_assets(), &on, cancel)?;
        self.drop_engine();
        Ok(())
    }

    /// The first-launch download: the models (their failure fails the call) and, on Windows,
    /// the graphics card helper as best effort (see [`download::download_first_launch`]). Then
    /// the engine is dropped, so the models load again with whatever is there now. Not a job:
    /// the welcome screen runs it before any other.
    pub fn download_first_launch(
        &self,
        on: impl Fn(DownloadProgress) + Sync,
        cancel: &AtomicBool,
    ) -> Result<()> {
        download::download_first_launch(
            &self.dirs,
            &model_assets(),
            &helper_assets(),
            &on,
            cancel,
        )?;
        self.drop_engine();
        Ok(())
    }

    /// Applies a fix from the "why?" dialog: the models load again when next needed, with the
    /// processor or the graphics card as chosen. [`DeviceFix::DownloadHelper`] does nothing
    /// here: the interface runs [`AppCore::download_helper`] for it. Refused with
    /// [`AppError::Busy`] while a job runs, so the models of a running job stay where the chip
    /// says they are.
    pub fn device_fix(&self, fix: DeviceFix) -> Result<()> {
        let _job = self.jobs.start()?;
        let prefer_gpu = match fix {
            DeviceFix::TryAgain => None,
            DeviceFix::UseProcessor => Some(false),
            DeviceFix::UseGraphicsCard => Some(true),
            DeviceFix::DownloadHelper { .. } => return Ok(()),
        };
        if let Some(prefer_gpu) = prefer_gpu {
            self.set_settings(Settings {
                prefer_gpu,
                ..self.settings()
            })?;
        }
        self.drop_engine();
        Ok(())
    }

    /// The engine, created on first use with the current settings. Loads no model.
    pub fn engine(&self) -> Result<Arc<Engine>> {
        let mut engine = lock(&self.engine);
        if let Some(e) = engine.as_ref() {
            return Ok(e.clone());
        }
        let opts = self.engine_options();
        let paths = ModelPaths::from_dir(&self.dirs.models)
            .map_err(|e| AppError::MissingModels(e.to_string()))?;
        let e = Arc::new(Engine::new(&paths, opts)?);
        *engine = Some(e.clone());
        Ok(e)
    }

    /// How the engine is created: the graphics card is tried only when chosen and, on Windows,
    /// only with the helper downloaded, which is loaded from the data folder.
    fn engine_options(&self) -> EngineOptions {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        EngineOptions {
            prefer_gpu: lock(&self.settings).prefer_gpu && self.helper_present(),
            gpu_helper_dir: Some(self.dirs.gpu.clone()),
            intra_threads: Some(threads.saturating_sub(1).max(1)),
            cache_dir: Some(self.dirs.cache.clone()),
        }
    }

    /// Asks the running job, if any, to stop.
    pub fn cancel(&self) {
        self.jobs.cancel();
    }

    /// Asks the job started with `ticket` ([`crate::jobs::with_ticket`]) to stop, and no other:
    /// the running one when it is that job, else that job as soon as it starts.
    pub fn cancel_ticket(&self, ticket: u64) {
        self.jobs.cancel_ticket(ticket);
    }

    /// Deletes the downloaded models, the graphics card helper, the saved watermarks and the
    /// model cache (the settings stay) and leaves empty folders behind. The loaded models are dropped too. Fails with
    /// [`AppError::Busy`] while a job runs, and no job can start until it is done.
    pub fn remove_downloaded_data(&self) -> Result<()> {
        let _job = self.jobs.start()?;
        self.drop_engine();
        download::remove_downloaded_data(&self.dirs)?;
        self.dirs.ensure()
    }

    fn session(&self) -> MutexGuard<'_, Session> {
        lock(&self.session)
    }

    /// Adds files and folders. Results of earlier runs (in the output folder) are left out.
    /// The board stays; the new photos show as not looked at yet.
    pub fn add_paths(&self, paths: &[PathBuf]) -> Result<AddResult> {
        let _job = self.jobs.start()?;
        let rule = self.settings().output;
        // Photo files are read without the lock; the job slot keeps the list from changing.
        let mut list = self.session().photos.clone();
        let result = list.add_paths(paths, &rule);
        let mut s = self.session();
        s.photos = list;
        if !result.added.is_empty() {
            // The board stays; the new photos are not looked at and show as not grouped.
            s.board.bump();
        }
        Ok(result)
    }

    /// Removes photo `id` from the list and from its group; the board stays.
    pub fn remove_photo(&self, id: PhotoId) -> Result<()> {
        let _job = self.jobs.start()?;
        let mut s = self.session();
        s.remove(id);
        drop(s);
        self.images.remove(id);
        lock(&self.match_cache).forget(id);
        Ok(())
    }

    /// Forgets all photos and everything learned from them, for a new set.
    pub fn clear_photos(&self) -> Result<()> {
        let _job = self.jobs.start()?;
        self.session().clear();
        self.images.clear();
        lock(&self.match_cache).clear();
        Ok(())
    }

    pub fn photos(&self) -> Vec<PhotoInfo> {
        self.session().photos.infos()
    }

    fn photo_path(&self, id: PhotoId) -> Result<PathBuf> {
        let s = self.session();
        Ok(s.photos.get(id).ok_or_else(|| no_photo(id))?.path.clone())
    }

    /// Loads the models in `kinds` that are not loaded yet, reporting [`ProgressEvent::LoadingModels`].
    pub fn ensure_models(
        &self,
        kinds: &[ModelKind],
        purpose: LoadPurpose,
        ev: Events,
    ) -> Result<()> {
        let job = self.jobs.start()?;
        self.ensure_models_in(&job, kinds, purpose, ev).map(|_| ())
    }

    /// [`AppCore::ensure_models`] inside a running job; returns the engine the models are in.
    ///
    /// Sends nothing when every model is loaded. Otherwise progress starts at 0.0, is estimated
    /// every 200 ms from the expected load times (never above 0.95) and ends at 1.0.
    fn ensure_models_in(
        &self,
        job: &Job,
        kinds: &[ModelKind],
        purpose: LoadPurpose,
        ev: Events,
    ) -> Result<Arc<Engine>> {
        let engine = self.engine()?;
        let mut missing: Vec<ModelKind> = Vec::new();
        for &k in kinds {
            if engine.backend(k).is_none() && !missing.contains(&k) {
                missing.push(k);
            }
        }
        if missing.is_empty() {
            return Ok(engine);
        }
        let expected: Vec<f32> = missing
            .iter()
            .map(|&k| self.expected_load_seconds(k))
            .collect();
        let total: f32 = expected.iter().sum();
        // The highest fraction sent so far, shared with the ticker thread; the bar never goes back.
        let last = Mutex::new(0.0f32);
        let emit = |fraction: f32| {
            let fraction = {
                let mut last = lock(&last);
                *last = last.max(fraction);
                *last
            };
            ev(ProgressEvent::LoadingModels {
                fraction,
                which: purpose,
            });
        };
        emit(0.0);
        let mut base = 0.0;
        for (&kind, &secs) in missing.iter().zip(&expected) {
            job.check()?;
            // A file deleted since the engine was made is missing data, not a photo problem.
            let file = self.dirs.models.join(model_file(kind));
            if !file.is_file() {
                self.drop_engine();
                return Err(AppError::MissingModels(file.display().to_string()));
            }
            let start = Instant::now();
            with_ticker(&|t| emit(load_fraction(base + t, total)), || {
                engine.load(kind)
            })?;
            self.record_load_seconds(kind, start.elapsed().as_secs_f32());
            base += secs;
        }
        emit(1.0);
        Ok(engine)
    }

    /// Seconds `kind` took to load last time, else an estimate from its file size.
    fn expected_load_seconds(&self, kind: ModelKind) -> f32 {
        if let Some(&s) = lock(&self.settings).load_seconds.get(&kind)
            && s > 0.0
        {
            return s;
        }
        let bytes = model_assets()
            .iter()
            .find(|a| a.name == model_file(kind))
            .map_or(0, |a| a.bytes);
        bytes as f32 / LOAD_BYTES_PER_SECOND
    }

    fn record_load_seconds(&self, kind: ModelKind, seconds: f32) {
        let mut s = lock(&self.settings);
        s.load_seconds.insert(kind, seconds);
        // Only a hint for the next progress bar: a failed save must not fail the job.
        let _ = s.save(&self.dirs.settings);
    }

    /// Reads the photos in files `paths` for their batch layers ([`ProgressEvent::Reading`]).
    fn read_layers(&self, job: &Job, ev: Events, paths: &[PathBuf]) -> Result<Arc<SetLayers>> {
        let on_reading = |fraction: f32| ev(ProgressEvent::Reading { fraction });
        let progress = Progress {
            on_fraction: &on_reading,
            cancel: job.flag(),
        };
        Ok(Arc::new(build_set_layers(paths, &progress)?))
    }

    /// Size of the image the area of photo `id` is drawn on.
    pub fn edit_size(&self, id: PhotoId) -> Result<(u32, u32)> {
        let s = self.session();
        let info = &s.photos.get(id).ok_or_else(|| no_photo(id))?.info;
        Ok(images::edit_size(info.width, info.height))
    }

    /// Keeps the area the editor shows for photo `id` (edit size, non-zero = area).
    pub fn put_draft(&self, id: PhotoId, w: u32, h: u32, bytes: Vec<u8>) -> Result<()> {
        let mut s = self.session();
        let info = &s.photos.get(id).ok_or_else(|| no_photo(id))?.info;
        let edit = images::edit_size(info.width, info.height);
        if (w, h) != edit || bytes.len() != w as usize * h as usize {
            return Err(Error::InvalidInput(format!(
                "area of {} values at {w}x{h}, expected {}x{}",
                bytes.len(),
                edit.0,
                edit.1
            ))
            .into());
        }
        s.data.entry(id).or_default().draft = Some(Draft { w, h, bytes });
        Ok(())
    }

    /// Forgets the draft of photo `id` (the editor was left without saving it).
    pub fn drop_draft(&self, id: PhotoId) {
        if let Some(d) = self.session().data.get_mut(&id) {
            d.draft = None;
        }
    }

    /// Small JPEG of photo `id` (long side [`images::THUMB_LONG_SIDE`]), kept in memory. A
    /// photo that cannot be read gets its [`crate::photos::Problem`].
    pub fn thumb_image(&self, id: PhotoId) -> Result<Vec<u8>> {
        let path = self.photo_path(id)?;
        self.noting_problem(id, self.images.thumb(id, &path))
    }

    /// JPEG of photo `id` at edit size, the image the area is drawn on, kept in memory. A
    /// photo that cannot be read gets its [`crate::photos::Problem`].
    pub fn edit_image(&self, id: PhotoId) -> Result<Vec<u8>> {
        let path = self.photo_path(id)?;
        self.noting_problem(id, self.images.edit(id, &path))
    }

    /// `result`, after noting the photo's problem when it is a failed read of photo `id`.
    fn noting_problem<T>(&self, id: PhotoId, result: Result<T>) -> Result<T> {
        if let Err(e) = &result
            && let Some(p) = Problem::of(e)
        {
            self.session().photos.set_problem(id, p);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_is_even() {
        assert_eq!(spread(3, 5), vec![0, 1, 2]);
        assert_eq!(spread(10, 5), vec![1, 3, 5, 7, 9]);
    }

    #[test]
    fn expected_load_time_from_size_until_measured() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        let seg = core.expected_load_seconds(ModelKind::Segmenter);
        assert!((seg - 480_487_402.0 / 20e6).abs() < 0.01, "{seg}");
        core.record_load_seconds(ModelKind::Segmenter, 3.5);
        assert_eq!(core.expected_load_seconds(ModelKind::Segmenter), 3.5);
        assert_eq!(
            Settings::load(&core.dirs.settings).load_seconds[&ModelKind::Segmenter],
            3.5
        );
    }

    #[test]
    fn bad_folder_names_are_refused() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        for name in ["", "..", "a/b", "x:y"] {
            let s = Settings {
                output: OutputRule::NextToOriginals {
                    folder_name: name.into(),
                },
                ..Settings::default()
            };
            assert!(matches!(core.set_settings(s), Err(AppError::BadFolderName)));
        }
        assert_eq!(core.settings().output, OutputRule::default());
    }

    #[test]
    fn settings_keep_measured_load_times() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        core.record_load_seconds(ModelKind::Face, 0.5);
        core.set_settings(Settings {
            prefer_gpu: false,
            ..Settings::default()
        })
        .unwrap();
        let s = core.settings();
        assert!(!s.prefer_gpu);
        assert_eq!(s.load_seconds[&ModelKind::Face], 0.5);
        assert_eq!(Settings::load(&core.dirs.settings), s);
    }

    #[test]
    fn device_fix_drops_the_engine_and_sets_the_choice() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        assert_eq!(core.device_status().state, crate::DeviceState::NotStarted);
        let models = crate::download::model_assets();
        for a in &models {
            std::fs::write(core.dirs.models.join(a.name), b"x").unwrap();
        }
        let first = core.engine().unwrap();
        core.device_fix(DeviceFix::TryAgain).unwrap();
        assert!(!Arc::ptr_eq(&first, &core.engine().unwrap()));
        assert!(core.settings().prefer_gpu);

        core.device_fix(DeviceFix::UseProcessor).unwrap();
        assert!(!core.settings().prefer_gpu);
        assert!(!Settings::load(&core.dirs.settings).prefer_gpu);
        let second = core.engine().unwrap();
        core.device_fix(DeviceFix::UseProcessor).unwrap();
        assert!(!Arc::ptr_eq(&second, &core.engine().unwrap()));

        core.device_fix(DeviceFix::UseGraphicsCard).unwrap();
        assert!(core.settings().prefer_gpu);
        assert_eq!(core.device_status().state, crate::DeviceState::NotStarted);

        // Not while a job runs: the engine and the choice stay.
        let third = core.engine().unwrap();
        {
            let _job = core.jobs.start().unwrap();
            assert!(matches!(
                core.device_fix(DeviceFix::UseProcessor),
                Err(AppError::Busy)
            ));
        }
        assert!(core.settings().prefer_gpu);
        assert!(Arc::ptr_eq(&third, &core.engine().unwrap()));
    }

    #[test]
    fn remove_downloaded_data_is_refused_during_a_job() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        let model = core.dirs.models.join("lama.onnx");
        std::fs::write(&model, b"x").unwrap();
        {
            let _job = core.jobs.start().unwrap();
            assert!(matches!(core.remove_downloaded_data(), Err(AppError::Busy)));
            assert!(model.exists());
        }
        core.set_settings(Settings::default()).unwrap();
        core.remove_downloaded_data().unwrap();
        assert!(!model.exists());
        assert!(core.dirs.models.is_dir() && core.dirs.watermarks.is_dir());
        assert!(core.dirs.settings.is_file());
    }

    #[test]
    fn engine_tries_the_graphics_card_only_with_the_helper() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        assert!(core.dirs.gpu.is_dir());
        assert!(core.settings().prefer_gpu);
        let opts = core.engine_options();
        assert_eq!(
            opts.gpu_helper_dir.as_deref(),
            Some(core.dirs.gpu.as_path())
        );
        // No helper: DirectML is never tried on Windows. Elsewhere there is no helper to need.
        assert_eq!(opts.prefer_gpu, !cfg!(windows));
        assert_eq!(core.helper_present(), !cfg!(windows));

        // With the helper in place (a stand-in of the right size and its checksum note).
        for a in crate::download::helper_assets() {
            let f = std::fs::File::create(core.dirs.gpu.join(a.name)).unwrap();
            f.set_len(a.bytes).unwrap();
            std::fs::write(core.dirs.gpu.join(format!("{}.sha256", a.name)), a.sha256).unwrap();
        }
        assert!(core.helper_present());
        assert!(core.engine_options().prefer_gpu);

        // The processor chosen: never the graphics card.
        core.set_settings(Settings {
            prefer_gpu: false,
            ..core.settings()
        })
        .unwrap();
        assert!(!core.engine_options().prefer_gpu);
    }

    #[test]
    fn download_helper_drops_the_engine_and_waits_for_jobs() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        for a in &crate::download::model_assets() {
            std::fs::write(core.dirs.models.join(a.name), b"x").unwrap();
        }
        // Present already (or nothing to download off Windows): no request is made.
        for a in crate::download::helper_assets() {
            let f = std::fs::File::create(core.dirs.gpu.join(a.name)).unwrap();
            f.set_len(a.bytes).unwrap();
            std::fs::write(core.dirs.gpu.join(format!("{}.sha256", a.name)), a.sha256).unwrap();
        }
        let first = core.engine().unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        core.download_helper(|_| {}, &cancel).unwrap();
        assert!(!Arc::ptr_eq(&first, &core.engine().unwrap()));

        let second = core.engine().unwrap();
        {
            let _job = core.jobs.start().unwrap();
            assert!(matches!(
                core.download_helper(|_| {}, &cancel),
                Err(AppError::Busy)
            ));
        }
        assert!(Arc::ptr_eq(&second, &core.engine().unwrap()));
    }

    #[test]
    fn remove_downloaded_data_removes_the_helper() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        let helper = core.dirs.gpu.join("DirectML.dll");
        std::fs::write(&helper, b"x").unwrap();
        core.remove_downloaded_data().unwrap();
        assert!(!helper.exists());
        assert!(core.dirs.gpu.is_dir());
    }

    #[test]
    fn first_launch_download_drops_the_engine() {
        let t = tempfile::tempdir().unwrap();
        let core = AppCore::new(DataDirs::at(t.path())).unwrap();
        // Everything present already (stand-ins of the right size with their notes): no request.
        let items = download::first_launch_assets(&core.dirs);
        for (dir, a) in &items {
            let f = std::fs::File::create(dir.join(a.name)).unwrap();
            f.set_len(a.bytes).unwrap();
            std::fs::write(dir.join(format!("{}.sha256", a.name)), a.sha256).unwrap();
        }
        let first = core.engine().unwrap();
        let cancel = AtomicBool::new(false);
        core.download_first_launch(|_| {}, &cancel).unwrap();
        assert!(!Arc::ptr_eq(&first, &core.engine().unwrap()));
        assert!(core.helper_present());
        assert!(core.engine_options().prefer_gpu);
    }
}
