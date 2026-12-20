import { ChoicePicker } from "./ChoicePicker";
import type { AudioDevice } from "./types";

interface Props {
  devices: AudioDevice[];
  value: string;
  disabled?: boolean;
  label: string;
  onChange: (value: string) => Promise<void>;
}

export function MicrophonePicker({ devices, value, ...props }: Props) {
  const automatic = { id: "default", name: "Automático — Windows", detail: "Sigue el micrófono predeterminado" };
  const options = [automatic, ...devices.map(device => ({
    id: device.id,
    name: device.name,
    detail: device.is_default ? "Predeterminado de Windows" : "Dispositivo de entrada",
  }))];
  const preferredMissing = value !== "default" && !devices.some(device => device.id === value);
  return <ChoicePicker {...props} options={options} value={value} icon="mic"
    currentName={value === "default" || preferredMissing ? devices.find(device => device.is_default)?.name : undefined}
    heading="MICRÓFONO DE ENTRADA" count={`${devices.length} detectados`}
    hint={preferredMissing ? "El micrófono elegido está desconectado. Al volver, Vozbit lo seleccionará de nuevo." : undefined}
    emptyMessage={devices.length ? undefined : "Conecta un micrófono para ver más opciones."}
    savingText="Cambiando micrófono…" errorText="No se pudo cambiar el micrófono"/>;
}
