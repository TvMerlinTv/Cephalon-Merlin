// „Was ist neu" – erscheint einmal nach einem Update auf eine Version mit Neuerungen.
import { For } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { CalendarDays, Bell, Flame, Keyboard, LayoutGrid, ClipboardCopy, Search, Globe } from 'lucide-solid';
import { Logo } from './Icons.jsx';
import { onEscape } from '../lib/keys.js';
import { t } from '../lib/i18n.js';

/** Version, deren Neuerungen der Dialog zeigt. */
export const NEWS_VERSION = '0.3.0';

const NEWS = [
  [Globe, 'Weltstatus: Invasionen, Darvos Angebot, The Circuit, Deep/Temporal Archimedea und Events – alles direkt aus dem offiziellen Weltstatus.'],
  [Flame, 'Bei den Void-Spalten steht jetzt, wie viele Relikte du von jeder Ära hast. Der Relikt-Planer zeigt laufende Spalten und was Veredeln auf Radiant bringt.'],
  [Bell, 'Neue Benachrichtigung: Invasionen mit Katalysator, Reaktor, Forma, Adapter oder Waffenteilen.'],
  [CalendarDays, 'Startseite: neue Karte „Diese Woche“. Über „Anpassen“ lassen sich alle Karten ausblenden und sortieren.'],
  [Search, 'Strg+K kann jetzt mehr: Overlay testen, Design und Sprache wechseln, Datenordner öffnen, nach Updates suchen.'],
  [Keyboard, 'Strg+F springt ins Suchfeld der Seite, Alt+← oder die Maus-Seitentaste gehen eine Seite zurück.'],
  [ClipboardCopy, 'Inventar und Statistik lassen sich als Tabelle kopieren – direkt in Excel oder Google Sheets einfügen.'],
  [LayoutGrid, 'Kurze Rückmeldungen unten rechts (Sync fertig, kopiert …) und viele kleine Verbesserungen und Fehlerkorrekturen.'],
];

export default function WhatsNew(props) {
  onEscape(() => props.onClose());
  return (
    <div class="modal-backdrop" onClick={props.onClose}>
      <div class="modal welcome" role="dialog" aria-label={t('Neu in Version {v}', { v: NEWS_VERSION })} onClick={(e) => e.stopPropagation()}>
        <div class="welcome-head">
          <Logo size={48} />
          <div>
            <h3>{t('Neu in Version {v}', { v: NEWS_VERSION })}</h3>
            <p class="muted">{t('Das bisher größte Update von Cephalon Merlin.')}</p>
          </div>
        </div>
        <ul class="help-steps welcome-steps">
          <For each={NEWS}>
            {([icon, text]) => (
              <li>
                <Dynamic component={icon} size={18} />
                <span>{t(text)}</span>
              </li>
            )}
          </For>
        </ul>
        <div class="update-actions">
          <button class="btn btn-primary" onClick={props.onClose}>
            {t('Alles klar')}
          </button>
        </div>
      </div>
    </div>
  );
}
