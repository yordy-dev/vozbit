use crate::storage;
use std::os::windows::process::CommandExt;
use std::path::{Path,PathBuf};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
const OBSERVE_SHA256: &str = "3c88a331dd86c3659a643eacc12310638d0f1ba951c08214e9635dff50a97ec7";
const DIFF_SHA256: &str = "8b00158683e9749e51619e263bed62f4aa4d954bebd6701b80f64921c17f5cd4";
const OBSERVATION_LIMIT: Duration = Duration::from_secs(120);
static GENERATION: AtomicU64 = AtomicU64::new(0);
// Windows PowerShell 5 cannot resolve $PSScriptRoot through a verbatim path.
// Keep the verified file, but use its DOS/UNC spelling when launching the shell.
fn shell_script_path(path:&Path)->PathBuf{
    let text=path.to_string_lossy();
    if let Some(unc)=text.strip_prefix(r"\\?\UNC\"){return PathBuf::from(format!(r"\\{unc}"));}
    if let Some(drive)=text.strip_prefix(r"\\?\"){
        if drive.as_bytes().get(1)==Some(&b':'){return PathBuf::from(drive);}
    }
    path.to_path_buf()
}
#[derive(Clone,serde::Serialize)]
pub(crate) struct ObservationAnchor {
    pub window:usize,
    pub focus:usize,
    pub runtime_id:Vec<i32>,
    pub baseline:String,
    pub span_start:usize,
    pub span_length:usize,
}
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}
pub fn observe(app: &AppHandle, pid: u32, text: &str, anchor:Option<ObservationAnchor>) {
    launch(app, pid, text, false, anchor);
}
pub fn selected_word(app: &AppHandle) {
    if let Some(pid) = crate::delivery::process_id(crate::delivery::capture_target()) {
        launch(app, pid, "", true, None);
    }
}
fn launch(app: &AppHandle, pid: u32, text: &str, selection: bool,anchor:Option<ObservationAnchor>) {
    stop();
    let Ok(settings) = storage::settings_snapshot(app) else { return; };
    if settings.get("private_mode").is_some_and(|value| value == "true")
        || (!selection && !storage::learning_enabled(&settings))
    {
        return;
    }
    let generation = GENERATION.load(Ordering::Relaxed);
    let app = app.clone();
    let text = text.to_string();
    std::thread::spawn(move || {
        #[cfg(test)] eprintln!("Learning worker start: pid={pid}, selection={selection}");
        let Ok(path) = app.path().resolve(
            "resources/observe-correction.ps1",
            tauri::path::BaseDirectory::Resource,
        ) else {
            observer_status(&app,"resource-path");
            return;
        };
        let diff = path.with_file_name("correction-diff.ps1");
        #[cfg(test)] eprintln!("Learning resources: {}",path.display());
        let resources_ok = crate::transcription::sha256(&path).ok().as_deref()
            == Some(OBSERVE_SHA256)
            && crate::transcription::sha256(&diff).ok().as_deref() == Some(DIFF_SHA256);
        #[cfg(test)] eprintln!("Learning integrity: {resources_ok}");
        if !resources_ok {
            crate::notice::show(&app,"El aprendizaje se desactivó porque sus recursos no pasaron la comprobación de integridad.");
            return;
        }
        let Some(system_root) = std::env::var_os("SystemRoot") else {
            observer_status(&app,"runtime-missing");
            return;
        };
        let powershell =
            PathBuf::from(system_root).join("System32/WindowsPowerShell/v1.0/powershell.exe");
        if !powershell.is_file() {
            observer_status(&app,"runtime-missing");
            return;
        }
        let Ok(mut child) = Command::new(powershell)
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-File",
            ])
            .arg(shell_script_path(&path))
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(if cfg!(test){Stdio::inherit()}else{Stdio::null()})
            .spawn()
        else {
            #[cfg(test)] eprintln!("Learning worker spawn failed");
            observer_status(&app,"observer-start");
            return;
        };
        #[cfg(test)] eprintln!("Learning child: {}",child.id());
        if let Some(mut input) = child.stdin.take() {
            if writeln!(
                input,
                "{}",
                serde_json::json!({"pid":pid,"owner":std::process::id(),"text":text,"selection":selection,"anchor":anchor,"duration_ms":OBSERVATION_LIMIT.as_millis()})
            ).is_err(){let _=child.kill();let _=child.wait();observer_status(&app,"observer-start");return;}
        }
        let Some(output) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return;
        };
        let (sender, receiver) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                match line {
                    Ok(line) => {
                        #[cfg(test)] eprintln!("Learning output: {} bytes",line.len());
                        if sender.send(line).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let started = Instant::now();
        let mut observed = 0_usize;
        let mut contexts = std::collections::HashSet::new();
        let mut saw_status=false;
        loop {
            if GENERATION.load(Ordering::Relaxed)!=generation{let _=child.kill();let _=child.wait();let _=reader.join();return;}
            while let Ok(line) = receiver.try_recv() {
                if GENERATION.load(Ordering::Relaxed)!=generation{break;}
                saw_status|=serde_json::from_str::<ObserverStatus>(&line).is_ok();
                if observed < 20 {
                    observed += apply_observation(&app, &line, selection, &mut contexts);
                }
            }
            if GENERATION.load(Ordering::Relaxed) != generation
                || started.elapsed() > OBSERVATION_LIMIT
            {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return;
            }
            match child.try_wait() {
                Ok(Some(_)) => break,
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return;
                }
                _ => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        let _ = child.wait();
        let _ = reader.join();
        while let Ok(line) = receiver.try_recv() {
            if GENERATION.load(Ordering::Relaxed)!=generation{return;}
            saw_status|=serde_json::from_str::<ObserverStatus>(&line).is_ok();
            if observed < 20 {
                observed += apply_observation(&app, &line, selection, &mut contexts);
            }
        }
        if selection && observed == 0 {
            crate::notice::show(
                &app,
                "No se pudo leer la selección. Agrégala desde Diccionario.",
            );
        }
        if !selection&&!saw_status&&observed==0{crate::notice::show(&app,"No se pudo iniciar el observador de correcciones. La palabra no se guardó; puedes añadirla en Diccionario.");}
    });
}
#[derive(Clone, serde::Deserialize)]
struct Candidate {
    term: String,
    replacement: String,
    context_term: Option<String>,
    context_replacement: Option<String>,
}

