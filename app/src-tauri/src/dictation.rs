use crate::audio::{self, CapturedInput};
use crate::delivery::{self, DeliveryStatus, DeliveryTarget};
use crate::storage;
use crate::streaming;
use crate::transcription::{self, TranscriptionEngine, TranscriptionResult};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State};

const MAX_DURATION: Duration = Duration::from_secs(120);
static SESSION_CANCELLED: AtomicBool = AtomicBool::new(false);
static OVERLAY_GENERATION: AtomicU64 = AtomicU64::new(0);
static JOB_ACTIVE: AtomicBool = AtomicBool::new(false);
const ERROR_DISPLAY_TIME: Duration = Duration::from_millis(2800);

struct DictationLease;
impl DictationLease {
    fn acquire()->Result<Self,String>{JOB_ACTIVE.compare_exchange(false,true,Ordering::AcqRel,Ordering::Acquire).map(|_|Self).map_err(|_|"Ya hay un dictado o reprocesamiento en curso".into())}
}
impl Drop for DictationLease{fn drop(&mut self){JOB_ACTIVE.store(false,Ordering::Release);}}

struct Session {
    _lease: DictationLease,
    stop: Arc<AtomicBool>,
    task: tauri::async_runtime::JoinHandle<Result<CapturedInput, String>>,
    target_tracker: Option<delivery::TargetTracker>,
    auto_insert: bool,
    literal: bool,
    language: String,
    engine: TranscriptionEngine,
    prefetch: Option<streaming::StreamSession>,
    parakeet_session: Option<crate::parakeet::Session>,
    indicator_visible: bool,
}

#[derive(Default)]
pub struct DictationState(Mutex<Option<Session>>);

#[derive(Default)]
pub struct LastAudioState(Mutex<Option<Vec<f32>>>);

#[derive(Default)]
pub struct LastResultState(Mutex<Option<DictationResult>>);

#[derive(Clone, Serialize)]
pub struct DictationStart {
    max_seconds: u64,
}

#[derive(Clone, Serialize)]
pub struct DictationResult {
    transcript: TranscriptionResult,
    captured_seconds: f64,
    dropped_chunks: u32,
    dictionary_changes: usize,
    dictionary_warning: Option<String>,
    delivery: DeliveryStatus,
    post_release_ms: u128,
    prefetched_segments: u32,
    streaming_used: bool,
    timing: Option<ReleaseTiming>,
}

#[derive(Clone, Serialize)]
struct ReleaseTiming {
    capture_ms: u128,
    recognition_ms: u128,
    dictionary_ms: u128,
    delivery_ms: u128,
    fallback: Option<&'static str>,
}

fn finalize_text(
    text: &mut String, engine_text: String, literal: bool,
    apply: impl FnOnce(&str) -> Result<storage::DictionaryPreview, String>,
) -> (usize, Option<String>) {
    if literal {
        *text = engine_text;
        return (0, None);
    }
    match apply(text) {
        Ok(preview) => {
            *text = preview.text;
            (preview.changes, None)
        }
        Err(error) => (0, Some(format!("El texto se obtuvo, pero no se pudo aplicar el diccionario: {error}"))),
    }
}

#[cfg(test)]
#[test]
fn literal_preserves_engine_output_and_does_not_affect_next_dictation() {
    let original = "dos elevado a ocho y girosol";
    let formatted = crate::formatting::format_transcript(original,"es",true,true,true);
    assert!(formatted.contains("2⁸"));
    let mut text = formatted.clone();
    assert_eq!(finalize_text(&mut text, original.into(), true, |_| panic!("literal applied dictionary")), (0,None));
    assert_eq!(text, original);
    text = formatted;
    let result = finalize_text(&mut text, original.into(), false, |value| {
        Ok(storage::DictionaryPreview { text: value.replace("girosol","girasol"), changes: 1 })
    });
    assert_eq!(result,(1,None));
    assert!(text.contains("2⁸") && text.contains("girasol"));
}

