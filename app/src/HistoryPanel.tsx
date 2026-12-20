import { useEffect, useRef, useState } from "react";
import { clearHistory, deleteHistory, inDesktop, listHistory, setHistoryFavorite, writeClipboardText } from "./api";
import { Icon } from "./Icons";
import type { HistoryItem } from "./types";
import "./history.css";

function errorText(error: unknown) { return error instanceof Error ? error.message : String(error); }

export function HistoryPanel({ revision }: { revision: number }) {
  const [items, setItems] = useState<HistoryItem[]>([]);
  const [query, setQuery] = useState("");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const [deleting, setDeleting] = useState<number | null>(null);
  const [clearMode, setClearMode] = useState<"recent" | "all" | null>(null);
  const [clearing, setClearing] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const menuControl = useRef<HTMLDivElement>(null);
  const menuTrigger = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!inDesktop) return;
    let active = true;
    setLoading(true);
    const timer = window.setTimeout(() => {
      void listHistory(query).then((found) => {
        if (active) { setItems(found); setError(""); }
      }).catch((reason: unknown) => {
        if (active) setError(errorText(reason));
      }).finally(() => { if (active) setLoading(false); });
    }, 160);
    return () => { active = false; window.clearTimeout(timer); };
  }, [query, revision]);

  useEffect(() => {
    if (menuOpen) menuControl.current?.querySelector<HTMLButtonElement>("[role=menuitem]")?.focus();
  }, [menuOpen]);

  function closeMenu(restoreFocus = false) {
    setMenuOpen(false);
    setClearMode(null);
    if (restoreFocus) menuTrigger.current?.focus();
  }

  async function copy(item: HistoryItem) {
    try {
      await writeClipboardText(item.text);
      setMessage("Texto copiado al portapapeles.");
      setError("");
    } catch (reason) { setError(`No se pudo copiar: ${errorText(reason)}`); }
  }

  async function toggleFavorite(item: HistoryItem) {
    try {
      await setHistoryFavorite(item.id, !item.favorite);
      setItems((current) => current.map((entry) => entry.id === item.id ? { ...entry, favorite: !entry.favorite } : entry));
      setMessage(item.favorite ? "Quitado de favoritos." : "Añadido a favoritos.");
    } catch (reason) { setError(errorText(reason)); }
  }

  async function remove(item: HistoryItem) {
    if (deleting !== item.id) { setDeleting(item.id); return; }
    try {
      await deleteHistory(item.id);
      setItems((current) => current.filter((entry) => entry.id !== item.id));
      setMessage("Transcripción eliminada de este equipo.");
      setError("");
    } catch (reason) { setError(errorText(reason)); }
    finally { setDeleting(null); }
  }

  async function clear(includeFavorites: boolean) {
    const mode = includeFavorites ? "all" : "recent";
    if (clearMode !== mode) { setClearMode(mode); return; }
    if (clearing) return;
    setClearing(true);
    try {
      const removed = await clearHistory(includeFavorites);
      setItems((current) => includeFavorites ? [] : current.filter((item) => item.favorite));
      setMessage(`${removed} transcripci${removed === 1 ? "ón eliminada" : "ones eliminadas"} de este equipo.`);
      setError("");
    } catch (reason) { setError(errorText(reason)); }
    finally { closeMenu(true); setClearing(false); }
  }

  return <section className="recent-section" aria-labelledby="recent-title">
    <div className="recent-tools">
      <h2 id="recent-title" className="vt-sr-only">Historial de dictados</h2>
      <div className="history-toolbar">
        {(items.length > 0 || query.length > 0) && <input aria-label="Buscar transcripciones" type="search" value={query} onChange={event => setQuery(event.target.value)} maxLength={200} placeholder="Buscar textos" />}
        {items.length > 0 && <div className="history-menu" ref={menuControl}
          onBlur={event => { if (!clearing && !event.currentTarget.contains(event.relatedTarget)) closeMenu(); }}
          onKeyDown={event => {
            if (event.key === "Escape" && menuOpen) { event.preventDefault(); closeMenu(true); return; }
            if (!["ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
            event.preventDefault();
            if (!menuOpen) { setMenuOpen(true); return; }
            const actions = [...event.currentTarget.querySelectorAll<HTMLButtonElement>("[role=menuitem]:not(:disabled)")];
            if (!actions.length) return;
            const current = actions.indexOf(document.activeElement as HTMLButtonElement);
            const next = event.key === "Home" ? 0 : event.key === "End" ? actions.length - 1 : (current + actions.length + (event.key === "ArrowDown" ? 1 : -1)) % actions.length;
            actions[next].focus();
          }}>
          <button ref={menuTrigger} className="history-menu-trigger" type="button" aria-label="Acciones del historial" aria-haspopup="menu" aria-expanded={menuOpen} onClick={() => menuOpen ? closeMenu() : setMenuOpen(true)}><Icon name="more" size={18}/></button>
          {menuOpen && <div role="menu" aria-label="Eliminar textos">
            <button role="menuitem" tabIndex={-1} type="button" disabled={clearing} className={clearMode === "recent" ? "confirm" : ""} onClick={() => void clear(false)}>{clearing && clearMode === "recent" ? "Eliminando…" : clearMode === "recent" ? "Confirmar borrado, conservar favoritos" : "Eliminar textos no favoritos"}</button>
            <button role="menuitem" tabIndex={-1} type="button" disabled={clearing} className={clearMode === "all" ? "confirm" : ""} onClick={() => void clear(true)}>{clearing && clearMode === "all" ? "Eliminando…" : clearMode === "all" ? "Confirmar borrado, incluidos favoritos" : "Eliminar todos los textos"}</button>
          </div>}
        </div>}
      </div>
    </div>
    {loading && items.length === 0 ? <div className="history-empty" role="status">Cargando tus transcripciones…</div> : null}
    {!loading && items.length === 0 && <div className="history-empty"><p>{query ? "No hay coincidencias." : "Todavía no hay transcripciones."}</p><span>{query ? "Prueba con otra palabra." : "Pulsa tu atajo global en cualquier aplicación y habla; el texto aparecerá aquí cuando lo guardes."}</span></div>}
    {error && <div className="error" role="alert">{error}</div>}
    {message && <p className="inline-message" role="status">{message}</p>}
    <div className="history-list">{items.map((item) => <article className="history-item" key={item.id}>
      <div className="history-copy-area">
        <div className="history-meta"><time dateTime={new Date(item.created_at_ms).toISOString()}>{new Date(item.created_at_ms).toLocaleString("es-PE", { dateStyle: "medium", timeStyle: "short" })}</time><span>{item.audio_seconds.toFixed(1)} s</span></div>
        <p>{item.text}</p>
      </div>
      <div className="history-actions"><button type="button" onClick={() => void copy(item)}><Icon name="copy" size={14}/>Copiar</button><button type="button" className={item.favorite ? "active" : ""} onClick={() => void toggleFavorite(item)} aria-pressed={item.favorite} aria-label={item.favorite ? "Quitar de favoritos" : "Añadir a favoritos"}><Icon name="star" size={16}/></button><button type="button" className={deleting === item.id ? "confirm" : ""} onClick={() => void remove(item)} aria-label={deleting === item.id ? "Confirmar eliminación" : "Eliminar transcripción"}><Icon name="trash" size={16}/>{deleting === item.id && <span>Confirmar</span>}</button></div>
    </article>)}</div>
  </section>;
}
