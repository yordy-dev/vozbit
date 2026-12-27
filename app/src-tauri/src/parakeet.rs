//! Local, resident Parakeet inference. Capture stays nonblocking; partial text stays internal.
use crate::parakeet_core::{Planner, Transcript, Word};
use crate::streaming::AudioStreamSink;
use crate::{resample, transcription};
use serde::Deserialize;
use std::io::{BufRead, BufReader, Write};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

const WORKER_SHA256: &str = "1d5be6a73115d1651ce957c14d8ad9d92acd8face2c061477bbc2d6b128d7014";
static POOL: Mutex<Option<Worker>> = Mutex::new(None);
static ACTIVE: Mutex<Option<Arc<Mutex<Child>>>> = Mutex::new(None);

#[derive(Clone, Deserialize)]
struct RawWord {
    w: String,
    start: f64,
    end: f64,
}

#[derive(Clone, Default, Deserialize)]
struct Output {
    #[serde(default)]
    ready: bool,
    #[serde(default)]
    text: String,
    #[serde(default)]
    words: Vec<RawWord>,
    #[serde(default)]
    engine_ms: u128,
    error: Option<String>,
}

struct Worker {
    child: Arc<Mutex<Child>>,
    input: ChildStdin,
    output: Receiver<Result<Output, String>>,
}

impl Worker {
    fn start(app: &AppHandle) -> Result<Self, String> {
        let (model, _, vad) = transcription::verify_parakeet_resources(app)?;
        let exe = app
            .path()
            .resolve(
                "resources/parakeet/vozbit-parakeet-worker.exe",
                tauri::path::BaseDirectory::Resource,
            )
            .map_err(|e| e.to_string())?;
        if transcription::sha256(&exe)? != WORKER_SHA256 {
            return Err("El trabajador Parakeet no pasó la comprobación de integridad".into());
        }
        let threads = std::thread::available_parallelism()
            .map(|n| (n.get() / 2).clamp(1, 4))
            .unwrap_or(2);
        Self::launch(&exe, &model, &vad, threads)
    }

    fn launch(
        exe: &std::path::Path,
        model: &std::path::Path,
        vad: &std::path::Path,
        threads: usize,
    ) -> Result<Self, String> {
        let mut command = Command::new(exe);
        command
            .arg(model)
            .arg(vad)
            .arg(threads.to_string())
            .env("PARAKEET_DEVICE", "cpu")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        // Above normal prevents background ASR starvation when browser renderers
        // occupy the CPU. Keep the two/four-thread cap; never use high/realtime.
        command.creation_flags(0x08000000 | 0x00008000);
        let mut child = command
            .spawn()
            .map_err(|e| format!("No se pudo preparar Parakeet: {e}"))?;
        let input = child.stdin.take().ok_or("Parakeet no aceptó audio")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("Parakeet no devolvió resultados")?;
        let child = Arc::new(Mutex::new(child));
        *ACTIVE
            .lock()
            .map_err(|_| "No se pudo supervisar Parakeet")? = Some(child.clone());
        let output = read_responses(stdout)?;
        let worker = Self {
            child,
            input,
            output,
        };
        if !worker.receive()?.ready {
            return Err("Parakeet no confirmó su preparación".into());
        }
        Ok(worker)
    }

    fn receive(&self) -> Result<Output, String> {
        let started = Instant::now();
        loop {
            if transcription::cancelled() {
                return Err("Transcripción cancelada".into());
            }
            match self.output.recv_timeout(Duration::from_millis(25)) {
                Ok(result) => {
                    let output = result?;
                    if let Some(error) = &output.error {
                        return Err(format!("Parakeet: {error}"));
                    }
                    return Ok(output);
                }
                Err(mpsc::RecvTimeoutError::Timeout)
                    if started.elapsed() < Duration::from_secs(180) => {}
                Err(_) => return Err("El trabajador Parakeet no respondió".into()),
            }
        }
    }