fn take_session(state: &DictationState) -> Result<Session, String> {
    state
        .0
        .lock()
        .map_err(|_| "No se pudo acceder al estado de grabación".to_string())?
        .take()
        .ok_or_else(|| "No hay una grabación activa".to_string())
}

fn show_overlay(app: &AppHandle, target: Option<DeliveryTarget>) -> Result<(), String> {
    let window = app
        .get_webview_window("overlay")
        .ok_or("No se encontró el indicador visual de grabación")?;
    let requested_size = LogicalSize::new(216_f64, 58_f64);
    window
        .set_size(requested_size)
        .map_err(|error| format!("No se pudo ajustar el indicador visual: {error}"))?;
    let target_monitor = target.and_then(delivery::window_center).and_then(|(x, y)| {
        window
            .available_monitors()
            .ok()?
            .into_iter()
            .find(|monitor| {
                let position = monitor.position();
                let size = monitor.size();
                x >= position.x
                    && y >= position.y
                    && x < position.x + size.width as i32
                    && y < position.y + size.height as i32
            })
    });
    if let Some(monitor) = target_monitor.or_else(|| window.current_monitor().ok().flatten()) {
        if let Ok(size) = window.outer_size() {
            let position = monitor.position();
            let area = monitor.size();
            let placement = storage::read_setting(app, "overlay_position")
                .ok()
                .flatten()
                .unwrap_or_else(|| "center".into());
            let x = position.x + (area.width as i32 - size.width as i32) / 2;
            let y = match placement.as_str() {
                "top_center" => position.y + 36,
                "bottom_center" => position.y + area.height as i32 - size.height as i32 - 58,
                _ => position.y + (area.height as i32 - size.height as i32) / 2,
            };
            let _ = window.set_position(PhysicalPosition::new(x, y));
            if storage::read_setting(app, "overlay_custom")
                .ok()
                .flatten()
                .as_deref()
                == Some("true")
            {
                if let (Some(x), Some(y)) = (
                    storage::read_setting(app, "overlay_x")
                        .ok()
                        .flatten()
                        .and_then(|s| s.parse::<i32>().ok()),
                    storage::read_setting(app, "overlay_y")
                        .ok()
                        .flatten()
                        .and_then(|s| s.parse::<i32>().ok()),
                ) {
                    if let Ok(monitors) = window.available_monitors() {
                        if monitors.iter().any(|m| {
                            x >= m.position().x
                                && y >= m.position().y
                                && x + size.width as i32 <= m.position().x + m.size().width as i32
                                && y + size.height as i32 <= m.position().y + m.size().height as i32
                        }) {
                            let _ = window.set_position(PhysicalPosition::new(x, y));
                        }
                    }
                }
            }
        }
    }
    let hold = storage::read_setting(app, "push_to_talk")
        .ok()
        .flatten()
        .as_deref()
        == Some("true");
    let _ = app.emit("overlay://config", OverlayConfig { hold });
    OVERLAY_GENERATION.fetch_add(1, Ordering::AcqRel);
    window
        .show()
        .map_err(|error| format!("No se pudo mostrar el indicador visual de grabación: {error}"))?;
    let _ = app.emit("dictation://state", "recording");
    Ok(())
}

#[derive(Clone, Serialize)]
struct OverlayConfig {
    hold: bool,
}

