use regex::{Captures, RegexBuilder};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

pub(crate) mod learning_memory;

static SCHEMA_READY: Mutex<bool> = Mutex::new(false);

fn valid_appearance_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

#[derive(Serialize)]
pub struct HistoryItem {
    id: i64,
    created_at_ms: i64,
    text: String,
    language: String,
    audio_seconds: f64,
    favorite: bool,
}

#[derive(Serialize)]
pub struct DictionaryEntry {
    term: String,
    replacement: String,
    source: String,
    enabled: bool,
}

#[derive(Serialize)]
pub struct DictionaryPreview {
    pub(crate) text: String,
    pub(crate) changes: usize,
}

#[derive(Serialize)]
pub struct BackupResult {
    path: String,
    history_entries: usize,
    dictionary_entries: usize,
}

#[derive(Serialize)]
struct BackupPayload {
    format: &'static str,
    created_at_ms: i64,
    settings: HashMap<String, String>,
    history: Vec<HistoryItem>,
    dictionary: Vec<DictionaryEntry>,
    suggestions: Vec<(String, String)>,
    learned_aliases: Vec<DictionaryEntry>,
}

#[derive(Serialize)]
pub struct AppSettings {
    tutorial_version: u8,
    theme: String,
    appearance_style: String,
    appearance_color: String,
    appearance_color_end: String,
    learn_corrections: bool,
    language: String,
    transcription_engine: String,
    preferred_device_id: String,
    auto_insert: bool,
    auto_save: bool,
    private_mode: bool,
    append_trailing_space: bool,
    transcription_to_clipboard: bool,
    send_enter_after_paste: bool,
    text_correction: bool,
    format_numbers: bool,
    math_symbols: bool,
    push_to_talk: bool,
    limit_warning: bool,
    overlay_position: String,
    overlay_opacity: u8,
    start_hidden: bool,
    launch_at_startup: bool,
    history_limit: i64,
}

#[derive(Deserialize)]
pub struct SettingsPatch {
    tutorial_version: Option<u8>,
    theme: Option<String>,
    appearance_style: Option<String>,
    appearance_color: Option<String>,
    appearance_color_end: Option<String>,
    learn_corrections: Option<bool>,
    language: Option<String>,
    transcription_engine: Option<String>,
    preferred_device_id: Option<String>,
    auto_insert: Option<bool>,
    auto_save: Option<bool>,
    private_mode: Option<bool>,
    append_trailing_space: Option<bool>,
    transcription_to_clipboard: Option<bool>,
    send_enter_after_paste: Option<bool>,
    text_correction: Option<bool>,
    format_numbers: Option<bool>,
    math_symbols: Option<bool>,
    push_to_talk: Option<bool>,
    limit_warning: Option<bool>,
    overlay_position: Option<String>,
    overlay_opacity: Option<u8>,
    start_hidden: Option<bool>,
    launch_at_startup: Option<bool>,
    history_limit: Option<i64>,
}

pub(crate) fn database_path(app: &AppHandle) -> Result<PathBuf, String> {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("VOICETEXT_DATA_DIR") {
        let path = PathBuf::from(folder);
        if !path.is_absolute() {
            return Err("La carpeta aislada de datos debe ser absoluta".into());
        }
        return Ok(path.join("voicetext.sqlite3"));
    }
    app.path()
        .app_data_dir()
        .map(|folder| folder.join("voicetext.sqlite3"))
        .map_err(|error| format!("No se encontró la carpeta de datos de la aplicación: {error}"))
}

