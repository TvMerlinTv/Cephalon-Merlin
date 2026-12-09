// Globale Suche (Strg+K): Seiten, Aktionen, Items aus der Item-Datenbank und von warframe.market.
// Pfeiltasten wählen, Enter öffnet, Esc schließt.
import { createEffect, createMemo, createResource, createSignal, For, onMount, Show } from 'solid-js';
import { Dynamic, Portal } from 'solid-js/web';
import { Search, Settings, RefreshCw, Package, Store, FileUp, ScanLine, Download, FolderOpen, FileText, Languages, Palette } from 'lucide-solid';
import { NAV } from './Sidebar.jsx';
import { loadMasteryDb } from '../lib/gamedb.js';
import { getItems } from '../lib/market.js';
import { searchList } from '../lib/search.js';
import { syncGame, importInventory } from '../lib/game.js';
import { onEscape } from '../lib/keys.js';
import { call, load, save } from '../lib/ipc.js';

const RECENT_KEY = 'cm.palette.recent.v1';
import { settings, setSettings } from '../lib/settings.js';
import { THEMES } from '../lib/theme.js';
import { toast } from '../lib/toast.js';
import { t, errText } from '../lib/i18n.js';

export default function CommandPalette(props) {
  onEscape(() => props.onClose());
  const [query, setQuery] = createSignal('');
  const [active, setActive] = createSignal(0);
  const [db] = createResource(() => loadMasteryDb().catch(() => null));
  const [market] = createResource(() => getItems().catch(() => []));
  let input;
  let listEl;
  onMount(() => input.focus());

  const run = (cmd, args, done) => () =>
    call(cmd, args)
      .then(() => done && toast(done))
      .catch((e) => toast(errText(e), 'err'));
  const commands = () => [
    ...NAV.map((n) => ({ group: 'Seiten', name: t(n.label), icon: n.icon, run: () => props.onNavigate(n.id) })),
    { group: 'Seiten', name: t('Einstellungen'), icon: Settings, run: () => props.onNavigate('settings') },
    { group: 'Aktionen', name: t('Mit Spiel synchronisieren'), icon: RefreshCw, run: () => syncGame() },
    { group: 'Aktionen', name: t('inventory.json importieren'), icon: FileUp, run: () => importInventory() },
    { group: 'Aktionen', name: t('Overlay testen: Belohnungen'), icon: ScanLine, run: run('overlay_test', { kind: 'rewards' }) },
    { group: 'Aktionen', name: t('Overlay testen: Relikt-Auswahl'), icon: ScanLine, run: run('overlay_test', { kind: 'selection' }) },
    { group: 'Aktionen', name: t('Nach Updates suchen'), icon: Download, run: run('update_check', undefined, t('Update-Prüfung gestartet')) },
    { group: 'Aktionen', name: t('Datenordner öffnen'), icon: FolderOpen, run: run('open_data_dir') },
    { group: 'Aktionen', name: t('Protokoll öffnen'), icon: FileText, run: run('open_log') },
    {
      group: 'Aktionen',
      name: settings.language === 'en' ? 'Sprache: Deutsch' : 'Language: English',
      icon: Languages,
      run: () => setSettings({ language: settings.language === 'en' ? 'de' : 'en' }),
    },
    ...THEMES.filter((th) => th.id !== settings.theme).map((th) => ({
      group: 'Design',
      name: `${t('Design:')} ${t(th.label)}`,
      icon: Palette,
      run: () => setSettings({ theme: th.id }),
    })),
  ];

  // Zuletzt geöffnete Items (max. 6) – erscheinen ohne Suchbegriff ganz oben
  const remember = (entry) => save(RECENT_KEY, [entry, ...load(RECENT_KEY, []).filter((x) => x.key !== entry.key)].slice(0, 6));
  const itemEntry = (item) => ({ group: 'Items', name: item.name, image: item.image, icon: Package, run: () => (remember({ key: `i:${item.id}` }), props.onItem({ item })) });
  const marketEntry = (m) => ({ group: 'Warframe Market', name: m.name, image: m.thumb, icon: Store, run: () => (remember({ key: `m:${m.slug}` }), props.onItem({ marketItem: m })) });
  const recent = createMemo(() => {
    const out = [];
    for (const { key } of load(RECENT_KEY, [])) {
      const id = key.slice(2);
      const e = key.startsWith('i:') ? db()?.items.find((x) => x.id === id) : (market() ?? []).find((x) => x.slug === id);
      if (e) out.push({ ...(key.startsWith('i:') ? itemEntry(e) : marketEntry(e)), group: 'Zuletzt geöffnet' });
    }
    return out;
  });

  const results = createMemo(() => {
    const q = query().trim();
    if (!q) return [...recent(), ...commands()];
    const out = searchList(commands(), q, 5);
    const items = searchList(db()?.items ?? [], q, 7);
    const names = new Set(items.map((i) => i.name));
    for (const item of items) out.push(itemEntry(item));
    const rest = (market() ?? []).filter((m) => !names.has(m.name));
    for (const m of searchList(rest, q, 7)) out.push(marketEntry(m));
    return out;
  });

  createEffect(() => {
    results();
    setActive(0);
  });
  const choose = (r) => {
    // erst ausführen, dann schließen: nach dem Schließen ist dieses Fenster (und seine props) abgebaut
    r.run();
    props.onClose();
  };
  const onKey = (e) => {
    const n = results().length;
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (!n) return;
      setActive((i) => (i + (e.key === 'ArrowDown' ? 1 : n - 1)) % n);
      queueMicrotask(() => listEl?.querySelector('.active')?.scrollIntoView({ block: 'nearest' }));
    } else if (e.key === 'Enter' && n) {
      e.preventDefault();
      choose(results()[active()]);
    }
  };

  return (
    <Portal>
      <div class="modal-backdrop" onClick={props.onClose}>
        <div class="modal palette" onClick={(e) => e.stopPropagation()}>
          <label class="search big">
            <Search size={17} />
            <input
              ref={input}
              value={query()}
              onInput={(e) => setQuery(e.currentTarget.value)}
              onKeyDown={onKey}
              placeholder={t('Seite, Item oder Aktion suchen …')}
              aria-label={t('Suchen')}
            />
            <kbd>Esc</kbd>
          </label>
          <ul class="palette-list" ref={listEl} role="listbox">
            <For each={results()}>
              {(r, i) => (
                <>
                  <Show when={i() === 0 || results()[i() - 1].group !== r.group}>
                    <li class="palette-group">{t(r.group)}</li>
                  </Show>
                  <li>
                    <button classList={{ active: active() === i() }} onMouseMove={() => setActive(i())} onClick={() => choose(r)} role="option" aria-selected={active() === i()}>
                      {r.image ? <img src={r.image} alt="" loading="lazy" /> : <Dynamic component={r.icon} size={18} />}
                      <span>{r.name}</span>
                    </button>
                  </li>
                </>
              )}
            </For>
            <Show when={!results().length}>
              <li class="palette-empty muted">{db.loading || market.loading ? t('Lade Daten …') : t('Nichts gefunden.')}</li>
            </Show>
          </ul>
          <div class="palette-foot muted small">
            <span>
              <kbd>↑</kbd> <kbd>↓</kbd> {t('wählen')}
            </span>
            <span>
              <kbd>Enter</kbd> {t('öffnen')}
            </span>
          </div>
        </div>
      </div>
    </Portal>
  );
}