#[tauri::command]
pub fn overlay_drag(window: tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "overlay" {
        return Err("Ventana no válida".into());
    }
    window.start_dragging().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn dictation_status(last_audio: State<'_, LastAudioState>) -> bool {
    last_audio.0.lock().map(|a| a.is_some()).unwrap_or(false)
}

#[tauri::command]
pub fn dictation_forget_audio(last_audio: State<'_, LastAudioState>) {
    if let Ok(mut audio) = last_audio.0.lock() {
        *audio = None;
    }
}

#[tauri::command]
pub fn dictation_last_result(last_result: State<'_, LastResultState>) -> Option<DictationResult> {
    last_result.0.lock().ok()?.clone()
}

pub fn cancel_processing(app: &AppHandle) {
    SESSION_CANCELLED.store(true, Ordering::Release);
    transcription::cancel();
    hide_overlay(app);
    let _ = app.emit("dictation://state", "idle");
}

#[tauri::command]
pub fn transcription_cancel(app: AppHandle) {
    cancel_processing(&app);
}

pub fn request_shutdown(state: &DictationState) {
    SESSION_CANCELLED.store(true, Ordering::Release);
    transcription::cancel();
    crate::learning::stop();
    if let Ok(mut session) = state.0.lock() {
        if let Some(active) = session.as_mut() {
            active.stop.store(true, Ordering::Release);
        }
        // Dropping the session terminates preload/streaming workers and the
        // focus tracker. The capture worker observes `stop` above.
        session.take();
    }
}

pub(crate) fn hide_overlay(app: &AppHandle) {
    OVERLAY_GENERATION.fetch_add(1, Ordering::AcqRel);
    if let Some(window) = app.get_webview_window("overlay") {
        let _ = window.hide();
    }
}

fn show_overlay_error(app: &AppHandle, message: &'static str) {
    let _ = app.emit("overlay://message", message);
    let _ = app.emit("dictation://state", "error");
    hide_overlay_later(app, ERROR_DISPLAY_TIME);
}

fn hide_overlay_later(app: &AppHandle, delay: Duration) {
    let generation = OVERLAY_GENERATION.load(Ordering::Acquire);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        std::thread::sleep(delay);
        if OVERLAY_GENERATION.load(Ordering::Acquire) == generation {
            hide_overlay(&app);
            let _ = app.emit("dictation://state", "idle");
        }
    });
}

#[tauri::command]
pub async fn dictation_start(
    app: AppHandle,
    state: State<'_, DictationState>,
    last_audio: State<'_, LastAudioState>,
    device_id: Option<String>,
    delivery_requested: bool,
    literal: Option<bool>,
    language: String,
) -> Result<DictationStart, String> {
    if !matches!(language.as_str(), "auto" | "es" | "en") {
        return Err("El idioma seleccionado no es válido".into());
    }
    let lease=DictationLease::acquire()?;
    crate::diagnostics::ensure_transcription_capacity(&app)?;
    crate::learning::stop();
    if storage::read_setting(&app, "private_mode")?.as_deref() == Some("true") {
        if let Ok(mut stored) = last_audio.0.lock() {
            *stored = None;
        }
    }
    SESSION_CANCELLED.store(false, Ordering::Release);
    transcription::reset_cancel();
    let engine = transcription::selected_engine(&app)?;
    if engine == TranscriptionEngine::ParakeetUltra {
        transcription::verify_parakeet_resources(&app)?;
    }
    let auto_insert = delivery_requested
        && storage::read_setting(&app, "auto_insert")?.as_deref() != Some("false");
    let ready_rx = {
        let mut session_slot = state
            .0
            .lock()
            .map_err(|_| "No se pudo acceder al estado de grabación".to_string())?;
        if session_slot.is_some() {
            return Err("Ya hay una grabación en curso".into());
        }
        let target_tracker = auto_insert.then(|| app.state::<delivery::TargetTracker>().begin());
        let stop = Arc::new(AtomicBool::new(false));
        let stop_for_worker = stop.clone();
        let worker_app = app.clone();
        let prefetch = if engine == TranscriptionEngine::Whisper {
            streaming::StreamSession::start(app.clone(), language.clone()).ok()
        } else {
            None
        };
        let mut parakeet_session = if engine == TranscriptionEngine::ParakeetUltra {
            crate::parakeet::warm(app.clone());
            crate::parakeet::Session::start(app.clone()).ok()
        } else {
            None
        };
        let prefetch_sink = parakeet_session
            .as_mut()
            .map(crate::parakeet::Session::sink)
            .or_else(|| prefetch.as_ref().map(streaming::StreamSession::sink));
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(), String>>(1);
        let ready_error = ready_tx.clone();
        let task = tauri::async_runtime::spawn_blocking(move || {
            let result = audio::capture_input(
                &worker_app,
                device_id,
                MAX_DURATION,
                stop_for_worker,
                Some(ready_tx),
                prefetch_sink,
            );
            if let Err(error) = &result {
                let _ = ready_error.try_send(Err(error.clone()));
                let _ = worker_app.emit("dictation://error", error.clone());
            }
            result
        });
        *session_slot = Some(Session {
            _lease: lease,
            stop,
            task,
            target_tracker,
            auto_insert,
            literal: literal.unwrap_or(false),
            language,
            engine,
            prefetch,
            parakeet_session,
            indicator_visible: delivery_requested,
        });
        ready_rx
    };

    let startup =
        tauri::async_runtime::spawn_blocking(move || ready_rx.recv_timeout(Duration::from_secs(5)))
            .await
            .map_err(|error| format!("La preparación del micrófono falló: {error}"))?;
    match startup {
        Ok(Ok(())) => {
            if delivery_requested {
                let overlay_target = state.0.lock().ok().and_then(|slot| {
                    slot.as_ref().and_then(|session| {
                        session
                            .target_tracker
                            .as_ref()
                            .and_then(delivery::TargetTracker::latest)
                    })
                });
                if let Err(error) = show_overlay(&app, overlay_target) {
                    if let Ok(session) = take_session(&state) {
                        session.stop.store(true, Ordering::Release);
                        let _ = session.task.await;
                        if let Some(prefetch) = session.prefetch {
                            let _ = tauri::async_runtime::spawn_blocking(move || prefetch.cancel())
                                .await;
                        }
                    }
                    return Err(error);
                }
            }
            Ok(DictationStart {
                max_seconds: MAX_DURATION.as_secs(),
            })
        }
        outcome => {
            if let Ok(session) = take_session(&state) {
                session.stop.store(true, Ordering::Release);
                let _ = session.task.await;
                if let Some(prefetch) = session.prefetch {
                    let _ = tauri::async_runtime::spawn_blocking(move || prefetch.cancel()).await;
                }
            }
            Err(match outcome {
                Ok(Err(error)) => error,
                Err(_) => "El micrófono no respondió a tiempo".into(),
                Ok(Ok(())) => unreachable!(),
            })
        }
    }
}

