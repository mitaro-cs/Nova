// «Разговор» с Nova (28.11): хозяин пишет простыми словами - разбираем по словам, без ИИ и без интернета, как «Спросите Nova».
// Разобранное намерение выполняет `Talk.svelte` обычными запросами управления.
export type Intent =
  | { kind: 'watching' }
  | { kind: 'who'; q: string }
  | { kind: 'add' }
  | { kind: 'invite' }
  | { kind: 'reg'; open: boolean }
  | { kind: 'seats'; n: number }
  | { kind: 'update' }
  | { kind: 'server' }
  | { kind: 'backup' }
  | { kind: 'cache' }
  | { kind: 'todo' }
  | { kind: 'settings'; page: string | null }
  | { kind: 'help' };

const low = (s: string) => s.toLowerCase().replaceAll('ё', 'е').replace(/[«»"'?!.,]/g, ' ').replace(/\s+/g, ' ').trim();

/** Слова → пункт настроек. */
const PAGE_WORDS: [RegExp, string][] = [
  [/почт|smtp|письм/, 'security'],
  [/два шага|безопасн/, 'security'],
  [/интернет|адрес|cloudpub|туннел/, 'net'],
  [/постер|описани|tmdb|кинопоиск|imdb/, 'meta'],
  [/ffmpeg|ночн|перекодир/, 'player'],
  [/тем[ауы] недели|витрин/, 'showcase'],
  [/просьб/, 'wishes'],
  [/папк/, 'folders'],
  [/зрител|пользовател|аккаунт/, 'people'],
  [/вход|журнал/, 'logins'],
  [/статистик|показател/, 'stats'],
  [/rutube|vk|сайт|ссылк/, 'video'],
];

export function parse(text: string): Intent {
  const s = low(text);
  if (!s) return { kind: 'help' };
  const who = s.match(/кто (?:уже )?(?:смотрел[аи]?|видел[аи]?|посмотрел[аи]?) (.+)/);
  if (who && who[1].trim().length >= 2) return { kind: 'who', q: who[1].trim() };
  if (/кто (?:сейчас )?смотрит|кто сейчас|кто онлайн|кто в nova/.test(s)) return { kind: 'watching' };
  const seats = s.match(/(\d+)\s*мест|мест[а]?\s*(\d+)/);
  if (seats) return { kind: 'seats', n: Number(seats[1] ?? seats[2]) };
  if (/регистрац/.test(s)) {
    if (/закр|выключ|останов|запрет/.test(s)) return { kind: 'reg', open: false };
    if (/откр|включ|разреш/.test(s)) return { kind: 'reg', open: true };
  }
  if (/позов|пригла|позвать|ссылк[уа] для|новог[оа] зрител/.test(s)) return { kind: 'invite' };
  if (/обнов/.test(s)) return { kind: 'update' };
  if (/копи[юя] баз|бэкап|резервн/.test(s)) return { kind: 'backup' };
  if (/кэш|кеш/.test(s)) return { kind: 'cache' };
  if (/добав|загруз|закин/.test(s)) return { kind: 'add' };
  if (/как дела|сервер|работает|состояни|нагрузк|диск|процессор/.test(s)) return { kind: 'server' };
  if (/дела|что нового|что случил|что требует|что нужно/.test(s)) return { kind: 'todo' };
  for (const [re, page] of PAGE_WORDS) if (re.test(s)) return { kind: 'settings', page };
  if (/настро/.test(s)) return { kind: 'settings', page: null };
  return { kind: 'help' };
}

export const SUGGESTIONS = ['Кто сейчас смотрит?', 'Что нового?', 'Как дела у сервера?', 'Позови нового зрителя', 'Закрой регистрацию', 'Сделай копию базы', 'Покажи настройки'];
