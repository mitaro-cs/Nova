import { chromium } from '@playwright/test';
import { test, expect } from './util-test';
import { env, url } from './util';

// Голос в комнате (29.11): два настоящих браузера с поддельным микрофоном (он пищит), один в наушниках, другой
// через динамики. Связь поднимается в обе стороны, голос доходит (собеседник «светится»), пока друг говорит -
// фильм тише (`nova-voice-duck`), выход из голоса закрывает связь.
test('голос: связь в обе стороны, речь доходит, фильм приглушается', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'два браузера с микрофоном - на компьютере');
  test.setTimeout(90000);
  const h = { 'x-fsfy': '1' };
  // Видео в комнате - по ссылке (само видео не нужно: проверяем голос).
  const link = (await (await page.request.post(url('/api/links'), { headers: h, data: { url: 'https://example.com/voice-test.mp4', label: 'Голос', duration: 600 } })).json()).id;
  const room = (await (await page.request.post(url('/api/rooms'), { headers: h, data: { linkId: link } })).json()).id as string;
  const login = `voice${Date.now().toString(36)}`, password = 'VoiceTest123';
  const made = await page.request.post(url('/api/admin/users'), { headers: h, data: { login, password, name: `Голос ${login.slice(-4)}`, role: 'viewer' } });
  expect(made.ok(), await made.text()).toBe(true);
  const browser = await chromium.launch({
    executablePath: process.env.PW_CHROMIUM || undefined,
    args: ['--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', '--autoplay-policy=no-user-gesture-required'],
  });
  try {
    const hostCtx = await browser.newContext({ storageState: 'e2e/.state.json', permissions: ['microphone'] });
    const viewCtx = await browser.newContext({ permissions: ['microphone'] });
    expect((await viewCtx.request.post(env().publicURL + '/api/auth/login', { headers: h, data: { login, password } })).ok()).toBe(true);
    await viewCtx.request.post(env().publicURL + '/api/me/consent', { headers: h, data: { version: 1 } });
    const viewerId = (await (await viewCtx.request.get(env().publicURL + '/api/me')).json()).user.profile.id as number;
    const inv = await page.request.post(url(`/api/rooms/${room}/invite`), { headers: h, data: { profileId: viewerId } });
    expect(inv.ok(), await inv.text()).toBe(true);

    const host = await hostCtx.newPage();
    const viewer = await viewCtx.newPage();
    await host.goto(url(`/room/${room}`));
    await viewer.goto(env().publicURL + `/room/${room}`);
    await viewer.evaluate(() => { (window as any).__duck = []; addEventListener('nova-voice-duck', (e) => (window as any).__duck.push((e as CustomEvent).detail.level)); });
    for (const [p, mode] of [[host, 'В наушниках'], [viewer, 'Через динамики']] as const) {
      const show = p.getByRole('button', { name: 'Показать чат', exact: true });
      if (await show.count()) await show.click();
      await p.getByRole('button', { name: /^Голос/ }).click();
      await p.getByRole('group', { name: 'Как вы слушаете?' }).getByRole('button', { name: new RegExp(mode) }).click();
      await expect(p.getByRole('button', { name: 'Выйти из голоса' })).toBeVisible();
    }
    // Связь - в обе стороны.
    await expect(host.locator(`.seats li[data-link="ok"]`)).toHaveCount(1, { timeout: 20000 });
    await expect(viewer.locator(`.seats li[data-link="ok"]`)).toHaveCount(1, { timeout: 20000 });
    // Поддельный микрофон пищит - собеседник «говорит» у другого, у зрителя фильм приглушается.
    await expect(viewer.locator('.seats li.talk')).not.toHaveCount(0, { timeout: 15000 });
    await expect.poll(() => viewer.evaluate(() => (window as any).__duck as number[]), { timeout: 15000 }).toContain(0.35);
    // Режим меняется на ходу, связь не рвётся.
    await host.getByRole('button', { name: 'В наушниках' }).click();
    await expect(host.getByRole('button', { name: 'Через динамики' })).toBeVisible();
    await expect(host.locator(`.seats li[data-link="ok"]`)).toHaveCount(1);
    // Выход из голоса: у собеседника связь пропадает.
    await viewer.getByRole('button', { name: 'Выйти из голоса' }).click();
    await expect(host.locator('.seats li[data-link="ok"]')).toHaveCount(0, { timeout: 10000 });
  } finally {
    await browser.close();
  }
});