#[derive(serde::Deserialize)]
struct ObservationBatch {
    #[serde(rename = "original")]
    _original: String,
    #[serde(rename = "edited")]
    _edited: String,
    candidates: Vec<Candidate>,
}

fn apply_observation(app: &AppHandle, line: &str, selection: bool, contexts: &mut std::collections::HashSet<String>) -> usize {
    if let Ok(status)=serde_json::from_str::<ObserverStatus>(line){
        if status.kind=="status" {
            observer_status(app,&status.code);
            return 0;
        }
    }
    if selection {
        let Ok(candidate) = serde_json::from_str::<Candidate>(line) else {
            return 0;
        };
        let result = tauri::async_runtime::block_on(storage::dictionary_upsert(
            app.clone(),
            candidate.term,
            candidate.replacement,
        ));
        if result.is_ok() {
            let _ = app.emit("learning://updated", ());
            crate::notice::show(app, "Palabra seleccionada agregada al diccionario");
        } else {
            crate::notice::show(
                app,
                "Selecciona una palabra o expresión de hasta 80 caracteres",
            );
        }
        return usize::from(result.is_ok());
    }

    let Ok(batch) = serde_json::from_str::<ObservationBatch>(line) else {
        return 0;
    };
    let mut learned = Vec::new();
    let mut last_id = None;
    let mut reviewed = 0;
    for candidate in batch.candidates.iter().take(20) {
        if locally_learnable(candidate) {
            match storage::save_auto_learned_word(app, &candidate.term, &candidate.replacement){
                Ok(id) => {
                    last_id = Some(id);
                    learned.push(format!("{} → {}", candidate.term, candidate.replacement));
                }
                Err(reason)=>crate::notice::show(app, &format!("No se guardó la corrección. {reason}")),
            }
        } else {
            let (term, replacement) = candidate.context_term.as_deref()
                .zip(candidate.context_replacement.as_deref())
                .unwrap_or((&candidate.term, &candidate.replacement));
            // Repeated snapshots of one edit are not independent evidence.
            if !contexts.insert(term.to_lowercase()) { continue; }
            match storage::queue_learning_suggestion(app, term, replacement) {
                Ok(Some(id)) => {
                    last_id = Some(id);
                    if candidate.context_term.is_some() {
                        learned.push(format!("{} → {} en esta frase", candidate.term, candidate.replacement));
                    } else {
                        learned.push("Puntuación en esta frase".into());
                    }
                }
                Ok(None) => {}
                Err(_) => crate::notice::show(app, "No se pudo guardar la corrección en este equipo."),
            }
        }
        reviewed += 1;
    }
    if reviewed > 0 {
        let _ = app.emit("learning://updated", ());
    }
    if let Some(id) = last_id {
        let message = if learned.len() == 1 {
            format!(
                "Corrección aprendida: {}. Puedes deshacerla en Diccionario.",
                learned[0]
            )
        } else {
            let preview = learned
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ");
            format!(
                "Correcciones aprendidas: {preview}{}. Revísalas en Diccionario.",
                if learned.len() > 3 { "…" } else { "" }
            )
        };
        crate::notice::learned(app, &message, id, learned.len() > 1);
    }
    reviewed
}

