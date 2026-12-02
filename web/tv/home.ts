// Главная, «Фильмы», «Сериалы»: герой и ряды (те же правила, что у сайта - lib/library.ts).

import type { Card } from '../src/lib/types';
import { featured, ofTab, shelves, type Tab } from '../src/lib/library';
import { bar, library, sections, type Screen } from './app';
import { poster, wide } from './cards';
import { esc, meta } from './util';

// «Праздник» (02.12.2026): снег на баннере главной с 1 декабря по 14 января, выключатель - тот же `nova-holiday`, что на
// сайте. На ТВ только здесь и только 24 снежинки: Tizen слабый.
function festive(): boolean {
  const d = new Date();
  let off = false;
  try {
    off = localStorage.getItem('nova-holiday') === 'off';
  } catch (e) {
    /* без хранилища - включено */
  }
  return !off && (d.getMonth() === 11 || (d.getMonth() === 0 && d.getDate() <= 14));
}

function snow(): string {
  if (!festive()) return '';
  let s = 7;
  const r = () => (s = (s * 16807) % 2147483647) / 2147483647;
  let h = '<div class="snow">';
  for (let i = 0; i < 24; i++) {
    const z = r();
    const d = (0.25 + z * 0.3).toFixed(2);
    h += '<i style="left:' + (r() * 100).toFixed(1) + '%;width:' + d + 'rem;height:' + d + 'rem;opacity:' + (0.35 + z * 0.55).toFixed(2) +
      ';animation-duration:' + (9 + (1 - z) * 10).toFixed(1) + 's;animation-delay:-' + (r() * 18).toFixed(1) + 's"></i>';
  }
  return h + '</div>';
}

function hero(c: Card): string {
  const art = c.backdrop || c.posterLarge || c.poster;
  const play = c.status === 'watching' && c.resume ? 'Продолжить' : 'Смотреть';
  return (
    '<section class="hero"' + (art ? ' style="background-image:url(' + esc(art) + ')"' : '') + '>' +
    '<div class="shade"></div>' + snow() + '<div class="info">' +
    '<h1>' + esc(c.title) + '</h1>' +
    '<p class="meta">' + esc(meta(c)) + '</p>' +
    (c.overview ? '<p class="ov">' + esc(c.overview) + '</p>' : '') +
    '<div class="btns">' +
    '<a class="f btn pri" data-first data-k="hero-play" data-href="/title/' + c.id + '">' + esc(play) + '</a>' +
    '<a class="f btn" data-k="hero-more" data-href="/title/' + c.id + '">Подробнее</a>' +
    '</div></div></section>'
  );
}

export function row(key: string, title: string, items: Card[], wideCards: boolean): string {
  let h = '<section class="sec"><h2>' + esc(title) + '</h2><div class="track">';
  for (let i = 0; i < items.length; i++) h += wideCards ? wide(items[i], key + '-') : poster(items[i], key + '-');
  return h + '</div></section>';
}

export function homeScreen(tab: Tab): Screen {
  return async (root) => {
    const lib = await library(true);
    const items = ofTab(lib.items, tab);
    if (!items.length) {
      root.innerHTML = bar('home') + sections(tab) + '<div class="empty">В этом разделе пока ничего нет</div>';
      return;
    }
    const top = featured(items, 1)[0] || items[0];
    let h = bar('home') + sections(tab) + hero(top) + '<div class="rows">';
    const list = shelves(items, lib.recent, tab);
    for (let i = 0; i < list.length; i++) {
      const s = list[i];
      h += row(s.key, s.title, s.items, s.key === 'continue');
    }
    root.innerHTML = h + '</div>';
  };
}