#[tauri::command]
pub async fn dictation_stop(
    app: AppHandle,
    state: State<'_, DictationState>,
    last_audio: State<'_, LastAudioState>,
    last_result: State<'_, LastResultState>,
    language: String,
) -> Result<DictationResult, String> {
    if !matches!(language.as_str(), "auto" | "es" | "en") {
        return Err("El idioma seleccionado no es válido".into());
    }
    let session = take_session(&state)?;
    let _lease=session._lease;
    let indicator_visible = session.indicator_visible;
    let target_tracker = session.target_tracker;
    let auto_insert = session.auto_insert;
    let literal = session.literal;
    let session_language = session.language;
    let engine = session.engine;
    let prefetched_segments = session
        .prefetch
        .as_ref()
        .map(streaming::StreamSession::completed_before_stop)
        .unwrap_or(0)
        + session
            .parakeet_session
            .as_ref()
            .map(crate::parakeet::Session::completed_before_stop)
            .unwrap_or(0);
    let prefetch = session.prefetch;
    let parakeet_session = session.parakeet_session;
    let released_at = Instant::now();
    let _ = app.emit("dictation://state", "processing");
    let result: Result<DictationResult, String> = async {
        session.stop.store(true, Ordering::Release);
        let captured = session
            .task
            .await
            .map_err(|error| format!("La grabación terminó inesperadamente: {error}"))??;
        if SESSION_CANCELLED.load(Ordering::Acquire) {
            return Err("Dictado cancelado".into());
        }
        let captured_seconds = captured.samples.len() as f64 / 16_000.0;
        if captured_seconds < 1.0 {
            return Err("Graba al menos un segundo antes de transcribir".into());
        }
        if crate::streaming_core::rms(&captured.samples) < 0.005 {
            return Err("La señal es demasiado baja para transcribir. Revisa el micrófono".into());
        }
        let dropped_chunks = captured.result.dropped_chunks;
        if let Ok(mut stored) = last_audio.0.lock() {
            *stored = if storage::read_setting(&app, "private_mode")?.as_deref() == Some("true") {
                None
            } else {
                Some(captured.samples.clone())
            };
        }
        let worker_app = app.clone();
        let recognition_start = Instant::now();
        let (transcript, dictionary_changes, dictionary_warning, delivery, streaming_used, timing) =
            tauri::async_runtime::spawn_blocking(move || {
                if SESSION_CANCELLED.load(Ordering::Acquire) {
                    return Err("Dictado cancelado".into());
                }
                let mut fallback = (engine == TranscriptionEngine::ParakeetUltra && parakeet_session.is_none())
                    .then_some("sesión anticipada no disponible");
                let (mut transcript, streaming_used) = if let Some(anticipated) = parakeet_session {
                    match anticipated.finish(captured.result.input_frames) {
                        Ok(result) => (
                            transcription::result_from_raw_for_engine(
                                &worker_app,
                                &result.text,
                                &language,
                                captured_seconds,
                                result.engine_ms,
                                engine,
                            )?,
                            true,
                        ),
                        Err(error) if !SESSION_CANCELLED.load(Ordering::Acquire) => {
                            // Never send text, audio, paths or worker output to diagnostics.
                            fallback = Some(if error.contains("unión") { "unión sin confirmar" }
                                else if error.contains("completo") { "audio incompleto" }
                                else if error.contains("intervalo") { "intervalo sin reconocer" }
                                else { "motor o marcas de tiempo" });
                            (transcription::transcribe_pcm_with_engine(
                                &worker_app,
                                &captured.samples,
                                &language,
                                engine,
                            )?,
                            false)
                        }
                        Err(_) => return Err("Dictado cancelado".into()),
                    }
                } else {
                    match prefetch {
                        Some(prefetch) if session_language == language => {
                            match prefetch.finish(captured.result.input_frames) {
                                Ok(streamed) => match transcription::result_from_raw(
                                    &worker_app,
                                    &streamed.raw_text,
                                    &language,
                                    captured_seconds,
                                    streamed.engine_ms,
                                ) {
                                    Ok(result) => (result, true),
                                    Err(_) => (
                                        transcription::transcribe_pcm_with_engine(
                                            &worker_app,
                                            &captured.samples,
                                            &language,
                                            engine,
                                        )?,
                                        false,
                                    ),
                                },
                                Err(_) => (
                                    transcription::transcribe_pcm_with_engine(
                                        &worker_app,
                                        &captured.samples,
                                        &language,
                                        engine,
                                    )?,
                                    false,
                                ),
                            }
                        }
                        Some(prefetch) => {
                            prefetch.cancel();
                            (
                                transcription::transcribe_pcm_with_engine(
                                    &worker_app,
                                    &captured.samples,
                                    &language,
                                    engine,
                                )?,
                                false,
                            )
                        }
                        None if engine == TranscriptionEngine::ParakeetUltra => (
                            transcription::transcribe_pcm_with_preload(
                                &worker_app,
                                &captured.samples,
                                &language,
                                None,
                            )?,
                            false,
                        ),
                        None => (
                            transcription::transcribe_pcm_with_engine(
                                &worker_app,
                                &captured.samples,
                                &language,
                                engine,
                            )?,
                            false,
                        ),
                    }
                };
                if SESSION_CANCELLED.load(Ordering::Acquire) {
                    return Err("Dictado cancelado".into());
                }
                let dictionary_start = Instant::now();
                let (changes, warning) = finalize_text(
                    &mut transcript.text, std::mem::take(&mut transcript.engine_text), literal,
                    |text| storage::apply_dictionary(&worker_app, text),
                );
                if SESSION_CANCELLED.load(Ordering::Acquire) {
                    return Err("Dictado cancelado".into());
                }
                if indicator_visible {
                    let _ = worker_app.emit("dictation://state", "completing");
                }
                if SESSION_CANCELLED.load(Ordering::Acquire) {
                    return Err("Dictado cancelado".into());
                }
                let delivery_start = Instant::now();
                let delivery_target = target_tracker
                    .as_ref()
                    .and_then(delivery::TargetTracker::freeze);
                let delivery = if auto_insert {
                    let mut delivered_text = transcript.text.clone();
                    let settings = storage::settings_snapshot(&worker_app)?;
                    if !literal && settings.get("append_trailing_space").is_none_or(|value| value != "false")
                    {
                        delivered_text.push(' ');
                    }
                    let mut status = delivery::deliver(
                        target_tracker.as_ref(),
                        delivery_target,
                        &delivered_text,
                        settings.get("transcription_to_clipboard").is_some_and(|value| value == "true"),
                    );
                    delivery::maybe_enter(target_tracker.as_ref(),delivery_target,&mut status,
                        settings.get("send_enter_after_paste").is_some_and(|value| value == "true")
                        && storage::read_setting(&worker_app, "send_enter_after_paste").ok().flatten().as_deref() == Some("true"));
                    if status.code.as_deref()==Some("AUTO_ENTER_SKIPPED"){
                        crate::notice::show(&worker_app,status.reason.as_deref().unwrap_or("Puedes enviar el texto manualmente"));
                    }
                    // Windows and Chromium can accept the insertion before UI Automation
                    // confirms it. Let the observer verify the actual field contents instead
                    // of suppressing learning on a false-negative delivery acknowledgement.
                    let delivery_target=status.actual_target();
                    if let Some(pid) = delivery::process_id(delivery_target).filter(|_| !literal) {
                        crate::learning::observe(&worker_app, pid, &delivered_text,status.observation());
                    }
                    status
                } else {
                    delivery::skipped()
                };
                if indicator_visible && (!auto_insert || delivery.verified) {
                    let _ = worker_app.emit("dictation://state", "done");
                    hide_overlay_later(&worker_app, Duration::from_millis(220));
                }
                let timing = ReleaseTiming {
                    capture_ms: recognition_start.duration_since(released_at).as_millis(),
                    recognition_ms: dictionary_start.duration_since(recognition_start).as_millis(),
                    dictionary_ms: delivery_start.duration_since(dictionary_start).as_millis(),
                    delivery_ms: delivery_start.elapsed().as_millis(),
                    fallback,
                };
                Ok::<_, String>((transcript, changes, warning, delivery, streaming_used, timing))
            })
            .await
            .map_err(|error| format!("La inferencia terminó inesperadamente: {error}"))??;
        Ok(DictationResult {
            transcript,
            captured_seconds,
            dropped_chunks,
            dictionary_changes,
            dictionary_warning,
            delivery,
            post_release_ms: released_at.elapsed().as_millis(),
            prefetched_segments,
            streaming_used,
            timing: Some(timing),
        })
    }
    .await;
    if let Ok(completed) = &result {
        if let Ok(mut slot) = last_result.0.lock() {
            *slot = Some(completed.clone());
        }
    }
    match &result {
        Ok(r) if auto_insert && !r.delivery.verified => {
            if indicator_visible {
                show_overlay_error(&app, if r.delivery.sent {"Revisa el destino"} else {"No se pudo insertar"});
            } else {
                hide_overlay(&app);
                let _ = app.emit("dictation://state", "idle");
            }
            crate::notice::show(
                &app,
                r.delivery
                    .reason
                    .as_deref()
                    .unwrap_or("No se pudo entregar. Copia el texto desde Inicio."),
            );
        }
        Ok(_) if indicator_visible => {}
        Ok(_) => {
            hide_overlay(&app);
            let _ = app.emit("dictation://state", "idle");
        }
        Err(e) if e == "Dictado cancelado" || e == "Transcripción cancelada" => {
            hide_overlay(&app);
            let _ = app.emit("dictation://state", "idle");
        }
        Err(e) => {
            if indicator_visible {
                show_overlay_error(&app, "Falló la transcripción");
            } else {
                hide_overlay(&app);
                let _ = app.emit("dictation://state", "idle");
            }
            crate::notice::show(&app, e);
        }
    }
    result
}

