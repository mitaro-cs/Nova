<script lang="ts">
  import { goto } from '$app/navigation';
  import { untrack } from 'svelte';
  import type { Snippet } from 'svelte';
  import { api } from '$lib/api';
  import { clock } from '$lib/fmt';
  import { forgetCatalog } from '$lib/catalog.svelte';
  import { extChanged } from '$lib/discover/sheet.svelte';
  import { noteOwnSave, progressSync } from '$lib/progressSync.svelte';
  import type { FileItem, PlayInfo, TitleDetail } from '$lib/types';
  import Controls from './Controls.svelte';
  import Overlay from './Overlay.svelte';
  import Panels from './Panels.svelte';
  import { heightLabel } from './codecs';
  import { defaultAudioTrack } from './audio-default';
  import { createHlsEngine, type HlsEngine, type Level } from './engine/hls';
  import { createLinkEngine } from './engine/link';
  import { createNativeEngine, type NativeEngine } from './engine/native';
  import { keyAction } from './input';
  import { levels as ladderOf } from './levels';
  import { nativeLevels } from './native-master';
  import { buildChain, detectCaps, type Quality, type Step } from './plan';
  import { createProgress, elsewherePosition } from './progress';
  import { levelLabel, qualityName, qualityTier } from './quality-label';
  import { createVolumeControl } from './volume';
  import EndScreen from './EndScreen.svelte';
  import { numbers } from './title';
  import Icon from '$lib/ui/Icon.svelte';
  import { loadCatalog } from '$lib/catalog.svelte';
  import { marksChanged } from '$lib/discover/sheet.svelte';
  import MomentSheet from './MomentSheet.svelte';
  import { loadPrefs, matchTrack, nightSaved, saveNight, savePrefs } from './memory';
  import { browserName, reportEvent } from './report';
  import { PlaySession, type Engine, type PlayEvent } from './session.svelte';
  import { inCredits as inCreditsAt, inIntro as inIntroAt, nearEnd, NextEpisode } from './skip.svelte';
  import { forgetSpeed, measureSpeed, startQuality } from './speed';
  import { needsSeek, remotePosition, type PlayerSync } from './sync';
  import { loadSubtitles, savedLook, saveLook, type SubLook } from './tracks';
  import { cueAt, type Cue } from './vtt';

  // Плеер: оболочка над модулями. Режим воспроизведения выбирает цепочка (`plan.ts`), ход ведёт
  // `PlaySession` (переход к запасному режиму с того же места, снижение качества при зависании),
  // а здесь - только то, что видит и делает зритель: управление, меню, клавиши, жесты, комната.
  // `src` - видео не с компьютера хоста (Rutube, VK, свой сайт, прямая ссылка - поток через сервер):
  // тот же плеер, без субтитров и озвучек.
  let {
    fileId = 0,
    src = null,
    onfail,
    sync = null,
    sidebar = false,
    alts = [],
    onalt,
    onwrong,
    expect = null,
    nextSource = null,
    nextPending = false,
    onnext,
    onfinish,
    onNearEnd,
    marks = [],
    children,
  }: {
    fileId?: number;
    /** `linkId` - ссылка, у которой сохраняем место; `start` - откуда начать (где остановился). */
    src?: { url: string; hls: boolean; dash?: boolean; title: string; linkId?: number; start?: number; season?: number | null; episodeNo?: number | null; series?: string | null } | null;
    /** Следующую серию по ссылке ещё ищем. */
    nextPending?: boolean;
    onfail?: () => void;
    sync?: PlayerSync | null;
    sidebar?: boolean;
    /** Видео по ссылке: другие видео этого фильма (другая озвучка) - меню «Озвучка». */
    alts?: { id: number; label: string }[];
    onalt?: (id: number) => void;
    /** Видео по ссылке оказалось не тем фильмом - убрать источник и взять следующий. */
    onwrong?: () => void;
    /** Длительность фильма (с): видео заметно короче или длиннее - похоже, это не он. */
    expect?: number | null;
    nextSource?: { id: number; title: string } | null;
    onnext?: () => void;
    onfinish?: () => void;
    onNearEnd?: () => void;
    /** Комната: реакции зала отметками на полосе перемотки. */
    marks?: { position: number; emoji: string }[];
    children?: Snippet;
  } = $props();

  let info = $state<PlayInfo | null>(null);
  let video: HTMLVideoElement | undefined = $state();
  let box: HTMLDivElement | undefined = $state();
  let localError = $state('');
  let toast = $state('');

  // ---------- воспроизведение ----------
  let session = $state.raw<PlaySession | null>(null);
  let nativeEngine: NativeEngine | null = null;
  let hlsEngine: HlsEngine | null = null;
  let sourceTracks:Partial<HlsEngine>|null=null;
  let quality = $state<Quality>('orig');
  let audio = $state(0);
  // Память (23.11): ночной звук - общий; у сериала - озвучка, субтитры и «пропускать заставку».
  let night = $state(nightSaved());
  // «Отметить момент» (23.11): секунда, которой поделиться (null - окно закрыто).
  let moment = $state<number | null>(null);
  function markMoment() {
    panel = '';
    video?.pause();
    moment = Math.floor(time);
  }
  let skipAlways = $state(false);
  let autoSkipped = false;
  let hlsHeight = $state<number | null>(null);
  let srcLevels = $state<Level[]>([]);
  let srcLevel = $state(-1);
  // Скорость до хоста у этого зрителя (Мбит/с) и сколько раз видео останавливалось - для выбора
  // качества и для «Управления» у хоста. Замер - сразу, параллельно со сведениями о файле.
  let mbit = $state<number | null>(null);
  let stallCount = 0;
  // Уже подвисало у этого зрителя - следующие серии сразу в автокачестве.
  let slow = false;
  const speed = typeof window === 'undefined' ? Promise.resolve(null) : measureSpeed();
  let desiredPlaying = true;

  let current = $state(0);
  let buffered = $state(0);
  let offset = $state(0);
  let mediaDuration = $state(0);
  let paused = $state(true);
  let volume = $state(1);
  let lastVolume = 1;
  let muted = $state(false);
  let volumeControl:ReturnType<typeof createVolumeControl>|null=null;
  $effect(()=>{if(!video)return;const control=createVolumeControl(video);volumeControl=control;return()=>{control.destroy();volumeControl=null;};});
  // Голосовой чат комнаты: пока говорит друг, фильм тише (`nova-voice-duck` из room/voice). Плавно, за 250 мс,
  // громкость, выбранная человеком, не меняется.
  let duckLevel = 1;
  $effect(() => {
    let raf = 0;
    const onDuck = (e: Event) => {
      const target = (e as CustomEvent<{ level: number }>).detail?.level ?? 1;
      const from = duckLevel, t0 = performance.now();
      cancelAnimationFrame(raf);
      const step = (t: number) => {
        const p = Math.min(1, (t - t0) / 250);
        duckLevel = from + (target - from) * p;
        try { if (video) video.volume = Math.min(1, volume) * duckLevel; } catch { /* iOS */ }
        if (p < 1) raf = requestAnimationFrame(step);
      };
      raf = requestAnimationFrame(step);
    };
    window.addEventListener('nova-voice-duck', onDuck);
    return () => { cancelAnimationFrame(raf); window.removeEventListener('nova-voice-duck', onDuck); };
  });
  let full = $state(false);
  let shown = $state(true);
  let dragging = $state(false);
  let panel = $state('');
  let rate = $state(1);
  let jump = $state<{ side: 'left' | 'right'; n: number; key: number } | null>(null);
  let topH = $state(80);
  let bottomH = $state(120);
  let roomBusy = $state(false);
  let mutedByBrowser = $state(false);

  const pipOk = typeof document !== 'undefined' && !/SmartTV|Tizen|webOS|HbbTV|NetCast/i.test(navigator.userAgent)
    && (!!document.pictureInPictureEnabled || 'webkitSetPresentationMode' in HTMLVideoElement.prototype);
  const mode = $derived(session?.step?.mode ?? 'raw');
  const failed = $derived(session?.state === 'failed');
  const waiting = $derived(!info && !localError ? true : session?.state === 'loading' || session?.state === 'buffering');
  const duration = $derived(info?.play.duration || (mediaDuration ? offset + mediaDuration : 0));
  const time = $derived(offset + current);
  // Заставка у видео по ссылке (26.11 «не могу пропустить»): кадры чужого сайта мы не разбираем, поэтому запоминаем, что
  // зритель сам перемотал в начале серии (рывок на 25-200 с в первые 7 минут), и в следующих сериях этого сериала
  // показываем «Пропустить заставку» на том же месте. Хранится у зрителя (`nova-intro:<сериал>`).
  let learnedIntro = $state<[number, number] | null>(null);
  const introKey = $derived(src?.series ? `nova-intro:${src.series}` : null);
  // Память сериала: своё видео - по номеру сериала, видео по ссылке - по сериалу из ленты.
  const prefsId = $derived(info?.kind !== 'series' ? null : src ? (src.series ? `l:${src.series}` : null) : info.titleId || null);
  // Уровень качества ссылки из памяти: ставим один раз, когда список уровней пришёл.
  let levelRestored = false;
  function restoreLevel(levels: Level[]) {
    if (levelRestored || !levels.length) return;
    levelRestored = true;
    const h = loadPrefs(prefsId).height;
    if (h == null) return;
    const lv = h === -1 ? null : levels.find((l) => l.height === h);
    if (h !== -1 && !lv) return;
    pickLevel(lv ? lv.i : -1, true);
  }
  $effect(() => {
    const k = introKey;
    learnedIntro = null;
    if (!k) return;
    try {
      const v = JSON.parse(localStorage.getItem(k) ?? 'null');
      if (Array.isArray(v) && v.length === 2 && v.every((x) => typeof x === 'number')) learnedIntro = [v[0], v[1]];
    } catch {
      /* без хранилища - без подсказки */
    }
  });
  function learnIntro(from: number, to: number) {
    if (!introKey || !src || info?.kind !== 'series') return;
    if (from > 420 || to - from < 25 || to - from > 200) return;
    const r: [number, number] = [Math.max(0, Math.floor(from) - 2), Math.round(to)];
    learnedIntro = r;
    try {
      localStorage.setItem(introKey, JSON.stringify(r));
    } catch {
      /* не запомнили - не страшно */
    }
  }
  const intro = $derived(info?.markers.intro ?? (src ? learnedIntro : null));
  const hevcOk = $derived.by(() => {
    if (!info?.play.hevc) return true;
    const caps = detectCaps(video);
    return info.play.tenBit ? caps.hevcMain10 : caps.hevcMain;
  });
  const origOk = $derived.by(() => {
    const p = info?.play;
    if (!p) return false;
    return (p.direct && audio === 0 && hevcOk) || (p.remux && !p.transcode && hevcOk) || (!p.remux && !info?.hls);
  });
  const ladder = $derived(ladderOf(info?.play.height ?? null));
  const bufferedPct = $derived(duration ? Math.min(100, ((offset + buffered) / duration) * 100) : 0);

  const qualityLabel = $derived.by(() => {
    const auto = `Авто${hlsHeight ? ` · ${qualityName(hlsHeight)}` : ''}`;
    if (src) {
      const level = srcLevels.find((l) => l.i === srcLevel);
      return level ? levelLabel(level, srcLevels) : auto;
    }
    const step = session?.step;
    if (step?.mode !== 'hls') return 'Оригинал';
    return step.quality === 'auto' ? auto : typeof step.quality === 'number' ? heightLabel(step.quality) : 'Оригинал';
  });

  const failText = $derived.by(() => {
    if (!failed) return '';
    const code = session?.failure;
    if (src) return 'Видео с сайта не воспроизводится - откройте его плеером сайта';
    if (code === 'network') return 'Видео не загружается. Проверьте интернет или скачайте файл';
    return info?.play.remux
      ? 'Видео не воспроизводится. Попробуйте ещё раз или скачайте файл'
      : 'Этот формат браузер не играет. Скачайте файл или напишите администрации Nova';
  });
  const error = $derived(localError || failText);

  let toastTimer: ReturnType<typeof setTimeout> | undefined;
  function say(text: string) {
    clearTimeout(toastTimer);
    toast = text;
    toastTimer = setTimeout(() => (toast = ''), 2200);
  }

  function onEvent(e: PlayEvent) {
    reportEvent(e, { browser: browserName() });
    if (e.type === 'stall') {
      stallCount++;
      slow = true;
      forgetSpeed();
      say('Интернет медленный - снизили качество');
    } else if (e.type === 'fallback') {
      say('Переключаю режим…');
    }
  }

  function makeEngine(step: Step): Engine {
    const caps = detectCaps(video);
    if (src) {
      const e = createLinkEngine({ url: src.url, hls: src.hls, dash: src.dash, nativeHls: caps.nativeHls, startLevel: srcLevel });
      sourceTracks=e;
      if ('onLevels' in e && e.onLevels && e.onLevel) {
        hlsEngine = e as HlsEngine;
        e.onLevels((l) => { srcLevels = l; restoreLevel(l); });
        e.onLevel((h) => (hlsHeight = h));
      }
        e.onAudioTracks?.((tracks) => {
          if (!info || !src) return;
          const previous = info.play.audio[audio];
          info.play.audio = tracks;
          const kept = previous ? tracks.findIndex(t => t.label === previous.label && t.lang === previous.lang) : -1;
          const saved = kept < 0 ? matchTrack(tracks, loadPrefs(prefsId).audio) : undefined;
          audio = kept >= 0 ? kept : saved ? saved.index : Math.max(0, defaultAudioTrack(tracks));
          sourceTracks?.setAudioTrack?.(audio);
        });
        e.onSubtitleTracks?.((tracks) => {
          if (!info || !src) return;
          const first = !info.play.subs.length;
          info.play.subs = tracks;
          const want = first ? matchTrack(tracks, loadPrefs(prefsId).subs) : undefined;
          if (want) void pickSubs(want.id);
        });
      return e;
    }
    if (step.mode === 'hls') {
      const e = createHlsEngine({ fileId, audio, mbit, light: true });
      e.onLevel((h) => (hlsHeight = h));
      hlsEngine = e;
      return e;
    }
    const e = createNativeEngine({ fileId, audio, hevc: hevcOk });
    nativeEngine = e;
    return e;
  }

  // Идёт смена потока (качество, дорожка, переход): остановка прежнего не считается паузой зрителя.
  let switching = false;

  /** Начать (или перезапустить после смены дорожки/качества) с места `at`. */
  function begin(at: number) {
    if (!info || !video) return;
    switching = true;
    session?.destroy();
    nativeEngine = null;
    hlsEngine = null;
    sourceTracks=null;
    hlsHeight = null;
    offset = 0;
    current = 0;
    buffered = 0;
    mediaDuration = 0;
    localError = '';
    const caps = detectCaps(video);
    const chain: Step[] = src
      ? [{ mode: src.hls ? 'hls' : 'raw', quality: 'auto', why: 'видео по ссылке' }]
      : buildChain(info, caps, { quality, audio, slow });
    // Safari: у видео по ссылке уровни качества - из мастер-плейлиста.
    if (src?.hls && caps.nativeHls && src.linkId) {
      srcLevels = [];
      srcLevel = -1;
      fetch(`/api/links/${src.linkId}/stream/index.m3u8`)
        .then(async (r) => (r.ok ? nativeLevels(await r.text()) : []))
        .then((l) => { srcLevels = l.map((x) => ({ i: x.i, height: x.height, label: x.label })); restoreLevel(srcLevels); })
        .catch(() => {});
    }
    const s = new PlaySession({ chain, makeEngine, report: onEvent });
    session = s;
    s.attach(video);
    s.start(at);
  }

  function destroyPlayback() {
    session?.destroy();
    session = null;
    nativeEngine = null;
    hlsEngine = null;
    sourceTracks=null;
  }

  // ---------- источник: файл хоста или видео по ссылке ----------
  let resourceGeneration = 0;
  const sourceIdentity = $derived(src ? `link:${src.linkId ?? ''}:${src.url}` : `file:${fileId}`);
  let ready = false;
  let remote: { playing: boolean; position: number } | null = null;
  let remoteAt = 0;
  let nextPrepared = false;
  let ended = $state(false);
  let creditsSkipped = $state(false);
  let subId = $state('');
  let cues = $state<Cue[]>([]);
  let subLook = $state<SubLook>(savedLook());
  let elsewhere = $state<number | null>(null);
  let mismatchOff = $state(false);
  const nextEpisode = new NextEpisode(() => goNext());

  $effect(() => {
    void sourceIdentity;
    return untrack(() => {
      const resource = ++resourceGeneration;
      levelRestored = false;
      const id = fileId;
      const s = src;
      untrack(() => {
        srcLevel = -1;
        srcLevels = [];
        desiredPlaying = true;
      });
      mismatchOff = false;
      ready = false;
      current = 0;
      offset = 0;
      mediaDuration = 0;
      buffered = 0;
      paused = true;
      info = null;
      localError = '';
      nextEpisode.cancel();
      ended = false;
      nextPrepared = false;
      creditsSkipped = false;
      doneSeen = false;
      subId = '';
      cues = [];
      elsewhere = null;
      destroyPlayback();
      if (s) {
        // Внешний источник: без запроса к серверу - и без отслеживания (begin читает и меняет состояние).
        untrack(() => {
          info = {
            play: { direct: !s.hls, remux: false, transcode: false, hevc: false, tenBit: false, duration: null, width: null, height: null, audio: [], subs: [] },
            titleId: 0, kind: (s.season != null && s.episodeNo != null) || numbers(s.title).episode != null ? 'series' : 'movie', title: s.title, episode: '', prev: null, next: null, nextInfo: null, season: s.season ?? null, position: 0,
            markers: { intro: null, credits: null, manual: false }, trickplay: null, hls: false,
          };
          begin(s.start && s.start > 5 ? s.start : 0);
        });
        return destroyPlayback;
      }
      api<PlayInfo>(`/api/files/${id}/info`).then(
        async (i) => {
          if (resource !== resourceGeneration) return;
          // Первый кадр не ждёт полного замера сети: максимум 150 мс, остальное в фоне.
          mbit = await Promise.race([speed, new Promise<null>((r) => setTimeout(() => r(null), 150))]);
          if (resource !== resourceGeneration) return;
          void speed.then(value=>{if(resource===resourceGeneration)mbit=value;});
          info = i;
          audio = Math.max(0, defaultAudioTrack(i.play.audio));
          // Сериал: как выбирали в прошлой серии - та же озвучка, те же субтитры, пропуск заставки.
          const prefs = i.kind === 'series' ? loadPrefs(i.titleId) : ({} as ReturnType<typeof loadPrefs>);
          const sameAudio = matchTrack(i.play.audio, prefs.audio);
          if (sameAudio) audio = sameAudio.index;
          skipAlways = !!prefs.skipIntro;
          autoSkipped = false;
          // Качество, которое зритель выбрал в прошлой серии, главнее замера сети.
          quality = prefs.quality ?? (slow || (mbit===null&&i.hls) ? 'auto' : startQuality(mbit, i.bitrate ?? null));
          // Подсказка - только когда сеть правда медленная (раньше всплывала на каждом запуске поверх чёрного кадра).
          if (quality === 'auto' && i.hls && slow && !prefs.quality) say('Сеть медленная - качество подстроится само');
          const sameSubs = matchTrack(i.play.subs, prefs.subs);
          const forced = i.play.subs.find((x) => x.forced && x.lang?.startsWith('ru'));
          if (sameSubs) void pickSubs(sameSubs.id);
          else if (forced && prefs.subs !== null) void pickSubs(forced.id);
          // Ссылка на момент (`?t=`, «Отметить момент») главнее места, где остановились.
          const at = Number(new URL(location.href).searchParams.get('t'));
          const start = sync && remote
            ? remotePosition(remote, remoteAt, performance.now())
            : at > 0 ? at
            : i.position > 5 && (!i.play.duration || i.position < i.play.duration - 20) ? i.position : 0;
          begin(start);
        },
        () => {
          if (resource === resourceGeneration) localError = 'Не удалось открыть файл';
        },
      );
      return destroyPlayback;
    });
  });

  // ---------- события <video> ----------
  function onLoaded() {
    if (!video) return;
    try {
      video.volume = Math.min(1,volume) * duckLevel;
    } catch {
      /* iOS не даёт менять громкость */
    }
    video.playbackRate = rate;
    switching = false;
    // В комнате играет и стоит то, что у всех: сначала - состояние комнаты.
    if (sync) {
      ready = true;
      // Пока грузилось, у остальных видео шло дальше.
      if (remote) applyRemote({ ...remote, position: remotePosition(remote, remoteAt, performance.now()) });
      return;
    }
    if (desiredPlaying) video.play().catch(() => (paused = true));
    else video.pause();
  }

  function onTime() {
    if (!video) return;
    current = video.currentTime;
    offset = nativeEngine?.offset ?? 0;
    if (video.buffered.length) buffered = video.buffered.end(video.buffered.length - 1);
    session?.setPlace(time);
    progress.save();
    if (src && (nearEnd(time, duration) || (linkCredits !== null && time >= linkCredits - 30)) && !nextPrepared) {
      nextPrepared = true;
      onNearEnd?.();
    }
  }

  function onEnded() {
    ended = true;
    onfinish?.();
    void progress.stop();
    if (canNext) {
      creditsSkipped = false;
      nextEpisode.start(Math.min(nextEpisode.left ?? 5, 5));
    }
  }

  // ---------- прогресс ----------
  const progress = createProgress({
    url: () => (src ? (src.linkId ? `/api/links/${src.linkId}/progress` : null) : `/api/progress/${fileId}`),
    position: () => time,
    duration: () => duration,
    net: () => {
      if (src) return undefined;
      const shownQuality = quality === 'orig' ? 'orig' : hlsHeight ? `${hlsHeight}p` : quality === 'auto' ? 'auto' : `${quality}p`;
      return { mbit, stalls: stallCount, quality: shownQuality };
    },
    onSave: noteOwnSave,
    onResult: ({ done, watched }) => {
      if (!done || doneSeen) return;
      doneSeen = true;
      // Досмотрено - «Просмотрено» видно сразу: каталог и отметки перечитаются при следующем показе, а не через 15 с.
      void loadCatalog(true);
      marksChanged();
      if (watched) markedWatched = true;
    },
  });
  let markedWatched = $state(false);
  let doneSeen = false;
  $effect(() => {
    if (!markedWatched) return;
    const t = setTimeout(() => (markedWatched = false), 4000);
    return () => clearTimeout(t);
  });

  $effect(() => {
    const onHide = () => void progress.save(true);
    window.addEventListener('pagehide', onHide);
    document.addEventListener('visibilitychange', onHide);
    return () => {
      void progress.stop();
      forgetCatalog();
      extChanged();
      window.removeEventListener('pagehide', onHide);
      document.removeEventListener('visibilitychange', onHide);
    };
  });

  // Смотрели на другом устройстве: предложить перейти туда, где остановились. В комнате место задаёт комната.
  $effect(() => {
    if (!progressSync.stamp || sync) return;
    untrack(() => void checkElsewhere());
  });
  async function checkElsewhere() {
    const url = src ? (src.linkId ? `/api/links/${src.linkId}/resume` : null) : `/api/progress/${fileId}`;
    if (!url || !duration) return;
    try {
      const r = await api<{ position: number | null }>(url);
      elsewhere = elsewherePosition(r.position, time, duration) ?? elsewhere;
    } catch {
      /* не вышло - останемся на своём месте */
    }
  }

  // Видео по ссылке сильно отличается по длине от фильма (больше 12%) - предупредить.
  const mismatch = $derived(
    !!src && !mismatchOff && !!expect && duration > 60 && Math.abs(duration - expect) / expect > 0.12
      ? { duration, expect: expect!, canReport: !!onwrong }
      : null,
  );
  // При заметном расхождении с длительностью карточки сначала приостанавливаем поток.
  // Зритель может явно продолжить, если знает, что источник указал неверную длительность.
  $effect(() => {
    if (!mismatch) return;
    desiredPlaying = false;
    video?.pause();
  });

  // ---------- заставка, титры, следующая серия ----------
  const canNext = $derived(!!info?.next || !!nextSource);
  // Видео по ссылке не знает, где титры (глав нет, кадры не разбираем): считаем титрами хвост по тому же правилу, что и
  // «досмотрено» на сервере (`play::finished`: 8 % видео, от 20 с до 10 мин, не больше четверти). Так и у сериала по
  // ссылке есть «Следующая серия», и у фильма - «Завершить» (26.11: «нет возможности пропустить титры»).
  // Карточка - только в последние 90 секунд (26.11: «сериал ещё идёт, а он уже предлагает завершить» - 8 % у серии на
  // 56 минут это четыре с половиной минуты). «Досмотрено» на сервере считается по-прежнему.
  const tailCredits = $derived(duration > 60 ? duration - Math.min(Math.max(duration * 0.03, 20), 90) : null);
  const linkCredits = $derived(src ? tailCredits : null);
  // Свой файл без найденных титров (поиск по кадрам закончился ничем - бывает у титров поверх кадра или без глав): то же
  // правило хвоста, что у ссылок. Раньше у такой серии не было ни «Далее», ни перехода на следующую (29.11).
  const creditsAt = $derived(info?.markers.credits ?? (src || (info && !info.markersPending) ? tailCredits : null));
  const isSeries = $derived(info?.kind === 'series');
  const inIntro = $derived(inIntroAt(time, intro));
  // Титры фильма (или последней серии): дальше смотреть нечего - «Пропустить титры» сразу ведёт к экрану конца,
  // а место «на титрах» сервер уже считает досмотренным.
  const movieCredits = $derived(!canNext && !ended && !error && !creditsSkipped && creditsAt != null && time >= creditsAt && time < duration - 1 && (!sync || !isSeries));
  // Титры ищутся по кадрам сразу при открытии фильма (25.11): пока сервер ищет - переспрашиваем, найденное ставим на ходу.
  $effect(() => {
    const i = info;
    if (!i || src || !i.markersPending) return;
    const id = fileId;
    let live = true;
    let n = 0;
    const t = setInterval(async () => {
      const r = await api<{ markers: PlayInfo['markers']; pending: boolean }>(`/api/files/${id}/markers`).catch(() => null);
      if (!live || !r || info !== i) return;
      i.markers = r.markers;
      if (!r.pending || ++n > 30) i.markersPending = false;
    }, 8000);
    return () => {
      live = false;
      clearInterval(t);
    };
  });
  function skipCredits() {
    video?.pause();
    onEnded();
  }
  const inCredits = $derived(
    inCreditsAt(time, { credits: creditsAt, hasNext: canNext, series: isSeries, skipped: creditsSkipped, failed: !!error }),
  );

  $effect(() => {
    if (inCredits && !paused) {
      nextEpisode.start(untrack(() => nextEpisode.left) ?? 10);
      return () => nextEpisode.pause();
    }
    if (!inCredits && !untrack(() => video?.ended)) nextEpisode.cancel();
  });
  $effect(() => {
    if (ended && nextSource && !creditsSkipped) nextEpisode.start(5);
  });
  // «Пропускать заставку в этом сериале»: один раз за серию, сразу как началась заставка.
  $effect(() => {
    if (!skipAlways || !inIntro || !intro || autoSkipped || sync) return;
    autoSkipped = true;
    untrack(() => seek(intro[1]));
    say('Заставку пропустили');
  });
  // Ночной звук включается, как только готова звуковая цепочка видео.
  $effect(() => {
    const control = volumeControl;
    if (!control || !night) return;
    void control.night(true);
  });
  async function toggleNight() {
    const on = !night;
    const ok = volumeControl ? await volumeControl.night(on) : false;
    night = on && ok;
    saveNight(night);
    say(night ? 'Ночной звук: тихие диалоги громче, взрывы тише' : 'Ночной звук выключен');
    if (on && !ok) say('Браузер не дал изменить звук');
  }
  function toggleSkipAlways() {
    skipAlways = !skipAlways;
    savePrefs(prefsId, { skipIntro: skipAlways });
    say(skipAlways ? 'Заставку в этом сериале будем пропускать сами' : 'Заставку больше не пропускаем');
  }
  // Свой выбор дорожек в сериале запоминаем (а не то, что включилось само).
  function chooseAudio(i: number) {
    const t = info?.play.audio.find((a) => a.index === i);
    if (t) savePrefs(prefsId, { audio: { label: t.label, lang: t.lang } });
    setAudio(i);
  }
  function chooseSubs(id: string) {
    const t = info?.play.subs.find((x) => x.id === id);
    savePrefs(prefsId, { subs: t ? { label: t.label, lang: t.lang } : null });
    void pickSubs(id);
  }

  function goNext() {
    nextEpisode.cancel();
    if (nextSource) {
      onnext?.();
      return;
    }
    if (!info?.next) return;
    // В комнате следующая серия - у всех сразу: комната сменит файл.
    if (sync) sync.local({ fileId: info.next, playing: true, position: 0 });
    else goto(`/watch/${info.next}`, { replace: true });
  }

  async function back() {
    await Promise.race([progress.stop(), new Promise((resolve) => setTimeout(resolve, 300))]);
    if (sync?.back) return sync.back();
    if (history.length > 1) history.back();
    else goto(info?.titleId ? `/title/${info.titleId}` : '/discover');
  }

  // ---------- действия зрителя ----------
  function seek(t: number, report = true) {
    if (!video || !duration || !session) return;
    t = Math.max(0, Math.min(duration - 1, t));
    if (report && !sync) learnIntro(time, t);
    if (mode === 'remux') {
      const local = t - offset;
      // Внутри уже полученного куска - обычная перемотка, иначе новый поток с нужного места.
      if (local >= 0 && local <= buffered) video.currentTime = local;
      else {
        offset = t;
        current = 0;
        session.seek(t);
      }
    } else {
      session.seek(t);
    }
    if (report && sync) {
      const playing = remote ? remote.playing : !paused;
      remote = { playing, position: t };
      remoteAt = performance.now();
      sync.local({ playing, position: t });
    }
    poke();
  }

  function toggle() {
    if (!video) return;
    volumeControl?.resume();
    // В комнате «пауза или пуск» решает состояние комнаты, а не своё видео: у зрителя оно могло
    // стоять (браузер не дал запустить, ещё грузится) - и «пауза» запускала видео у всех.
    const play = sync && remote ? !remote.playing : video.paused;
    desiredPlaying = play;
    if (play) hlsEngine?.resumeBuffering();
    if (play) {
      if (sync) playRemote();
      else video.play().catch(() => {});
    } else video.pause();
    if (sync) {
      remote = { playing: play, position: time };
      remoteAt = performance.now();
      sync.local({ playing: play, position: time });
    }
    poke();
  }

  function setAudio(i: number) {
    panel = '';
    if (i === audio) return;
    audio = i;
    if (src && sourceTracks?.setAudioTrack) { sourceTracks.setAudioTrack(i); return; }
    begin(time);
  }

  function setQuality(q: Quality) {
    panel = '';
    savePrefs(prefsId, { quality: q });
    if (q === quality) return;
    quality = q;
    begin(time);
  }

  function pickLevel(i: number, quiet = false) {
    panel = '';
    srcLevel = i;
    if (!quiet) savePrefs(prefsId, { height: i === -1 ? -1 : (srcLevels.find((l) => l.i === i)?.height ?? -1) });
    if (hlsEngine) hlsEngine.setLevel(i);
    else if (video && src?.hls && src.linkId) {
      // Safari играет HLS сам: другой уровень - тот же поток с высотой в запросе, с того же места.
      const url = new URL(i === -1 ? src.url : `/api/links/${src.linkId}/stream/index.m3u8`, location.href);
      if (i !== -1) url.searchParams.set('level', String(i));
      const at = video.currentTime;
      video.src = url.href;
      video.addEventListener('loadedmetadata', () => (video!.currentTime = at), { once: true });
    }
    const chosen = srcLevels.find((l) => l.i === i);
    if (quiet) return;
    say(i === -1 ? 'Качество - автоматически' : `Качество ${chosen ? levelLabel(chosen, srcLevels) : qualityName(720)}`);
  }

  async function pickSubs(id: string) {
    panel = '';
    subId = id;
    cues = [];
    if (src && sourceTracks?.setSubtitleTrack) { sourceTracks.setSubtitleTrack(id ? Number(id.replace(/^(hls|dash|native):/,'')) : -1); return; }
    if (!id) return;
    const loaded = await loadSubtitles(fileId, id);
    if (loaded === null) subId = '';
    else cues = loaded;
  }
  function setLook(p: Partial<SubLook>) {
    subLook = { ...subLook, ...p };
    saveLook(subLook);
  }
  const subtitle = $derived(subId ? cueAt(cues, time) : '');

  function setRate(r: number) {
    rate = Math.max(0.25, Math.min(3, Math.round(r * 100) / 100));
    if (video) video.playbackRate = rate;
    say(rate === 1 ? 'Обычная скорость' : `Скорость ×${String(rate).replace('.', ',')}`);
  }

  async function setVolume(v: number) {
    const requested=Math.max(0, Math.min(2, v));
    volume = volumeControl ? await volumeControl.set(requested) : Math.min(1,requested);
    if (volume > 0) lastVolume = volume;
    muted = volume === 0;
    say(requested>1&&volume<=1?'Браузер не поддерживает усиление звука':muted ? 'Звук выключен' : `Громкость ${Math.round(volume * 100)}%`);
    if (video) {
      video.volume = Math.min(1,volume) * duckLevel;
      video.muted = muted;
    }
    try {
      localStorage.setItem('fsfy-volume', String(Math.min(1,volume)));
    } catch {
      /* приватный режим */
    }
  }
  /** Из значка звука: -1 - вернуть прежнюю громкость, остальное - как есть. */
  function onVolume(v: number) {
    setVolume(v < 0 ? lastVolume : v);
  }

  async function pip() {
    try {
      if (document.pictureInPictureElement) await document.exitPictureInPicture();
      else if(video?.requestPictureInPicture)await video.requestPictureInPicture();
      else (video as (HTMLVideoElement & {webkitSetPresentationMode?:(mode:string)=>void})|undefined)?.webkitSetPresentationMode?.('picture-in-picture');
    } catch {
      say('Картинка в картинке недоступна');
    }
  }

  const desktop = () => !!(window as Window & { __NOVA_DESKTOP__?: boolean }).__NOVA_DESKTOP__;

  // Окно приложения: полный экран - у самого окна (одним шагом), а не у HTML-элемента поверх уже меняющегося окна.
  // Раньше включались сразу два полных экрана, и WebView2 секунды три держал видео в размерах прежнего окна
  // (картинка с широкими чёрными полосами), пока слой видео не пересоберётся. Теперь окно меняется один раз, а слой
  // видео сразу и ещё несколько раз после перехода получает «толчок» пересчёта размера.
  function setWindowFullscreen(enabled: boolean) {
    full = enabled;
    if (enabled) {
      (box?.querySelector(':focus') as HTMLElement | null)?.blur();
      poke();
    }
    void api('/api/host/fullscreen', { method: 'POST', json: { enabled } }).catch(() => (full = !enabled));
    refreshVideoLayer();
  }
  // Наш собственный «толчок» размера не должен пересчитывать, полный ли экран: окно ещё могло не успеть измениться.
  let nudging = false;
  function refreshVideoLayer() {
    for (const ms of [60, 350, 900, 1800, 3000]) {
      setTimeout(() => {
        const v = video;
        if (!v) return;
        v.style.width = 'calc(100% - 0.5px)';
        requestAnimationFrame(() => requestAnimationFrame(() => (v.style.width = '')));
        nudging = true;
        window.dispatchEvent(new Event('resize'));
        nudging = false;
      }, ms);
    }
  }

  function fullscreen() {
    if (desktop()) return setWindowFullscreen(!full);
    if (document.fullscreenElement) document.exitFullscreen();
    else if (box?.requestFullscreen) box.requestFullscreen().catch(() => {});
    else {
      // iPhone: полный экран только у самого <video>; пока оно не готово, браузер бросает InvalidStateError.
      try {
        (video as HTMLVideoElement & { webkitEnterFullscreen?: () => void } | undefined)?.webkitEnterFullscreen?.();
      } catch {
        say('Полный экран пока недоступен');
      }
    }
  }

  // Браузер не даёт запустить видео со звуком без нажатия (зашёл по ссылке) - без звука, и кнопка
  // «Включить звук»: иначе у этого зрителя стоит, у остальных идёт.
  function playRemote() {
    video?.play().catch((e: DOMException) => {
      if (!video || e?.name !== 'NotAllowedError') return void (paused = true);
      video.muted = true;
      mutedByBrowser = true;
      video.play().catch(() => (paused = true));
    });
  }
  function unmute() {
    if (!video) return;
    video.muted = false;
    mutedByBrowser = false;
  }

  // ---------- совместный просмотр ----------
  // Команды комнаты в комнату не отправляем (seek(…, false)); свои нажатия уходят всегда.
  function applyRemote(s: { playing: boolean; position: number }) {
    remote = s;
    remoteAt = performance.now();
    desiredPlaying = s.playing;
    if (!video || !ready || !duration) return;
    // Большой разрыв - перемотка (у перепаковки это новый поток - не дёргаем по мелочи).
    if (needsSeek(time, s.position, mode, video.seeking)) seek(s.position, false);
    if (s.playing) {
      hlsEngine?.resumeBuffering();
      if (video.paused) playRemote();
    }
    if (!s.playing && !video.paused) video.pause();
  }
  $effect(() => {
    if (!sync) return;
    return untrack(() => sync.listen((s) => applyRemote(s)));
  });

  async function watchTogether() {
    if (roomBusy || sync || (!fileId && !src?.linkId)) return;
    roomBusy = true;
    try {
      const room = await api<{ id: string }>('/api/rooms', { method: 'POST', json: { ...(src?.linkId ? { linkId: src.linkId } : { fileId }), position: time } });
      video?.pause();
      if (document.fullscreenElement) await document.exitFullscreen().catch(() => {});
      if (full && desktop()) setWindowFullscreen(false);
      await goto(`/room/${room.id}`);
    } catch {
      say('Не удалось начать совместный просмотр');
    } finally {
      roomBusy = false;
    }
  }

  // ---------- серии ----------
  let episodeFiles = $state<FileItem[]>([]);
  let episodeSeason = $state(1);
  let episodesBusy = $state(false);
  async function openEpisodes() {
    if (panel === 'episodes') {
      panel = '';
      return;
    }
    panel = 'episodes';
    episodeSeason = info?.season ?? 1;
    if (!info?.titleId || episodeFiles.length) return;
    episodesBusy = true;
    try {
      const detail = await api<TitleDetail>(`/api/titles/${info.titleId}`);
      episodeFiles = detail.files;
    } catch {
      say('Не удалось загрузить серии');
    } finally {
      episodesBusy = false;
    }
  }
  function pickEpisode(id: number) {
    void progress.stop();
    panel = '';
    if (id === fileId) return;
    if (sync) sync.local({ playing: true, position: 0, fileId: id });
    else goto(`/watch/${id}`, { replace: true });
  }

  function onPanel(name: string) {
    if (name === 'episodes') return void openEpisodes();
    panel = panel === name ? '' : name;
  }

  // ---------- управление: показ и скрытие, жесты, клавиши ----------
  let hideTimer: ReturnType<typeof setTimeout> | undefined;
  // На паузе управление и название видны всегда и не гаснут (просьба владельца, 23.11): даже если перед паузой
  // управление уже спряталось (пауза пробелом или щелчком по видео).
  const ui = $derived(shown || paused);
  function poke() {
    shown = true;
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      // На паузе управление не прячем: перемотать можно в любой момент.
      if (!panel && !dragging && !paused) shown = false;
    }, 4000);
  }

  // Касания: двойное - ±10 с у левого/правого края (как в приложениях), одно - показать или спрятать
  // управление. Мышь: щелчок - пауза, двойной - во весь экран.
  let lastTap = { at: 0, x: 0 };
  let tapTimer: ReturnType<typeof setTimeout> | undefined;
  function tap(e: PointerEvent) {
    if (e.pointerType === 'mouse') return toggle();
    const w = (e.currentTarget as HTMLElement).clientWidth;
    const side = e.clientX < w / 3 ? 'left' : e.clientX > (w * 2) / 3 ? 'right' : null;
    const now = performance.now();
    if (side && now - lastTap.at < 300 && Math.abs(e.clientX - lastTap.x) < 80) {
      clearTimeout(tapTimer);
      seek(time + (side === 'right' ? 10 : -10));
      jump = { side, n: jump?.side === side ? jump.n + 10 : 10, key: now };
      setTimeout(() => jump?.key === now && (jump = null), 650);
      lastTap = { at: now, x: e.clientX };
      return;
    }
    lastTap = { at: now, x: e.clientX };
    clearTimeout(tapTimer);
    tapTimer = setTimeout(() => {
      if (shown && !paused) {
        clearTimeout(hideTimer);
        shown = false;
      } else poke();
    }, side ? 260 : 0);
  }

  function key(e: KeyboardEvent) {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    // Открыто окно «Отметить момент»: Esc закрывает его, остальные клавиши - для поля подписи, а не плеера.
    if (moment !== null) {
      if (e.code === 'Escape') {
        e.preventDefault();
        moment = null;
      }
      return;
    }
    if (e.target instanceof HTMLElement && e.target.closest('input, textarea, [contenteditable="true"]')) {
      // Фокус остался в поле (окно ссылки закрылось, чат комнаты): Esc - убрать фокус; поле не
      // в плеере (от прошлой страницы) - Esc работает как обычно.
      if (e.code !== 'Escape') return;
      e.target.blur();
      if (box?.contains(e.target)) return;
    }
    const action = keyAction(e, { pipOk, canNext, hasSubs: !!info?.play.subs.length, inIntro: inIntro && !!intro, duration });
    if (!action) return;
    switch (action.type) {
      case 'swallow':
        e.preventDefault();
        return;
      case 'toggle':
        say(paused ? 'Воспроизведение' : 'Пауза');
        toggle();
        break;
      case 'seek':
        seek(time + action.delta);
        say(action.delta > 0 ? 'Вперёд на 10 секунд' : 'Назад на 10 секунд');
        break;
      case 'volume':
        setVolume(volume + action.delta);
        break;
      case 'fullscreen':
        fullscreen();
        break;
      case 'mute':
        setVolume(muted ? lastVolume : 0);
        break;
      case 'skipIntro':
        if (intro) seek(intro[1]);
        break;
      case 'next':
        goNext();
        break;
      case 'captions':
        void pickSubs(subId ? '' : (info?.play.subs[0]?.id ?? ''));
        break;
      case 'escape':
        // Esc не выводит окно из полноэкранного режима: закрывает меню, иначе - назад в сервис.
        if (panel) panel = '';
        else if (full && desktop()) setWindowFullscreen(false);
        else if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
        else void back();
        break;
      case 'rate':
        setRate(rate + action.delta);
        break;
      case 'pip':
        void pip();
        break;
      case 'keys':
        panel = panel === 'keys' ? '' : 'keys';
        break;
      case 'percent': {
        const target = (duration * action.tenth) / 10;
        seek(target);
        say(`Переход к ${clock(target)}`);
        break;
      }
    }
    poke();
    e.preventDefault();
  }

  $effect(() => {
    try {
      const saved = localStorage.getItem('fsfy-volume');
      const v = Number(saved);
      if (saved !== null && v >= 0 && v <= 1) {
        volume = v;
        muted = v === 0;
        if (v > 0) lastVolume = v;
      }
    } catch {
      /* нет хранилища */
    }
    // В окне приложения полного экрана HTML нет (его заменяет полный экран окна, `DESKTOP_SCRIPT` в main.rs).
    const native = desktop();
    const fs = () => {
      full = !!document.fullscreenElement;
      if (full) {
        (box?.querySelector(':focus') as HTMLElement | null)?.blur();
        poke();
      }
    };
    document.addEventListener('fullscreenchange', fs);
    // Окно приложения могли вывести из полного экрана и снаружи (F11, системная кнопка): сверяем с размером экрана.
    const sync = () => {
      if (native && !nudging) full = innerWidth >= screen.width - 1 && innerHeight >= screen.height - 1;
    };
    window.addEventListener('resize', sync);
    return () => {
      window.removeEventListener('resize', sync);
      document.removeEventListener('fullscreenchange', fs);
      // Ушли из плеера в полном экране окна - окно возвращаем в обычный размер.
      if (full && native) void api('/api/host/fullscreen', { method: 'POST', json: { enabled: false } }).catch(() => {});
    };
  });

  $effect(() => {
    const title = src?.title || info?.title;
    if (!title || !('mediaSession' in navigator)) return;
    navigator.mediaSession.metadata = new MediaMetadata({
      title,
      artist: 'Nova',
      artwork: [{ src: new URL('/media-artwork.png', location.href).href, sizes: '512x512', type: 'image/png' }],
    });
    return () => {
      navigator.mediaSession.metadata = null;
    };
  });
