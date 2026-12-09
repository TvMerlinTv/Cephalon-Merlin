// Kurze Rückmeldungen unten rechts ("Inventar aktualisiert", "Kopiert" …). Verschwinden von selbst.
import { createSignal } from 'solid-js';

const [toasts, setToasts] = createSignal([]);
export { toasts };
let next = 0;

/** kind: 'ok' | 'err' | 'info' */
export function toast(text, kind = 'ok', ms = kind === 'err' ? 6000 : 3000) {
  if (!text) return;
  const id = ++next;
  // Höchstens 4 gleichzeitig; dieselbe Meldung nicht doppelt stapeln
  setToasts((l) => [...l.filter((x) => x.text !== text).slice(-3), { id, text, kind }]);
  setTimeout(() => dismissToast(id), ms);
}

export const dismissToast = (id) => setToasts((l) => l.filter((x) => x.id !== id));