#[tauri::command]
pub async fn dictation_reprocess(
    app: AppHandle,
    last_audio: State<'_, LastAudioState>,
    last_result: State<'_, LastResultState>,
    language: String,
) -> Result<DictationResult, String> {
    let _lease=DictationLease::acquire()?;
    if storage::read_setting(&app, "private_mode")?.as_deref() == Some("true") {
        return Err("El modo privado no conserva audio para reprocesarlo".into());
    }
    crate::diagnostics::ensure_transcription_capacity(&app)?;
    SESSION_CANCELLED.store(false, Ordering::Release);
    transcription::reset_cancel();
    if !matches!(language.as_str(), "auto" | "es" | "en") {
        return Err("El idioma seleccionado no es válido".into());
    }
    let samples = last_audio
        .0
        .lock()
        .map_err(|_| "No se pudo acceder a la última grabación".to_string())?
        .clone()
        .ok_or_else(|| {
            crate::notice::show(&app, "Todavía no hay una grabación para reprocesar");
            "Todavía no hay una grabación para reprocesar".to_string()
        })?;
    let _ = app.emit("dictation://state", "processing");
    let released_at = Instant::now();
    let worker_app = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        if SESSION_CANCELLED.load(Ordering::Acquire) {
            return Err("Dictado cancelado".into());
        }
        let captured_seconds = samples.len() as f64 / 16_000.0;
        let mut transcript = transcription::transcribe_pcm(&worker_app, &samples, &language)?;
        let (dictionary_changes, dictionary_warning) = finalize_text(
            &mut transcript.text, std::mem::take(&mut transcript.engine_text), false,
            |text| storage::apply_dictionary(&worker_app, text),
        );
        Ok::<_, String>(DictationResult {
            transcript,
            captured_seconds,
            dropped_chunks: 0,
            dictionary_changes,
            dictionary_warning,
            delivery: delivery::skipped(),
            post_release_ms: released_at.elapsed().as_millis(),
            prefetched_segments: 0,
            streaming_used: false,
            timing: None,
        })
    })
    .await
    .map_err(|error| format!("El reprocesamiento terminó inesperadamente: {error}"))
    .and_then(|result| result);
    let _ = app.emit("dictation://state", "idle");
    if let Ok(completed) = &result {
        if let Ok(mut slot) = last_result.0.lock() {
            *slot = Some(completed.clone());
        }
    }
    if let Err(error) = &result {
        crate::notice::show(&app, error);
    }
    result
}

#[tauri::command]
pub async fn dictation_cancel(
    app: AppHandle,
    state: State<'_, DictationState>,
    show_error: Option<bool>,
) -> Result<(), String> {
    let session = take_session(&state)?;
    cancel_processing(&app);
    let indicator_visible = session.indicator_visible;
    session.stop.store(true, Ordering::Release);
    let _ = session.task.await;
    if let Some(prefetch) = session.prefetch {
        let _ = tauri::async_runtime::spawn_blocking(move || prefetch.cancel()).await;
    }
    if show_error.unwrap_or(false) {
        if indicator_visible {
            show_overlay_error(&app, "Error de grabación");
        } else {
            hide_overlay(&app);
            let _ = app.emit("dictation://state", "idle");
        }
        crate::notice::show(
            &app,
            "No se pudo grabar. Revisa el micrófono y vuelve a intentar.",
        );
    } else {
        hide_overlay(&app);
        let _ = app.emit("dictation://state", "idle");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_one_dictation_job_can_own_cancellation_and_delivery(){
        let first=DictationLease::acquire().unwrap();
        assert!(DictationLease::acquire().is_err());
        drop(first);
        assert!(DictationLease::acquire().is_ok());
    }
}