</script>

<svelte:window onkeydown={key} onpointermove={poke} />

<div class="player" class:idle={!ui} class:with-sidebar={sidebar} bind:this={box} style:--top-h="{topH}px" style:--bottom-h="{bottomH}px" onpointermove={poke} role="application" aria-label="Видеоплеер">
  <!-- svelte-ignore a11y_media_has_caption -->
  <video
    bind:this={video}
    playsinline
    preload="auto"
    onloadedmetadata={onLoaded}
    ondurationchange={() => (mediaDuration = video && isFinite(video.duration) ? video.duration : 0)}
    ontimeupdate={onTime}
    onprogress={onTime}
    onplay={() => {
      volumeControl?.resume();
      paused = false;
      desiredPlaying = true;
      hlsEngine?.resumeBuffering();
      poke();
    }}
    onpause={() => {
      paused = true;
      if (!switching && session?.state !== 'loading') desiredPlaying = false;
      hlsEngine?.pauseBuffering();
      poke();
      void progress.save(true);
    }}
    onended={onEnded}
    onpointerup={tap}
    ondblclick={(e) => (e as MouseEvent).detail && matchMedia('(pointer: fine)').matches && fullscreen()}
  ></video>

  <Overlay
    shown={ui}
    {jump}
    {subtitle}
    {subLook}
    spinner={waiting}
    {toast}
    {mismatch}
    {elsewhere}
    {mutedByBrowser}
    {error}
    roomError={!!sync}
    failedFile={src ? 0 : fileId}
    failedLink={!!src}
    skipTo={inIntro && intro ? intro[1] : null}
    skipCredits={movieCredits}
    series={isSeries}
    {nextPending}
    onskipcredits={skipCredits}
    onwatchcredits={() => (creditsSkipped = true)}
    next={(inCredits || (nextEpisode.left !== null && !inCredits)) && canNext
      ? { title: nextSource?.title ?? info?.nextInfo?.label ?? '', still: info?.nextInfo?.still ?? null, countdown: nextEpisode.left, inCredits }
      : null}
    onback={back}
    onretry={() => {
      localError = '';
      if (session) session.retry();
      else if (info) begin(time);
    }}
    {onfail}
    {onwrong}
    ondismissmismatch={() => {
      mismatchOff = true;
      desiredPlaying = true;
      video?.play().catch(() => (paused = true));
    }}
    ongoelsewhere={() => {
      if (elsewhere === null) return;
      seek(elsewhere);
      elsewhere = null;
    }}
    onstay={() => (elsewhere = null)}
    onunmute={unmute}
    onskipintro={(to) => seek(to)}
    onnext={goNext}
    onstaycredits={() => {
      creditsSkipped = true;
      nextEpisode.cancel();
    }}
  />

  <!-- Совместный просмотр: чат и реакции поверх видео (видны и во весь экран). -->
  <!-- Экран конца с оценкой - только у фильма: у сериала после серии - следующая серия (или выбор серии). -->
  {#if ended && !canNext && !sync && !error && info && !isSeries}
    <EndScreen titleId={info.titleId} linkId={src?.linkId ?? null} title={src?.title ?? info.title} onreplay={() => { ended = false; seek(0); toggle(); }} onback={back} />
  {/if}
  {#if markedWatched}
    <p class="watched-chip" role="status"><Icon name="check" size={16} /> Отмечено: просмотрено</p>
  {/if}
  {#if moment !== null}
    <MomentSheet at={moment} title={src?.title ?? info?.title ?? ''} {fileId} linkId={src?.linkId ?? null} titleId={info?.titleId ?? 0} onclose={() => (moment = null)} />
  {/if}
  {@render children?.()}

  <Controls
    {marks}
    onmoment={duration ? markMoment : undefined}
    title={src?.title ?? info?.title ?? ''}
    episode={info?.episode ?? ''}
    season={src?.season ?? info?.season ?? null}
    episodeNo={src?.episodeNo ?? null}
    shown={ui}
    {paused}
    busy={waiting || !!error}
    {panel}
    {time}
    {duration}
    {bufferedPct}
    {intro}
    trickplay={info?.trickplay ?? null}
    {fileId}
    {volume}
    {muted}
    {qualityLabel}
    {rate}
    showEpisodes={info?.kind === 'series' && !src}
    showAudio={(info?.play.audio.length ?? 0) > 1}
    showSubs={!!info?.play.subs.length}
    subsOn={!!subId}
    showQuality={!!info?.hls || (!!src && (src.hls || srcLevels.length > 1))}
    {canNext}
    canTogether={!sync && (!!fileId || !!src?.linkId)}
    {roomBusy}
    {pipOk}
    {full}
    onback={back}
    ontogether={watchTogether}
    ontoggle={toggle}
    onskip={(d) => seek(time + d)}
    onseek={seek}
    ondrag={(d) => (dragging = d)}
    onvolume={onVolume}
    onpanel={onPanel}
    onnext={goNext}
    onpip={pip}
    onfullscreen={fullscreen}
    onheight={(t, b) => {
      topH = t;
      bottomH = b;
    }}
  />

  {#if panel && info}
    <Panels
      {panel}
      {info}
      linked={!!src}
      {fileId}
      {episodeFiles}
      bind:episodeSeason
      {episodesBusy}
      {qualityLabel}
      {rate}
      {volume}
      onvolume={onVolume}
      onnext={canNext?goNext:undefined}
      {alts}
      linkId={src?.linkId ?? null}
      canReportWrong={!!onwrong}
      {audio}
      {subId}
      {subLook}
      {quality}
      {origOk}
      {ladder}
      {srcLevels}
      {srcLevel}
      onpanel={onPanel}
      onepisode={pickEpisode}
      onalt={(id) => {
        panel = '';
        if (id !== src?.linkId) onalt?.(id);
      }}
      onwrong={() => {
        panel = '';
        onwrong?.();
      }}
      onaudio={chooseAudio}
      onsubs={chooseSubs}
      {night}
      onnight={toggleNight}
      skipAlways={info?.kind === 'series' && !src && intro ? skipAlways : null}
      onskipalways={toggleSkipAlways}
      onlook={setLook}
      onmoment={duration ? markMoment : undefined}
      onpip={pipOk ? () => { panel = ''; void pip(); } : undefined}
      onrate={setRate}
      onquality={setQuality}
      onlevel={pickLevel}
    />
  {/if}
</div>

<style>
  .watched-chip { position: absolute; z-index: 7; top: max(18px, env(safe-area-inset-top)); left: 50%; display: flex; align-items: center; gap: 8px; margin: 0; padding: 10px 16px; border-radius: 999px; background: #fff; color: #000; font-size: 14px; font-weight: 700; transform: translateX(-50%); animation: chip-in 0.35s var(--ease, ease) both; pointer-events: none; }
  @keyframes chip-in { from { opacity: 0; transform: translate(-50%, -8px); } }
  .player {
    position: fixed;
    inset: 0;
    background: #000;
    color: #fff;
    overflow: hidden;
    -webkit-user-select: none;
    user-select: none;
  }
  /* Чат комнаты сбоку - только на большом экране; на телефоне лёжа (низкий экран) он ложится поверх кадра. */
  @media (min-width: 801px) and (min-height: 501px) {
    .player.with-sidebar video {
      width: calc(100% - 360px);
    }
    .player.with-sidebar :global(.top),
    .player.with-sidebar :global(.bottom) {
      right: 360px;
    }
    /* Меню настроек и подсказки - левее чата, иначе уходят под него. */
    .player.with-sidebar :global(.panel) {
      right: calc(360px + clamp(14px, 3vw, 36px));
    }
  }
  .player.idle {
    cursor: none;
  }
  video {
    width: 100%;
    height: 100%;
    object-fit: contain;
    background: #000;
  }
</style>
