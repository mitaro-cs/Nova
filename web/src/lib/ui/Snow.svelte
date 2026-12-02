<script lang="ts">
  // Снег «Праздника»: редкие снежинки падают поверх родителя (родитель - position: relative/absolute и overflow: hidden).
  // Только transform и opacity, без JS в кадре; при «Анимации: выкл.» снежинки висят на месте.
  let { count = 40 }: { count?: number } = $props();
  let s = 7;
  const r = () => (s = (s * 16807) % 2147483647) / 2147483647;
  const flakes = Array.from({ length: 60 }, () => {
    const z = r();
    return { x: r() * 100, d: 2 + z * 3, o: 0.35 + z * 0.55, dx: (r() - 0.5) * 80, t: 9 + (1 - z) * 10, delay: r() * 18, y: r() * 90 };
  });
  const shown = $derived(flakes.slice(0, Math.min(count, flakes.length)));
</script>

<div class="snow" aria-hidden="true">
  {#each shown as f, i (i)}
    <i style:left="{f.x.toFixed(1)}%" style:width="{f.d.toFixed(1)}px" style:height="{f.d.toFixed(1)}px" style:opacity={f.o.toFixed(2)} style:--dx="{f.dx.toFixed(0)}px" style:--y="{f.y.toFixed(0)}%" style:animation-duration="{f.t.toFixed(1)}s" style:animation-delay="-{f.delay.toFixed(1)}s"></i>
  {/each}
</div>

<style>
  .snow { position: absolute; inset: 0; z-index: 2; overflow: hidden; pointer-events: none; contain: strict; }
  i { position: absolute; top: -12px; border-radius: 50%; background: #fff; will-change: transform; animation: fall linear infinite; }
  /* Высота родителя неизвестна: падаем на 120 % высоты экрана - на любом герое снежинка уходит за низ. */
  @keyframes fall { to { transform: translate3d(var(--dx), 120vh, 0); } }
  :global(.no-motion) i { animation: none; top: var(--y); }
</style>