#[derive(serde::Deserialize)]
struct ObserverStatus{kind:String,code:String}
fn observer_status(app:&AppHandle,code:&str){
    let _=app.emit("learning://status",code);
    if let Some(message)=observer_failure(code){crate::notice::show(app,message);}
}
fn observer_failure(code:&str)->Option<&'static str>{
    match code{
        "initial-target"|"initial-pattern"|"changed-pattern"|"unavailable-editable"|"changed-anchors"=>Some("No se pudo seguir este campo para aprender correcciones. La palabra no se guardó; puedes añadirla en Diccionario."),
        "field-too-large"=>Some("Este campo es demasiado extenso para el aprendizaje automático. La palabra no se guardó."),
        "observer-error"=>Some("El observador de correcciones falló. La palabra no se guardó; puedes añadirla en Diccionario."),
        "resource-path"|"runtime-missing"|"observer-start"=>Some("No se pudo iniciar el observador de correcciones. La palabra no se guardó; puedes añadirla en Diccionario."),
        _=>None,
    }
}

fn locally_learnable(candidate: &Candidate) -> bool {
    storage::clear_single_word_correction(&candidate.term, &candidate.replacement)
}

#[cfg(test)]
mod tests {
    use super::{locally_learnable, shell_script_path, Candidate};
    use std::path::Path;

    #[test]
    fn powershell_receives_usable_drive_and_unc_paths(){
        for(input,expected)in[(r"\\?\C:\Usuarios\José\Mi app\observe.ps1",r"C:\Usuarios\José\Mi app\observe.ps1"),(r"\\?\UNC\servidor\recurso\observe.ps1",r"\\servidor\recurso\observe.ps1"),(r"C:\app\observe.ps1",r"C:\app\observe.ps1"),(r"\\?\Volume{123}\observe.ps1",r"\\?\Volume{123}\observe.ps1")]{assert_eq!(shell_script_path(Path::new(input)),Path::new(expected));}
    }

    fn candidate(term: &str, replacement: &str) -> Candidate {
        Candidate {
            term: term.into(),
            replacement: replacement.into(),
            context_term: None,
            context_replacement: None,
        }
    }

    #[test]
    fn only_safe_single_words_are_learned_locally() {
        for (from, to) in [
            ("sí", "no"), ("lunes", "martes"), ("tres", "dos"), ("lunes", "LUNES2"),
            ("domingo", "DOM"), ("profesor", "profesora"), ("casa", "cama"),
            ("jueves", "viernes"), ("marzo", "mayo"), ("Julio", "JUL"),
            ("informe", "OTRO"), ("prueba", "pruebas"), ("código", "código2"),
        ] {
            assert!(!locally_learnable(&candidate(from, to)), "{from} => {to}");
        }
        assert!(locally_learnable(&candidate("girosol", "girasol")));
        assert!(locally_learnable(&candidate("correccion", "corrección")));
        assert!(locally_learnable(&candidate("Lazerabcdefgh", "Laserabcdefgh")));
        assert!(locally_learnable(&candidate("Rook", "RUC")));
        assert!(locally_learnable(&candidate("postgre", "PostgreSQL")));
        assert!(locally_learnable(&candidate("postgresql", "PostgreSQL")));
        assert!(locally_learnable(&candidate("giresel", "girasoles")));
        assert!(!locally_learnable(&candidate("hola amigo", "hola, amigo")));
        assert!(!locally_learnable(&candidate("https://uno", "https://dos")));
        assert!(!locally_learnable(&candidate("13", "3")));
    }
}
