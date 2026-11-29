import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test, expect } from './util-test';
import { url } from './util';

// Конец серии по ссылке (29.11, «не наладил пропуск титров и переход на следующую серию»): в хвосте - карточка
// «Следующая серия» с отсчётом, по нулю сама включается следующая серия с начала.
test('серия по ссылке: карточка «Следующая серия» и переход сам', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'настоящее видео - на компьютере');
  test.setTimeout(90000);
  const dir = mkdtempSync(join(tmpdir(), 'nova-next-'));
  const file = join(dir, 'ep.mp4');
  execFileSync('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc2=size=320x180:rate=12:duration=90', '-c:v', 'libx264', '-preset', 'ultrafast', '-pix_fmt', 'yuv420p', file]);
  const clip = readFileSync(file);
  rmSync(dir, { recursive: true, force: true });
  const h = { 'x-fsfy': '1' };
  const ids: number[] = [];
  for (const e of [1, 2]) {
    const r = await page.request.post(url('/api/links'), { headers: h, data: { url: `https://example.com/next-${Date.now()}-${e}.mp4`, extId: 'tt1196946', season: 7, episode: e, label: `Менталист, 7 сезон, ${e} серия` } });
    ids.push((await r.json()).id);
  }
  await page.route('**/api/links/*/stream/p?*', (route) => {
    const range = /bytes=(\d+)-(\d*)/.exec(route.request().headers().range ?? '');
    const start = Number(range?.[1] ?? 0), end = range?.[2] ? Number(range[2]) : clip.length - 1;
    return route.fulfill({ status: range ? 206 : 200, contentType: 'video/mp4', headers: { 'accept-ranges': 'bytes', 'content-length': String(end - start + 1), ...(range ? { 'content-range': `bytes ${start}-${end}/${clip.length}` } : {}) }, body: clip.subarray(start, end + 1) });
  });
  await page.goto(url(`/watch/link/${ids[0]}`));
  const video = page.locator('video');
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.readyState), { timeout: 20000 }).toBeGreaterThanOrEqual(2);
  await video.evaluate((v: HTMLVideoElement) => { v.muted = true; v.currentTime = v.duration - 22; void v.play(); });
  await expect(page.getByRole('button', { name: /Следующая серия · \d+/ })).toBeVisible({ timeout: 15000 });
  await expect(page).toHaveURL(new RegExp(`/watch/link/${ids[1]}`), { timeout: 20000 });
  await expect.poll(() => video.evaluate((v: HTMLVideoElement) => v.currentTime)).toBeLessThan(10);
});
