import { useEffect, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { createDataBackup, exportDiagnostics, runDiagnostics } from "./api";
import { Icon, VoiceTextMark, type IconName } from "./Icons";
import type { AppSettings, AudioDevice, AudioTestResult, DiagnosticReport, DictationResult, ModelStatus, ShortcutAction, ShortcutBindings } from "./types";
import "./settings.css";
import { MicrophonePicker } from "./MicrophonePicker";

type Category = "general" | "model" | "output" | "appearance" | "data" | "help";

interface Props {
  initialCategory?: Category;
  devices: AudioDevice[];
  settings: AppSettings;
  model: ModelStatus | null;
  shortcuts: ShortcutBindings | null;
  lastResult: DictationResult | null;
  error: string;
  onPatch: (patch: Partial<AppSettings>) => Promise<void>;
  onShortcutChange: (action: ShortcutAction, shortcut: string) => Promise<void>;
  onTestMicrophone: () => Promise<AudioTestResult>;
  onRefreshModel: () => Promise<void>;
  onRefreshDevices: () => Promise<void>;
  onReprocess: () => Promise<void>;
  onHelp: () => void;
  onAbout: () => void;
  onRepeatTutorial: () => void;
  onHistory: () => void;
}

function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return <div className="setting-row"><div><strong>{title}</strong>{hint && <small>{hint}</small>}</div>{children}</div>;
}

const categories: { id: Category; label: string; icon: IconName }[] = [
  { id: "general", label: "Dictado", icon: "mic" },
  { id: "output", label: "Texto y diccionario", icon: "book" },
  { id: "appearance", label: "Apariencia", icon: "star" },
  { id: "data", label: "Aplicación y datos", icon: "settings" },
];

const shortcutDefaults: Record<ShortcutAction, string> = {
  transcription: "Ctrl+Shift+Space",
  cancel: "Ctrl+Alt+Escape",
  reprocess: "Ctrl+Alt+Space",
  learn_selected: "Ctrl+Alt+L",
};

