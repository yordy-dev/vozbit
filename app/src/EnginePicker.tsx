import { ChoicePicker } from "./ChoicePicker";
import type { AppSettings, ModelStatus } from "./types";

type Engine = AppSettings["transcription_engine"];

export function isEngineReady(engine: Engine, model: ModelStatus | null) {
  if (!model) return false;
  return engine === "parakeet_ultra"
    ? Boolean(model.parakeet_available && model.parakeet_sha256_ok && model.parakeet_engine_available && model.parakeet_vad_sha256_ok)
    : Boolean(model.available && model.sha256_ok && model.engine_available && model.vad_sha256_ok);
}

const engines: { id: Engine; name: string }[] = [
  { id: "parakeet_ultra", name: "Parakeet Ultra" },
  { id: "whisper", name: "Whisper base" },
];

export function EnginePicker({ model, value, disabled, onChange, label = "Motor de voz desde Inicio" }: {
  label?: string;
  model: ModelStatus | null;
  value: Engine;
  disabled: boolean;
  onChange: (engine: Engine) => Promise<void>;
}) {
  const options = engines.map(engine => {
    const ready = isEngineReady(engine.id, model);
    return { ...engine, unavailable: !ready, detail: ready ? "Disponible en este equipo" : "Revisar archivos del motor" };
  });
  return <ChoicePicker options={options} value={value} disabled={disabled || !model} onChange={onChange}
    currentName={model ? undefined : "Comprobando motores…"} icon="chip" label={label} heading="MOTOR DE VOZ"
    savingText="Cambiando motor…" errorText="No se pudo cambiar el motor"/>;
}
