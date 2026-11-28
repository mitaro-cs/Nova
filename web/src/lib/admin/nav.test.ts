import { describe, expect, it } from 'vitest';
import { PAGES, resolve } from './nav';

describe('«Управление»: стол, разговор, настройки', () => {
  it('без адреса - монтажный стол', () => {
    expect(resolve(null, null)).toEqual({ view: 'desk', page: null });
    expect(resolve('summary', 'now')).toEqual({ view: 'desk', page: null });
  });
  it('прежние адреса ведут на пункт настроек', () => {
    expect(resolve('folders', null)).toEqual({ view: 'settings', page: 'folders' });
    expect(resolve('wishes', null)).toEqual({ view: 'settings', page: 'wishes' });
    expect(resolve('settings', null, null)).toEqual({ view: 'settings', page: null });
    expect(resolve('version', null)).toEqual({ view: 'settings', page: 'update' });
    expect(resolve('viewers', 'signup')).toEqual({ view: 'settings', page: 'signup' });
    expect(resolve('system', 'net')).toEqual({ view: 'settings', page: 'net' });
    expect(resolve('summary', 'stats')).toEqual({ view: 'settings', page: 'stats' });
  });
  it('пункт настроек по адресу, неизвестный - список', () => {
    expect(resolve('settings', null, 'meta')).toEqual({ view: 'settings', page: 'meta' });
    expect(resolve('settings', null, 'nope')).toEqual({ view: 'settings', page: null });
  });
  it('разговор и мастер - отдельно', () => {
    expect(resolve('talk', null).view).toBe('talk');
    expect(resolve('setup', null).view).toBe('setup');
  });
  it('у пунктов разные id и есть пояснение', () => {
    expect(new Set(PAGES.map((p) => p.id)).size).toBe(PAGES.length);
    for (const p of PAGES) expect(p.hint.length).toBeGreaterThan(10);
  });
});
