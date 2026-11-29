<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '$lib/ui/Icon.svelte';
  import type { IconName } from '$lib/ui/icons';

  // Ряд действий сериала (выбор владельца 29.11, вариант B «Где остановились + значки с подписями», макет An9NTiMwd4aeagEsTPWEkw):
  // белая главная кнопка в две строки - что включится и сколько осталось, с полоской хода; рядом круги с подписями -
  // частые отметки в одно нажатие; остальное - под «Ещё». На телефоне главная во всю ширину, круги ровно под ней
  // (а на телефоне у `slim` главная - в MobileHero, здесь остаются круги).
  type Go = { label: string; sub?: string | null; progress?: number | null; href?: string; onclick?: () => void; disabled?: boolean; wait?: boolean; icon?: IconName };
  type Act = { label: string; icon: IconName; on?: boolean; disabled?: boolean; onclick: () => void };
  let { go, acts, more }: { go: Go | null; acts: Act[]; more?: Snippet } = $props();
  let open = $state(false);
  const subId = `sa-sub-${Math.random().toString(36).slice(2, 8)}`;
  let popped = $state('');
  function hit(a: Act) {
    popped = '';
    requestAnimationFrame(() => (popped = a.label));
    a.onclick();
  }
</script>

{#snippet inner(g: Go)}
  <Icon name={g.icon ?? 'play'} size={18} />
  <span class="t"><b>{g.label}</b>{#if g.sub}<small id={subId}>{g.sub}</small>{/if}</span>
  {#if g.progress != null && g.progress > 0}<i class="bar" style:--p={Math.min(1, g.progress)} aria-hidden="true"></i>{/if}
{/snippet}

<div class="sa">
  {#if go}
    {#if go.href && !go.disabled}
      <a class="go" href={go.href} aria-label={go.label} aria-describedby={go.sub ? subId : undefined}>{@render inner(go)}</a>
    {:else}
      <button class="go" class:wait={go.wait} disabled={go.disabled} aria-busy={go.wait || undefined} aria-label={go.label} aria-describedby={go.sub ? subId : undefined} onclick={go.onclick}>{@render inner(go)}</button>
    {/if}
  {/if}
  <div class="ics">
    {#each acts as a (a.label)}
      <button class="ic" class:on={a.on} class:pop={popped === a.label} aria-pressed={a.on ?? undefined} disabled={a.disabled} onclick={() => hit(a)}>
        <span class="c"><Icon name={a.on && a.icon === 'plus' ? 'check' : a.icon} size={19} /></span><span class="l">{a.label}</span>
      </button>
    {/each}
    {#if more}
      <button class="ic" class:on={open} aria-expanded={open} onclick={() => (open = !open)}>
        <span class="c"><Icon name="dots" size={19} /></span><span class="l">Ещё</span>
      </button>
    {/if}
  </div>
  {#if more && open}<div class="more">{@render more()}</div>{/if}
</div>

<style>
  .sa { display: flex; flex-wrap: wrap; align-items: center; gap: 14px 20px; max-width: 100%; }
  .go {
    position: relative;
    display: inline-grid;
    grid-template-columns: auto auto;
    align-items: center;
    column-gap: 11px;
    min-height: 58px;
    padding: 9px 30px 9px 26px;
    border: 0;
    border-radius: 999px;
    overflow: hidden;
    background: #fff;
    color: #000;
    font: inherit;
    text-decoration: none;
    cursor: pointer;
    transition: transform 0.25s var(--ease, ease), opacity 0.2s;
  }
  .go:hover:not(:disabled) { transform: translateY(-1px); }
  .go:active:not(:disabled) { transform: scale(0.97); }
  .go:disabled { cursor: default; }
  .go.wait { animation: breathe 1.6s ease-in-out infinite; }
  @keyframes breathe { 50% { opacity: 0.6; } }
  .t { display: grid; gap: 2px; line-height: 1.3; text-align: left; }
  .t b { font-size: 16px; font-weight: 700; }
  .t small { font-size: 12.5px; font-weight: 600; color: #000000a6; white-space: nowrap; }
  .bar { position: absolute; left: 0; right: 0; bottom: 0; height: 3px; background: #0000001f; }
  .bar::after { content: ''; position: absolute; inset: 0; background: #000; opacity: 0.55; transform-origin: left; transform: scaleX(var(--p)); }
  .ics { display: flex; gap: 4px; }
  .ic { display: grid; justify-items: center; gap: 7px; width: 76px; padding: 0; border: 0; background: none; color: #ffffffcc; font: inherit; font-size: 12px; font-weight: 500; cursor: pointer; }
  .ic:disabled { opacity: 0.45; cursor: default; }
  .c { width: 48px; height: 48px; border-radius: 50%; display: grid; place-items: center; background: #ffffff1f; box-shadow: inset 0 0 0 1px #ffffff14; color: #fff; transition: background 0.2s, transform 0.25s var(--ease, ease), color 0.2s; }
  .ic:hover:not(:disabled) .c { background: #ffffff33; transform: translateY(-2px); }
  .ic:active:not(:disabled) .c { transform: scale(0.92); }
  .ic.on .c { background: #fff; color: #000; box-shadow: none; }
  .ic.on .l { color: #fff; }
  .ic.pop .c { animation: pop 0.35s var(--spring, cubic-bezier(0.34, 1.4, 0.5, 1)); }
  @keyframes pop { 40% { transform: scale(1.14); } }
  .l { text-align: center; line-height: 1.2; }
  .ic:focus-visible, .go:focus-visible { outline: 2px solid #fff; outline-offset: 3px; border-radius: 999px; }
  .more { flex-basis: 100%; min-width: 0; animation: down 0.25s var(--ease, ease) both; }
  @keyframes down { from { opacity: 0; transform: translateY(-6px); } }
  @media (max-width: 640px) {
    .sa { gap: 14px; }
    .go { flex: 1 1 100%; justify-content: center; }
    .ics { width: 100%; justify-content: space-between; }
    .ic { width: auto; flex: 1; }
  }
  :global(.no-motion) .go.wait, :global(.no-motion) .more { animation: none; }
</style>
