// Weitere Weltstatus-Bereiche: Invasionen, Darvos Angebot, The Circuit, Archimedea, Events.
// Alles kommt fertig aufbereitet aus dem Rust-Teil (world.rs) – hier nur die Anzeige.
import { createMemo, createResource, createSignal, For, Show } from 'solid-js';
import { Check, ChevronDown, ChevronRight, CircleDot, FlaskConical, Hourglass, PartyPopper, ShoppingBag, Sparkles, Swords } from 'lucide-solid';
import { world, countdown, now } from '../lib/world.js';
import { game } from '../lib/game.js';
import { loadMasteryDb, evaluate } from '../lib/gamedb.js';
import { Plat } from './Icons.jsx';
import { t, num } from '../lib/i18n.js';
import { load, save } from '../lib/ipc.js';
import '../world-extras.css';

const live = (x) => !!x && new Date(x.expiry).getTime() > now();

/** Klappbarer Kasten (Zustand pro Bereich gemerkt). */
const OPEN_KEY = 'cm.worldextras.open.v1';
const [openState, setOpenState] = createSignal(load(OPEN_KEY, {}));
function Box(props) {
  const open = () => openState()[props.id] ?? props.defaultOpen ?? true;
  const toggle = () => {
    const next = { ...openState(), [props.id]: !open() };
    setOpenState(next);
    save(OPEN_KEY, next);
  };
  return (
    <section class="wx-box">
      <div class="wx-head">
        <button class="wx-toggle" onClick={toggle} aria-expanded={open()}>
          {open() ? <ChevronDown size={15} /> : <ChevronRight size={15} />}
          {props.icon}
          <h3>{props.title}</h3>
        </button>
        {props.extra}
      </div>
      <Show when={open()}>
        <div class="wx-body">{props.children}</div>
      </Show>
    </section>
  );
}

function Rewards(props) {
  return (
    <span class="wx-rewards">
      <For each={props.list} fallback={<span class="muted">–</span>}>
        {(r) => (
          <span class="wx-reward" classList={{ rare: r.rare }}>
            {r.count > 1 ? `${r.count}× ` : ''}
            {r.name}
          </span>
        )}
      </For>
    </span>
  );
}

// ---------- Invasionen ----------
export const rareInvasions = () => (world.invasions ?? []).filter((i) => [...i.attackerReward, ...i.defenderReward].some((r) => r.rare));

export function Invasions() {
  const [onlyRare, setOnlyRare] = createSignal(load('cm.invasions.rare', false));
  const list = () => (onlyRare() ? rareInvasions() : world.invasions ?? []);
  const toggleRare = () => {
    setOnlyRare(!onlyRare());
    save('cm.invasions.rare', onlyRare());
  };
  return (
    <Show when={(world.invasions ?? []).length}>
      <Box
        id="invasions"
        icon={<Swords size={15} />}
        title={t('Invasionen')}
        extra={
          <label class="check wx-filter" title={t('Nur Invasionen mit Katalysator, Reaktor, Forma, Adapter oder Waffenteilen')}>
            <input type="checkbox" checked={onlyRare()} onChange={toggleRare} /> {t('Nur wertvolle')}
          </label>
        }
      >
        <ul class="wx-list">
          <For each={list()} fallback={<li class="muted small">{t('Gerade keine Invasion mit wertvoller Belohnung.')}</li>}>
            {(inv) => (
              <li class="wx-inv">
                <div class="wx-inv-head">
                  <b>{inv.node}</b>
                  <span class="muted small">
                    {inv.attacker} vs. {inv.defender}
                  </span>
                </div>
                <div class="wx-inv-sides">
                  <Show when={inv.attackerReward.length} fallback={<span class="muted small">{t('nur Gegenseite')}</span>}>
                    <Rewards list={inv.attackerReward} />
                  </Show>
                  <Rewards list={inv.defenderReward} />
                </div>
                <div class="wx-bar" title={`${inv.attacker} ${num(inv.completion)} % · ${inv.defender} ${num(Math.round((100 - inv.completion) * 10) / 10)} %`}>
                  <span style={{ width: `${inv.completion}%` }} />
                </div>
              </li>
            )}
          </For>
        </ul>
      </Box>
    </Show>
  );
}

// ---------- Darvo ----------
export function DarvoDeal() {
  const soldOut = () => world.deal && world.deal.sold >= world.deal.total;
  return (
    <Show when={live(world.deal)}>
      <Box
        id="darvo"
        icon={<ShoppingBag size={15} />}
        title={t('Darvos Angebot')}
        extra={<span class="wx-time">{countdown(world.deal.expiry)}</span>}
      >
        <div class="wx-deal">
          <b>{world.deal.item}</b>
          <span class="wx-deal-price">
            <s class="muted">{world.deal.original}</s> {world.deal.price} <Plat size={12} /> <em>−{world.deal.discount} %</em>
          </span>
          <span class="muted small" classList={{ 'wx-soldout': soldOut() }}>
            {soldOut() ? t('Ausverkauft') : t('{a} von {b} verkauft', { a: num(world.deal.sold), b: num(world.deal.total) })}
          </span>
        </div>
      </Box>
    </Show>
  );
}

