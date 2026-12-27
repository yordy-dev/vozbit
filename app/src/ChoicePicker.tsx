import { useEffect, useId, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { Icon, type IconName } from "./Icons";
import "./microphone-picker.css";

interface Choice<Value extends string> {
  id: Value;
  name: string;
  detail: string;
  unavailable?: boolean;
}

interface Props<Value extends string> {
  options: Choice<Value>[];
  value: Value;
  currentName?: string;
  disabled?: boolean;
  label: string;
  icon: IconName;
  heading: string;
  count?: string;
  hint?: string;
  emptyMessage?: string;
  savingText: string;
  errorText: string;
  onChange: (value: Value) => Promise<void>;
}

export function ChoicePicker<Value extends string>({ options, value, currentName, disabled, label, icon, heading, count, hint, emptyMessage, savingText, errorText, onChange }: Props<Value>) {
  const id = useId();
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [position, setPosition] = useState<CSSProperties>({});
  const search = useRef({ text: "", time: 0 });
  const selected = Math.max(0, options.findIndex(option => option.id === value));

  useEffect(() => {
    if (!open) return;
    function reposition() {
      if (!trigger.current) return;
      const box = trigger.current.getBoundingClientRect();
      const source = getComputedStyle(trigger.current);
      const variables: Record<string, string> = {};
      for (const token of ["surface", "field", "text", "text-secondary", "text-tertiary", "stroke", "hover", "accent", "accent-soft"]) variables[`--vt-${token}`] = source.getPropertyValue(`--vt-${token}`);
      const below = innerHeight - box.bottom - 12;
      const above = box.top - 12;
      const upwards = below < 180 && above > below;
      const width = Math.min(Math.max(box.width, 290), innerWidth - 20);
      setPosition({ ...variables, position: "fixed", width, left: Math.max(10, Math.min(box.left, innerWidth - width - 10)), ...(upwards ? { bottom: innerHeight - box.top + 6 } : { top: box.bottom + 6 }), maxHeight: Math.max(64, Math.min(340, upwards ? above : below)), colorScheme: source.colorScheme });
    }
    function outside(event: Event) {
      if (!(event.target instanceof Node)) return;
      if (!trigger.current?.contains(event.target) && !menu.current?.contains(event.target)) setOpen(false);
    }
    reposition();
    window.addEventListener("resize", reposition);
    document.addEventListener("scroll", reposition, true);
    document.addEventListener("pointerdown", outside);
    document.addEventListener("focusin", outside);
    return () => {
      window.removeEventListener("resize", reposition);
      document.removeEventListener("scroll", reposition, true);
      document.removeEventListener("pointerdown", outside);
      document.removeEventListener("focusin", outside);
    };
  }, [open]);

  useEffect(() => { if (disabled || saving) setOpen(false); }, [disabled, saving]);
  useEffect(() => { if (open) menu.current?.querySelector(`#${CSS.escape(`${id}-option-${active}`)}`)?.scrollIntoView({ block: "nearest" }); }, [active, id, open]);

  async function select(index: number) {
    const option = options[index];
    if (saving || disabled || !option || option.unavailable) return;
    setOpen(false); setError(""); trigger.current?.focus();
    if (option.id === value) return;
    setSaving(true);
    try { await onChange(option.id); }
    catch (reason) { setError(`${errorText}: ${String(reason)}`); }
    finally { setSaving(false); }
  }
  function keyboard(event: KeyboardEvent<HTMLButtonElement>) {
    if (saving) return;
    if (event.key === "Tab") { setOpen(false); return; }
    if (event.key === "Escape" && open) { setOpen(false); event.stopPropagation(); return; }
    if (["ArrowDown", "ArrowUp", "Home", "End", "Enter", " ", "F4"].includes(event.key)) {
      event.preventDefault();
      if (!open) { setActive(event.key === "Home" ? 0 : event.key === "End" ? options.length - 1 : selected); setOpen(true); return; }
      if (event.key === "Enter" || event.key === " ") { void select(active); return; }
      if (event.key === "Home") setActive(0);
      else if (event.key === "End") setActive(options.length - 1);
      else if (event.key === "F4") setOpen(false);
      else setActive(index => Math.max(0, Math.min(options.length - 1, index + (event.key === "ArrowUp" ? -1 : 1))));
    } else if (event.key.length === 1 && !event.ctrlKey && !event.altKey && !event.metaKey) {
      event.preventDefault();
      const text = (Date.now() - search.current.time < 700 ? search.current.text : "") + event.key.toLocaleLowerCase();
      search.current = { text, time: Date.now() };
      const found = options.findIndex(option => option.name.toLocaleLowerCase().startsWith(text));
      if (found >= 0) { setActive(found); setOpen(true); }
    }
  }

  return <div className="vt-mic-picker">
    <button ref={trigger} type="button" className={`vt-mic-trigger ${open ? "is-open" : ""}`} role="combobox" aria-label={label} aria-haspopup="listbox" aria-controls={open ? id : undefined} aria-expanded={open} aria-activedescendant={open ? `${id}-option-${active}` : undefined} aria-busy={saving} aria-disabled={saving || undefined} disabled={disabled} onKeyDown={keyboard} onClick={() => { if (saving) return; setActive(selected); setOpen(current => !current); }}>
      <span className="vt-mic-trigger-icon"><Icon name={icon} size={16}/></span><span className="vt-mic-trigger-text">{saving ? savingText : currentName ?? options[selected]?.name}</span><Icon name="chevron-down" size={15}/>
    </button>
    {hint && <p className="vt-mic-hint">{hint}</p>}
    {error && <p className="vt-mic-error" role="alert">{error}</p>}
    {open && createPortal(<div ref={menu} className="vt-mic-menu" style={position}>
      <div className="vt-mic-menu-heading">{heading}{count && <span>{count}</span>}</div>
      <div role="listbox" id={id} aria-label={label}>
        {options.map((option,index) => <div role="option" id={`${id}-option-${index}`} aria-selected={option.id === value} aria-disabled={option.unavailable || undefined} key={option.id} className={`vt-mic-option ${active === index ? "is-active" : ""}`} onPointerMove={() => setActive(index)} onPointerDown={event => event.preventDefault()} onClick={() => void select(index)}>
          <span className="vt-mic-option-icon"><Icon name={icon} size={17}/></span><span className="vt-mic-option-label"><strong>{option.name}</strong>{option.detail && <small>{option.detail}</small>}</span>{option.id === value && <svg className="vt-mic-check" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" aria-hidden="true"><path d="m5 12 4 4L19 6"/></svg>}
        </div>)}
      </div>
      <div className="vt-mic-menu-foot">{emptyMessage ?? "↑ ↓ Elegir · Enter Confirmar · Esc Cerrar"}</div>
    </div>, document.body)}
  </div>;
}