fn open(app: &AppHandle) -> Result<Connection, String> {
    let path = database_path(app)?;
    fs::create_dir_all(path.parent().ok_or("Ruta de datos inválida")?)
        .map_err(|error| format!("No se pudo crear la carpeta de datos: {error}"))?;
    let connection = Connection::open(&path)
        .map_err(|error| format!("No se pudo abrir la base de datos local: {error}"))?;
    connection
        .busy_timeout(Duration::from_secs(3))
        .map_err(|error| error.to_string())?;
    let mut schema_ready = SCHEMA_READY
        .lock()
        .map_err(|_| "No se pudo preparar la base local".to_string())?;
    if !*schema_ready {
        connection
            .execute_batch(
                "PRAGMA journal_mode=WAL;
             BEGIN;
             CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY,
                created_at_ms INTEGER NOT NULL,
                text TEXT NOT NULL,
                language TEXT NOT NULL,
                audio_seconds REAL NOT NULL,
                favorite INTEGER NOT NULL DEFAULT 0
             );
             CREATE INDEX IF NOT EXISTS history_created ON history(created_at_ms DESC);
             CREATE TABLE IF NOT EXISTS dictionary (
                term TEXT PRIMARY KEY COLLATE NOCASE,
                replacement TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS dictionary_meta(term TEXT PRIMARY KEY COLLATE NOCASE,source TEXT NOT NULL DEFAULT 'manual',enabled INTEGER NOT NULL DEFAULT 1);
             CREATE TABLE IF NOT EXISTS suggestions(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS auto_learned_words(term TEXT PRIMARY KEY COLLATE NOCASE,added_at_ms INTEGER NOT NULL,last_used_at_ms INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS learned_aliases(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT NOT NULL,learned_at_ms INTEGER NOT NULL);
             DELETE FROM settings WHERE key IN ('learning_judge_api_key_dpapi','learning_judge_base_url','learning_judge_model');
             PRAGMA user_version=4;
             COMMIT;",
            )
            .map_err(|error| format!("No se pudo preparar la base local: {error}"))?;
        learning_memory::prepare(&connection).map_err(|error| error.to_string())?;
        *schema_ready = true;
    }
    Ok(connection)
}

pub(crate) fn read_setting(app: &AppHandle, key: &str) -> Result<Option<String>, String> {
    open(app)?
        .query_row("SELECT value FROM settings WHERE key=?1", [key], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|error| format!("No se pudo leer la configuración local: {error}"))
}

pub(crate) fn settings_snapshot(app: &AppHandle) -> Result<HashMap<String, String>, String> {
    read_settings(&open(app)?).map_err(|error| format!("No se pudieron leer los ajustes: {error}"))
}

fn read_settings(db: &Connection) -> rusqlite::Result<HashMap<String, String>> {
    let mut statement = db.prepare("SELECT key, value FROM settings")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

pub(crate) fn write_setting(app: &AppHandle, key: &str, value: &str) -> Result<(), String> {
    open(app)?
        .execute("INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![key, value])
        .map_err(|error| format!("No se pudo guardar la configuración local: {error}"))?;
    Ok(())
}

#[tauri::command]
pub async fn settings_get(app: AppHandle) -> Result<AppSettings, String> {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri_plugin_autostart::ManagerExt;
        let settings = settings_snapshot(&app)?;
        Ok(AppSettings {
            tutorial_version: settings.get("tutorial_version").cloned()
                .and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(0),
            theme: settings.get("theme").cloned()
                .map(|value| {
                    if value == "contrast" {
                        "dark".into()
                    } else {
                        value
                    }
                })
                .filter(|value| matches!(value.as_str(), "system" | "light" | "dark"))
                .unwrap_or_else(|| "system".into()),
            appearance_style: settings.get("appearance_style").cloned()
                .filter(|value| matches!(value.as_str(), "default" | "solid" | "gradient"))
                .unwrap_or_else(|| "default".into()),
            appearance_color: settings.get("appearance_color").cloned()
                .filter(|value| valid_appearance_color(value))
                .unwrap_or_else(|| "#16843b".into()),
            appearance_color_end: settings.get("appearance_color_end").cloned()
                .filter(|value| valid_appearance_color(value))
                .unwrap_or_else(|| "#35bd58".into()),
            learn_corrections: settings.get("learn_corrections").map(String::as_str) == Some("true")
                && settings.get("learning_consent_v048").map(String::as_str) == Some("true"),
            language: settings.get("language").cloned().unwrap_or_else(|| "es".into()),
            transcription_engine: settings.get("transcription_engine").cloned()
                .filter(|value| matches!(value.as_str(), "whisper" | "parakeet_ultra"))
                .unwrap_or_else(|| "whisper".into()),
            preferred_device_id: settings.get("preferred_device_id").cloned().unwrap_or_default(),
            auto_insert: settings.get("auto_insert").map(String::as_str) != Some("false"),
            auto_save: settings.get("auto_save").map(String::as_str) != Some("false"),
            private_mode: settings.get("private_mode").map(String::as_str) == Some("true"),
            append_trailing_space: settings.get("append_trailing_space").map(String::as_str)
                != Some("false"),
            transcription_to_clipboard: settings.get("transcription_to_clipboard").map(String::as_str)
                == Some("true"),
            send_enter_after_paste: settings.get("send_enter_after_paste").map(String::as_str) == Some("true"),
            text_correction: settings.get("text_correction").map(String::as_str) != Some("false"),
            format_numbers: settings.get("format_numbers").map(String::as_str) != Some("false"),
            math_symbols: settings.get("math_symbols").map(String::as_str) != Some("false"),
            limit_warning: settings.get("limit_warning").is_some_and(|v| v == "true"),
            push_to_talk: settings.get("push_to_talk").map(String::as_str) == Some("true"),
            overlay_position: settings.get("overlay_position").cloned()
                .filter(|value| matches!(value.as_str(), "top_center" | "center" | "bottom_center"))
                .unwrap_or_else(|| "center".into()),
            overlay_opacity: settings.get("overlay_opacity").cloned()
                .and_then(|value| value.parse::<u8>().ok())
                .filter(|value| (40..=100).contains(value))
                .unwrap_or(100),
            start_hidden: settings.get("start_hidden").map(String::as_str) == Some("true"),
            launch_at_startup: app.autolaunch().is_enabled().unwrap_or(false),
            history_limit: settings.get("history_limit").cloned()
                .and_then(|value| value.parse::<i64>().ok())
                .filter(|value| (5..=500).contains(value))
                .unwrap_or(20),
        })
    })
    .await
    .map_err(|error| format!("La lectura de configuración terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn settings_patch(app: AppHandle, patch: SettingsPatch) -> Result<(), String> {
    if patch.tutorial_version.is_some_and(|version| version > 1) {
        return Err("La versión del tutorial no es válida".into());
    }
    if let Some(theme) = &patch.theme {
        if !matches!(theme.as_str(), "system" | "light" | "dark") {
            return Err("El tema seleccionado no es válido".into());
        }
    }
    if patch
        .appearance_style
        .as_deref()
        .is_some_and(|value| !matches!(value, "default" | "solid" | "gradient"))
        || patch
            .appearance_color
            .as_deref()
            .is_some_and(|value| !valid_appearance_color(value))
        || patch
            .appearance_color_end
            .as_deref()
            .is_some_and(|value| !valid_appearance_color(value))
    {
        return Err("El color de la interfaz no es válido".into());
    }
    if let Some(language) = &patch.language {
        if !matches!(language.as_str(), "auto" | "es" | "en") {
            return Err("El idioma seleccionado no es válido".into());
        }
    }
    if let Some(engine) = &patch.transcription_engine {
        if !matches!(engine.as_str(), "whisper" | "parakeet_ultra") {
            return Err("El motor de transcripción seleccionado no es válido".into());
        }
    }
    if let Some(device) = &patch.preferred_device_id {
        if device.len() > 1000 || device.chars().any(char::is_control) {
            return Err("El identificador del micrófono no es válido".into());
        }
    }
    if let Some(position) = &patch.overlay_position {
        if !matches!(position.as_str(), "top_center" | "center" | "bottom_center") {
            return Err("La posición del indicador no es válida".into());
        }
    }
    if patch
        .overlay_opacity
        .is_some_and(|value| !(40..=100).contains(&value))
    {
        return Err("La transparencia del indicador debe estar entre 40 % y 100 %".into());
    }
    if let Some(limit) = patch.history_limit {
        if !(5..=500).contains(&limit) {
            return Err("El límite del historial debe estar entre 5 y 500".into());
        }
    }
    if let Some(enabled) = patch.launch_at_startup {
        use tauri_plugin_autostart::ManagerExt;
        if enabled {
            app.autolaunch()
                .enable()
                .map_err(|error| format!("No se pudo activar el inicio con Windows: {error}"))?;
        } else {
            app.autolaunch()
                .disable()
                .map_err(|error| format!("No se pudo desactivar el inicio con Windows: {error}"))?;
        }
    }
    let opacity_change = patch.overlay_opacity;
    let refresh_app = app.clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<(), String> {
        if patch.transcription_engine.as_deref() == Some("parakeet_ultra") {
            crate::transcription::verify_parakeet_resources(&app)?;
        }
        if let Some(version) = patch.tutorial_version { write_setting(&app, "tutorial_version", &version.to_string())?; }
        if let Some(theme) = patch.theme { write_setting(&app, "theme", &theme)?; }
        if let Some(style) = patch.appearance_style { write_setting(&app, "appearance_style", &style)?; }
        if let Some(color) = patch.appearance_color { write_setting(&app, "appearance_color", &color)?; }
        if let Some(color) = patch.appearance_color_end { write_setting(&app, "appearance_color_end", &color)?; }
        if let Some(enabled) = patch.learn_corrections {
            write_setting(&app, "learn_corrections", if enabled {"true"} else {"false"})?;
            if enabled { write_setting(&app, "learning_consent_v048", "true")?; }
            else { crate::learning::stop(); }
        }
        if patch.overlay_position.is_some() { write_setting(&app, "overlay_custom", "false")?; }
        if let Some(language) = patch.language {
            write_setting(&app, "language", &language)?;
        }
        if let Some(enabled) = patch.limit_warning {
            write_setting(&app, "limit_warning", if enabled { "true" } else { "false" })?;
        }
        if let Some(engine) = patch.transcription_engine {
            write_setting(&app, "transcription_engine", &engine)?;
            if engine == "whisper" {
                crate::parakeet::release_if_idle();
            } else {
                crate::parakeet::warm(app.clone());
            }
        }
        if let Some(device) = patch.preferred_device_id {
            write_setting(&app, "preferred_device_id", &device)?;
        }
        if let Some(enabled) = patch.auto_insert {
            write_setting(&app, "auto_insert", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.auto_save {
            write_setting(&app, "auto_save", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.private_mode {
            write_setting(&app, "private_mode", if enabled { "true" } else { "false" })?;
            if enabled { crate::learning::stop(); }
        }
        if let Some(enabled) = patch.append_trailing_space {
            write_setting(&app, "append_trailing_space", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.transcription_to_clipboard {
            write_setting(&app, "transcription_to_clipboard", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.send_enter_after_paste {
            write_setting(&app, "send_enter_after_paste", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.text_correction {
            write_setting(&app, "text_correction", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.format_numbers {
            write_setting(&app, "format_numbers", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.math_symbols {
            write_setting(&app, "math_symbols", if enabled { "true" } else { "false" })?;
        }
        if let Some(enabled) = patch.push_to_talk {
            write_setting(&app, "push_to_talk", if enabled { "true" } else { "false" })?;
        }
        if let Some(position) = patch.overlay_position {
            write_setting(&app, "overlay_position", &position)?;
        }
        if let Some(value) = patch.overlay_opacity {
            write_setting(&app, "overlay_opacity", &value.to_string())?;
        }
        if let Some(enabled) = patch.start_hidden {
            write_setting(&app, "start_hidden", if enabled { "true" } else { "false" })?;
        }
        if let Some(limit) = patch.history_limit {
            write_setting(&app, "history_limit", &limit.to_string())?;
            open(&app)?
                .execute(
                    "DELETE FROM history WHERE favorite=0 AND id NOT IN (SELECT id FROM history WHERE favorite=0 ORDER BY created_at_ms DESC,id DESC LIMIT ?1)",
                    [limit],
                )
                .map_err(|error| format!("No se pudo ajustar el historial: {error}"))?;
        }
        Ok(())
    })
    .await
    .map_err(|error| format!("El guardado de configuración terminó inesperadamente: {error}"))??;
    if let Some(value) = opacity_change {
        use tauri::Emitter;
        let _ = refresh_app.emit("overlay://opacity", value);
    }
    Ok(())
}

#[tauri::command]
pub async fn history_save(
    app: AppHandle,
    text: String,
    language: String,
    audio_seconds: f64,
) -> Result<i64, String> {
    if read_setting(&app, "private_mode")?.as_deref() == Some("true") {
        return Err("El modo privado está activo; esta transcripción no se guardará".into());
    }
    if text.trim().is_empty() || text.len() > 100_000 {
        return Err("El texto debe tener entre 1 y 100 000 caracteres".into());
    }
    if !matches!(language.as_str(), "auto" | "es" | "en") {
        return Err("El idioma seleccionado no es válido".into());
    }
    if !audio_seconds.is_finite() || !(1.0..=120.0).contains(&audio_seconds) {
        return Err("La duración del audio no es válida".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut connection = open(&app)?;
        let limit = read_setting(&app, "history_limit")?
            .and_then(|value| value.parse::<i64>().ok())
            .filter(|value| (5..=500).contains(value))
            .unwrap_or(20);
        let transaction = connection.transaction()
            .map_err(|error| format!("No se pudo iniciar el guardado del historial: {error}"))?;
        let created_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?
            .as_millis() as i64;
        transaction
            .execute(
                "INSERT INTO history(created_at_ms,text,language,audio_seconds) VALUES (?1,?2,?3,?4)",
                params![created_at_ms, text.trim(), language, audio_seconds],
            )
            .map_err(|error| format!("No se pudo guardar la transcripción: {error}"))?;
        let inserted_id = transaction.last_insert_rowid();
        transaction
            .execute(
                "DELETE FROM history WHERE favorite=0 AND id NOT IN (SELECT id FROM history WHERE favorite=0 ORDER BY created_at_ms DESC,id DESC LIMIT ?1)",
                [limit],
            )
            .map_err(|error| format!("No se pudo limitar el historial: {error}"))?;
        transaction.commit().map_err(|error| format!("No se pudo confirmar el historial: {error}"))?;
        Ok(inserted_id)
    })
    .await
    .map_err(|error| format!("El guardado terminó inesperadamente: {error}"))?
}

pub(crate) fn database_quick_check(app: &AppHandle) -> Result<(), String> {
    let connection = open(app)?;
    let result: String = connection
        .query_row("PRAGMA quick_check(1)", [], |row| row.get(0))
        .map_err(|error| format!("No se pudo comprobar la base local: {error}"))?;
    if result.eq_ignore_ascii_case("ok") {
        Ok(())
    } else {
        Err(format!("La base local informó un problema: {result}"))
    }
}

#[tauri::command]
pub async fn history_clear(app: AppHandle, include_favorites: bool) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let connection = open(&app)?;
        let sql = if include_favorites {
            "DELETE FROM history"
        } else {
            "DELETE FROM history WHERE favorite=0"
        };
        connection
            .execute(sql, [])
            .map_err(|error| format!("No se pudo limpiar el historial: {error}"))
    })
    .await
    .map_err(|error| format!("La limpieza terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn data_backup_create(app: AppHandle) -> Result<BackupResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        database_quick_check(&app)?;
        let connection = open(&app)?;
        let mut history_statement = connection.prepare(
            "SELECT id,created_at_ms,text,language,audio_seconds,favorite FROM history ORDER BY created_at_ms DESC,id DESC"
        ).map_err(|error| error.to_string())?;
        let history = history_statement.query_map([], |row| Ok(HistoryItem {
            id: row.get(0)?, created_at_ms: row.get(1)?, text: row.get(2)?, language: row.get(3)?,
            audio_seconds: row.get(4)?, favorite: row.get::<_, i64>(5)? != 0,
        })).map_err(|error| error.to_string())?
            .collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
        let dictionary = read_dictionary(&connection)?;
        let settings = read_settings(&connection).map_err(|error| error.to_string())?;
        let suggestions = {
            let mut statement = connection.prepare("SELECT term,replacement FROM suggestions ORDER BY rowid")
                .map_err(|error| error.to_string())?;
            let collected = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .map_err(|error| error.to_string())?
                .collect::<Result<Vec<_>, _>>().map_err(|error| error.to_string())?;
            collected
        };
        let created_at_ms = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|error| error.to_string())?.as_millis() as i64;
        let payload = BackupPayload {
            format: "vozbit-backup-v2", created_at_ms, settings, history,
            learned_aliases: read_learned_aliases(&connection)?,
            dictionary, suggestions,
        };
        let directory = database_path(&app)?.parent().ok_or("Ruta de datos inválida")?.join("backups");
        fs::create_dir_all(&directory).map_err(|error| format!("No se pudo crear la carpeta de respaldos: {error}"))?;
        let path = directory.join(format!("vozbit-backup-{created_at_ms}.json"));
        let bytes = serde_json::to_vec_pretty(&payload).map_err(|error| format!("No se pudo preparar el respaldo: {error}"))?;
        fs::write(&path, bytes).map_err(|error| format!("No se pudo escribir el respaldo: {error}"))?;
        Ok(BackupResult {
            path: path.to_string_lossy().into_owned(),
            history_entries: payload.history.len(),
            dictionary_entries: payload.dictionary.len() + payload.learned_aliases.len(),
        })
    }).await.map_err(|error| format!("El respaldo terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn history_list(app: AppHandle, query: String) -> Result<Vec<HistoryItem>, String> {
    if query.len() > 200 {
        return Err("La búsqueda es demasiado larga".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let connection = open(&app)?;
        let mut statement = connection
            .prepare("SELECT id,created_at_ms,text,language,audio_seconds,favorite FROM history WHERE instr(lower(text),lower(?1))>0 ORDER BY created_at_ms DESC,id DESC LIMIT 500")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map([query], |row| {
                Ok(HistoryItem {
                    id: row.get(0)?,
                    created_at_ms: row.get(1)?,
                    text: row.get(2)?,
                    language: row.get(3)?,
                    audio_seconds: row.get(4)?,
                    favorite: row.get::<_, i64>(5)? != 0,
                })
            })
            .map_err(|error| error.to_string())?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("No se pudo leer el historial: {error}"))
    })
    .await
    .map_err(|error| format!("La búsqueda terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn history_set_favorite(app: AppHandle, id: i64, favorite: bool) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let connection = open(&app)?;
        let count = connection
            .execute(
                "UPDATE history SET favorite=?1 WHERE id=?2",
                params![favorite, id],
            )
            .map_err(|error| error.to_string())?;
        if count == 0 {
            return Err("La transcripción ya no existe".into());
        }
        Ok(())
    })
    .await
    .map_err(|error| format!("El cambio terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn history_delete(app: AppHandle, id: i64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let connection = open(&app)?;
        let count = connection
            .execute("DELETE FROM history WHERE id=?1", [id])
            .map_err(|error| error.to_string())?;
        if count == 0 {
            return Err("La transcripción ya no existe".into());
        }
        Ok(())
    })
    .await
    .map_err(|error| format!("El borrado terminó inesperadamente: {error}"))?
}

fn read_dictionary(connection: &Connection) -> Result<Vec<DictionaryEntry>, String> {
    let mut statement = connection
        .prepare("SELECT d.term,d.replacement,coalesce(m.source,'manual'),coalesce(m.enabled,1) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE coalesce(m.enabled,1)=1 ORDER BY d.term COLLATE NOCASE")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(DictionaryEntry {
                term: row.get(0)?,
                replacement: row.get(1)?,
                source: row.get(2)?,
                enabled: row.get::<_, i64>(3)? != 0,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

pub(crate) fn dictionary_prompt_terms(app: &AppHandle) -> Result<Vec<String>, String> {
    let connection = open(app)?;
    let entries = read_dictionary(&connection)?;
    let mut terms = Vec::new();
    let mut length = 0_usize;
    for entry in entries {
        if !entry.enabled || matches!(entry.source.as_str(), "punctuation" | "context") {
            continue;
        }
        let candidate = entry.replacement.trim();
        if !is_vocabulary_prompt_term(candidate) || length + candidate.len() > 500 {
            continue;
        }
        length += candidate.len();
        terms.push(candidate.to_string());
    }
    Ok(terms)
}

fn is_vocabulary_prompt_term(term: &str) -> bool {
    !term.is_empty()
        && term.chars().count() <= 40
        && term.chars().all(|character| {
            character.is_alphabetic() || character.is_whitespace() || character == '-'
        })
}

#[tauri::command]
pub async fn dictionary_list(app: AppHandle) -> Result<Vec<DictionaryEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || read_dictionary(&open(&app)?))
        .await
        .map_err(|error| format!("La lectura del diccionario terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn dictionary_upsert(
    app: AppHandle,
    term: String,
    replacement: String,
) -> Result<(), String> {
    let term = term.trim().to_string();
    let replacement = replacement.trim().to_string();
    if term.is_empty()
        || replacement.is_empty()
        || term.chars().count() > 80
        || replacement.chars().count() > 80
        || term.chars().any(char::is_control)
        || replacement.chars().any(char::is_control)
    {
        return Err("Los campos admiten entre 1 y 80 caracteres sin saltos de línea".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let connection = open(&app)?;
        let count: i64 = connection
            .query_row("SELECT count(*) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE coalesce(m.enabled,1)=1", [], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        let exists: i64 = connection
            .query_row("SELECT count(*) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE d.term=?1 AND coalesce(m.enabled,1)=1", [&term], |row| row.get(0))
            .map_err(|error| error.to_string())?;
        if count >= 500 && exists == 0 {
            return Err("El diccionario alcanzó el límite de 500 términos".into());
        }
        connection
            .execute("INSERT INTO dictionary(term,replacement) VALUES(?1,?2) ON CONFLICT(term) DO UPDATE SET replacement=excluded.replacement", params![term, replacement])
            .map_err(|error| format!("No se pudo guardar el término: {error}"))?;
        connection.execute("INSERT INTO dictionary_meta(term,source,enabled) VALUES(?1,'manual',1) ON CONFLICT(term) DO UPDATE SET source='manual',enabled=1",[&term]).map_err(|error| format!("No se pudo activar el término: {error}"))?;
        Ok(())
    })
    .await
    .map_err(|error| format!("El guardado del término terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn dictionary_delete(app: AppHandle, term: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let connection = open(&app)?;
        let count = connection
            .execute("DELETE FROM dictionary WHERE term=?1", [&term])
            .map_err(|error| error.to_string())?;
        if count == 0 {
            return Err("El término ya no existe".into());
        }
        connection
            .execute("DELETE FROM dictionary_meta WHERE term=?1", [&term])
            .map_err(|e| e.to_string())?;
        connection
            .execute("DELETE FROM auto_learned_words WHERE term=?1", [&term])
            .map_err(|e| e.to_string())?;
        connection
            .execute("DELETE FROM learned_aliases WHERE replacement=?1", [&term])
            .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|error| format!("El borrado del término terminó inesperadamente: {error}"))?
}

#[tauri::command]
pub async fn dictionary_apply_removals(
    app: AppHandle,
    saved_terms: Vec<String>,
    suggestion_terms: Vec<String>,
) -> Result<(), String> {
    if saved_terms.len() + suggestion_terms.len() > 500
        || saved_terms.iter().chain(&suggestion_terms).any(|term| {
            term.trim().is_empty()
                || term.chars().count() > 80
                || term.chars().any(char::is_control)
        })
    {
        return Err("La selección de términos no es válida".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut connection = open(&app)?;
        let tx = connection
            .transaction()
            .map_err(|error| error.to_string())?;
        for term in saved_terms {
            tx.execute(
                "DELETE FROM learned_aliases WHERE replacement=?1 OR term=?1",
                [&term],
            )
            .map_err(|error| error.to_string())?;
            tx.execute("DELETE FROM auto_learned_words WHERE term=?1", [&term])
                .map_err(|error| error.to_string())?;
            tx.execute("DELETE FROM dictionary_meta WHERE term=?1", [&term])
                .map_err(|error| error.to_string())?;
            tx.execute("DELETE FROM dictionary WHERE term=?1", [&term])
                .map_err(|error| error.to_string())?;
        }
        for term in suggestion_terms {
            tx.execute("DELETE FROM suggestions WHERE term=?1", [&term])
                .map_err(|error| error.to_string())?;
        }
        tx.commit().map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| format!("La actualización del diccionario terminó inesperadamente: {error}"))?
}

fn apply_entries(entries: &[DictionaryEntry], text: &str) -> Result<DictionaryPreview, String> {
    if entries.is_empty() {
        return Ok(DictionaryPreview {
            text: text.to_string(),
            changes: 0,
        });
    }
    let mut ordered = entries.iter().filter(|e| e.enabled).collect::<Vec<_>>();
    if ordered.is_empty() {
        return Ok(DictionaryPreview {
            text: text.to_string(),
            changes: 0,
        });
    }
    ordered.sort_by_key(|entry| std::cmp::Reverse(entry.term.chars().count()));
    let terms = ordered
        .into_iter()
        .map(|entry| regex::escape(&entry.term))
        .collect::<Vec<_>>()
        .join("|");
    let pattern = RegexBuilder::new(&format!(r"(?:{terms})"))
        .case_insensitive(true)
        .build()
        .map_err(|_| "No se pudo preparar el diccionario".to_string())?;
    let replacements: HashMap<String, &DictionaryEntry> = entries
        .iter()
        .filter(|entry| entry.enabled)
        .map(|entry| (entry.term.to_lowercase(), entry))
        .collect();
    let mut changes = 0;
    // The second (dictionary) pass must respect the same spans as the formatter.
    let mut literals = crate::formatting::technical_literals().find_iter(text).peekable();
    let updated = pattern.replace_all(text, |captures: &Captures<'_>| {
        let found = captures.get(0).unwrap();
        while literals.peek().is_some_and(|span| span.end() <= found.start()) {
            literals.next();
        }
        if literals.peek().is_some_and(|span| span.start() < found.end()) {
            return found.as_str().to_owned();
        }
        let left = text[..found.start()].chars().next_back();
        let right = text[found.end()..].chars().next();
        if left.is_some_and(|c| c.is_alphanumeric() || c == '_')
            || right.is_some_and(|c| c.is_alphanumeric() || c == '_')
        {
            return found.as_str().to_string();
        }
        let replacement = replacements
            .get(&captures[0].to_lowercase())
            .filter(|entry| entry.source != "punctuation" || entry.term == found.as_str())
            .map(|entry| entry.replacement.clone())
            .unwrap_or_else(|| captures[0].to_string());
        if replacement != found.as_str() {
            changes += 1;
        }
        replacement
    });
    Ok(DictionaryPreview {
        text: updated.into_owned(),
        changes,
    })
}

// Keep the exact rules and aliases so Undo restores their behavior, not only a label.
#[tauri::command]
pub async fn dictionary_word_set_enabled(
    app: AppHandle,
    word: String,
    enabled: bool,
) -> Result<(), String> {
    if word.trim().is_empty() || word.chars().count() > 80 || word.chars().any(char::is_control) {
        return Err("La palabra no es válida".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let mut connection = open(&app)?;
        set_word_enabled_in_connection(&mut connection, &word, enabled)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn set_word_enabled_in_connection(
    connection: &mut Connection,
    word: &str,
    enabled: bool,
) -> Result<(), String> {
    let tx = connection.transaction().map_err(|e| e.to_string())?;
    if enabled {
        let count: i64 = tx.query_row("SELECT count(*) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE coalesce(m.enabled,1)=1 OR d.replacement=?1 COLLATE NOCASE", [word], |row| row.get(0)).map_err(|e|e.to_string())?;
        if count > 500 {
            return Err("El diccionario alcanzó el límite de 500 términos activos".into());
        }
    }
    tx.execute("INSERT INTO dictionary_meta(term,source,enabled) SELECT term,'manual',?2 FROM dictionary WHERE replacement=?1 COLLATE NOCASE ON CONFLICT(term) DO UPDATE SET enabled=excluded.enabled", params![word, enabled]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

pub(crate) fn apply_dictionary(app: &AppHandle, text: &str) -> Result<DictionaryPreview, String> {
    let connection = open(app)?;
    let aliases = read_learned_aliases(&connection)?;
    // Keep legacy data recoverable but stop applying unsafe automatic substitutions.
    let aliases: Vec<_> = aliases.into_iter()
        .filter(|entry| clear_single_word_correction(&entry.term, &entry.replacement))
        .collect();
    let alias_preview = apply_entries(&aliases, text)?;
    let entries = read_dictionary(&connection)?;
    let mut preview = apply_entries(&entries, &alias_preview.text)?;
    preview.changes += alias_preview.changes;
    Ok(preview)
}

fn read_learned_aliases(connection: &Connection) -> Result<Vec<DictionaryEntry>, String> {
    let mut statement = connection
        .prepare("SELECT a.term,a.replacement FROM learned_aliases a JOIN dictionary_meta m ON m.term=a.replacement WHERE m.enabled=1 ORDER BY length(a.term) DESC")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok(DictionaryEntry {
                term: row.get(0)?,
                replacement: row.get(1)?,
                source: "learned_alias".into(),
                enabled: true,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as i64
}

pub(crate) fn save_auto_learned_word(
    app: &AppHandle,
    observed: &str,
    correct: &str,
) -> Result<i64, String> {
    let observed = observed.trim();
    let correct = correct.trim();
    if !clear_single_word_correction(observed, correct) {
        return Err("La corrección no es una palabra aprendible".into());
    }
    let mut connection = open(app)?;
    let settings = read_settings(&connection).map_err(|error| error.to_string())?;
    if !learning_enabled(&settings) {
        return Err("El aprendizaje está en pausa.".into());
    }
    save_auto_learned_word_in_connection(&mut connection, observed, correct)?;
    let event_id = connection.last_insert_rowid();
    let stored_word: Option<(String, String, i64)> = connection
        .query_row(
            "SELECT d.replacement,coalesce(m.source,''),coalesce(m.enabled,0) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE d.term=?1",
            [correct],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| format!("No se pudo verificar la palabra aprendida: {error}"))?;
    let stored_alias: Option<String> = connection
        .query_row(
            "SELECT replacement FROM learned_aliases WHERE term=?1",
            [observed],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| format!("No se pudo verificar la corrección aprendida: {error}"))?;
    if stored_word
        .as_ref()
        .is_none_or(|(replacement, _, enabled)| replacement != correct || *enabled != 1)
        || stored_alias.as_deref() != Some(correct)
    {
        return Err("La corrección no pudo confirmarse después de guardarla".into());
    }
    Ok(event_id)
}

const DICTIONARY_FULL: &str = "El diccionario tiene 500 términos activos. Quita uno para guardar otro.";

fn save_auto_learned_word_in_connection(
    connection: &mut Connection,
    observed: &str,
    correct: &str,
) -> Result<(), String> {
    let timestamp = now_ms();
    let tx = connection
        .transaction()
        .map_err(|error| error.to_string())?;
    let protected: Option<(String, i64)> = tx
        .query_row(
            "SELECT coalesce(source,'manual'),coalesce(enabled,1) FROM dictionary_meta WHERE term=?1",
            [correct],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    if protected.as_ref().is_some_and(|(_, enabled)| *enabled == 0) {
        return Err("La palabra está desactivada en el diccionario".into());
    }
    if protected.is_none() {
        let active: i64 = tx.query_row(
            "SELECT count(*) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE coalesce(m.enabled,1)=1",
            [], |row| row.get(0)
        ).map_err(|e| e.to_string())?;
        if active >= 500 { return Err(DICTIONARY_FULL.into()); }
    }
    let conflict: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM dictionary WHERE term=?1 AND term<>?2)
         OR EXISTS(SELECT 1 FROM learned_aliases WHERE term=?1 AND replacement<>?2)",
        params![observed, correct], |r| r.get(0)
    ).map_err(|e|e.to_string())?;
    if conflict {
        return Err("La palabra ya tiene una regla. Revísala en Diccionario.".into());
    }
    let manual = protected
        .as_ref()
        .is_some_and(|(source, _)| source == "manual");
    if !manual {
        tx.execute(
            "INSERT INTO dictionary(term,replacement) VALUES(?1,?1) ON CONFLICT(term) DO NOTHING",
            [correct],
        )
        .map_err(|error| error.to_string())?;
        tx.execute(
            "INSERT INTO dictionary_meta(term,source,enabled) VALUES(?1,'learned',1) ON CONFLICT(term) DO UPDATE SET source='learned',enabled=1",
            [correct],
        )
        .map_err(|error| error.to_string())?;
        tx.execute(
            "INSERT INTO auto_learned_words(term,added_at_ms,last_used_at_ms) VALUES(?1,?2,?2) ON CONFLICT(term) DO UPDATE SET last_used_at_ms=excluded.last_used_at_ms",
            params![correct, timestamp],
        )
        .map_err(|error| error.to_string())?;
    }
    tx.execute(
        "INSERT INTO learned_aliases(term,replacement,learned_at_ms) VALUES(?1,?2,?3) ON CONFLICT(term) DO UPDATE SET replacement=excluded.replacement,learned_at_ms=excluded.learned_at_ms",
        params![observed, correct, timestamp],
    )
    .map_err(|error| error.to_string())?;
    learning_memory::remember(&tx, "alias", observed, correct).map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM suggestions WHERE term=?1", [observed])
        .map_err(|error| error.to_string())?;

    tx.commit().map_err(|error| error.to_string())
}

fn punctuation_context(before: &str, after: &str) -> bool {
    // The observer supplies up to two surrounding words on either side.
    // Require one internal punctuation edit only, with identical words and case.
    fn parts(text: &str) -> Option<(Vec<&str>, Vec<&str>)> {
        let mut words = Vec::new();
        let mut marks = Vec::new();
        for token in text.split(' ') {
            let word = token.trim_end_matches([',', '.', ';']);
            if word.is_empty() || !word.chars().all(char::is_alphabetic)
                || token.len() > word.len() + 1 { return None; }
            words.push(word);
            marks.push(&token[word.len()..]);
        }
        Some((words, marks))
    }
    let (Some((old, a)), Some((new, b))) = (parts(before), parts(after)) else { return false };
    (3..=5).contains(&old.len()) && old == new && a.last() == b.last()
        && a.iter().zip(b.iter()).filter(|(x, y)| x != y).count() == 1
}

pub(crate) fn learning_enabled(settings: &HashMap<String, String>) -> bool {
    let enabled = |key: &str| settings.get(key).is_some_and(|value| value == "true");
    !enabled("private_mode") && enabled("learn_corrections") && enabled("learning_consent_v048")
}

pub(crate) fn queue_learning_suggestion(
    app: &AppHandle, term: &str, replacement: &str,
) -> Result<Option<i64>, String> {
    let mut db = open(app)?;
    if !learning_enabled(&read_settings(&db).map_err(|e| e.to_string())?) {
        return Ok(None);
    }
    let saved = record_suggestion(&mut db, term.trim(), replacement.trim())
        .map_err(|error| error.to_string())?;
    Ok(saved.then(|| db.last_insert_rowid()))
}

fn record_suggestion(db: &mut Connection, term: &str, replacement: &str) -> rusqlite::Result<bool> {
    if !reviewable_correction(term, replacement) { return Ok(false); }
    let tx = db.transaction()?;
    let source = if punctuation_context(term, replacement) {
        Some("punctuation")
    } else if learning_memory::contextual_edit(term, replacement) {
        Some("context")
    } else { None };
    let repeated = source.is_some() && tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM suggestions WHERE term=?1 COLLATE BINARY AND replacement=?2)
         AND NOT EXISTS(SELECT 1 FROM dictionary WHERE term=?1 OR term=?2)
         AND NOT EXISTS(SELECT 1 FROM dictionary_meta WHERE term=?1)
         AND (SELECT count(*) FROM dictionary d LEFT JOIN dictionary_meta m ON d.term=m.term WHERE coalesce(m.enabled,1)=1) < 500",
        params![term, replacement], |row| row.get::<_, bool>(0))?;
    if repeated {
        tx.execute("INSERT INTO dictionary(term,replacement) VALUES(?1,?2)", params![term, replacement])?;
        let kind = source.expect("repeated corrections have a source");
        tx.execute("INSERT INTO dictionary_meta(term,source,enabled) VALUES(?1,?2,1)", params![term,kind])?;
        learning_memory::remember(&tx, kind, term, replacement)?;
        tx.execute("DELETE FROM suggestions WHERE term=?1", [term])?;
    } else {
        tx.execute(
            "INSERT INTO suggestions(term,replacement) VALUES(?1,?2) ON CONFLICT(term) DO UPDATE SET term=excluded.term,replacement=excluded.replacement",
            params![term, replacement],
        )?;
        tx.execute("DELETE FROM suggestions WHERE rowid NOT IN (SELECT rowid FROM suggestions ORDER BY rowid DESC LIMIT 100)", [])?;
    }
    tx.commit()?;
    Ok(repeated)
}

fn sensitive_word(word: &str) -> bool {
    matches!(word, "no"|"sí"|"si"|"antes"|"después"|"sin"|"con"|"menos"|"más"|"jamás"|
        "lunes"|"martes"|"miércoles"|"miercoles"|"jueves"|"viernes"|"sábado"|"sabado"|"domingo"|
        "enero"|"febrero"|"marzo"|"abril"|"mayo"|"junio"|"julio"|"agosto"|"septiembre"|"octubre"|"noviembre"|"diciembre"|
        "hoy"|"ayer"|"mañana"|"nunca"|"siempre"|"tampoco"|"también"|"ninguno"|"ninguna") || crate::formatting::is_number_word(word)
}

pub(crate) fn clear_single_word_correction(term: &str, replacement: &str) -> bool {
    let old_len = term.chars().count();
    let new_len = replacement.chars().count();
    if !(3..=32).contains(&old_len)
        || !(3..=32).contains(&new_len)
        || !term.chars().all(char::is_alphabetic)
        || !replacement.chars().all(char::is_alphabetic)
        || term == replacement
    {
        return false;
    }
    let old = term.to_lowercase();
    let new = replacement.to_lowercase();
    if old == new {
        return replacement.chars().skip(1).any(char::is_uppercase);
    }
    if sensitive_word(&old) || sensitive_word(&new) {
        return false;
    }
    if replacement.chars().skip(1).any(char::is_uppercase) {
        return (new.starts_with(&old) && old_len >= 3)
            || (old == "rook" && new == "ruc");
    }
    // Keep common short distinctions (sí/si, tú/tu, está/esta) out of global rules.
    if old_len == new_len && old_len >= 6 && new.contains(['á','é','í','ó','ú']) {
        let plain = new.replace('á', "a").replace('é', "e").replace('í', "i")
            .replace('ó', "o").replace('ú', "u");
        if plain == old { return true; }
    }
    if old_len < 6 || new_len < 6 {
        return false;
    }
    let shared_prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let shared_suffix = old.chars().rev().zip(new.chars().rev())
        .take_while(|(a, b)| a == b).count();
    if (shared_prefix < 3 && (shared_prefix < 2 || shared_suffix < 5))
        || old.starts_with(&new)
        || new.starts_with(&old)
        || (old_len == new_len && shared_prefix >= old_len.saturating_sub(2))
    {
        return false;
    }
    let old_chars: Vec<char> = old.chars().collect();
    let new_chars: Vec<char> = new.chars().collect();
    let mut previous: Vec<usize> = (0..=new_chars.len()).collect();
    for (row, old_char) in old_chars.iter().enumerate() {
        let mut current = vec![row + 1; new_chars.len() + 1];
        for (column, new_char) in new_chars.iter().enumerate() {
            current[column + 1] = (previous[column + 1] + 1)
                .min(current[column] + 1)
                .min(previous[column] + usize::from(old_char != new_char));
        }
        previous = current;
    }
    let distance = previous[new_chars.len()];
    distance <= 4 && distance * 2 <= old_len.max(new_len)
}

fn reviewable_correction(term: &str, replacement: &str) -> bool {
    let term = term.trim();
    let replacement = replacement.trim();
    if term.is_empty()
        || replacement.is_empty()
        || term == replacement
        || term.chars().count() > 80
        || replacement.chars().count() > 80
        || term.chars().any(char::is_control)
        || replacement.chars().any(char::is_control)
        || [term, replacement].iter().any(|value| {
            value.contains('@')
                || value.contains('\\')
                || value.contains("://")
                || value
                    .as_bytes()
                    .windows(6)
                    .any(|digits| digits.iter().all(u8::is_ascii_digit))
        })
    {
        return false;
    }
    // A change to a number without nearby words would be a dangerous global rule.
    if [term, replacement]
        .iter()
        .any(|value| value.chars().any(|c| c.is_ascii_digit()))
    {
        return [term, replacement].iter().all(|value| {
            value.split_whitespace().count() >= 3 && value.chars().any(char::is_alphabetic)
        });
    }
    true
}

#[cfg(test)]
#[allow(dead_code)]
pub(crate) fn save_suggestion(
    app: &AppHandle,
    term: &str,
    replacement: &str,
    context_term: Option<&str>,
    context_replacement: Option<&str>,
) -> Result<bool, String> {
    let mut db = open(app)?;
    save_observed_correction_in_connection(
        &mut db,
        term,
        replacement,
        context_term,
        context_replacement,
    )
}

#[cfg(test)]
fn save_suggestion_in_connection(
    db: &mut Connection,
    term: &str,
    replacement: &str,
) -> Result<bool, String> {
    save_observed_correction_in_connection(db, term, replacement, None, None)
}

#[cfg(test)]
fn verified_learned_rule(db: &mut Connection, term: &str, replacement: &str) -> Result<(), String> {
    let tx = db.transaction().map_err(|error| error.to_string())?;
    tx.execute(
        "INSERT INTO dictionary(term,replacement) VALUES(?1,?2) ON CONFLICT(term) DO UPDATE SET replacement=excluded.replacement",
        params![term, replacement],
    )
    .map_err(|error| error.to_string())?;
    tx.execute(
        "INSERT INTO dictionary_meta(term,source,enabled) VALUES(?1,'learned',1) ON CONFLICT(term) DO UPDATE SET source='learned',enabled=1",
        [term],
    )
    .map_err(|error| error.to_string())?;
    tx.execute("DELETE FROM suggestions WHERE term=?1", [term])
        .map_err(|error| error.to_string())?;

    let stored: (String, String, i64) = tx
        .query_row(
            "SELECT d.replacement,coalesce(m.source,''),coalesce(m.enabled,0) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE d.term=?1",
            [term],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|error| format!("La regla no pudo releerse antes de guardarse: {error}"))?;
    if stored.0 != replacement || stored.1 != "learned" || stored.2 != 1 {
        return Err("La regla aprendida no coincide con la corrección observada".into());
    }
    let preview = apply_entries(
        &[DictionaryEntry {
            term: term.to_string(),
            replacement: replacement.to_string(),
            source: "learned".into(),
            enabled: true,
        }],
        term,
    )?;
    if preview.text != replacement || preview.changes != 1 {
        return Err("La regla se guardó, pero no superó la prueba de aplicación".into());
    }
    tx.commit().map_err(|error| error.to_string())?;

    let confirmed: (String, String, i64) = db
        .query_row(
            "SELECT d.replacement,coalesce(m.source,''),coalesce(m.enabled,0) FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE d.term=?1",
            [term],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .map_err(|error| format!("La regla no persistió después de la transacción: {error}"))?;
    if confirmed.0 != replacement || confirmed.1 != "learned" || confirmed.2 != 1 {
        return Err("La regla no persistió después de la transacción".into());
    }
    Ok(())
}

#[cfg(test)]
fn rule_is_protected(db: &Connection, term: &str) -> Result<bool, String> {
    db.query_row(
        "SELECT coalesce(m.source,'manual')='manual' OR coalesce(m.enabled,1)=0 FROM dictionary d LEFT JOIN dictionary_meta m ON m.term=d.term WHERE d.term=?1",
        [term],
        |row| row.get(0),
    )
    .optional()
    .map(|value| value.unwrap_or(false))
    .map_err(|error| error.to_string())
}

#[cfg(test)]
fn save_observed_correction_in_connection(
    db: &mut Connection,
    term: &str,
    replacement: &str,
    context_term: Option<&str>,
    context_replacement: Option<&str>,
) -> Result<bool, String> {
    if !reviewable_correction(term, replacement) {
        return Err("Corrección inválida o sin contexto suficiente".into());
    }
    let count: i64 = db
        .query_row("SELECT count(*) FROM dictionary", [], |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let protected_rule = rule_is_protected(db, term)?;
    if clear_single_word_correction(term, replacement) && !protected_rule && count < 500 {
        verified_learned_rule(db, term, replacement)?;
        return Ok(true);
    }

    if let (Some(context_term), Some(context_replacement)) = (context_term, context_replacement) {
        let context_term = context_term.trim();
        let context_replacement = context_replacement.trim();
        if reviewable_correction(context_term, context_replacement)
            && !rule_is_protected(db, context_term)?
            && count < 500
        {
            verified_learned_rule(db, context_term, context_replacement)?;
            return Ok(true);
        }
    }

    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM suggestions WHERE term=?1", [term])
        .map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT INTO suggestions(term,replacement) VALUES(?1,?2)",
        params![term, replacement],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM suggestions WHERE rowid NOT IN (SELECT rowid FROM suggestions ORDER BY rowid DESC LIMIT 100)",[]).map_err(|e|e.to_string())?;
    let stored: String = tx
        .query_row(
            "SELECT replacement FROM suggestions WHERE term=?1",
            [term],
            |row| row.get(0),
        )
        .map_err(|error| format!("La sugerencia no pudo releerse: {error}"))?;
    if stored != replacement {
        return Err("La sugerencia guardada no coincide con la corrección".into());
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(false)
}

#[cfg(test)]
mod learning_tests {
    #[test]
    fn repeated_word_is_learned_in_its_phrase_only() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE suggestions(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT);
            CREATE TABLE dictionary(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT NOT NULL);
            CREATE TABLE dictionary_meta(term TEXT PRIMARY KEY COLLATE NOCASE,source TEXT,enabled INTEGER);").unwrap();
        let before = "en el kiosco verde";
        let after = "en el quiosco verde";
        assert!(!super::record_suggestion(&mut db,before,after).unwrap());
        assert!(super::record_suggestion(&mut db,before,after).unwrap());
        let rules = super::read_dictionary(&db).unwrap();
        let event_id = db.last_insert_rowid();
        super::learning_memory::undo(&mut db, event_id).unwrap();
        assert!(super::read_dictionary(&db).unwrap().is_empty());
        assert!(super::learning_memory::undo(&mut db, event_id).is_err());
        assert_eq!(apply_entries(&rules, "Estoy en el kiosco verde.").unwrap().text, "Estoy en el quiosco verde.");
        assert_eq!(apply_entries(&rules, "Veo un kiosco azul.").unwrap().changes,0);
        for (old,new) in [("el lunes próximo","el martes próximo"),("yo sí quiero","yo no quiero"),
            ("son tres personas","son dos personas"),("la clase empieza","la clase termina"),
            ("mi profesor llega","mi profesora llega"),("en enero viene","en febrero viene")] {
            for _ in 0..2 { assert!(!super::record_suggestion(&mut db,old,new).unwrap()); }
        }
    }

    #[test]
    fn only_repeated_unambiguous_punctuation_is_promoted() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE suggestions(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT);
            CREATE TABLE dictionary(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT);
            CREATE TABLE dictionary_meta(term TEXT PRIMARY KEY COLLATE NOCASE,source TEXT,enabled INTEGER);").unwrap();
        let before = "Hola amigo cómo";
        let after = "Hola, amigo cómo";
        assert!(!super::record_suggestion(&mut db, before, after).unwrap());
        assert!(super::read_dictionary(&db).unwrap().is_empty());
        assert!(super::record_suggestion(&mut db, before, after).unwrap());
        let entries = super::read_dictionary(&db).unwrap();
        assert_eq!(apply_entries(&entries, before).unwrap().text, after);
        for (a,b) in [(after,before), ("Hola amigo", "Hola, amigo"),
            ("precio es 12", "precio es 13"), ("ayer vino Juan", "ayer, vino Pedro"),
            ("ya está listo", "ya está listo."), ("Hola amigo cómo", "Hola. amigo cómo")] {
            for _ in 0..2 { assert!(!super::record_suggestion(&mut db, a, b).unwrap()); }
        }
        assert_eq!(super::read_dictionary(&db).unwrap().len(), 1);
    }

    #[test]
    fn learned_punctuation_must_match_the_exact_context() {
        let entries = [DictionaryEntry {
            term: "Hola amigo cómo".into(), replacement: "Hola, amigo cómo".into(),
            source: "punctuation".into(), enabled: true,
        }];
        assert_eq!(apply_entries(&entries, "Hola amigo cómo estás").unwrap().text, "Hola, amigo cómo estás");
        for text in ["Hola amigo mío", "HOLA AMIGO CÓMO", "Hola amigo cómo_1", "Hola, amigo cómo"] {
            assert_eq!(apply_entries(&entries, text).unwrap().text, text);
        }
    }

    #[test]
    fn automatic_enter_is_optional_and_accepts_only_boolean_settings(){
        let empty:super::SettingsPatch=serde_json::from_str("{}").unwrap();assert_eq!(empty.send_enter_after_paste,None);
        for enabled in [false,true]{let patch:super::SettingsPatch=serde_json::from_value(serde_json::json!({"send_enter_after_paste":enabled})).unwrap();assert_eq!(patch.send_enter_after_paste,Some(enabled));}
        assert!(serde_json::from_value::<super::SettingsPatch>(serde_json::json!({"send_enter_after_paste":"true"})).is_err());
    }
    use super::{
        apply_entries, clear_single_word_correction, is_vocabulary_prompt_term,
        read_learned_aliases, reviewable_correction, save_auto_learned_word_in_connection,
        save_observed_correction_in_connection, save_suggestion_in_connection,
        set_word_enabled_in_connection, valid_appearance_color, DictionaryEntry,
    };
    use rusqlite::Connection;
    #[test]
    fn learns_only_single_word_replacements_automatically() {
        assert!(clear_single_word_correction("Rook", "RUC"));
        assert!(clear_single_word_correction("postgre", "PostgreSQL"));
        assert!(clear_single_word_correction("girosol", "girasoles"));
        assert!(clear_single_word_correction("giresel", "girasoles"));
        assert!(clear_single_word_correction("Girosol", "Girasoles"));
        assert!(!clear_single_word_correction("10", "10409027276"));
        assert!(!clear_single_word_correction("tí", "que"));
        assert!(!clear_single_word_correction("otra frase", "texto nuevo"));
        assert!(!clear_single_word_correction(
            "clave",
            "usuario@example.com"
        ));
        assert!(!clear_single_word_correction("hola", "bola"));
        assert!(!clear_single_word_correction("girasol", "girasoles"));
        assert!(!clear_single_word_correction("girasoles", "girasol"));
        assert!(!clear_single_word_correction("amigos", "amigas"));
        assert!(!clear_single_word_correction("profesor", "profesora"));
        assert!(!clear_single_word_correction("camino", "destino"));
    }

    #[test]
    fn settings_snapshot_reads_values_from_a_single_database() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE settings(key TEXT PRIMARY KEY,value TEXT NOT NULL);
            INSERT INTO settings VALUES ('language','es'),('private_mode','true');").unwrap();
        let settings = super::read_settings(&db).unwrap();
        assert_eq!(settings["language"], "es");
        assert_eq!(settings["private_mode"], "true");
        assert!(!settings.contains_key("send_enter_after_paste"));
        let mut settings = settings;
        settings.insert("learn_corrections".into(), "true".into());
        settings.insert("learning_consent_v048".into(), "true".into());
        assert!(!super::learning_enabled(&settings));
        settings.remove("private_mode");
        assert!(super::learning_enabled(&settings));
        settings.remove("learning_consent_v048");
        assert!(!super::learning_enabled(&settings));
    }

    #[test]
    fn numerical_edits_need_context_and_review() {
        assert!(!reviewable_correction("13x", "3x"));
        assert!(reviewable_correction(
            "ecuación es 13x + 4",
            "ecuación es 3x + 4"
        ));
        assert!(!clear_single_word_correction(
            "ecuación es 13x + 4",
            "ecuación es 3x + 4"
        ));
        assert!(!reviewable_correction(
            "RUC 10409027276 es",
            "RUC 10409027270 es"
        ));
        assert!(!reviewable_correction(
            "usuario@example.com",
            "usuario@example.org"
        ));
    }

    #[test]
    fn math_corrections_do_not_bias_whisper_prompt() {
        assert!(is_vocabulary_prompt_term("RUC"));
        assert!(is_vocabulary_prompt_term("PostgreSQL"));
        assert!(!is_vocabulary_prompt_term("ecuación es 3x + 4"));
        assert!(!is_vocabulary_prompt_term("10409027276"));
    }

    #[test]
    fn dictionary_skips_technical_literals_even_inside_sentences() {
        let rules = [DictionaryEntry {
            term: "postgre".into(), replacement: "PostgreSQL".into(),
            source: "learned_alias".into(), enabled: true,
        }];
        let preview = apply_entries(&rules,
            r"postgre y https://site/postgre o postgre@ejemplo.com, postgre.py, C:\postgre\db y `postgre`."
        ).unwrap();
        assert_eq!(preview.text, r"PostgreSQL y https://site/postgre o postgre@ejemplo.com, postgre.py, C:\postgre\db y `postgre`."
        );
        assert_eq!(preview.changes, 1);
    }

    #[test]
    fn learned_word_replaces_future_transcripts_and_can_be_disabled() {
        let mut entries = vec![DictionaryEntry {
            term: "girosol".into(),
            replacement: "girasoles".into(),
            source: "learned".into(),
            enabled: true,
        }];
        let corrected = apply_entries(&entries, "Vi girosol. Los girasoles crecieron.").unwrap();
        assert_eq!(corrected.text, "Vi girasoles. Los girasoles crecieron.");
        assert_eq!(corrected.changes, 1);
        entries[0].enabled = false;
        assert_eq!(
            apply_entries(&entries, "Vi girosol.").unwrap().text,
            "Vi girosol."
        );
    }

    #[test]
    fn clear_correction_is_saved_but_manual_and_disabled_rules_are_preserved() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE dictionary(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT NOT NULL);
            CREATE TABLE dictionary_meta(term TEXT PRIMARY KEY COLLATE NOCASE,source TEXT,enabled INTEGER);
            CREATE TABLE suggestions(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT);").unwrap();
        assert!(save_suggestion_in_connection(&mut db, "girosol", "girasoles").unwrap());
        let stored: String = db
            .query_row(
                "SELECT replacement FROM dictionary WHERE term='girosol'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(stored, "girasoles");
        db.execute(
            "UPDATE dictionary_meta SET enabled=0 WHERE term='girosol'",
            [],
        )
        .unwrap();
        assert!(!save_suggestion_in_connection(&mut db, "girosol", "girasoles").unwrap());
        let enabled: i64 = db
            .query_row(
                "SELECT enabled FROM dictionary_meta WHERE term='girosol'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(enabled, 0);
        db.execute(
            "UPDATE dictionary_meta SET source='manual',enabled=1 WHERE term='girosol'",
            [],
        )
        .unwrap();
        assert!(!save_suggestion_in_connection(&mut db, "girosol", "girasoles").unwrap());
        let source: String = db
            .query_row(
                "SELECT source FROM dictionary_meta WHERE term='girosol'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(source, "manual");
    }

    #[test]
    fn short_word_is_learned_with_context_and_verified_after_commit() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE dictionary(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT NOT NULL);
            CREATE TABLE dictionary_meta(term TEXT PRIMARY KEY COLLATE NOCASE,source TEXT,enabled INTEGER);
            CREATE TABLE suggestions(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT);").unwrap();
        assert!(save_observed_correction_in_connection(
            &mut db,
            "tí",
            "que",
            Some("El tí viene mañana"),
            Some("El que viene mañana"),
        )
        .unwrap());
        let stored: (String, String, i64) = db
            .query_row(
                "SELECT d.replacement,m.source,m.enabled FROM dictionary d JOIN dictionary_meta m ON m.term=d.term WHERE d.term='El tí viene mañana'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(stored, ("El que viene mañana".into(), "learned".into(), 1));
        let exact_count: i64 = db
            .query_row(
                "SELECT count(*) FROM dictionary WHERE term='tí'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(exact_count, 0);
    }

    #[test]
    fn corrected_word_is_visible_as_vocabulary_and_alias_fixes_parakeet_output() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE dictionary(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT NOT NULL);
            CREATE TABLE dictionary_meta(term TEXT PRIMARY KEY COLLATE NOCASE,source TEXT,enabled INTEGER);
            CREATE TABLE suggestions(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT);
            CREATE TABLE auto_learned_words(term TEXT PRIMARY KEY COLLATE NOCASE,added_at_ms INTEGER,last_used_at_ms INTEGER);
            CREATE TABLE learned_aliases(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT,learned_at_ms INTEGER);")
            .unwrap();
        save_auto_learned_word_in_connection(&mut db, "Rook", "RUC").unwrap();
        let visible: (String, String, String) = db
            .query_row(
                "SELECT d.term,d.replacement,m.source FROM dictionary d JOIN dictionary_meta m ON m.term=d.term",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(visible, ("RUC".into(), "RUC".into(), "learned".into()));
        let alias: String = db
            .query_row(
                "SELECT replacement FROM learned_aliases WHERE term='Rook'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(alias, "RUC");
        save_auto_learned_word_in_connection(&mut db, "Ruk", "RUC").unwrap();
        let event_id = db.last_insert_rowid();
        super::learning_memory::undo(&mut db,event_id).unwrap();
        let remaining = read_learned_aliases(&db).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].term, "Rook");
        let first = db.query_row("SELECT id FROM learning_actions WHERE term='Rook'", [], |r| r.get(0)).unwrap();
        super::learning_memory::undo(&mut db, first).unwrap();
        assert!(super::read_dictionary(&db).unwrap().is_empty());
        save_auto_learned_word_in_connection(&mut db, "Rook", "RUC").unwrap();
        assert!(super::learning_memory::undo(&mut db, first).is_err());
        assert!(super::learning_memory::undo(&mut db,event_id).is_err());
        for n in 0..300 {
            save_auto_learned_word_in_connection(&mut db, &format!("variant{n}"), &format!("word{n}")).unwrap();
        }
        assert_eq!(read_learned_aliases(&db).unwrap().len(), 301);
        for n in 300..499 {
            save_auto_learned_word_in_connection(&mut db, &format!("variant{n}"), &format!("word{n}")).unwrap();
        }
        assert!(save_auto_learned_word_in_connection(&mut db, "next", "other").is_err());
        assert_eq!(super::read_dictionary(&db).unwrap().len(), 500);
        assert!(super::read_dictionary(&db).unwrap().iter().any(|word| word.term == "RUC"));
    }

    #[test]
    fn local_learning_keeps_manual_word_and_adds_exact_alias() {
        let mut db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE dictionary(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT NOT NULL);
            CREATE TABLE dictionary_meta(term TEXT PRIMARY KEY COLLATE NOCASE,source TEXT,enabled INTEGER);
            CREATE TABLE suggestions(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT);
            CREATE TABLE auto_learned_words(term TEXT PRIMARY KEY COLLATE NOCASE,added_at_ms INTEGER,last_used_at_ms INTEGER);
            CREATE TABLE learned_aliases(term TEXT PRIMARY KEY COLLATE NOCASE,replacement TEXT,learned_at_ms INTEGER);
            INSERT INTO dictionary(term,replacement) VALUES('PostgreSQL','PostgreSQL');
            INSERT INTO dictionary_meta(term,source,enabled) VALUES('PostgreSQL','manual',1);")
            .unwrap();
        save_auto_learned_word_in_connection(&mut db, "postgresql", "PostgreSQL").unwrap();
        let source: String = db
            .query_row(
                "SELECT source FROM dictionary_meta WHERE term='PostgreSQL'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let alias: String = db
            .query_row(
                "SELECT replacement FROM learned_aliases WHERE term='postgresql'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(source, "manual");
        assert_eq!(alias, "PostgreSQL");
        let previous_id = db.last_insert_rowid();
        super::learning_memory::undo(&mut db, previous_id).unwrap();
        assert_eq!(super::read_dictionary(&db).unwrap()[0].source, "manual");
        assert!(read_learned_aliases(&db).unwrap().is_empty());
        save_auto_learned_word_in_connection(&mut db, "postgre", "PostgreSQL").unwrap();
        assert_eq!(
            apply_entries(&read_learned_aliases(&db).unwrap(), "Uso postgre hoy.")
                .unwrap()
                .text,
            "Uso PostgreSQL hoy."
        );
        set_word_enabled_in_connection(&mut db, "PostgreSQL", false).unwrap();
        assert_eq!(
            apply_entries(&read_learned_aliases(&db).unwrap(), "Uso postgre hoy.")
                .unwrap()
                .text,
            "Uso postgre hoy."
        );
        set_word_enabled_in_connection(&mut db, "PostgreSQL", true).unwrap();
        assert_eq!(
            apply_entries(&read_learned_aliases(&db).unwrap(), "Uso postgre hoy.")
                .unwrap()
                .text,
            "Uso PostgreSQL hoy."
        );
    }

    #[test]
    fn appearance_accepts_only_hex_colors() {
        for color in ["#000000", "#FFFFFF", "#16843b"] {
            assert!(valid_appearance_color(color));
        }
        for color in ["red", "#fff", "#zzzzzz", "url(x)", "", "#1234567"] {
            assert!(!valid_appearance_color(color));
        }
    }
}

#[tauri::command]
pub fn dictionary_suggestions(app: AppHandle) -> Result<Vec<DictionaryEntry>, String> {
    let db = open(&app)?;
    let mut query = db
        .prepare("SELECT term,replacement FROM suggestions ORDER BY rowid DESC LIMIT 100")
        .map_err(|e| e.to_string())?;
    let rows = query
        .query_map([], |r| {
            Ok(DictionaryEntry {
                term: r.get(0)?,
                replacement: r.get(1)?,
                source: "suggestion".into(),
                enabled: false,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn dictionary_review(
    app: AppHandle,
    term: String,
    replacement: String,
    accept: bool,
) -> Result<(), String> {
    if accept {
        if clear_single_word_correction(term.trim(), replacement.trim()) && learning_enabled(&settings_snapshot(&app)?) {
            save_auto_learned_word(&app, &term, &replacement)?;
        } else {
            dictionary_upsert(app.clone(), term.clone(), replacement).await?;
        }
        crate::notice::show(&app, "Corrección guardada en el diccionario");
    }
    open(&app)?
        .execute("DELETE FROM suggestions WHERE term=?1", [&term])
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn dictionary_set_enabled(app: AppHandle, term: String, enabled: bool) -> Result<(), String> {
    open(&app)?.execute("INSERT INTO dictionary_meta(term,enabled) VALUES(?1,?2) ON CONFLICT(term) DO UPDATE SET enabled=excluded.enabled",params![term,enabled]).map_err(|e|e.to_string())?;
    Ok(())
}

#[tauri::command]
pub async fn dictionary_preview(app: AppHandle, text: String) -> Result<DictionaryPreview, String> {
    if text.chars().count() > 10_000 {
        return Err("La vista previa no puede superar 10 000 caracteres".into());
    }
    tauri::async_runtime::spawn_blocking(move || apply_dictionary(&app, &text))
        .await
        .map_err(|error| format!("La vista previa terminó inesperadamente: {error}"))?
}
