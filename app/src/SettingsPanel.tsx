import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createDataBackup, exportDiagnostics, runDiagnostics } from "./api";
import { Icon, VoiceTextMark, type IconName } from "./Icons";
import type { AppSettings, AudioDevice, AudioTestResult, DiagnosticReport, DictationResult, ModelStatus, ShortcutAction, ShortcutBindings } from "./types";
import "./settings.css";
import { MicrophonePicker } from "./MicrophonePicker";
import { ChoicePicker } from "./ChoicePicker";
import { EnginePicker, isEngineReady } from "./EnginePicker";

type Category = "general" | "model" | "output" | "appearance" | "data" | "help";

interface Props {
  initialCategory?: Category;
  repair?: "engine" | "microphone" | ShortcutAction | null;
  scrollMemory: Partial<Record<Category, number>>;
  returnControl: string | null;
  devices: AudioDevice[];
  settings: AppSettings;
  model: ModelStatus | null;
  shortcuts: ShortcutBindings | null;
  lastResult: DictationResult | null;
  error: string;
  onPatch: (patch: Partial<AppSettings>) => Promise<void>;
  onCategoryChange: (category: Category) => void;
  onShortcutChange: (action: ShortcutAction, shortcut: string) => Promise<void>;
  onTestMicrophone: () => Promise<AudioTestResult>;
  onRefreshModel: () => Promise<void>;
  onRefreshDevices: () => Promise<void>;
  onReprocess: () => Promise<void>;
  onHelp: () => void;
  onAbout: () => void;
  onHistory: () => void;
}

function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return <div className="setting-row"><div><strong>{title}</strong>{hint && <small>{hint}</small>}</div>{children}</div>;
}

function SettingChoice<T extends string>({ label, value, options, disabled, onChange }: {
  label: string;
  value: T;
  options: [T, string][];
  disabled: boolean;
  onChange: (next: T) => Promise<void>;
}) {
  return <div className="setting-control">
    <ChoicePicker label={label} heading={label.toUpperCase()} icon="settings"
      options={options.map(([id, name]) => ({ id, name, detail: "" }))}
      value={value} disabled={disabled} onChange={onChange}
      savingText="Guardando…" errorText="No se pudo guardar"/>
  </div>;
}

const categories: { id: Category; label: string; icon: IconName }[] = [
  { id: "general", label: "Dictado", icon: "mic" },
  { id: "output", label: "Texto y diccionario", icon: "book" },
  { id: "appearance", label: "Apariencia", icon: "star" },
  { id: "data", label: "Aplicación y datos", icon: "settings" },
];