// ---------- The Circuit ----------
export function Circuit() {
  const [db] = createResource(() => loadMasteryDb().catch(() => null));
  // Warframes der Woche: schon gemeistert?
  const mastered = createMemo(() => {
    const out = new Set();
    if (!db() || !game.inventory) return out;
    for (const item of db().items) if (evaluate(item, game.inventory).status === 'mastered') out.add(item.name.toLowerCase());
    return out;
  });
  return (
    <Show when={live(world.circuit)}>
      <Box id="circuit" icon={<CircleDot size={15} />} title={t('The Circuit (Duviri)')} extra={<span class="wx-time">{countdown(world.circuit.expiry)}</span>}>
        <div class="wx-circuit">
          <div>
            <small class="muted">{t('Normal – Warframes')}</small>
            <div class="wx-chips">
              <For each={world.circuit.normal}>
                {(n) => (
                  <span class="wx-chip" classList={{ done: mastered().has(n.toLowerCase()) }} title={mastered().has(n.toLowerCase()) ? t('Schon gemeistert') : undefined}>
                    <Show when={mastered().has(n.toLowerCase())}>
                      <Check size={11} />
                    </Show>
                    {n}
                  </span>
                )}
              </For>
            </div>
          </div>
          <div>
            <small class="muted">{t('Steel Path – Incarnon-Adapter')}</small>
            <div class="wx-chips">
              <For each={world.circuit.hard}>{(n) => <span class="wx-chip sp">{n}</span>}</For>
            </div>
          </div>
        </div>
      </Box>
    </Show>
  );
}

// ---------- Archimedea ----------
const ARCH = { deep: 'Deep Archimedea', temporal: 'Temporal Archimedea', other: 'Archimedea' };

function Named(props) {
  return (
    <span class={`wx-chip ${props.class ?? ''}`} title={props.n.desc || undefined}>
      {props.n.name}
    </span>
  );
}

export function Archimedea() {
  return (
    <For each={(world.archimedea ?? []).filter(live)}>
      {(a) => (
        <Box id={`arch-${a.kind}`} defaultOpen={false} icon={a.kind === 'temporal' ? <Hourglass size={15} /> : <FlaskConical size={15} />} title={t(ARCH[a.kind])} extra={<span class="wx-time">{countdown(a.expiry)}</span>}>
          <ol class="wx-arch">
            <For each={a.missions}>
              {(m) => (
                <li>
                  <div>
                    <b>{m.missionType}</b> <span class="muted">· {m.faction}</span>
                  </div>
                  <Show when={m.deviation}>
                    <div class="wx-arch-row">
                      <small class="muted">{t('Abweichung')}</small>
                      <Named n={m.deviation} class="dev" />
                    </div>
                  </Show>
                  <div class="wx-arch-row">
                    <small class="muted">{t('Risiken')}</small>
                    <For each={m.risks}>{(r) => <Named n={r} />}</For>
                    <For each={m.hardRisks.filter((r) => !m.risks.some((x) => x.name === r.name))}>{(r) => <Named n={r} class="sp" />}</For>
                  </div>
                </li>
              )}
            </For>
          </ol>
          <Show when={a.variables.length}>
            <div class="wx-arch-row wx-arch-vars">
              <small class="muted">{t('Persönliche Modifikatoren')}</small>
              <For each={a.variables}>{(v) => <Named n={v} />}</For>
            </div>
          </Show>
          <p class="muted small wx-note">{t('Orange: nur in der Elite-Stufe. Mit der Maus über einen Eintrag fahren für die Beschreibung.')}</p>
        </Box>
      )}
    </For>
  );
}

// ---------- Events ----------
export function Events() {
  return (
    <Show when={(world.events ?? []).filter(live).length}>
      <Box id="events" icon={<PartyPopper size={15} />} title={t('Events')}>
        <ul class="wx-list">
          <For each={(world.events ?? []).filter(live)}>
            {(e) => (
              <li class="wx-event">
                <div class="wx-inv-head">
                  <b>{e.name}</b>
                  <span class="wx-time">{countdown(e.expiry)}</span>
                </div>
                <Show when={e.tooltip || e.node}>
                  <div class="muted small">{[e.tooltip, e.node].filter(Boolean).join(' · ')}</div>
                </Show>
                <Show when={e.progress != null}>
                  <div class="wx-bar wx-bar-event" title={`${num(e.progress)} %`}>
                    <span style={{ width: `${e.progress}%` }} />
                  </div>
                </Show>
                <Show when={e.rewards.length}>
                  <div class="wx-ev-rewards">
                    <Sparkles size={12} /> <Rewards list={e.rewards.map((r) => ({ ...r, rare: true }))} />
                  </div>
                </Show>
              </li>
            )}
          </For>
        </ul>
      </Box>
    </Show>
  );
}