export function SettingsPanel(p: Props) {
  const [category, setCategory] = useState<Category>(p.initialCategory === "model" ? "general" : p.initialCategory === "help" ? "data" : p.initialCategory ?? "general");
  const [shortcutCandidates, setShortcutCandidates] = useState<Record<ShortcutAction, string>>({
    transcription: p.shortcuts?.transcription.shortcut ?? shortcutDefaults.transcription,
    cancel: p.shortcuts?.cancel.shortcut ?? shortcutDefaults.cancel,
    reprocess: p.shortcuts?.reprocess.shortcut ?? shortcutDefaults.reprocess,
    learn_selected: p.shortcuts?.learn_selected.shortcut ?? shortcutDefaults.learn_selected,
  });
  const [message, setMessage] = useState("");
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [hasAudio, setHasAudio] = useState(false);
  const [opacityDraft, setOpacityDraft] = useState(p.settings.overlay_opacity);
  const [colorDraft, setColorDraft] = useState(p.settings.appearance_color);
  const [colorEndDraft, setColorEndDraft] = useState(p.settings.appearance_color_end);
  const [diagnostics, setDiagnostics] = useState<DiagnosticReport | null>(null);
  const [diagnosticsOpen, setDiagnosticsOpen] = useState(false);
  const busyRef = useRef(false);
  const contentRef = useRef<HTMLDivElement>(null);
  const whisperReady = Boolean(p.model?.available && p.model.sha256_ok && p.model.engine_available && p.model.vad_sha256_ok);
  const parakeetReady = Boolean(p.model?.parakeet_available && p.model.parakeet_sha256_ok && p.model.parakeet_engine_available && p.model.parakeet_vad_sha256_ok);

  useEffect(() => { void invoke<boolean>("dictation_status").then(setHasAudio).catch(() => undefined); }, []);
  useEffect(() => {
    if (!p.shortcuts) return;
    setShortcutCandidates({
      transcription: p.shortcuts.transcription.shortcut,
      cancel: p.shortcuts.cancel.shortcut,
      reprocess: p.shortcuts.reprocess.shortcut,
      learn_selected: p.shortcuts.learn_selected.shortcut,
    });
  }, [p.shortcuts]);
  useEffect(() => { if (p.initialCategory) setCategory(p.initialCategory === "model" ? "general" : p.initialCategory === "help" ? "data" : p.initialCategory); }, [p.initialCategory]);
  useEffect(() => { setColorDraft(p.settings.appearance_color); setColorEndDraft(p.settings.appearance_color_end); }, [p.settings.appearance_color, p.settings.appearance_color_end]);
  useEffect(() => setOpacityDraft(p.settings.overlay_opacity), [p.settings.overlay_opacity]);
  useEffect(() => {
    const selectTourCategory = (event: Event) => {
      const next = (event as CustomEvent<Category>).detail;
      if (categories.some(item => item.id === next)) setCategory(next);
    };
    window.addEventListener("voicetext:settings-category", selectTourCategory);
    return () => window.removeEventListener("voicetext:settings-category", selectTourCategory);
  }, []);
  useEffect(() => { if (contentRef.current) contentRef.current.scrollTop = 0; }, [category]);

  async function action(task: () => Promise<unknown>, success = "Guardado") {
    if (busyRef.current) return;
    busyRef.current = true;
    setBusy(true);
    setFailed(false);
    setMessage("Procesando…");
    try {
      const result = await task();
      setMessage(typeof result === "string" ? result : success);
    } catch (error) {
      setFailed(true);
      setMessage(String(error));
    } finally {
      busyRef.current = false;
      setBusy(false);
    }
  }

  const patch = (value: Partial<AppSettings>) => void action(() => p.onPatch(value));
  const toggle = (key: keyof AppSettings, label: string) => <button type="button" role="switch" className="switch" aria-label={label} aria-checked={Boolean(p.settings[key])} disabled={busy} onClick={() => patch({ [key]: !p.settings[key] })}><span /></button>;
  const selectCategory = (next: Category) => { setCategory(next); setMessage(""); setFailed(false); };

  const shortcutEditor = (action: ShortcutAction, label: string) => {
    const status = p.shortcuts?.[action];
    const candidate = shortcutCandidates[action];
    return <div className="setting-control shortcut-editor" data-tour={action === "transcription" ? "shortcut" : undefined}>
      <input
        aria-label={label}
        aria-invalid={status?.error ? "true" : undefined}
        value={candidate}
        disabled={busy}
        readOnly
        onKeyDown={event => {
          if (event.key === "Tab") return;
          event.preventDefault();
          if (["Control", "Alt", "Shift", "Meta"].includes(event.key)) {
            if (action === "transcription" && event.ctrlKey && event.shiftKey && !event.altKey && !event.metaKey) {
              setShortcutCandidates(current => ({ ...current, [action]: "Ctrl+Shift" }));
            }
            return;
          }
          const key = event.key === " " ? "Space" : event.key === "Esc" ? "Escape" : event.key.length === 1 ? event.key.toUpperCase() : event.key;
          const next = [event.ctrlKey ? "Ctrl" : "", event.altKey ? "Alt" : "", event.shiftKey ? "Shift" : "", event.metaKey ? "Meta" : "", key].filter(Boolean).join("+");
          setShortcutCandidates(current => ({ ...current, [action]: next }));
        }}
      />
      <button type="button" disabled={busy || candidate === status?.shortcut} onClick={() => void actionTask(action, candidate)}>Guardar</button>
      <button type="button" disabled={busy} title={`Restaurar ${shortcutDefaults[action]}`} aria-label={`Restaurar ${label}`} onClick={() => { const next = shortcutDefaults[action]; setShortcutCandidates(current => ({ ...current, [action]: next })); void actionTask(action, next); }}><Icon name="rotate-ccw" size={15}/></button>
    </div>;
  };

  const actionTask = async (shortcutAction: ShortcutAction, shortcut: string) => {
    await action(() => p.onShortcutChange(shortcutAction, shortcut), "Atajo guardado");
  };

  async function diagnose() {
    await action(async () => {
      const report = await runDiagnostics();
      setDiagnostics(report);
      const failures = report.checks.filter(item => item.status === "error").length;
      const warnings = report.checks.filter(item => item.status === "warning").length;
      if (failures > 0) return `Diagnóstico completado con ${failures} problema${failures === 1 ? "" : "s"}.`;
      return warnings > 0 ? `Diagnóstico completado con ${warnings} aviso${warnings === 1 ? "" : "s"}.` : "Diagnóstico completado: recursos locales disponibles.";
    });
  }

  return <div className="vt-settings-layout">
    <aside className="vt-settings-sidebar" aria-label="Categorías de configuración">
      <p>CONFIGURACIÓN</p>
      <nav>{categories.map(item => <button key={item.id} type="button" className={category === item.id ? "active" : ""} aria-current={category === item.id ? "page" : undefined} onClick={() => selectCategory(item.id)}><Icon name={item.icon} size={17}/><span>{item.label}</span></button>)}</nav>
      <div className="vt-settings-tail">Sin cuenta · datos en este equipo.</div>
    </aside>

    <div className="vt-settings-content" ref={contentRef}>
      {(message || p.error) && <div className={`settings-feedback ${failed || p.error ? "is-error" : ""}`} role={failed || p.error ? "alert" : "status"}>{p.error || message}</div>}

      <section className="vt-settings-page" hidden={category !== "general"}>
        <h1>Dictado</h1><p className="vt-settings-lead">Tu atajo. Tu manera de hablar.</p>
        <h2 className="vt-settings-group-label">CONTROL DEL DICTADO</h2><div className="surface settings-card">
          <Row title="Atajo de transcripción" hint="Haz clic en el campo y pulsa una combinación. Si Ctrl + Shift interfiere con tu editor, elige otra.">{shortcutEditor("transcription", "Atajo de transcripción")}</Row>
          <Row title="Cancelar dictado" hint="Detiene la grabación o el procesamiento sin entregar texto.">{shortcutEditor("cancel", "Atajo para cancelar dictado")}</Row>
          <Row title="Modo de grabación"><select disabled={busy} aria-label="Modo de grabación" value={p.settings.push_to_talk ? "hold" : "toggle"} onChange={event => patch({ push_to_talk: event.target.value === "hold" })}><option value="toggle">Pulsar para iniciar / detener</option><option value="hold">Mantener y soltar</option></select></Row>
        </div>
        <h2 className="vt-settings-group-label">MICRÓFONO E IDIOMA</h2><div className="surface settings-card">
          <Row title="Micrófono" hint="Automático sigue el dispositivo predeterminado de Windows."><div className="setting-control"><MicrophonePicker label="Micrófono en Ajustes" devices={p.devices} value={p.settings.preferred_device_id} disabled={busy} onChange={value => p.onPatch({preferred_device_id:value})}/><button type="button" disabled={busy} aria-label="Actualizar micrófonos" onClick={() => void action(p.onRefreshDevices, "Micrófonos actualizados")}><Icon name="rotate-ccw" size={15}/></button></div></Row>
          <Row title="Idioma"><select disabled={busy} aria-label="Idioma" value={p.settings.language} onChange={event => patch({ language: event.target.value as AppSettings["language"] })}><option value="es">Español</option><option value="en">Inglés</option><option value="auto">Automático</option></select></Row>
        </div>
      </section>

      <section className="vt-settings-page" hidden={category !== "general"}>
        <details className="vt-advanced"><summary>Más opciones de dictado</summary>
        <h2 className="vt-settings-group-label">MOTOR DE TRANSCRIPCIÓN</h2><div className="surface settings-card">
          <Row title="Motor de voz" hint="Solo puedes cambiar a un motor cuyos archivos estén listos."><select disabled={busy || !p.model} aria-label="Motor de transcripción" value={p.settings.transcription_engine} onChange={event => patch({ transcription_engine: event.target.value as AppSettings["transcription_engine"] })}><option value="parakeet_ultra" disabled={!parakeetReady && p.settings.transcription_engine !== "parakeet_ultra"}>Parakeet Ultra{!parakeetReady ? " · revisar archivos" : ""}</option><option value="whisper" disabled={!whisperReady && p.settings.transcription_engine !== "whisper"}>Whisper base{!whisperReady ? " · revisar archivos" : ""}</option></select></Row>
          <Row title="Parakeet Ultra" hint="Carga el modelo durante la grabación; procesa el audio completo al soltar."><span className={`status-badge ${parakeetReady ? "ready" : "problem"}`}>{parakeetReady ? "Disponible" : "Revisar archivos"}</span></Row>
          <Row title="Whisper base" hint="Alternativa local que procesa fragmentos mientras hablas."><span className={`status-badge ${whisperReady ? "ready" : "problem"}`}>{whisperReady ? "Disponible" : "Revisar archivos"}</span></Row>
          <Row title="Comprobar modelos" hint="Verifica integridad y disponibilidad de los motores."><button className="soft-button" type="button" disabled={busy} onClick={() => void action(p.onRefreshModel, "Modelos comprobados")}>Comprobar</button></Row>
          <Row title="Comprobar micrófono" hint="Prueba de cinco segundos sin conservar audio."><button className="soft-button" type="button" disabled={busy} onClick={() => void action(async () => { const result = await p.onTestMicrophone(); return `Pico ${Math.round(result.peak * 100)} % · ${result.dropped_chunks} fragmentos perdidos`; })}>Probar entrada</button></Row>
        </div>
        </details>
      </section>

      <section className="vt-settings-page" hidden={category !== "output"}>
        <h1>Texto y diccionario</h1><p className="vt-settings-lead">El texto llega listo. Tus palabras se quedan.</p>
        <div className="surface settings-card">
          <Row title="Aprender de mis correcciones" hint="Lee el campo del último dictado durante 30 segundos. Todo se procesa localmente.">{toggle("learn_corrections", "Aprender de mis correcciones")}</Row>
          <Row title="Transcripción a portapapeles" hint="Copia cada dictado al terminar.">{toggle("transcription_to_clipboard", "Transcripción a portapapeles")}</Row>
          <Row title="Enviar con Enter" hint="Pulsa Enter después de pegar el texto completo. En chats y búsquedas suele enviar; en documentos puede crear una línea.">{toggle("send_enter_after_paste", "Enviar con Enter")}</Row>
        </div>
        {p.settings.private_mode && <p className="vt-privacy-note">El modo privado está activo: el aprendizaje está pausado.</p>}
        <details className="vt-advanced"><summary>Más opciones de texto</summary>
        <h2 className="vt-settings-group-label">ENTREGA</h2><div className="surface settings-card">
          <Row title="Entrega del texto" hint="Conserva el campo elegido al navegar y cambia de destino cuando eliges otro campo para escribir."><select data-tour="delivery" disabled={busy} aria-label="Entrega del texto" value={p.settings.auto_insert ? "direct" : "manual"} onChange={event => patch({ auto_insert: event.target.value === "direct" })}><option value="direct">Escribir en el campo elegido</option><option value="manual">Revisar en Inicio y copiar</option></select></Row>
          <Row title="Puntuación y mayúsculas" hint="Corrige órdenes explícitas, espacios y mayúsculas; no reescribe frases.">{toggle("text_correction", "Puntuación y mayúsculas")}</Row>
          <Row title="Números en cifras">{toggle("format_numbers", "Números en cifras")}</Row>
          <Row title="Operadores matemáticos">{toggle("math_symbols", "Operadores matemáticos")}</Row>
          <Row title="Espacio al terminar">{toggle("append_trailing_space", "Espacio al terminar")}</Row>
        </div>
        <h2 className="vt-settings-group-label">DICCIONARIO</h2><div className="surface settings-card">
          <Row title="Agregar palabra seleccionada" hint="Selecciona texto en un editor compatible.">{shortcutEditor("learn_selected", "Atajo para agregar palabra seleccionada")}</Row>
        </div>
        </details>
      </section>

      <section className="vt-settings-page" hidden={category !== "appearance"}>
        <h1>Apariencia</h1><p className="vt-settings-lead">Aspecto de la interfaz y del indicador mini.</p>
        <h2 className="vt-settings-group-label">INTERFAZ</h2><div className="surface settings-card">
          <Row title="Tema de la interfaz" hint="Sistema sigue automáticamente la preferencia de Windows."><div className="vt-theme-grid" role="group" aria-label="Tema de la interfaz">{([
            ["system", "Sistema", "Sigue Windows"],
            ["light", "Claro", "Luminoso"],
            ["dark", "Oscuro", "Poca luz"],
          ] as const).map(([value, label, detail]) => <button key={value} type="button" className={`vt-theme-option is-${value}`} aria-pressed={p.settings.theme === value} disabled={busy} onClick={() => patch({ theme: value })}><span className="vt-theme-swatch" aria-hidden="true"><i/><i/></span><strong>{label}</strong><small>{detail}</small></button>)}</div></Row>
        </div>
        <h2 className="vt-settings-group-label">COLOR DE ACENTO</h2><div className="surface settings-card">
          <Row title="Estilo" hint="Personaliza la interfaz sin cambiar los colores de la pastilla."><div className="vt-segmented" role="group" aria-label="Estilo de color">{([["default", "Original"], ["solid", "Color único"], ["gradient", "Degradado"]] as const).map(([value,label]) => <button type="button" key={value} disabled={busy} aria-pressed={p.settings.appearance_style === value} onClick={() => patch({ appearance_style: value })}>{label}</button>)}</div></Row>
          {p.settings.appearance_style !== "default" && <>
            <Row title={p.settings.appearance_style === "gradient" ? "Colores del degradado" : "Tu color"}><div className="vt-color-picker"><label><span>Principal</span><input type="color" aria-label="Color principal" value={colorDraft} disabled={busy} onChange={event => setColorDraft(event.target.value)}/></label>{p.settings.appearance_style === "gradient" && <label><span>Final</span><input type="color" aria-label="Color final" value={colorEndDraft} disabled={busy} onChange={event => setColorEndDraft(event.target.value)}/></label>}<button type="button" className="soft-button" disabled={busy || (colorDraft === p.settings.appearance_color && colorEndDraft === p.settings.appearance_color_end)} onClick={() => patch({ appearance_color: colorDraft, appearance_color_end: colorEndDraft })}>Guardar color</button></div></Row>
            <div className="vt-color-preview" style={{ background: p.settings.appearance_style === "gradient" ? `linear-gradient(115deg,${colorDraft},${colorEndDraft})` : colorDraft }} aria-label="Vista previa del color"/>
          </>}
        </div>
        <h2 className="vt-settings-group-label">INDICADOR MINI</h2><div className="surface settings-card">
          <Row title="Vista previa" hint="Aparece solo durante grabación y procesamiento. No toma el foco ni tiene botones."><div className={`vt-mini-well ${p.settings.overlay_position}`}><div className="vt-mini-pill" style={{ background: `rgba(32,42,37,${opacityDraft / 100})` }}><VoiceTextMark size={19}/><span className="vt-mini-divider"/><span className="vt-mini-wave" aria-hidden="true">{Array.from({ length: 12 }, (_, index) => <i key={index}/>)}</span></div></div></Row>
          <Row title="Posición" hint="Arriba, centro o abajo de la pantalla."><div className="vt-segmented" role="group" aria-label="Posición del indicador">{([ ["top_center", "Arriba"], ["center", "Centro"], ["bottom_center", "Abajo"] ] as const).map(([value, label]) => <button key={value} type="button" disabled={busy} aria-pressed={p.settings.overlay_position === value} onClick={() => patch({ overlay_position: value })}>{label}</button>)}</div></Row>
          <Row title="Opacidad del fondo" hint="El ícono y las ondas conservan su contraste."><div className="opacity-control"><input type="range" min="40" max="100" step="5" value={opacityDraft} aria-label="Opacidad del indicador" aria-valuetext={`${opacityDraft} %`} disabled={busy} onChange={event => setOpacityDraft(Number(event.target.value))}/><output>{opacityDraft} %</output><button className="soft-button" type="button" disabled={busy || opacityDraft === p.settings.overlay_opacity} onClick={() => patch({ overlay_opacity: opacityDraft })}>Aplicar</button></div></Row>
        </div>
      </section>

      <section className="vt-settings-page" hidden={category !== "data"}>
        <h1>Aplicación y datos</h1><p className="vt-settings-lead">Decide cuándo abrirla y qué conservar.</p>
        <h2 className="vt-settings-group-label">APLICACIÓN</h2><div className="surface settings-card">
          <Row title="Iniciar con Windows">{toggle("launch_at_startup", "Iniciar con Windows")}</Row>
        </div>
        <div className="surface settings-card"><Row title="Conservar textos" hint="Se guardan solo en este equipo.">{toggle("auto_save", "Conservar textos")}</Row><Row title="Textos guardados"><button className="soft-button" type="button" onClick={p.onHistory}>Abrir</button></Row></div>
        <details className="vt-advanced"><summary>Más opciones de aplicación</summary>
        <h2 className="vt-settings-group-label">HISTORIAL</h2><div className="surface settings-card">
          <Row title="Modo privado" hint="No guarda historial, no aprende correcciones y no conserva el último audio para reprocesarlo.">{toggle("private_mode", "Modo privado")}</Row>
          <Row title="Iniciar oculto" hint="Vozbit permanece accesible desde la bandeja.">{toggle("start_hidden", "Iniciar oculto")}</Row>
          <Row title="Entradas recientes" hint="Los favoritos se conservan aparte."><select disabled={busy} aria-label="Límite de historial" value={p.settings.history_limit} onChange={event => patch({ history_limit: Number(event.target.value) })}>{[20, 50, 100, 250, 500].map(value => <option key={value} value={value}>{value}</option>)}</select></Row>
          <Row title="Reprocesar último audio" hint={p.settings.private_mode ? "No disponible en modo privado." : "Disponible solo durante esta sesión. No vuelve a insertar en otra app."}><button className="soft-button" type="button" disabled={!hasAudio || busy || p.settings.private_mode} onClick={() => void action(p.onReprocess, "Reprocesado")}>Reprocesar</button></Row>
          <Row title="Atajo para reprocesar" hint="Reprocesa el último audio disponible cuando Vozbit está inactivo.">{shortcutEditor("reprocess", "Atajo para reprocesar último audio")}</Row>
        </div>
        <h2 className="vt-settings-group-label">RESPALDO</h2><div className="surface settings-card">
          <Row title="Crear respaldo local" hint="Guarda configuración, historial y diccionario en la carpeta local de Vozbit. El archivo puede contener texto sensible."><button className="soft-button" type="button" disabled={busy} onClick={() => void action(async () => { const backup = await createDataBackup(); return `Respaldo creado: ${backup.history_entries} textos y ${backup.dictionary_entries} reglas · ${backup.path}`; })}>Crear respaldo</button></Row>
        </div>
        <div className={`settings-extra ${diagnosticsOpen ? "is-open" : ""}`}><button className="settings-extra-trigger" type="button" aria-expanded={diagnosticsOpen} onClick={() => setDiagnosticsOpen((open) => !open)}>Diagnóstico local <span>Avanzado</span><Icon name="chevron-down" size={16}/></button>{diagnosticsOpen && <div className="surface settings-card" aria-label="Diagnóstico local sin contenido del dictado">
          <Row title="Atajos globales"><span className="diagnostic-value">{p.shortcuts ? `${Object.values(p.shortcuts).filter(item => item.registered).length} de 4 activos` : "Comprobando"}</span></Row>
          <Row title="Modelo y voz"><span className="diagnostic-value">{(p.settings.transcription_engine === "parakeet_ultra" ? parakeetReady : whisperReady) ? "Modelo y detector listos" : "Revisar modelo o detector"}</span></Row>
          <Row title="Último dictado" hint="Solo métricas de esta sesión; aquí no se muestra audio ni texto."><span className="diagnostic-value">{p.lastResult ? `${p.lastResult.captured_seconds.toFixed(1)} s de audio · ${(p.lastResult.post_release_ms / 1000).toFixed(1)} s desde soltar · ${(p.lastResult.transcript.inference_ms / 1000).toFixed(1)} s de motor · ${p.lastResult.prefetched_segments} fragmentos anticipados · ${p.lastResult.dropped_chunks} fragmentos perdidos` : "Sin dictados en esta sesión"}</span></Row>
          <Row title="Almacenamiento y temporales" hint="No incluye audio ni texto dictado."><button className="soft-button" type="button" disabled={busy} onClick={() => void diagnose()}>Ejecutar diagnóstico</button></Row>
          <Row title="Informe para soporte" hint="Guarda versión, recursos y códigos técnicos. Nunca incluye el audio ni el texto dictado."><button className="soft-button" type="button" disabled={busy} onClick={() => void action(async () => `Informe guardado: ${await exportDiagnostics()}`)}>Guardar informe</button></Row>
          {diagnostics && <div className="diagnostic-report" role="status"><p>Vozbit {diagnostics.app_version} · {diagnostics.os_version} · {diagnostics.architecture} · {diagnostics.logical_processors} procesadores lógicos</p><p>{Math.round(diagnostics.available_memory_bytes / 1024 / 1024)} MiB de memoria disponibles · CPU: {diagnostics.cpu_features.join(", ") || "características estándar"}</p>{diagnostics.checks.map(item => <p key={item.id} className={item.status === "ok" ? "ready" : item.status === "warning" ? "warning" : "problem"}><strong>{item.status === "ok" ? "Correcto" : item.status === "warning" ? "Aviso" : "Revisar"}</strong> · {item.detail}</p>)}{diagnostics.stale_files_removed > 0 && <p>Se limpiaron {diagnostics.stale_files_removed} archivos temporales antiguos.</p>}</div>}
        </div>}</div>
        <p className="vt-privacy-note">{p.settings.private_mode ? "Modo privado activo: no se guarda historial, aprendizaje ni audio para reprocesar." : "Todo permanece en este equipo. El último audio se conserva en memoria para reprocesarlo y desaparece al salir."}</p>
        </details>
      </section>

      <section className="vt-settings-page vt-settings-help" hidden={category !== "data"}>
        <details className="vt-advanced"><summary>Ayuda y acerca de Vozbit</summary>
        <div className="surface settings-card">
          <Row title="Cómo dictar" hint="Coloca el cursor en un campo, usa el atajo, habla y termina según tu modo de grabación."><button className="soft-button" type="button" onClick={p.onHelp}>Abrir ayuda</button></Row>
          <Row title="Tutorial" hint="Repite el recorrido de inicio."><button className="soft-button" type="button" onClick={p.onRepeatTutorial}>Repetir tutorial</button></Row>
          <Row title="Acerca de Vozbit" hint="Versión, privacidad y componentes locales."><button className="soft-button" type="button" onClick={p.onAbout}>Ver información</button></Row>
        </div>
        </details>
      </section>
    </div>
  </div>;
}
