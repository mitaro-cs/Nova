<script lang="ts">
  // Салют «Праздника» в полночь 1 января (один раз за год, не поверх фильма): белые и тёплые искры разлетаются из
  // шести точек, посередине «С Новым годом!». Только transform и opacity; через 7 с исчезает сам.
  let { done }: { done: () => void } = $props();
  let s = 11;
  const r = () => (s = (s * 16807) % 2147483647) / 2147483647;
  const bursts = Array.from({ length: 6 }, (_, b) => ({
    x: 14 + r() * 72,
    y: 14 + r() * 42,
    at: b * 0.75 + r() * 0.3,
    sparks: Array.from({ length: 22 }, (_, k) => {
      const a = (k / 22) * Math.PI * 2 + r() * 0.2;
      const d = 90 + r() * 90;
      return { dx: Math.cos(a) * d, dy: Math.sin(a) * d, warm: r() > 0.55 };
    }),
  }));
  $effect(() => {
    const t = setTimeout(done, 7000);
    return () => clearTimeout(t);
  });
</script>

<div class="salute" role="status" aria-live="polite">
  {#each bursts as b, i (i)}
    <div class="burst" style:left="{b.x}%" style:top="{b.y}%" style:--at="{b.at}s">
      {#each b.sparks as p, k (k)}<i class:warm={p.warm} style:--dx="{p.dx.toFixed(0)}px" style:--dy="{p.dy.toFixed(0)}px"></i>{/each}
    </div>
  {/each}
  <p>С Новым годом!</p>
</div>

<style>
  .salute { position: fixed; inset: 0; z-index: 90; pointer-events: none; overflow: hidden; background: #00000059; animation: veil 7s ease both; }
  @keyframes veil { 0%, 100% { opacity: 0; } 8%, 85% { opacity: 1; } }
  .burst { position: absolute; width: 0; height: 0; }
  i { position: absolute; left: -2px; top: -2px; width: 4px; height: 4px; border-radius: 50%; background: #fff; opacity: 0; animation: spark 1.7s cubic-bezier(0.15, 0.7, 0.3, 1) var(--at) both; }
  i.warm { background: #fff3dc; }
  @keyframes spark {
    0% { opacity: 1; transform: translate(0, 0) scale(1.4); }
    70% { opacity: 1; }
    100% { opacity: 0; transform: translate(var(--dx), calc(var(--dy) + 40px)) scale(0.6); }
  }
  p { position: absolute; left: 0; right: 0; top: 50%; margin: -0.6em 0 0; text-align: center; color: #fff; font-size: clamp(38px, 7vw, 96px); font-weight: 800; letter-spacing: -0.04em; text-shadow: 0 6px 40px #000; animation: words 7s cubic-bezier(0.22, 1, 0.36, 1) both; }
  @keyframes words { 0% { opacity: 0; transform: translateY(18px) scale(0.96); } 12%, 82% { opacity: 1; transform: none; } 100% { opacity: 0; } }
  :global(.no-motion) i { animation: none; }
</style>
