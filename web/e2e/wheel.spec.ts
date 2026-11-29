import { test, expect } from './util-test';
import { url } from './util';

// Колесо мыши над лентой «Топ-10» листает страницу вниз (лента запирала прокрутку: `overscroll-behavior: contain` по обеим осям).
test('колесо над «Топ-10» листает страницу', async ({ page }) => {
  test.skip(test.info().project.name !== 'desktop', 'колесо мыши - компьютер');
  await page.route('**/api/top/week', async (r) => {
    const lib = await (await page.request.get(url('/api/library'))).json();
    await r.fulfill({ json: lib.items.slice(0, 8).map((card: unknown, i: number) => ({ card, viewers: 9 - i })) });
  });
  await page.goto(url('/'));
  const row = page.locator('.top10 ol').first();
  await row.scrollIntoViewIfNeeded();
  const box = (await row.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  const before = await page.evaluate(() => scrollY);
  await page.mouse.wheel(0, 500);
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(before + 200);
});
