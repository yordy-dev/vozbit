import { useEffect, useEffectEvent, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { availableMonitors, getCurrentWindow, LogicalSize, PhysicalPosition } from "@tauri-apps/api/window";
import { cancelDictation, forgetLastAudio, getLastDictation, getModelStatus, getSettings, getShortcutsStatus, inDesktop, listInputDevices, listenDictationError, listenMicLevel, listenShortcutState, listenShortcutToggle, patchSettings, reprocessDictation, saveHistory, startDictation, stopDictation, testInputDevice, updateShortcutAction, writeClipboardText } from "./api";
import { DictionaryPanel } from "./DictionaryPanel";
import { HistoryPanel } from "./HistoryPanel";
import { Icon, VoiceTextLogo } from "./Icons";
import { SettingsPanel } from "./SettingsPanel";
import Help from "./Help";
import type { AppSettings, AudioDevice, DictationResult, ModelStatus, ShortcutAction, ShortcutBindings } from "./types";
import { version as appVersion } from "../package.json";
import "./dictation.css";
import { appearanceStyle } from "./appearance";
import { MicrophonePicker } from "./MicrophonePicker";
import { EnginePicker, isEngineReady } from "./EnginePicker";

type View = "home" | "history" | "dictionary" | "settings" | "about" | "help";
type DictationState = "idle" | "starting" | "recording" | "transcribing";
type SettingsCategory = "general" | "model" | "output" | "appearance" | "data" | "help";
type Repair = "engine" | "microphone" | ShortcutAction;

const shortcutNames: Record<ShortcutAction, string> = {
  transcription: "dictar",
  literal: "dictar literalmente",
  cancel: "cancelar el dictado",
  reprocess: "reprocesar el audio",
  learn_selected: "aprender una palabra",
};

const DEFAULT_SETTINGS: AppSettings = {
  tutorial_version: 0,
  theme: "system",
  appearance_style: "default",
  appearance_color: "#16843b",
  appearance_color_end: "#35bd58",
  learn_corrections: false,
  language: "es",
  transcription_engine: "whisper",
  preferred_device_id: "default",
  auto_insert: true,
  auto_save: true,
  private_mode: false,
  append_trailing_space: true,
  transcription_to_clipboard: false,
  send_enter_after_paste: false,
  text_correction: true,
  format_numbers: true,
  math_symbols: true,
  push_to_talk: false,
  limit_warning: false,
  overlay_position: "center",
  overlay_opacity: 100,
  start_hidden: false,
  launch_at_startup: false,
  history_limit: 20,
};

function errorText(error: unknown): string { return error instanceof Error ? error.message : String(error); }

function RecordingMeter({ startedAt, maxSeconds }: { startedAt: number; maxSeconds: number }) {
  const [elapsed, setElapsed] = useState(0);
  const [meter, setMeter] = useState(0);
  useEffect(() => {
    const timer = window.setInterval(() => setElapsed(Math.floor((Date.now() - startedAt) / 1000)), 1000);
    return () => window.clearInterval(timer);
  }, [startedAt]);
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    void listenMicLevel(({rms}) => {
      if (active) setMeter(Math.min(100, Math.round(Math.sqrt(rms) * 100)));
    }).then(fn => { if (active) unlisten = fn; else fn(); }).catch(() => undefined);
    return () => { active = false; unlisten?.(); };
  }, []);
  return <div className="vt-recording-detail">
    <span>{elapsed} de {maxSeconds} s</span>
    <div className="vt-recording-meter" role="meter" aria-label="Nivel del micrófono" aria-valuemin={0} aria-valuemax={100} aria-valuenow={meter}><span style={{width:`${meter}%`}}/></div>
  </div>;
}

