import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { inDesktop, listDictionary, upsertDictionary } from "./api";
import { Icon } from "./Icons";
import "./learning-memory.css";

type Learning = Pick<DictionaryEntry, "term" | "replacement"> & { id: number; kind: string };

async function readDictionary() {
  const [saved, pending, learned] = await Promise.all([
    listDictionary(), invoke<DictionaryEntry[]>("dictionary_suggestions"), invoke<Learning[]>("learning_recent"),
  ]);
  return { saved, pending, learned: learned ?? [] };
}
import type { DictionaryEntry } from "./types";

export function DictionaryPanel({ onBack, learning, privateMode, onLearningSettings }: {
  onBack: () => void;
  learning: boolean;
  privateMode: boolean;
  onLearningSettings: () => void;
}) {
  const [entries, setEntries] = useState<DictionaryEntry[]>([]);
  const [suggestions, setSuggestions] = useState<DictionaryEntry[]>([]);
  const [recent, setRecent] = useState<Learning[]>([]);
  const [term, setTerm] = useState("");
  const [query, setQuery] = useState("");
  const [undo, setUndo] = useState<string[]>([]);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [reviewOpen, setReviewOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const locked = useRef(false);
  const input = useRef<HTMLInputElement>(null);

  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | undefined;
    const refresh = async () => {
      try {
        const { saved, pending, learned } = await readDictionary();
        if (active) { setEntries(saved); setSuggestions(pending); setRecent(learned); }
      } catch (reason) { if (active) setError(String(reason)); }
    };
    if (inDesktop) {
      void refresh();
      void listen("learning://updated", refresh).then(fn => { if (active) unlisten = fn; else fn(); }).catch(reason => { if (active) setError(String(reason)); });
    }
    return () => { active = false; unlisten?.(); };
  }, []);

  async function action(task: () => Promise<void>) {
    if (locked.current) return;
    locked.current = true; setBusy(true); setError(""); setMessage("");
    try {
      await task();
      const { saved, pending, learned } = await readDictionary();
      setEntries(saved); setSuggestions(pending); setRecent(learned);
    }
    catch (reason) { setError(String(reason)); }
    finally { locked.current = false; setBusy(false); }
  }
  async function add(event: FormEvent) {
    event.preventDefault();
    const word = term.trim().normalize("NFC");
    if (!word) return;
    if (entries.some(entry => entry.enabled && entry.replacement.toLocaleLowerCase("es") === word.toLocaleLowerCase("es"))) { setError("Esta palabra ya está en tu diccionario."); return; }
    await action(async () => { await upsertDictionary(word, word); setTerm(""); setMessage(`Palabra guardada: ${word}`); });
    input.current?.focus();
  }
  async function remove(word: string) {
    await action(async () => { await invoke("dictionary_word_set_enabled", { word, enabled: false }); setUndo(words => [...words, word]); setMessage(`«${word}» eliminada`); });
  }
  async function restore() {
    const word = undo.at(-1); if (!word) return;
    await action(async () => { await invoke("dictionary_word_set_enabled", { word, enabled: true }); setUndo(words => words.slice(0, -1)); setMessage(`«${word}» restaurada`); });
  }
  async function review(entry: DictionaryEntry, accept: boolean) {
    await action(async () => { await invoke("dictionary_review", { term: entry.term, replacement: entry.replacement, accept }); setMessage(accept ? "Corrección guardada" : "Propuesta descartada"); });
  }
  async function undoLearning(id: number) {
    await action(async () => {
      await invoke("learning_undo", { id });
      setMessage("Aprendizaje deshecho.");
    });
  }
  const words = [...new Set(entries.filter(entry => entry.enabled).map(entry => entry.replacement))].sort((a,b) => a.localeCompare(b, "es"));
  const visible = words.filter(word => word.toLocaleLowerCase("es").includes(query.toLocaleLowerCase("es")));
  return <section className="vt-simple-dictionary">
    <button className="vt-back" onClick={onBack}><Icon name="arrow-left" size={14}/>Inicio</button>
    <h1>Diccionario</h1>
    <div className="vt-learning-status"><span>{privateMode ? "Aprendizaje pausado por modo privado" : learning ? "Aprendizaje activo" : "Aprendizaje desactivado"}</span><button type="button" className="vt-quiet-button" onClick={onLearningSettings}>Ajustes</button></div>
    <form className="vt-word-form" onSubmit={event => void add(event)}>
      <input ref={input} aria-label="Añade una palabra" placeholder="Añade una palabra" value={term} onChange={event => setTerm(event.target.value)} maxLength={80} required/>
      <button className="pill-button" disabled={!inDesktop || busy || !term.trim()}>Añadir</button>
    </form>
    {recent.length > 0 && <details className="vt-learned-actions">
      <summary>Aprendizajes recientes</summary>
      {recent.map(item => <div key={item.id} className="vt-learned-row">
        <div><small>{item.kind === "alias" ? "Palabra" : "Solo en esta frase"}</small>
          <span>{item.term} → <strong>{item.replacement}</strong></span></div>
        <button type="button" className="vt-quiet-button" disabled={busy}
          aria-label={`Deshacer aprendizaje de ${item.term} a ${item.replacement}`}
          onClick={() => void undoLearning(item.id)}>Deshacer</button>
      </div>)}
    </details>}
    <div className="vt-word-heading"><span>{words.length === 1 ? "1 palabra" : `${words.length} palabras`}</span></div>
    {(words.length > 7 || query) && <input className="vt-word-search" aria-label="Buscar palabras" placeholder="Buscar palabra…" value={query} onChange={event => setQuery(event.target.value)}/>}
    <div className="vt-word-chips">{visible.map(word => <div className="vt-word-chip" key={word}><span>{word}</span><button disabled={busy} aria-label={`Quitar ${word}`} onClick={() => void remove(word)}>×</button></div>)}</div>
    {visible.length === 0 && <p className="vt-word-empty">{query ? "No hay coincidencias." : "Añade tu primera palabra. Las que aprendas al corregir aparecerán aquí."}</p>}
    {suggestions.length > 0 && <div className="vt-word-review"><button className="vt-text-action" aria-expanded={reviewOpen} onClick={() => setReviewOpen(open => !open)}>{suggestions.length} correcciones por confirmar</button>{reviewOpen && suggestions.map(entry => <div key={entry.term}><p>{entry.term} → <strong>{entry.replacement}</strong></p><button disabled={busy} onClick={() => void review(entry,true)}>Guardar</button><button disabled={busy} aria-label={`Descartar ${entry.replacement}`} onClick={() => void review(entry,false)}>×</button></div>)}</div>}
    {(message || undo.length > 0) && <div className="vt-word-feedback" role="status"><span>{message}</span>{undo.length > 0 && <button disabled={busy} onClick={() => void restore()}>Deshacer</button>}</div>}
    {error && <p className="error" role="alert">{error}</p>}
  </section>;
}
