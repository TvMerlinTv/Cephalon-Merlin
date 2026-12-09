import { For } from 'solid-js';
import { CircleAlert, CircleCheck, Info, X } from 'lucide-solid';
import { toasts, dismissToast } from '../lib/toast.js';
import { t } from '../lib/i18n.js';

const ICON = { ok: CircleCheck, err: CircleAlert, info: Info };

export default function Toasts() {
  return (
    <div class="toasts" role="status" aria-live="polite">
      <For each={toasts()}>
        {(x) => {
          const Icon = ICON[x.kind] ?? Info;
          return (
            <div class={`toast toast-${x.kind}`}>
              <Icon size={16} />
              <span>{x.text}</span>
              <button class="icon-btn" onClick={() => dismissToast(x.id)} aria-label={t('Schließen')}>
                <X size={13} />
              </button>
            </div>
          );
        }}
      </For>
    </div>
  );
}