export default function App() {
  const [view, setView] = useState<View>("home");
  const [showTutorial, setShowTutorial] = useState(false);
  const [settingsReady, setSettingsReady] = useState(false);
  const [devices, setDevices] = useState<AudioDevice[]>([]);
  const [devicesReady, setDevicesReady] = useState(false);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [model, setModel] = useState<ModelStatus | null>(null);
  const [shortcuts, setShortcuts] = useState<ShortcutBindings | null>(null);
  const [settingsError, setSettingsError] = useState("");
  const [dictationState, setDictationState] = useState<DictationState>("idle");
  const [dictationStartedAt, setDictationStartedAt] = useState<number | null>(null);
  const [dictationMaxSeconds, setDictationMaxSeconds] = useState(120);
  const [dictationResult, setDictationResult] = useState<DictationResult | null>(null);
  const [recovery, setRecovery] = useState(false);
  const [dictationError, setDictationError] = useState("");
  const [dictationRepair, setDictationRepair] = useState<Repair | null>(null);
  const [historyRevision, setHistoryRevision] = useState(0);
  const [copyStatus, setCopyStatus] = useState("");
  const [viewBeforeSettings, setViewBeforeSettings] = useState<View>("home");
  const [settingsCategory, setSettingsCategory] = useState<SettingsCategory>("general");
  const [settingsRepair, setSettingsRepair] = useState<Repair | null>(null);
  const settingsButton = useRef<HTMLButtonElement>(null);
  const recoveryHeading = useRef<HTMLHeadingElement>(null);
  const returnFocus = useRef<HTMLElement | null>(null);
  const restoreFocus = useRef(false);
  const focusRecovery = useRef(false);
  const settingsScroll = useRef<Partial<Record<SettingsCategory, number>>>({});
  const settingsReturnControl = useRef<string | null>(null);
  const resizeRevision = useRef(0);
  const resizeQueue = useRef<Promise<void>>(Promise.resolve());
  const compactPosition = useRef<PhysicalPosition | null>(null);
  const wasExpanded = useRef(false);
  const dictationStateRef = useRef<DictationState>("idle");
  const literalRef = useRef(false);
  const stopOnReadyRef = useRef(false);
  const cancelOnReadyRef = useRef(false);

  const modelsReady = isEngineReady(settings.transcription_engine, model);
  const shortcut = shortcuts?.transcription ?? null;
  const unavailableShortcut = shortcuts && (Object.keys(shortcutNames) as ShortcutAction[]).find(action => shortcuts[action]?.registered === false);
  const expanded = view === "settings" || view === "help" || view === "about";

  function updateDictationState(value: DictationState) {
    dictationStateRef.current = value;
    setDictationState(value);
  }

  function reportDictationError(message: string, repair: Repair | null = null) {
    setDictationError(message);
    setDictationRepair(repair);
  }

  useEffect(() => {
    if (restoreFocus.current && !expanded) {
      restoreFocus.current = false;
      const target = returnFocus.current;
      (target?.isConnected ? target : settingsButton.current)?.focus({preventScroll:true});
    }
    if (focusRecovery.current && view === "home" && recoveryHeading.current) {
      focusRecovery.current = false;
      recoveryHeading.current.focus();
    }
  }, [expanded, view, recovery, dictationResult]);

  useEffect(() => {
    if (!inDesktop) return;
    const revision = ++resizeRevision.current;
    resizeQueue.current = resizeQueue.current.catch(() => undefined).then(async () => {
      if (revision !== resizeRevision.current) return;
      const currentWindow = getCurrentWindow();
      const origin = await currentWindow.outerPosition();
      if (expanded && !wasExpanded.current) compactPosition.current = origin;
      const desiredPosition = !expanded && wasExpanded.current && compactPosition.current ? compactPosition.current : origin;
      const width = expanded ? Math.min(960, Math.max(480, window.screen.availWidth - 40)) : 360;
      let height = expanded ? Math.min(700, Math.max(548, window.screen.availHeight - 55)) : 500;
      if (!expanded) {
        const [inner, outer, scale] = await Promise.all([
          currentWindow.innerSize(), currentWindow.outerSize(), currentWindow.scaleFactor(),
        ]);
        if (revision !== resizeRevision.current) return;
        // setSize uses the inner size; account for the native title bar and borders.
        height = Math.round(540 - (outer.height - inner.height) / scale);
      }
      await currentWindow.setSize(new LogicalSize(width, height));
      if (revision !== resizeRevision.current) return;
      const [outer, monitors] = await Promise.all([currentWindow.outerSize(), availableMonitors()]);
      const monitor = monitors.find(({ workArea }) =>
        desiredPosition.x >= workArea.position.x && desiredPosition.y >= workArea.position.y &&
        desiredPosition.x < workArea.position.x + workArea.size.width &&
        desiredPosition.y < workArea.position.y + workArea.size.height
      ) ?? monitors[0];
      if (monitor) {
        const { position, size } = monitor.workArea;
        const x = Math.max(position.x, Math.min(desiredPosition.x, position.x + size.width - outer.width));
        const y = Math.max(position.y, Math.min(desiredPosition.y, position.y + size.height - outer.height));
        if (x !== origin.x || y !== origin.y) await currentWindow.setPosition(new PhysicalPosition(x, y));
      }
      if (!expanded) compactPosition.current = null;
      wasExpanded.current = expanded;
    }).catch((reason: unknown) => setSettingsError(`No se pudo ajustar la ventana: ${errorText(reason)}`));
  }, [expanded]);

  async function refreshDevices() {
    setDevices(await listInputDevices());
    setDevicesReady(true);
  }

  useEffect(() => {
    if (!inDesktop) return;
    void getSettings().then((stored) => {
      setSettings({ ...stored, preferred_device_id: stored.preferred_device_id || "default" });
      setSettingsReady(true);
      if (stored.tutorial_version < 1) setShowTutorial(true);
    }).catch((reason: unknown) => setSettingsError(`No se pudo preparar la configuración: ${errorText(reason)}`));
    void refreshDevices().catch((reason: unknown) => reportDictationError(`No se pudieron consultar los micrófonos: ${errorText(reason)}`, "microphone"));
    void getModelStatus().then(setModel).catch((reason: unknown) => reportDictationError(`No se pudo comprobar el motor local: ${errorText(reason)}`, "engine"));
    void getShortcutsStatus().then(setShortcuts).catch((reason: unknown) => setDictationError(`No se pudieron verificar los atajos: ${errorText(reason)}`));
  }, []);

  useEffect(() => {
    if (!inDesktop) return;
    const refresh = () => void refreshDevices().catch(() => undefined);
    window.addEventListener("focus", refresh);
    navigator.mediaDevices?.addEventListener("devicechange", refresh);
    return () => {
      window.removeEventListener("focus", refresh);
      navigator.mediaDevices?.removeEventListener("devicechange", refresh);
    };
  }, []);

  useEffect(() => {
    if (!inDesktop) return;
    let active = true;
    let cleanup: (() => void) | undefined;
    void listen<string>("ui://navigate", (event) => {
      if (!active) return;
      const destination = event.payload;
      if (destination === "tutorial") { setView("home"); setShowTutorial(true); }
      else if (destination === "last") { setView("home"); void recoverLastResult(); }
      else if (["home", "dictionary", "settings", "help"].includes(destination)) {
        setView(destination as View);
      }
    }).then((unlisten) => { if (active) cleanup = unlisten; else unlisten(); });
    return () => { active = false; cleanup?.(); };
  }, []);

  useEffect(() => {
    if (!inDesktop) return;
    if (!inDesktop) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void listenDictationError((message) => {
      if (!active) return;
      reportDictationError(message, "microphone");
      if(dictationStateRef.current==='recording') {
        updateDictationState("transcribing");
        void cancelDictation(true).catch(()=>{}).finally(()=>{
          if (active) { updateDictationState("idle"); setDictationStartedAt(null); }
        });
      }
    }).then((fn) => { if (active) unlisten = fn; else fn(); });
    return () => { active = false; unlisten?.(); };
  }, []);

  useEffect(() => {
    if (dictationState !== "recording" || dictationStartedAt === null) return;
    const timeout = window.setTimeout(() => void finishAtLimit(), Math.max(0, dictationStartedAt + dictationMaxSeconds * 1000 - Date.now()));
    return () => window.clearTimeout(timeout);
  }, [dictationState, dictationStartedAt, dictationMaxSeconds]);

  const finishAtLimit = useEffectEvent(() => { void finishDictation(); });

  const capturingShortcut = () => document.hasFocus() && Boolean(document.activeElement?.closest("[data-shortcut-capture]"));

  const handleShortcutToggle = useEffectEvent(() => {
    if (dictationStateRef.current === "idle" && !capturingShortcut()) void beginDictation(true);
    else if (dictationStateRef.current === "recording") void finishDictation();
  });

  const handleShortcutState = useEffectEvent((state: "pressed" | "released", literal = false) => {
    const current = dictationStateRef.current;
    if (state === "pressed" && current === "idle" && !capturingShortcut()) {
      void beginDictation(true, literal);
      return;
    }
    if (literalRef.current !== literal) return;
    const stopping = settings.push_to_talk ? state === "released" : state === "pressed";
    if (stopping && current === "starting") stopOnReadyRef.current = true;
    if (stopping && current === "recording") void finishDictation();
  });

  const handleShortcutCancel = useEffectEvent(() => {
    if (dictationStateRef.current === "recording") void abortDictation();
    else if (dictationStateRef.current === "transcribing") void invoke("transcription_cancel");
    else if (dictationStateRef.current === "starting") cancelOnReadyRef.current = true;
  });

  const handleShortcutReprocess = useEffectEvent(() => {
    if (dictationStateRef.current === "idle" && !capturingShortcut()) void reprocessLast().catch(() => undefined);
  });

  useEffect(() => {
    if (!inDesktop) return;
    let active = true;
    const unsubscribers: Array<() => void> = [];
    let shortcutDown = false;
    let literalDown = false;
    void listen<"pressed" | "released">("shortcut://literal", ({payload}) => {
      if (!active || (payload === "pressed" && literalDown)) return;
      literalDown = payload === "pressed";
      handleShortcutState(payload, true);
    }).then(fn => { if (active) unsubscribers.push(fn); else fn(); });
    void listen("shortcut://cancel", () => { if (active) handleShortcutCancel(); }).then(fn => { if (active) unsubscribers.push(fn); else fn(); });
    void listen("shortcut://reprocess", () => { if (active) handleShortcutReprocess(); }).then(fn => { if (active) unsubscribers.push(fn); else fn(); });
    void listenShortcutToggle(() => { if (active) handleShortcutToggle(); }).then(fn => { if (active) unsubscribers.push(fn); else fn(); });
    void listenShortcutState((state) => {
      if (!active) return;
      if (state === "pressed" && shortcutDown) return;
      shortcutDown = state === "pressed";
      handleShortcutState(state);
    }).then(fn => { if (active) unsubscribers.push(fn); else fn(); }).catch((reason: unknown) => setDictationError(`No se pudo escuchar el atajo: ${errorText(reason)}`));
    return () => { active = false; unsubscribers.forEach((unlisten) => unlisten()); };
  }, []);

  async function patchAppSettings(patch: Partial<AppSettings>) {
    setSettingsError("");
    try {
      await patchSettings(patch);
      setSettings((current) => ({ ...current, ...patch }));
      if (patch.private_mode === true) await forgetLastAudio();
      if (patch.history_limit !== undefined) setHistoryRevision((current) => current + 1);
    } catch (reason) {
      const message = errorText(reason);
      setSettingsError(message);
      throw reason;
    }
  }

  async function finishTutorial() {
    setShowTutorial(false);
    setView("home");
    if (settings.tutorial_version < 1) {
      try { await patchAppSettings({ tutorial_version: 1 }); }
      catch { setSettingsError("No se pudo guardar que completaste el tutorial; volverá a aparecer al iniciar."); }
    }
  }

  async function changeShortcut(action: ShortcutAction, next: string) {
    setSettingsError("");
    try {
      setShortcuts(await updateShortcutAction(action, next));
      if (dictationRepair === action) reportDictationError("");
    }
    catch (reason) { setSettingsError(errorText(reason)); throw reason; }
  }

  async function copyCompletedTranscription(completed: DictationResult): Promise<string | null> {
    if (!settings.transcription_to_clipboard) return null;
    try {
      await writeClipboardText(completed.transcript.text);
      return "Transcripción copiada al portapapeles.";
    } catch (reason) {
      return `No se pudo copiar al portapapeles: ${errorText(reason)}`;
    }
  }

  async function beginDictation(fromShortcut = false, literal = false) {
    if (!inDesktop) { reportDictationError("Abre la aplicación de escritorio para dictar."); return; }
    if (dictationStateRef.current !== "idle") return;
    if (!settingsReady || !model) { reportDictationError("Vozbit está comprobando la configuración."); return; }
    if (!modelsReady) { reportDictationError("El motor local necesita revisión.", "engine"); return; }
    if (devicesReady && !devices.length) { reportDictationError("Conecta un micrófono o revisa los permisos de Windows.", "microphone"); return; }
    stopOnReadyRef.current = false;
    cancelOnReadyRef.current = false;
    literalRef.current = literal;
    updateDictationState("starting");
    reportDictationError("");
    try {
      const session = await startDictation(settings.preferred_device_id, fromShortcut, settings.language, literal);
      setDictationMaxSeconds(session.max_seconds);
      setDictationStartedAt(Date.now());
      updateDictationState("recording");
      if (cancelOnReadyRef.current) { cancelOnReadyRef.current = false; void abortDictation(); return; }
      if (stopOnReadyRef.current) {
        stopOnReadyRef.current = false;
        void finishDictation();
      }
    } catch (reason) {
      const message = errorText(reason);
      reportDictationError(message, /micrófono|captura|permiso/i.test(message) ? "microphone" : null);
      updateDictationState("idle");
    }
  }

  async function acceptResult(completed: DictationResult) {
    setDictationResult(completed);
    setRecovery(!completed.delivery.verified);
    const messages: string[] = [];
    if (completed.delivery.code === "AUTO_ENTER_SKIPPED") {
      messages.push("Texto insertado. Pulsa Enter para enviarlo.");
    } else if (completed.delivery.verified && completed.delivery.reason) {
      messages.push(completed.delivery.reason);
    }
    if (settings.auto_save && !settings.private_mode) {
      try {
        await saveHistory(completed);
        setHistoryRevision(current => current + 1);
      } catch (reason) {
        setRecovery(true);
        messages.push(`No se pudo guardar en el historial: ${errorText(reason)}`);
      }
    }
    if (completed.dictionary_warning) messages.push("Revisa el texto. No se pudo aplicar el diccionario.");
    const clipboardMessage = await copyCompletedTranscription(completed);
    if (clipboardMessage && (!messages.length || clipboardMessage.startsWith("No se pudo"))) messages.push(clipboardMessage);
    setCopyStatus(messages.join(" "));
  }

  async function finishDictation() {
    if (dictationStateRef.current !== "recording") return;
    updateDictationState("transcribing");
    reportDictationError("");
    try {
      await acceptResult(await stopDictation(settings.language));
    } catch (reason) {
      const message = errorText(reason);
      if (message === "Dictado cancelado" || message === "Transcripción cancelada") setCopyStatus("Dictado cancelado.");
      else reportDictationError(message);
    } finally {
      setDictationStartedAt(null);
      updateDictationState("idle");
    }
  }

  async function abortDictation() {
    if (dictationStateRef.current !== "recording") return;
    updateDictationState("transcribing");
    try { await cancelDictation(); setCopyStatus("Grabación cancelada."); }
    catch (reason) { reportDictationError(errorText(reason)); }
    finally { setDictationStartedAt(null); updateDictationState("idle"); }
  }

  async function reprocessLast() {
    if (dictationStateRef.current !== "idle" || !modelsReady) return;
    updateDictationState("transcribing");
    reportDictationError("");
    try {
      await acceptResult(await reprocessDictation(settings.language));
    } catch (reason) {
      reportDictationError(errorText(reason));
      throw reason;
    } finally {
      updateDictationState("idle");
    }
  }

  async function copyResult() {
    if (!dictationResult) return;
    try { await writeClipboardText(dictationResult.transcript.text); setCopyStatus("Texto copiado."); }
    catch (reason) { setCopyStatus(`No se pudo copiar: ${errorText(reason)}`); }
  }

  async function recoverLastResult() {
    reportDictationError("");
    try {
      const last = await getLastDictation();
      if (!last) { setDictationError("No hay un dictado recuperable en esta sesión."); return; }
      focusRecovery.current = true;
      setDictationResult(last);
      setRecovery(true);
      setCopyStatus("");
    } catch (reason) { reportDictationError(`No se pudo recuperar el último texto: ${errorText(reason)}`); }
  }

  const canDictate = settingsReady && modelsReady && Boolean(shortcut?.registered) && devicesReady && devices.length > 0;
  const statusText = dictationState === "recording" ? "Grabando" : dictationState === "transcribing" ? "Procesando el dictado" : dictationState === "starting" ? "Preparando el micrófono" : !settingsReady || !model || !shortcuts || !devicesReady ? "Comprobando Vozbit" : !modelsReady ? "Revisa el motor local" : !devices.length ? "Conecta un micrófono" : !shortcut?.registered ? "Configura el atajo de dictado" : "Listo para dictar";
  const recoveryTitle = dictationResult?.delivery.verified ? "Texto insertado" : dictationResult?.delivery.sent ? "Revisa el campo antes de pegar otra vez" : "Texto listo para copiar";

  function openSettings(category: SettingsCategory = "general", repair: Repair | null = null) {
    if (!expanded) {
      setViewBeforeSettings(view);
      returnFocus.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    }
    settingsReturnControl.current = null;
    setSettingsRepair(repair);
    setSettingsCategory(category);
    setView("settings");
  }

  function leaveExpanded() {
    if (view === "settings") { restoreFocus.current = true; setView(viewBeforeSettings); }
    else setView("settings");
  }

  return <>
    <div className={`vt-app vt-simple ${expanded ? "vt-app-expanded" : "vt-app-compact"}`} data-theme={settings.theme} data-appearance={settings.appearance_style} style={appearanceStyle(settings)}>
      <header className="vt-topbar">
        <VoiceTextLogo />
        <div className="vt-header-actions">
          {settings.private_mode && <button className="vt-quiet-button" type="button" onClick={() => openSettings("data")} aria-label="Modo privado activo, abrir Ajustes">Privado</button>}
          {recovery && view !== "home" && <button className="vt-top-icon" type="button" title="Copiar texto disponible" aria-label="Copiar texto disponible" onClick={() => void copyResult()}><Icon name="copy" size={17}/></button>}
          {expanded ? <button className="vt-top-action" type="button" onClick={leaveExpanded} aria-label="Volver"><Icon name="arrow-left" size={17}/><span>Volver</span></button> : <button ref={settingsButton} className="vt-top-icon" type="button" onClick={() => openSettings()} aria-label="Abrir Ajustes" title="Ajustes"><Icon name="settings" size={19}/></button>}
        </div>
      </header>

      {expanded ? <main className="vt-expanded-main">
        {view === "settings" ? <SettingsPanel
          initialCategory={settingsCategory} repair={settingsRepair} devices={devices} settings={settings}
          model={model} shortcuts={shortcuts} lastResult={dictationResult} error={settingsError}
          scrollMemory={settingsScroll.current} returnControl={settingsReturnControl.current}
          onPatch={patchAppSettings} onShortcutChange={changeShortcut}
          onTestMicrophone={() => testInputDevice(devices.some(device => device.id === settings.preferred_device_id) ? settings.preferred_device_id : "default", false)}
          onRefreshModel={async () => {
            const next = await getModelStatus();
            setModel(next);
            setSettingsError("");
            const ready = settings.transcription_engine === "parakeet_ultra"
              ? next.parakeet_available && next.parakeet_sha256_ok && next.parakeet_engine_available && next.parakeet_vad_sha256_ok
              : next.available && next.sha256_ok && next.engine_available && next.vad_sha256_ok;
            if (!ready) throw new Error("El motor elegido todavía necesita sus archivos o su detector de voz.");
            reportDictationError("");
          }}
          onRefreshDevices={refreshDevices} onReprocess={reprocessLast}
          onCategoryChange={(category) => { setSettingsCategory(category); setSettingsRepair(null); }}
          onHistory={() => { settingsReturnControl.current = "history"; setView("history"); }}
          onHelp={() => { settingsReturnControl.current = "help"; setView("help"); }}
          onAbout={() => { settingsReturnControl.current = "about"; setView("about"); }}/>
        : view === "help" ? <div className="vt-expanded-page"><Help shortcuts={shortcuts} onRepeatTutorial={() => { setView("home"); setShowTutorial(true); }}/></div>
        : <div className="vt-expanded-page"><InfoPage title="Acerca de Vozbit" text="Aplicación independiente de dictado para Windows. Usa motores locales de voz; no requiere cuenta ni suscripción."/></div>}
      </main> : <>
        <main className="vt-compact-main">
          {view === "dictionary" ? <DictionaryPanel onBack={() => setView("home")} learning={settings.learn_corrections} privateMode={settings.private_mode} onLearningSettings={() => openSettings(settings.private_mode ? "data" : "output")} /> : view === "history" ? <><button className="vt-back" onClick={() => { setSettingsCategory("data"); setView("settings"); }}><Icon name="arrow-left" size={14}/>Aplicación y datos</button><header className="vt-screen-header"><h1>Textos guardados</h1></header><HistoryPanel revision={historyRevision}/></> : <>
            {!inDesktop && <div className="notice">Abre la aplicación de escritorio para usar el micrófono y el motor local.</div>}
            <section className={`surface vt-status-card ${dictationState}`}>
              <h1 className="vt-ready-title vt-status-heading" aria-live="polite"><span aria-hidden="true" className={`vt-status-dot ${dictationState === "idle" && !canDictate ? "warning" : dictationState}`}/>{literalRef.current && dictationState === "recording" ? "Dictado literal" : statusText}</h1>
              {canDictate && dictationState === "idle" && <p>{settings.auto_insert ? "Coloca el cursor donde quieres escribir y usa tu atajo." : "Dicta y copia el texto desde esta ventana."}</p>}
              <div className="vt-shortcut"><strong>{settings.push_to_talk ? "Mantén y suelta" : "Pulsa, habla y pulsa"}</strong><kbd>{shortcut?.shortcut ?? "Preparando…"}</kbd></div>
              {dictationState === "recording" && dictationStartedAt !== null && <RecordingMeter startedAt={dictationStartedAt} maxSeconds={dictationMaxSeconds}/>}
            </section>
            {settingsError && <div className="error vt-action-alert" role="alert"><span>{settingsError}</span><button type="button" onClick={() => openSettings()}>Abrir Ajustes</button></div>}
            {unavailableShortcut && <div className="error vt-action-alert" role="alert"><span>El atajo para {shortcutNames[unavailableShortcut]} no está disponible.</span><button type="button" onClick={() => openSettings(unavailableShortcut === "learn_selected" ? "output" : unavailableShortcut === "reprocess" ? "data" : "general", unavailableShortcut)}>Cambiar atajo</button></div>}
            {dictationError && <div className="error vt-action-alert" role="alert"><span>{dictationError}</span>{dictationRepair && <button type="button" onClick={() => openSettings("general", dictationRepair)}>{dictationRepair === "engine" ? "Revisar motor" : "Probar micrófono"}</button>}</div>}
            {!dictationError && model && !modelsReady && <button className="soft-button vt-inline-action" type="button" onClick={() => openSettings("general", "engine")}>Revisar motor</button>}
            {!dictationError && devicesReady && !devices.length && <button className="soft-button vt-inline-action" type="button" onClick={() => openSettings("general", "microphone")}>Revisar micrófono</button>}
            {dictationResult && recovery && <section className="surface vt-recovery-card" aria-labelledby="vt-recovery-title">
              <h2 ref={recoveryHeading} id="vt-recovery-title" tabIndex={-1}>{recoveryTitle}</h2>
              {dictationResult.delivery.reason && <p>{dictationResult.delivery.reason}</p>}
              <p className="vt-recovery-text">{dictationResult.transcript.text}</p>
              <button className="vt-copy-button" type="button" onClick={() => void copyResult()}><Icon name="copy" size={15}/>Copiar texto</button>
            </section>}
            <div className="surface vt-source-card" role="group" aria-label="Entrada y motor de voz">
              <div className="vt-source-field">
                <span className="vt-mic-caption">Micrófono</span>
                <MicrophonePicker label="Micrófono desde Inicio" devices={devices} value={settings.preferred_device_id} disabled={!inDesktop || !settingsReady || dictationState !== "idle"} onChange={value => patchAppSettings({preferred_device_id:value})}/>
              </div>
              <div className="vt-source-field">
                <span className="vt-mic-caption">Motor de voz</span>
                <EnginePicker model={model} value={settings.transcription_engine} disabled={!inDesktop || !settingsReady || dictationState !== "idle"} onChange={engine => patchAppSettings({transcription_engine:engine})}/>
              </div>
            </div>
            <button className="vt-dictionary-link" type="button" onClick={() => setView("dictionary")}><Icon name="book" size={17}/><span>Diccionario</span><Icon name="arrow-right" size={16}/></button>
            {showTutorial && <section className="surface vt-first-guide" aria-labelledby="vt-first-guide-title">
              <h2 id="vt-first-guide-title">Tu primer dictado</h2>
              <p>Pulsa «Probar dictado», di «Hola signo coma equipo» y termina la prueba. Aquí verás «Hola, equipo».</p>
              <div>
                <button type="button" className="soft-button" disabled={dictationState !== "idle" && dictationState !== "recording"} onClick={() => dictationState === "recording" ? void finishDictation() : void beginDictation()}>{dictationState === "recording" ? "Terminar prueba" : "Probar dictado"}</button>
                <button type="button" className="vt-quiet-button" onClick={() => void finishTutorial()}>Cerrar guía</button>
              </div>
            </section>}
          </>}
        </main>
      </>}
      <div className={view === "home" ? "vt-session-feedback" : "vt-sr-only"} role="status">
        {copyStatus || (dictationResult?.delivery.verified && !recovery && dictationState === "idle" ? "Texto insertado." : "")}
      </div>
    </div>
  </>;
}

function InfoPage({ title, text }: { title: string; text: string }) {
  return <><header className="page-header"><h1>{title}</h1><p>{text}</p><div className="page-rule"><span /></div></header><section className="surface info-surface"><ul><li>Transcripción local con Parakeet Ultra o Whisper base.</li><li>Detección de voz con Silero VAD.</li><li>Historial y diccionario almacenados en tu equipo.</li><li>Audio temporal eliminado al salir.</li></ul><p>Versión {appVersion}</p></section></>;
}