    fn transcribe(&mut self, pcm: &[f32]) -> Result<Output, String> {
        if pcm.is_empty() || pcm.len() > 16_000 * 125 {
            return Err("Tamaño de audio inválido".into());
        }
        let mut bytes = Vec::with_capacity(4 + pcm.len() * 2);
        bytes.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        for sample in pcm {
            let value = (sample.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        self.input
            .write_all(&bytes)
            .and_then(|_| self.input.flush())
            .map_err(|e| format!("No se pudo enviar audio a Parakeet: {e}"))?;
        self.receive()
    }
}

fn read_responses(
    stdout: std::process::ChildStdout,
) -> Result<Receiver<Result<Output, String>>, String> {
    let (sender, output) = mpsc::channel();
    thread::Builder::new()
        .name("vozbit-parakeet-json".into())
        .spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let parsed = line
                    .map_err(|e| e.to_string())
                    .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()));
                if sender.send(parsed).is_err() {
                    break;
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(output)
}

impl Drop for Worker {
    fn drop(&mut self) {
        if let Ok(mut child) = self.child.lock() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn with_worker<T>(
    app: &AppHandle,
    operation: impl FnOnce(&mut Worker) -> Result<T, String>,
) -> Result<T, String> {
    let mut pool = POOL
        .lock()
        .map_err(|_| "No se pudo acceder al motor Parakeet")?;
    if transcription::cancelled() {
        return Err("Transcripción cancelada".into());
    }
    if pool.as_mut().is_some_and(|w| {
        w.child
            .lock()
            .map(|mut c| c.try_wait().ok().flatten().is_some())
            .unwrap_or(true)
    }) {
        pool.take();
    }
    if pool.is_none() {
        *pool = Some(Worker::start(app)?);
    }
    let result = operation(pool.as_mut().ok_or("Parakeet no está preparado")?);
    if result.is_err() {
        pool.take();
    }
    result
}

pub(crate) fn warm(app: AppHandle) {
    let _ = thread::Builder::new()
        .name("vozbit-parakeet-warm".into())
        .spawn(move || {
            let _ = with_worker(&app, |_| Ok(()));
        });
}

// Switching engines must never interrupt a transcription already in progress.
pub(crate) fn release_if_idle() {
    if let Ok(mut pool) = POOL.try_lock() {
        pool.take();
    }
}

pub(crate) fn stop_worker() {
    if let Ok(mut active) = ACTIVE.lock() {
        if let Some(child) = active.take() {
            if let Ok(mut child) = child.lock() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

pub(crate) fn full(app: &AppHandle, samples: &[f32]) -> Result<ResultText, String> {
    let output = with_worker(app, |worker| worker.transcribe(samples))?;
    Ok(ResultText {
        text: output.text,
        engine_ms: output.engine_ms,
    })
}

pub(crate) struct Session {
    sink: Option<AudioStreamSink>,
    worker: Option<JoinHandle<Result<(ResultText, usize), String>>>,
    aborted: Arc<AtomicBool>,
    overflow: Arc<AtomicBool>,
    prefetched: Arc<AtomicU32>,
}

pub(crate) struct ResultText {
    pub(crate) text: String,
    pub(crate) engine_ms: u128,
}

impl Session {
    pub(crate) fn start(app: AppHandle) -> Result<Self, String> {
        // Enough slots for the entire 120 s capture: a slow inference never
        // blocks the microphone callback or silently drops part of a paragraph.
        let (sink, receiver, overflow) = AudioStreamSink::channel(256);
        let aborted = Arc::new(AtomicBool::new(false));
        let prefetched = Arc::new(AtomicU32::new(0));
        let abort = aborted.clone();
        let completed = prefetched.clone();
        let worker = thread::Builder::new()
            .name("vozbit-parakeet-audio".into())
            .spawn(move || run(app, receiver, abort, completed))
            .map_err(|e| e.to_string())?;
        Ok(Self {
            sink: Some(sink),
            worker: Some(worker),
            aborted,
            overflow,
            prefetched,
        })
    }

    pub(crate) fn sink(&mut self) -> AudioStreamSink {
        self.sink.take().expect("sesión nueva")
    }
    pub(crate) fn completed_before_stop(&self) -> u32 {
        self.prefetched.load(Ordering::Acquire)
    }

    pub(crate) fn finish(mut self, expected_frames: usize) -> Result<ResultText, String> {
        self.sink.take();
        let result = self
            .worker
            .take()
            .ok_or("No se encontró la sesión Parakeet")?
            .join()
            .map_err(|_| "Parakeet terminó inesperadamente")??;
        if self.overflow.load(Ordering::Acquire) || result.1 != expected_frames {
            return Err(
                "El audio anticipado no está completo; se usará la grabación completa".into(),
            );
        }
        Ok(result.0)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.aborted.store(true, Ordering::Release);
        self.sink.take();
    }
}

fn run(
    app: AppHandle,
    receiver: Receiver<crate::streaming_core::AudioChunk>,
    aborted: Arc<AtomicBool>,
    prefetched: Arc<AtomicU32>,
) -> Result<(ResultText, usize), String> {
    run_audio(
        receiver,
        aborted,
        prefetched,
        |window, rate| decode(&app, window, rate),
    )
}

fn run_audio(
    receiver: Receiver<crate::streaming_core::AudioChunk>,
    aborted: Arc<AtomicBool>,
    prefetched: Arc<AtomicU32>,
    decode_window: impl FnMut(&crate::parakeet_core::Window,u32)->Result<Output,String>,
) -> Result<(ResultText, usize), String> {
    run_planned_audio(receiver,aborted,prefetched,Planner::default(),decode_window)
}

fn drain_audio(receiver:&Receiver<crate::streaming_core::AudioChunk>,planner:&mut Planner)->Result<bool,String>{
    loop{match receiver.try_recv(){
        Ok(chunk)=>planner.append(&chunk.samples,chunk.sample_rate)?,
        Err(mpsc::TryRecvError::Empty)=>return Ok(false),
        Err(mpsc::TryRecvError::Disconnected)=>return Ok(true),
    }}
}

struct CachedOutput {
    frames: usize,
    offset: f64,
    from: f64,
    prefix: Transcript,
    output: Output,
}

struct AudioDecoding {
    planner: Planner,
    transcript: Transcript,
    engine_ms: u128,
    cached: Option<CachedOutput>,
    aborted: Arc<AtomicBool>,
    prefetched: Arc<AtomicU32>,
}

impl AudioDecoding {
    fn pending(&mut self, receiver: &Receiver<crate::streaming_core::AudioChunk>,
        decode: &mut impl FnMut(&crate::parakeet_core::Window,u32)->Result<Output,String>) -> Result<bool,String> {
        while let Some(window)=self.planner.next(false) {
            ensure_active(&self.aborted)?;
            self.accept(window, decode, false)?;
            self.prefetched.fetch_add(1,Ordering::Release);
            if drain_audio(receiver,&mut self.planner)? { return Ok(true); }
        }
        Ok(false)
    }

    fn accept(
        &mut self,
        mut window: crate::parakeet_core::Window,
        decode: &mut impl FnMut(&crate::parakeet_core::Window, u32) -> Result<Output, String>,
        final_audio: bool,
    ) -> Result<(), String> {
        let rate = self.planner.rate;
        let frames = (window.offset * rate as f64).round() as usize + window.samples.len();
        let previous = self.cached.take();
        if let Some(cached) = previous.as_ref().filter(|p| final_audio && p.frames == frames) {
            // Replay the same words against their original prefix, now including
            // lookahead. No second inference or artificial overlap at release.
            let mut output = cached.output.clone();
            window.offset = cached.offset;
            window.from = cached.from;
            output.engine_ms = 0;
            self.transcript = cached.prefix.clone();
            return append_output(output, &window, &mut self.transcript, &mut self.engine_ms);
        }
        let mut output = decode(&window, rate)?;
        let mut prefix = self.transcript.clone();
        if let Err(error) = append_output(output.clone(), &window, &mut self.transcript, &mut self.engine_ms) {
            let Some(previous) = previous else { return Err(error) };
            ensure_active(&self.aborted)?;
            // Re-evaluate only the previous boundary with more context.
            // Bound the retry to one adjacent window, even after repeated conflicts.
            if window.from - previous.from > 3.5 { return Err(error); }
            if previous.offset < window.offset {
                window = self.planner.extend_left(&window, previous.offset);
                output = decode(&window, rate)?;
                self.engine_ms += output.engine_ms;
            }
            window.from = previous.from;
            prefix = previous.prefix;
            let mut joined = prefix.clone();
            let mut already_counted = 0;
            append_output(output.clone(), &window, &mut joined, &mut already_counted)?;
            if !joined.covers(&self.transcript) { return Err(error); }
            self.transcript = joined;
        }
        if !final_audio {
            self.cached = Some(CachedOutput {
                frames, offset: window.offset, from: window.from, prefix, output,
            });
        }
        Ok(())
    }

    fn finish(mut self, decode: &mut impl FnMut(&crate::parakeet_core::Window,u32)->Result<Output,String>) -> Result<(ResultText,usize),String> {
        if let Some(window) = self.planner.next(true) {
            self.accept(window, decode, true)?;
        }
        finish_audio(self.transcript,self.engine_ms,self.planner.frames())
    }
}

fn run_planned_audio(receiver: Receiver<crate::streaming_core::AudioChunk>, aborted: Arc<AtomicBool>,
    prefetched: Arc<AtomicU32>, planner: Planner,
    mut decode: impl FnMut(&crate::parakeet_core::Window,u32)->Result<Output,String>) -> Result<(ResultText,usize),String> {
    let mut state=AudioDecoding{planner,transcript:Transcript::default(),engine_ms:0,cached:None,aborted,prefetched};
    while let Ok(chunk)=receiver.recv() {
        ensure_active(&state.aborted)?;
        state.planner.append(&chunk.samples,chunk.sample_rate)?;
        if drain_audio(&receiver,&mut state.planner)? { break; }
        if state.pending(&receiver,&mut decode)? { break; }
    }
    ensure_active(&state.aborted)?;
    state.finish(&mut decode)
}

fn finish_audio(
    transcript: Transcript,
    engine_ms: u128,
    frames: usize,
) -> Result<(ResultText, usize), String> {
    let text = transcript.text();
    if text.is_empty() {
        return Err("Parakeet no reconoció voz".into());
    }
    Ok((ResultText { text, engine_ms }, frames))
}

fn ensure_active(aborted: &AtomicBool) -> Result<(), String> {
    if aborted.load(Ordering::Acquire) || transcription::cancelled() {
        Err("Transcripción cancelada".into())
    } else {
        Ok(())
    }
}

fn decode(
    app: &AppHandle,
    window: &crate::parakeet_core::Window,
    rate: u32,
) -> Result<Output, String> {
    let pcm = resample::to_16khz(&window.samples, rate)?;
    with_worker(app, |worker| worker.transcribe(&pcm))
}

fn append_output(
    output: Output,
    window: &crate::parakeet_core::Window,
    transcript: &mut Transcript,
    total_ms: &mut u128,
) -> Result<(), String> {
    *total_ms += output.engine_ms;
    if output.text.trim().is_empty() && crate::streaming_core::rms(&window.samples) >= 0.005 {
        return Err(
            "Parakeet omitió un intervalo con audio; se usará la grabación completa".into(),
        );
    }
    if output.words.is_empty() && !output.text.trim().is_empty() {
        return Err("Parakeet no confirmó los límites de las palabras".into());
    }
    transcript.append(
        output
            .words
            .into_iter()
            .map(|w| Word {
                text: w.w,
                start: w.start,
                end: w.end,
            })
            .collect(),
        window,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::streaming_core::AudioChunk;
    use std::path::PathBuf;

    #[test]
    fn uncertain_boundary_keeps_the_background_worker_alive() {
        let (sender, receiver) = mpsc::channel();
        let send = |tx: &mpsc::Sender<AudioChunk>, n| {
            tx.send(AudioChunk { sample_rate: 16000, samples: vec![0.1; n] }).unwrap()
        };
        send(&sender, 56000);
        let mut sender = Some(sender);
        let prefetched = Arc::new(AtomicU32::new(0));
        let mut calls = 0;
        let result = run_audio(receiver, Arc::new(AtomicBool::new(false)), prefetched.clone(), |window, _| {
            calls += 1;
            if calls < 3 {
                send(sender.as_ref().unwrap(), 48000);
            } else {
                drop(sender.take());
            }
            let words = [("Sí", 1.0), ("quiero", 4.0), ("dictar", 7.0), ("ahora", 9.2)]
                .into_iter()
                .filter(|(_, t)| *t >= window.offset && *t < window.until + 0.5)
                .map(|(w, t)| RawWord { w: w.into(), start: t-window.offset, end: t-window.offset+0.15 })
                .collect();
            Ok(Output { text: "voz".into(), words, ..Output::default() })
        });
        let (output, frames) = result.unwrap();
        assert_eq!(frames, 152000);
        assert_eq!(output.text, "Sí quiero dictar ahora");
        assert_eq!(prefetched.load(Ordering::Acquire), 3);
        assert_eq!(calls, 3);
    }

    fn test_output(offset:f64)->Output{
        Output{text:"uno dos".into(),words:vec![RawWord{w:"uno".into(),start:2.2-offset,end:2.4-offset},RawWord{w:"dos".into(),start:3.2-offset,end:3.4-offset}],..Output::default()}
    }

    #[test]
    fn closed_capture_decodes_the_backlog_once_instead_of_replaying_windows(){
        let(sender,receiver)=mpsc::channel();for _ in 0..24{sender.send(AudioChunk{sample_rate:16000,samples:vec![0.1;8000]}).unwrap();}drop(sender);
        let mut calls=0;let result=run_audio(receiver,Arc::new(AtomicBool::new(false)),Arc::new(AtomicU32::new(0)),|window,_|{calls+=1;assert_eq!(window.samples.len(),12*16000);Ok(test_output(0.0))}).unwrap();
        assert_eq!(calls,1);assert_eq!(result.1,12*16000);assert_eq!(result.0.text,"uno dos");
    }

    #[test]
    fn final_lookahead_is_reused_only_when_every_captured_sample_was_decoded(){
        for extra in [false,true]{
            let(sender,receiver)=mpsc::channel();sender.send(AudioChunk{sample_rate:16000,samples:vec![0.1;56000]}).unwrap();let mut sender=Some(sender);let mut calls=0;
            let result=run_audio(receiver,Arc::new(AtomicBool::new(false)),Arc::new(AtomicU32::new(0)),|window,_|{
                calls+=1;if let Some(sender)=sender.take(){if extra{sender.send(AudioChunk{sample_rate:16000,samples:vec![0.1]}).unwrap();}drop(sender);}Ok(test_output(window.offset))
            }).unwrap();
            assert_eq!(calls,if extra{2}else{1});assert_eq!(result.1,56000+usize::from(extra));assert_eq!(result.0.text,"uno dos");
        }
    }

    #[test]
    fn cancelled_audio_is_never_returned_or_decoded() {
        let (sender, receiver) = mpsc::channel();
        sender
            .send(AudioChunk {
                sample_rate: 16000,
                samples: vec![0.1; 16000],
            })
            .unwrap();
        drop(sender);
        let result = run_audio(
            receiver,
            Arc::new(AtomicBool::new(true)),
            Arc::new(AtomicU32::new(0)),
            |_, _| panic!("Una sesión cancelada no debe reconocer ni entregar texto"),
        );
        assert!(matches!(result, Err(error) if error == "Transcripción cancelada"));
    }

    #[test]
    fn missing_voiced_interval_requests_full_audio() {
        let window = crate::parakeet_core::Window {
            samples: vec![0.1; 16000],
            offset: 0.0,
            from: 0.0,
            until: 1.0,
        };
        let mut transcript = Transcript::default();
        assert!(append_output(Output::default(), &window, &mut transcript, &mut 0).is_err());
        assert!(transcript.text().is_empty());
    }

    fn tokens(text: &str) -> Vec<String> {
        // Normalize the intended number/math formatting on both sides: saying
        // "cuarenta y dos" and receiving "42" is not an ASR word error.
        crate::formatting::format_transcript(text, "es", true, true, true)
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect()
    }

    fn errors(reference: &str, actual: &str) -> usize {
        let a = tokens(reference);
        let b = tokens(actual);
        let mut row: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.iter().enumerate() {
            let mut diagonal = row[0];
            row[0] = i + 1;
            for (j, y) in b.iter().enumerate() {
                let old = row[j + 1];
                row[j + 1] = (row[j] + 1)
                    .min(old + 1)
                    .min(diagonal + usize::from(x != y));
                diagonal = old;
            }
        }
        row[b.len()]
    }

    #[test]
    #[ignore = "Real local ASR benchmark, paced microphone-equivalent input; run explicitly"]
    fn long_paragraphs_keep_quality_and_reduce_release_wait() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let resources = root.join("resources");
        let mut worker = Worker::launch(
            &resources.join("parakeet/vozbit-parakeet-worker.exe"),
            &resources.join("models/ultra-q8_0.gguf"),
            &resources.join("models/silero-vad-f16.gguf"),
            2,
        )
        .unwrap();
        let fixture_dir = root.join("../../analysis/test-fixtures/buffered");
        let mut report = Vec::new();
        let cases = std::env::var("VOZBIT_BENCH_CASES").unwrap_or_else(|_| "parrafo,continuo,largo".into());
        for name in cases.split(',') {
            assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
            let mut wav = hound::WavReader::open(fixture_dir.join(format!("{name}.wav"))).unwrap();
            assert_eq!(wav.spec().sample_rate, 16_000);
            let pcm: Vec<f32> = wav
                .samples::<i16>()
                .map(|x| f32::from(x.unwrap()) / 32768.0)
                .collect();
            let reference =
                std::fs::read_to_string(fixture_dir.join(format!("{name}.txt"))).unwrap();
            let baseline_start = Instant::now();
            let baseline = worker.transcribe(&pcm).unwrap();
            let baseline_ms = baseline_start.elapsed().as_millis();
            let (sender, receiver) = mpsc::channel();
            let prefetched = Arc::new(AtomicU32::new(0));
            let completed = prefetched.clone();
            let task = thread::spawn(move || {
                let result = run_audio(
                    receiver,
                    Arc::new(AtomicBool::new(false)),
                    completed,
                    |window, rate| {
                        let input = resample::to_16khz(&window.samples, rate)?;
                        worker.transcribe(&input)
                    },
                );
                (worker, result)
            });
            let start = Instant::now();
            for (i, chunk) in pcm.chunks(8000).enumerate() {
                let due = Duration::from_secs_f64(((i * 8000 + chunk.len()) as f64) / 16000.0);
                if let Some(wait) = due.checked_sub(start.elapsed()) {
                    thread::sleep(wait);
                }
                if sender
                    .send(AudioChunk {
                        sample_rate: 16_000,
                        samples: chunk.to_vec(),
                    })
                    .is_err()
                {
                    break;
                }
            }
            let release = Instant::now();
            let before_stop = prefetched.load(Ordering::Acquire);
            drop(sender);
            let (returned, result) = task.join().unwrap();
            worker = returned;
            let release_ms = release.elapsed().as_millis();
            let (buffered, frames) = result.unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(frames, pcm.len());
            let baseline_errors = errors(&reference, &baseline.text);
            let buffered_errors = errors(&reference, &buffered.text);
            let item = serde_json::json!({"case": name, "audio_seconds": pcm.len() as f64 / 16000.0,
                "baseline_ms": baseline_ms, "release_ms": release_ms, "before_stop": before_stop,
                "buffered_engine_ms": buffered.engine_ms,
                "baseline_errors": baseline_errors, "buffered_errors": buffered_errors,
                "reference_words": tokens(&reference).len(), "baseline": baseline.text, "buffered": buffered.text});
            println!("{item}");
            report.push(item);
        }
        std::fs::write(
            fixture_dir.join("resultados.json"),
            serde_json::to_vec_pretty(&report).unwrap(),
        )
        .unwrap();
        for item in &report {
            assert!(
                item["buffered_errors"].as_u64().unwrap()
                    <= item["baseline_errors"].as_u64().unwrap(),
                "Quality regression: {}",
                item["case"]
            );
            assert!(
                item["audio_seconds"].as_f64().unwrap() < 6.0 || item["release_ms"].as_u64().unwrap() < item["baseline_ms"].as_u64().unwrap(),
                "No latency improvement: {}",
                item["case"]
            );
            if item["audio_seconds"].as_f64().unwrap() > 6.0 { assert!(item["before_stop"].as_u64().unwrap() > 0); }
        }
    }
}