const shortcutDefaults: Record<ShortcutAction, string> = {
  literal: "Ctrl+Alt+K",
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
    literal: p.shortcuts?.literal?.shortcut ?? shortcutDefaults.literal,
    learn_selected: p.shortcuts?.learn_selected.shortcut ?? shortcutDefaults.learn_selected,
  });
  const [message, setMessage] = useState("");
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);
  const [detailOpen, setDetailOpen] = useState(Boolean(p.repair || p.initialCategory !== "general"));
  const [editingShortcut, setEditingShortcut] = useState<ShortcutAction | null>(null);
  const [hasAudio, setHasAudio] = useState(false);
  const [opacityDraft, setOpacityDraft] = useState(p.settings.overlay_opacity);
  const [colorDraft, setColorDraft] = useState(p.settings.appearance_color);
  const [colorEndDraft, setColorEndDraft] = useState(p.settings.appearance_color_end);
  const [diagnostics, setDiagnostics] = useState<DiagnosticReport | null>(null);
  const [diagnosticsOpen, setDiagnosticsOpen] = useState(false);
  const busyRef = useRef(false);
  const contentRef = useRef<HTMLDivElement>(null);
  const sidebarRef = useRef<HTMLElement>(null);
  const shortcutFocus = useRef<HTMLInputElement>(null);
  const whisperReady = isEngineReady("whisper", p.model);
  const parakeetReady = isEngineReady("parakeet_ultra", p.model);

  useEffect(() => { void invoke<boolean>("dictation_status").then(setHasAudio).catch(() => undefined); }, []);
  useEffect(() => {
    if (!p.shortcuts) return;
    setShortcutCandidates({
      transcription: p.shortcuts.transcription.shortcut,
      cancel: p.shortcuts.cancel.shortcut,
      reprocess: p.shortcuts.reprocess.shortcut,
      literal: p.shortcuts.literal?.shortcut ?? shortcutDefaults.literal,
      learn_selected: p.shortcuts.learn_selected.shortcut,
    });
  }, [p.shortcuts]);
  useEffect(() => { if (p.initialCategory) setCategory(p.initialCategory === "model" ? "general" : p.initialCategory === "help" ? "data" : p.initialCategory); }, [p.initialCategory]);
  useEffect(() => { setColorDraft(p.settings.appearance_color); setColorEndDraft(p.settings.appearance_color_end); }, [p.settings.appearance_color, p.settings.appearance_color_end]);
  useEffect(() => setOpacityDraft(p.settings.overlay_opacity), [p.settings.overlay_opacity]);
  useLayoutEffect(() => {
    if (contentRef.current) contentRef.current.scrollTop = p.scrollMemory[category] ?? 0;
  }, [category, detailOpen, p.scrollMemory]);
  useEffect(() => {
    if (!p.returnControl) return;
    const target = contentRef.current?.querySelector<HTMLElement>(`[data-settings-return="${p.returnControl}"]`);
    const group = target?.closest("details");
    if (group) group.open = true;
    target?.focus({preventScroll:true});
  }, [p.returnControl]);
  useEffect(() => {
    if (!p.repair) return;
    setDetailOpen(true);
    const frame = requestAnimationFrame(() => {
      const target = contentRef.current?.querySelector<HTMLElement>(`[data-repair="${p.repair}"]`);
      for (let details = target?.closest("details"); details; details = details.parentElement?.closest("details")) details.open = true;
      target?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [p.repair]);

  useEffect(() => {
    if (!editingShortcut) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<string>("shortcut://capture", ({payload}) => {
      if (active && document.activeElement === shortcutFocus.current) {
        setShortcutCandidates(current => ({ ...current, [editingShortcut]: payload }));
      }
    }).then(fn => { if (active) unlisten = fn; else fn(); }).catch(() => undefined);
    void invoke("shortcut_capture", { enabled: true }).catch(() => undefined);
    shortcutFocus.current?.focus();
    return () => {
      active = false;
      unlisten?.();
      void invoke("shortcut_capture", { enabled: false }).catch(() => undefined);
    };
  }, [editingShortcut]);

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
  const toggle = (key: keyof AppSettings, label: string, unavailable = false) => <button type="button" role="switch" className="switch" aria-label={label} aria-checked={Boolean(p.settings[key])} disabled={busy || unavailable} onClick={() => patch({ [key]: !p.settings[key] })}><span /></button>;
  const selectCategory = (next: Category) => {
    setCategory(next);
    setEditingShortcut(null);
    p.onCategoryChange(next);
    setDetailOpen(true);
    setMessage("");
    setFailed(false);
    if (matchMedia("(max-width: 600px)").matches) requestAnimationFrame(() => contentRef.current?.querySelector<HTMLElement>(".vt-settings-page:not([hidden]) h1")?.focus());
  };

  const returnToCategories = () => {
    setEditingShortcut(null);
    setDetailOpen(false);
    requestAnimationFrame(() => sidebarRef.current?.querySelector<HTMLElement>("[aria-current=page]")?.focus());
  };

  const shortcutEditor = (action: ShortcutAction, label: string) => {
    const status = p.shortcuts?.[action];
    const candidate = shortcutCandidates[action];
    if (editingShortcut !== action) return <div className="setting-control shortcut-editor">
      <kbd>{status?.shortcut ?? shortcutDefaults[action]}</kbd>
      <button type="button" className="soft-button" data-repair={action} aria-label={`Cambiar ${label.toLowerCase()}`} disabled={busy} onClick={() => {
        setShortcutCandidates(current => ({ ...current, [action]: status?.shortcut ?? shortcutDefaults[action] }));
        setEditingShortcut(action);
      }}>Cambiar</button>
    </div>;
    return <div className="setting-control shortcut-editor" onBlur={event => {
      if (!busyRef.current && !event.currentTarget.contains(event.relatedTarget)) setEditingShortcut(null);
    }}>
      <input ref={shortcutFocus} data-shortcut-capture
        aria-label={label}
        aria-invalid={status?.error ? "true" : undefined}
        value={candidate}
        readOnly
        onKeyDown={event => {
          if (event.key === "Tab") return;
          event.preventDefault();
          if (event.key === "Escape" && !event.altKey && !event.ctrlKey && !event.shiftKey && !event.metaKey) {
            closeShortcutEditor(action);
            return;
          }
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
      <button type="button" disabled={busy} title={`Restaurar ${shortcutDefaults[action]}`} aria-label={`Restaurar ${label}`} onClick={() => void actionTask(action, shortcutDefaults[action])}><Icon name="rotate-ccw" size={15}/></button>
      <button type="button" className="vt-quiet-button" disabled={busy} onClick={() => closeShortcutEditor(action)}>Cancelar</button>
    </div>;
  };

  function closeShortcutEditor(shortcutAction: ShortcutAction) {
    setEditingShortcut(null);
    requestAnimationFrame(() => contentRef.current?.querySelector<HTMLElement>(`[data-repair="${shortcutAction}"]`)?.focus());
  }

  const actionTask = async (shortcutAction: ShortcutAction, shortcut: string) => {
    await action(async () => {
      await p.onShortcutChange(shortcutAction, shortcut);
      closeShortcutEditor(shortcutAction);
    }, "Atajo guardado");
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

  return <div className="vt-settings-layout" data-detail={detailOpen}>
    <aside ref={sidebarRef} className="vt-settings-sidebar" aria-label="Categorías de ajustes">
      <p>Ajustes</p>
      <nav>{categories.map(item => <button key={item.id} type="button" className={category === item.id ? "active" : ""} aria-current={category === item.id ? "page" : undefined} onClick={() => selectCategory(item.id)}><Icon name={item.icon} size={17}/><span>{item.label}</span></button>)}</nav>
    </aside>

    <div className="vt-settings-content" ref={contentRef} onScroll={event => { p.scrollMemory[category] = event.currentTarget.scrollTop; }}>
      <button type="button" className="vt-back vt-settings-category-back" onClick={returnToCategories}><Icon name="arrow-left" size={14}/>Categorías</button>
      {(message || p.error) && <div className={`settings-feedback ${failed || p.error ? "is-error" : ""}`} role={failed || p.error ? "alert" : "status"}>{p.error || message}</div>}

      <section className="vt-settings-page" hidden={category !== "general"}>
        <h1 tabIndex={-1}>Dictado</h1>
        <h2 className="vt-settings-group-label">CONTROL DEL DICTADO</h2><div className="surface settings-card">
          <Row title="Atajo de dictado" hint="Elige Cambiar y pulsa la combinación que quieras usar.">{shortcutEditor("transcription", "Atajo de dictado")}</Row>
          <Row title="Cancelar dictado" hint="Detiene la grabación o el procesamiento sin entregar texto.">{shortcutEditor("cancel", "Atajo para cancelar dictado")}</Row>
          <Row title="Modo de grabación"><SettingChoice label="Modo de grabación" disabled={busy}
            value={p.settings.push_to_talk ? "hold" : "toggle"}
            options={[["toggle", "Pulsar para iniciar y detener"], ["hold", "Mantener y soltar"]]}
            onChange={mode => p.onPatch({ push_to_talk: mode === "hold" })}/></Row>
          <Row title="Dictado literal" hint="Usa este atajo para conservar el texto del motor en un solo dictado, sin aplicar formato ni diccionario.">{shortcutEditor("literal", "Atajo de dictado literal")}</Row>
          <Row title="Aviso de límite de grabación" hint="Suena una vez cuando quedan 10 segundos de los 2 minutos disponibles.">{toggle("limit_warning", "Aviso de límite de grabación")}</Row>
        </div>
        <h2 className="vt-settings-group-label">MICRÓFONO E IDIOMA</h2><div className="surface settings-card">
          <Row title="Micrófono" hint="Automático sigue el dispositivo predeterminado de Windows."><div className="setting-control"><MicrophonePicker label="Micrófono en Ajustes" devices={p.devices} value={p.settings.preferred_device_id} disabled={busy} onChange={value => p.onPatch({preferred_device_id:value})}/><button type="button" disabled={busy} aria-label="Actualizar micrófonos" onClick={() => void action(p.onRefreshDevices, "Micrófonos actualizados")}><Icon name="rotate-ccw" size={15}/></button></div></Row>
          <Row title="Idioma"><SettingChoice<AppSettings["language"]> label="Idioma" value={p.settings.language} disabled={busy}
            options={[["es", "Español"], ["en", "Inglés"], ["auto", "Automático"]]}
            onChange={language => p.onPatch({ language })}/></Row>
          <Row title="Comprobar micrófono" hint="Habla durante la prueba. Si Windows bloquea la entrada, revisa Privacidad y seguridad → Micrófono."><button data-repair="microphone" className="soft-button" type="button" disabled={busy} onClick={() => void action(async () => { const result = await p.onTestMicrophone(); return result.peak >= 0.01 ? `Señal detectada en ${result.device_name}.` : `Entrada silenciosa en ${result.device_name}. Revisa el volumen de entrada.`; })}>Probar entrada</button></Row>
        </div>
      </section>

      <section className="vt-settings-page" hidden={category !== "general"}>
        <details className="vt-advanced"><summary>Más opciones de dictado</summary>
        <h2 className="vt-settings-group-label">MOTOR DE TRANSCRIPCIÓN</h2><div className="surface settings-card">
          <Row title="Motor de voz" hint="Solo puedes cambiar a un motor cuyos archivos estén listos."><div className="setting-control"><EnginePicker label="Motor de transcripción" model={p.model} value={p.settings.transcription_engine} disabled={busy} onChange={transcription_engine => p.onPatch({ transcription_engine })}/></div></Row>
          <Row title="Parakeet Ultra" hint="Adelanta la transcripción mientras hablas. Si un fragmento queda dudoso, vuelve a procesar el audio completo."><span className={`status-badge ${parakeetReady ? "ready" : "problem"}`}>{parakeetReady ? "Disponible" : "Revisar archivos"}</span></Row>
          <Row title="Whisper base" hint="Alternativa local que procesa fragmentos mientras hablas."><span className={`status-badge ${whisperReady ? "ready" : "problem"}`}>{whisperReady ? "Disponible" : "Revisar archivos"}</span></Row>
          <Row title="Comprobar modelos" hint="Verifica los archivos del motor elegido y su detector de voz."><button data-repair="engine" className="soft-button" type="button" disabled={busy} onClick={() => void action(p.onRefreshModel, "Motor disponible")}>Comprobar</button></Row>
        </div>
        </details>
      </section>

      <section className="vt-settings-page" hidden={category !== "output"}>
        <h1 tabIndex={-1}>Texto y diccionario</h1>
        <div className="surface settings-card">
          <Row title="Entrega del texto" hint="Si eliges otro campo editable, Vozbit puede usarlo como destino."><SettingChoice label="Entrega del texto" disabled={busy}
            value={p.settings.auto_insert ? "direct" : "manual"}
            options={[["direct", "Escribir en el campo elegido"], ["manual", "Revisar en Inicio y copiar"]]}
            onChange={mode => p.onPatch({ auto_insert: mode === "direct" })}/></Row>
          <Row title="Transcripción a portapapeles" hint="Copia cada dictado al terminar.">{toggle("transcription_to_clipboard", "Transcripción a portapapeles")}</Row>
          <Row title="Enviar con Enter" hint={p.settings.auto_insert ? "Solo tras confirmar el pegado y el foco. Puede enviar un mensaje o crear una línea." : "Disponible cuando Vozbit escribe en el campo elegido."}>{toggle("send_enter_after_paste", "Enviar con Enter", !p.settings.auto_insert)}</Row>
          <Row title="Aprender de mis correcciones" hint={p.settings.private_mode ? "Pausado mientras el modo privado esté activo." : "Corrige en el mismo campo antes de 2 minutos y del próximo dictado. Una variante similar repetida en la misma frase se aprende solo para esa frase."}>{toggle("learn_corrections", "Aprender de mis correcciones", p.settings.private_mode)}</Row>
        </div>
        <details className="vt-advanced"><summary>Más opciones de texto</summary>
        <h2 className="vt-settings-group-label">FORMATO DEL TEXTO</h2><div className="surface settings-card">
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
        <h1 tabIndex={-1}>Apariencia</h1>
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
        <h1 tabIndex={-1}>Aplicación y datos</h1>
        <h2 className="vt-settings-group-label">APLICACIÓN</h2><div className="surface settings-card">
          <Row title="Iniciar con Windows">{toggle("launch_at_startup", "Iniciar con Windows")}</Row>
          <Row title="Iniciar oculto" hint="Vozbit permanece accesible desde la bandeja.">{toggle("start_hidden", "Iniciar oculto")}</Row>
          <Row title="Modo privado" hint="Pausa el historial, el aprendizaje y el guardado de audio. Los textos anteriores se conservan.">{toggle("private_mode", "Modo privado")}</Row>
        </div>
        <div className="surface settings-card"><Row title="Conservar textos" hint={p.settings.private_mode ? "En pausa por modo privado." : "Se guardan solo en este equipo."}>{toggle("auto_save", "Conservar textos", p.settings.private_mode)}</Row><Row title="Textos guardados"><button data-settings-return="history" className="soft-button" type="button" onClick={p.onHistory}>Abrir</button></Row></div>
        <details className="vt-advanced"><summary>Más opciones de aplicación</summary>
        <h2 className="vt-settings-group-label">HISTORIAL</h2><div className="surface settings-card">
          <Row title="Entradas recientes" hint="Los favoritos se conservan aparte."><SettingChoice label="Límite de historial" value={String(p.settings.history_limit)} disabled={busy || p.settings.private_mode}
            options={Array.from(new Set([20, 50, 100, 250, 500, p.settings.history_limit])).sort((a,b) => a-b).map(n => [String(n), String(n)])}
            onChange={n => p.onPatch({ history_limit: Number(n) })}/></Row>
          <Row title="Reprocesar último audio" hint={p.settings.private_mode ? "No disponible en modo privado." : "Disponible solo durante esta sesión. No vuelve a insertar en otra app."}><button className="soft-button" type="button" disabled={!hasAudio || busy || p.settings.private_mode} onClick={() => void action(p.onReprocess, "Reprocesado")}>Reprocesar</button></Row>
          <Row title="Atajo para reprocesar" hint="Reprocesa el último audio disponible cuando Vozbit está inactivo.">{shortcutEditor("reprocess", "Atajo para reprocesar último audio")}</Row>
        </div>
        <h2 className="vt-settings-group-label">RESPALDO</h2><div className="surface settings-card">
          <Row title="Crear respaldo local" hint="Guarda ajustes, historial, diccionario y correcciones en la carpeta local de Vozbit. El archivo puede contener texto sensible."><button className="soft-button" type="button" disabled={busy} onClick={() => void action(async () => { const backup = await createDataBackup(); return `Respaldo creado: ${backup.history_entries} textos y ${backup.dictionary_entries} reglas · ${backup.path}`; })}>Crear respaldo</button></Row>
        </div>
        <div className={`settings-extra ${diagnosticsOpen ? "is-open" : ""}`}><button className="settings-extra-trigger" type="button" aria-expanded={diagnosticsOpen} onClick={() => setDiagnosticsOpen((open) => !open)}>Diagnóstico local <span>Avanzado</span><Icon name="chevron-down" size={16}/></button>{diagnosticsOpen && <div className="surface settings-card" aria-label="Diagnóstico local sin contenido del dictado">
          <Row title="Atajos globales"><span className="diagnostic-value">{p.shortcuts ? `${Object.values(p.shortcuts).filter(item => item.registered).length} de ${Object.keys(p.shortcuts).length} activos` : "Comprobando"}</span></Row>
          <Row title="Modelo y voz"><span className="diagnostic-value">{(p.settings.transcription_engine === "parakeet_ultra" ? parakeetReady : whisperReady) ? "Modelo y detector listos" : "Revisar modelo o detector"}</span></Row>
          <Row title="Último dictado" hint="Solo se muestran tiempos y cifras de esta sesión."><span className="diagnostic-value">{p.lastResult ? `${p.lastResult.captured_seconds.toFixed(1)} s de audio · ${(p.lastResult.post_release_ms / 1000).toFixed(1)} s desde soltar · ${(p.lastResult.transcript.inference_ms / 1000).toFixed(1)} s acumulados de motor · ${p.lastResult.prefetched_segments} fragmentos anticipados · ${p.lastResult.dropped_chunks} fragmentos perdidos` : "Sin dictados en esta sesión"}</span></Row>
          {p.lastResult?.timing && <Row title="Tiempo desde que sueltas el atajo" hint="El reconocimiento incluye el formato. La entrega incluye la verificación del destino.">
            <span className="diagnostic-value">
              Cierre {p.lastResult.timing.capture_ms} ms · Reconocimiento {p.lastResult.timing.recognition_ms} ms · Diccionario {p.lastResult.timing.dictionary_ms} ms · Entrega {p.lastResult.timing.delivery_ms} ms
              {p.lastResult.timing.fallback && ` · Se procesó todo el audio por ${p.lastResult.timing.fallback}`}
            </span>
          </Row>}
          <Row title="Almacenamiento y temporales" hint="No incluye audio ni texto dictado."><button className="soft-button" type="button" disabled={busy} onClick={() => void diagnose()}>Ejecutar diagnóstico</button></Row>
          <Row title="Informe para soporte" hint="Guarda versión, recursos y códigos técnicos. Nunca incluye el audio ni el texto dictado."><button className="soft-button" type="button" disabled={busy} onClick={() => void action(async () => `Informe guardado: ${await exportDiagnostics()}`)}>Guardar informe</button></Row>
          {diagnostics && <div className="diagnostic-report" role="status"><p>Vozbit {diagnostics.app_version} · {diagnostics.os_version} · {diagnostics.architecture} · {diagnostics.logical_processors} procesadores lógicos</p><p>{Math.round(diagnostics.available_memory_bytes / 1024 / 1024)} MiB de memoria disponibles · CPU: {diagnostics.cpu_features.join(", ") || "características estándar"}</p>{diagnostics.checks.map(item => <p key={item.id} className={item.status === "ok" ? "ready" : item.status === "warning" ? "warning" : "problem"}><strong>{item.status === "ok" ? "Correcto" : item.status === "warning" ? "Aviso" : "Revisar"}</strong> · {item.detail}</p>)}{diagnostics.stale_files_removed > 0 && <p>Se limpiaron {diagnostics.stale_files_removed} archivos temporales antiguos.</p>}</div>}
        </div>}</div>
        <p className="vt-privacy-note">{p.settings.private_mode ? "Modo privado activo. Si activas la copia al portapapeles, Windows y otras aplicaciones podrán acceder al texto." : "Todo permanece en este equipo. El último audio se conserva en memoria para reprocesarlo y desaparece al salir."}</p>
        </details>
      </section>

      <section className="vt-settings-page vt-settings-help" hidden={category !== "data"}>
        <details className="vt-advanced"><summary>Ayuda y acerca de Vozbit</summary>
        <div className="surface settings-card">
          <Row title="Cómo dictar" hint="Coloca el cursor en un campo, usa el atajo, habla y termina según tu modo de grabación."><button data-settings-return="help" className="soft-button" type="button" onClick={p.onHelp}>Abrir ayuda</button></Row>
          <Row title="Acerca de Vozbit" hint="Versión, privacidad y componentes locales."><button data-settings-return="about" className="soft-button" type="button" onClick={p.onAbout}>Ver información</button></Row>
        </div>
        </details>
      </section>
    </div>
  </div>;
}
