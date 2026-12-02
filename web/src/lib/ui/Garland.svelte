<script lang="ts">
  // Гирлянда «Праздника» над шапкой: провод провисает дугами, тёплые лампочки мягко мерцают по очереди (только opacity).
  // Лампочки - в процентах ширины, поэтому раскладка не зависит от окна; на узком экране видна каждая вторая.
  const SEG = 6;
  const PER = 6;
  const SAG = 9;
  const top = (t: number) => 3 + 4 * SAG * t * (1 - t);
  const bulbs = Array.from({ length: SEG * PER - 1 }, (_, k) => {
    const u = ((k + 1) / (SEG * PER)) * SEG;
    return { x: ((k + 1) / (SEG * PER)) * 100, y: top(u - Math.floor(u)), delay: (k % 5) * 0.52 };
  });
  const wire = Array.from({ length: SEG }, (_, k) => `Q${(k + 0.5) * (1000 / SEG)} ${3 + 2 * SAG} ${(k + 1) * (1000 / SEG)} 3`).join(' ');
</script>

<div class="garland" aria-hidden="true">
  <svg viewBox="0 0 1000 24" preserveAspectRatio="none"><path d="M0 3 {wire}" /></svg>
  {#each bulbs as b, i (i)}<i style:left="{b.x.toFixed(2)}%" style:top="{b.y.toFixed(1)}px" style:animation-delay="-{b.delay.toFixed(2)}s"></i>{/each}
</div>

<style>
  .garland { position: absolute; left: 0; right: 0; top: env(safe-area-inset-top); height: 24px; z-index: -1; pointer-events: none; }
  svg { position: absolute; inset: 0; width: 100%; height: 100%; overflow: visible; }
  path { fill: none; stroke: #ffffff3d; stroke-width: 1.2; vector-effect: non-scaling-stroke; }
  i { position: absolute; width: 6px; height: 9px; margin-left: -3px; border-radius: 50% 50% 45% 45%; background: #fff3dc; animation: glow 2.6s ease-in-out infinite; }
  /* Свечение - отдельный слой с радиальным градиентом, мерцает прозрачностью (не box-shadow и не filter). */
  i::after { content: ''; position: absolute; left: 50%; top: 50%; width: 30px; height: 30px; margin: -15px; border-radius: 50%; background: radial-gradient(#fff3dc59, #fff3dc00 70%); animation: inherit; }
  @keyframes glow { 50% { opacity: 0.4; } }
  @media (max-width: 640px) { i:nth-of-type(even) { display: none; } }
  :global(.no-motion) i { animation: none; }
</style>
