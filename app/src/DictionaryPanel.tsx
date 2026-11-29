import { useEffect, useMemo, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { applyDictionaryRemovals, inDesktop, listDictionary, upsertDictionary } from "./api";
import type { DictionaryEntry } from "./types";
import "./dictionary.css";

function errorText(error: unknown) { return error instanceof Error ? error.message : String(error); }
function entryKey(item: DictionaryEntry) { return `${item.source}:${item.term}`; }

export function DictionaryPanel() {
  const [entries, setEntries] = useState<DictionaryEntry[]>([]);
  const [suggestions, setSuggestions] = useState<DictionaryEntry[]>([]);
  const [term, setTerm] = useState("");
  const [replacement, setReplacement] = useState("");
  const [query, setQuery] = useState("");
  const [pendingRemoval, setPendingRemoval] = useState<Set<string>>(new Set());
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  async function refresh() {
    const [saved, pending] = await Promise.all([listDictionary(), invoke<DictionaryEntry[]>("dictionary_suggestions")]);
    setEntries(saved); setSuggestions(pending); setError("");
  }

  useEffect(() => {
    if (!inDesktop) return;
    void refresh().catch((reason: unknown) => setError(errorText(reason)));
    let active = true;
    let cleanup: (() => void) | undefined;
    void listen("learning://updated", () => void refresh().catch((reason: unknown) => setError(`No se pudo actualizar el diccionario: ${errorText(reason)}`))).then((fn) => { if (active) cleanup = fn; else fn(); });
    return () => { active = false; cleanup?.(); };
  }, []);

  async function saveTerm(event: FormEvent) {
    event.preventDefault();
    setBusy(true); setError(""); setMessage("");
    try {
      await upsertDictionary(term, replacement.trim() || term.trim());
      await refresh();
      setTerm(""); setReplacement("");
      setMessage("Término guardado. Se aplicará a los próximos dictados.");
    } catch (reason) { setError(errorText(reason)); }
    finally { setBusy(false); }
  }

  function toggleRemoval(item: DictionaryEntry) {
    const key = entryKey(item);
    setPendingRemoval((current) => {
      const next = new Set(current);
      if (next.has(key)) next.delete(key); else next.add(key);
      return next;
    });
    setMessage("");
  }

  async function saveChanges() {
    if (pendingRemoval.size === 0) return;
    setBusy(true); setError(""); setMessage("");
    try {
      const savedTerms = entries.filter((item) => pendingRemoval.has(entryKey(item))).map((item) => item.term);
      const suggestionTerms = suggestions.filter((item) => pendingRemoval.has(entryKey(item))).map((item) => item.term);
      await applyDictionaryRemovals(savedTerms, suggestionTerms);
      setPendingRemoval(new Set());
      await refresh();
      setMessage("Cambios guardados en el diccionario local.");
    } catch (reason) { setError(errorText(reason)); }
    finally { setBusy(false); }
  }

  const visibleEntries = useMemo(() => [...entries, ...suggestions]
    .filter((item) => `${item.term} ${item.replacement}`.toLocaleLowerCase("es").includes(query.toLocaleLowerCase("es")))
    .sort((a, b) => Number(a.source === "suggestion") - Number(b.source === "suggestion") || a.term.localeCompare(b.term, "es")), [entries, suggestions, query]);

  return <>
    <header className="page-header"><h1>Diccionario</h1><p>Guarda nombres y términos. Las palabras aprendidas al corregir también aparecen aquí.</p><div className="page-rule"><span /></div></header>
    <section className="surface dictionary-surface">
      <div className="dictionary-intro"><div><h2>Añadir término</h2><p>Indica qué detectó Vozbit y, si hace falta, cómo debe escribirlo exactamente.</p></div></div>
      <form className="dictionary-form" onSubmit={(event) => void saveTerm(event)}>
        <label><span>Detectado</span><input data-tour="dictionary-form" aria-label="Palabra o texto reconocido" value={term} onChange={(event) => setTerm(event.target.value)} maxLength={80} required placeholder="Ej. postgre" /></label>
        <label><span>Debe escribir</span><input aria-label="Corrección exacta opcional" value={replacement} onChange={(event) => setReplacement(event.target.value)} maxLength={80} placeholder="Ej. PostgreSQL (opcional)" /></label>
        <button className="pill-button" type="submit" disabled={!inDesktop || busy}>{busy ? "Guardando…" : "Agregar"}</button>
      </form>
      <div className="dictionary-divider" />
      <div className="dictionary-list-heading"><div><p className="section-label">PALABRAS DEL DICCIONARIO</p><span>{entries.length} guardadas · {suggestions.length} por revisar</span></div>{(entries.length + suggestions.length) > 8 && <input type="search" aria-label="Buscar palabras" placeholder="Buscar" value={query} onChange={(event) => setQuery(event.target.value)} />}</div>
      {visibleEntries.length === 0 ? <p className="dictionary-empty">{query ? "No hay coincidencias." : "Todavía no hay palabras guardadas."}</p> : <div className="dictionary-terms">{visibleEntries.map((item) => {
        const pending = pendingRemoval.has(entryKey(item));
        return <div className={`dictionary-term ${pending ? "is-pending-removal" : ""}`} key={entryKey(item)}>
          <div><strong>{item.replacement}</strong>{item.term !== item.replacement && <span><b>Detectado:</b> {item.term}</span>}<small>{item.source === "suggestion" ? "Por revisar" : item.source === "learned" ? "Aprendida automáticamente" : "Agregada manualmente"}</small></div>
          <button type="button" onClick={() => toggleRemoval(item)} aria-label={pending ? `Conservar ${item.replacement}` : `Quitar ${item.replacement}`} title={pending ? "Conservar" : "Quitar"}>×</button>
        </div>;
      })}</div>}
      <div className="dictionary-savebar"><button type="button" className="soft-button" disabled={busy || pendingRemoval.size === 0} onClick={() => setPendingRemoval(new Set())}>Cancelar</button><button type="button" className="pill-button" disabled={busy || pendingRemoval.size === 0} onClick={() => void saveChanges()}>Guardar cambios</button></div>
      {error && <div className="error" role="alert">{error}</div>}
      {message && <p className="inline-message" role="status">{message}</p>}
    </section>
  </>;
}
