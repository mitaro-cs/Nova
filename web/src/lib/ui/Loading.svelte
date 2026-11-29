<script lang="ts">
  import Logo from './Logo.svelte';
  let { label = 'Загружаем историю', compact = false }: { label?: string; compact?: boolean } = $props();
</script>
<!-- Загрузка (29.11, просьба владельца): только знак, без надписей («Открываем историю» и т.п. читались как
     непонятные сообщения); подпись - для экранного диктора. Появляется через 0,35 с: быстрая загрузка не мелькает. -->
<div class="loading" class:compact role="status" aria-live="polite">
  <div class="symbol" aria-hidden="true"><i></i><i></i><span><Logo /></span></div>
  <span class="sr">{label}</span>
</div>
<style>
  .loading { display: grid; justify-items: center; gap: 20px; padding: 40px 16px; color: #ddd; animation: appear .3s ease-out .35s both; }
  @keyframes appear { from { opacity: 0; } }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); white-space: nowrap; }
  .symbol { position: relative; width: 90px; height: 90px; display: grid; place-items: center; }
  .symbol > i { position: absolute; inset: 0; border: 1px solid #ffffff18; border-top-color: #fff; border-radius: 50%; animation: orbit 1.8s linear infinite; }
  .symbol > i:nth-child(2) { inset: 10px; border-top-color: transparent; border-right-color: #ffffff70; animation-direction: reverse; animation-duration: 2.4s; }
  .symbol span { width: 38px; overflow: hidden; animation: glow 2s ease-in-out infinite; }
  .symbol :global(.word) { display: none; }
  .compact { display: flex; justify-content: flex-start; padding: 12px 0; gap: 10px; } .compact .symbol { width: 24px; height: 24px; } .compact .symbol span { display: none; } .compact .symbol > i:nth-child(2) { inset: 4px; }
  @keyframes orbit { to { transform: rotate(360deg); } } @keyframes glow { 50% { opacity: .3; } }
  :global(.no-motion) .loading, :global(.no-motion) .loading i, :global(.no-motion) .symbol span { animation: none; }
</style>
