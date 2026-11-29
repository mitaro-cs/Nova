import { post } from '$lib/api';

// Голосовой чат комнаты: браузеры говорят друг с другом напрямую (WebRTC), сервер Nova только
// передаёт сигналы (предложение, ответ, адреса) через поток событий комнаты. Новенький звонит всем,
// кто уже в чате; встречные звонки разводит «вежливый» (у кого id больше - уступает).
// Адрес снаружи узнаём у общих STUN-серверов - иначе через туннель браузеры друг друга не найдут.
//
// Чтобы разговор шёл без помех (29.11, просьба владельца):
// - сигналы одного человека обрабатываются строго по очереди, адреса ждут предложения (раньше терялись
//   и связь иногда молча не появлялась); оборвалась - переподключаемся сами (ICE restart);
// - «наушники» или «динамики»: в наушниках эхоподавление выключено - система не переводит звук фильма
//   в «режим звонка» (в Safari и окне на Mac он становился глухим); в динамиках включено - друзья не слышат ваш фильм;
// - шумовые ворота: микрофон передаёт, только пока вы говорите - звук фильма и шум в паузах не уходят;
// - пока говорит друг, фильм на секунду тише (событие `nova-voice-duck`, его слушает плеер);
// - Opus для голоса: защита от потерь (FEC), в тишине не передаём (DTX), моно.

const ICE: RTCIceServer[] = [{ urls: 'stun:stun.l.google.com:19302' }, { urls: 'stun:stun.cloudflare.com:3478' }];
const MODE_KEY = 'nova-voice-mode';
/** Во сколько раз тише фильм, пока говорит друг. */
const DUCK = 0.35;

export type VoiceMode = 'phones' | 'speakers';
export type PeerState = 'connecting' | 'ok' | 'retry' | 'failed';

type Signal =
  | { type: 'offer' | 'answer'; sdp: RTCSessionDescriptionInit }
  | { type: 'ice'; candidate: RTCIceCandidateInit };

/** Голосовой Opus: моно, FEC и DTX, до 40 кбит/с. */
export function tuneOpus(sdp: string): string {
  const pt = /a=rtpmap:(\d+) opus\/48000/i.exec(sdp)?.[1];
  if (!pt) return sdp;
  const want: Record<string, string> = { useinbandfec: '1', usedtx: '1', stereo: '0', 'sprop-stereo': '0', maxaveragebitrate: '40000' };
  const line = new RegExp(`a=fmtp:${pt} ([^\\r\\n]*)`);
  const found = line.exec(sdp);
  const params = new Map((found?.[1] ?? '').split(';').map((p) => p.trim()).filter(Boolean).map((p) => p.split('=') as [string, string]));
  for (const [k, v] of Object.entries(want)) params.set(k, v);
  const fmtp = `a=fmtp:${pt} ${[...params].map(([k, v]) => `${k}=${v}`).join(';')}`;
  if (found) return sdp.replace(line, fmtp);
  return sdp.replace(new RegExp(`(a=rtpmap:${pt} opus/48000[^\\r\\n]*)(\\r?\\n)`, 'i'), `$1$2${fmtp}$2`);
}

function storedMode(): VoiceMode | null {
  try {
    const v = localStorage.getItem(MODE_KEY);
    return v === 'phones' || v === 'speakers' ? v : null;
  } catch {
    return null;
  }
}

export class Voice {
  on = $state(false);
  muted = $state(false);
  busy = $state(false);
  error = $state('');
  /** Как слушает человек: в наушниках или через динамики (запоминается). null - ещё не выбрал. */
  mode = $state<VoiceMode | null>(storedMode());
  /** Кто в голосовом чате (id профилей). */
  ids = $state<number[]>([]);
  /** Кто сейчас говорит. */
  speaking = $state<Record<number, boolean>>({});
  /** Связь с каждым собеседником. */
  links = $state<Record<number, PeerState>>({});

  private peers = new Map<number, RTCPeerConnection>();
  private queues = new Map<number, Promise<void>>();
  private pendingIce = new Map<number, RTCIceCandidateInit[]>();
  private retryTimers = new Map<number, ReturnType<typeof setTimeout>>();
  private tries = new Map<number, number>();
  private audios = new Map<number, HTMLAudioElement>();
  private stops = new Map<number, () => void>();
  private mic: MediaStream | null = null;
  private out: MediaStream | null = null;
  private gateStop: (() => void) | null = null;
  private ctx: AudioContext | null = null;
  private duckTimer: ReturnType<typeof setTimeout> | undefined;
  private ducked = false;

  constructor(
    private room: string,
    private me: number,
  ) {}

  private send(to: number, data: Signal) {
    post(`/api/rooms/${this.room}/signal`, { to, data }).catch(() => {});
  }

  setMode(mode: VoiceMode) {
    this.mode = mode;
    try {
      localStorage.setItem(MODE_KEY, mode);
    } catch {
      /* выбор просто не запомнится */
    }
    // Уже в голосе - пересобираем микрофон с новым эхоподавлением, связь не рвём.
    if (this.on) void this.reopenMic();
  }

  private async openMic(): Promise<MediaStream> {
    const phones = this.mode === 'phones';
    return navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: !phones, noiseSuppression: true, autoGainControl: true, channelCount: 1 },
    });
  }

  async join() {
    this.error = '';
    if (!navigator.mediaDevices?.getUserMedia) {
      this.error = 'Микрофон работает только по защищённой ссылке (https) или в окне на этом компьютере';
      return;
    }
    this.busy = true;
    try {
      this.mic = await this.openMic();
    } catch {
      this.error = 'Нет доступа к микрофону - разрешите его в браузере';
      this.busy = false;
      return;
    }
    this.out = this.gate(this.mic);
    this.on = true;
    this.muted = false;
    const others = this.ids.filter((i) => i !== this.me);
    await post(`/api/rooms/${this.room}/voice`, { on: true }).catch(() => {});
    for (const id of others) this.call(id);
    this.busy = false;
  }

  private async reopenMic() {
    try {
      const fresh = await this.openMic();
      this.mic?.getTracks().forEach((t) => t.stop());
      this.gateStop?.();
      this.mic = fresh;
      this.out = this.gate(fresh);
      const track = this.out.getAudioTracks()[0];
      if (track) track.enabled = !this.muted;
      for (const pc of this.peers.values()) for (const s of pc.getSenders()) if (s.track?.kind === 'audio' || !s.track) await s.replaceTrack(track ?? null).catch(() => {});
    } catch {
      this.error = 'Не удалось переключить микрофон';
    }
  }

  leave(tell = true) {
    for (const id of [...this.peers.keys()]) this.drop(id);
    this.gateStop?.();
    this.gateStop = null;
    this.mic?.getTracks().forEach((t) => t.stop());
    this.out?.getTracks().forEach((t) => t.stop());
    this.mic = this.out = null;
    this.ctx?.close().catch(() => {});
    this.ctx = null;
    if (this.on && tell) post(`/api/rooms/${this.room}/voice`, { on: false }).catch(() => {});
    this.on = false;
    this.speaking = {};
    this.links = {};
    this.duck(false, true);
  }

  toggleMute() {
    this.muted = !this.muted;
    this.out?.getAudioTracks().forEach((t) => (t.enabled = !this.muted));
  }

  /** Кто в чате - из комнаты; ушедших отключаем. */
  setIds(ids: number[]) {
    this.ids = ids;
    for (const id of [...this.peers.keys()]) if (!ids.includes(id)) this.drop(id);
  }

  /** Сигналы одного человека - строго по очереди: адрес не обгоняет предложение. */
  signal(from: number, data: Signal) {
    if (!this.on || from === this.me) return;
    const prev = this.queues.get(from) ?? Promise.resolve();
    const next = prev.then(() => this.handle(from, data)).catch(() => {});
    this.queues.set(from, next);
  }

  private async handle(from: number, data: Signal) {
    if (!this.on) return;
    const pc = this.pc(from);
    if (data.type === 'offer') {
      if (pc.signalingState !== 'stable') {
        // Позвонили друг другу разом: уступает тот, у кого id больше.
        if (this.me < from) return;
        await pc.setLocalDescription({ type: 'rollback' });
      }
      await pc.setRemoteDescription(data.sdp);
      await this.flushIce(from, pc);
      const answer = await pc.createAnswer();
      await pc.setLocalDescription({ type: 'answer', sdp: tuneOpus(answer.sdp ?? '') });
      if (pc.localDescription) this.send(from, { type: 'answer', sdp: pc.localDescription.toJSON() });
    } else if (data.type === 'answer') {
      if (pc.signalingState === 'have-local-offer') {
        await pc.setRemoteDescription(data.sdp);
        await this.flushIce(from, pc);
      }
    } else if (data.type === 'ice') {
      // Предложения ещё нет - адрес подождёт.
      if (!pc.remoteDescription) {
        const list = this.pendingIce.get(from) ?? [];
        list.push(data.candidate);
        this.pendingIce.set(from, list);
      } else await pc.addIceCandidate(data.candidate).catch(() => {});
    }
  }

  private async flushIce(id: number, pc: RTCPeerConnection) {
    const list = this.pendingIce.get(id);
    this.pendingIce.delete(id);
    for (const c of list ?? []) await pc.addIceCandidate(c).catch(() => {});
  }

  private setLink(id: number, s: PeerState) {
    if (this.links[id] !== s) this.links = { ...this.links, [id]: s };
  }

  private pc(id: number): RTCPeerConnection {
    const have = this.peers.get(id);
    if (have) return have;
    const pc = new RTCPeerConnection({ iceServers: ICE });
    this.peers.set(id, pc);
    this.setLink(id, 'connecting');
    const track = this.out?.getAudioTracks()[0];
    if (track) pc.addTrack(track, this.out!);
    pc.onicecandidate = (e) => e.candidate && this.send(id, { type: 'ice', candidate: e.candidate.toJSON() });
    pc.ontrack = (e) => {
      const s = e.streams[0] ?? new MediaStream([e.track]);
      // Голос - без лишней задержки: буфер против рывков, но не больше нужного.
      try {
        (e.receiver as RTCRtpReceiver & { jitterBufferTarget?: number | null }).jitterBufferTarget = 60;
      } catch {
        /* старый браузер - его буфер по умолчанию */
      }
      let a = this.audios.get(id);
      if (!a) {
        a = new Audio();
        a.autoplay = true;
        this.audios.set(id, a);
      }
      a.srcObject = s;
      a.play().catch(() => {});
      this.meter(id, s);
    };
    pc.onconnectionstatechange = () => {
      const st = pc.connectionState;
      if (st === 'connected') {
        clearTimeout(this.retryTimers.get(id));
        this.tries.delete(id);
        this.setLink(id, 'ok');
      } else if (st === 'disconnected') {
        // Часто проходит само; не прошло за 4 с - переподключаемся.
        this.setLink(id, 'retry');
        clearTimeout(this.retryTimers.get(id));
        this.retryTimers.set(id, setTimeout(() => pc.connectionState === 'disconnected' && this.restart(id), 4000));
      } else if (st === 'failed') this.restart(id);
    };
    return pc;
  }

  /** Связь оборвалась: перезапуск ICE делает тот, у кого id меньше (второй ответит на его предложение). */
  private restart(id: number) {
    const pc = this.peers.get(id);
    if (!pc || !this.on) return;
    this.setLink(id, 'retry');
    if (this.me > id) {
      // Ждём предложения; не пришло за 12 с - связи нет.
      clearTimeout(this.retryTimers.get(id));
      this.retryTimers.set(id, setTimeout(() => pc.connectionState !== 'connected' && this.setLink(id, 'failed'), 12000));
      return;
    }
    const tries = this.tries.get(id) ?? 0;
    if (tries >= 3) return this.setLink(id, 'failed');
    this.tries.set(id, tries + 1);
    pc.restartIce();
    void this.call(id, true);
  }

  private async call(id: number, iceRestart = false) {
    const pc = this.pc(id);
    try {
      const offer = await pc.createOffer({ iceRestart });
      await pc.setLocalDescription({ type: 'offer', sdp: tuneOpus(offer.sdp ?? '') });
      if (pc.localDescription) this.send(id, { type: 'offer', sdp: pc.localDescription.toJSON() });
    } catch {
      this.setLink(id, 'failed');
    }
  }

  private drop(id: number) {
    this.peers.get(id)?.close();
    this.peers.delete(id);
    this.queues.delete(id);
    this.pendingIce.delete(id);
    clearTimeout(this.retryTimers.get(id));
    this.retryTimers.delete(id);
    this.tries.delete(id);
    const a = this.audios.get(id);
    if (a) a.srcObject = null;
    this.audios.delete(id);
    this.stops.get(id)?.();
    this.stops.delete(id);
    const { [id]: _, ...rest } = this.speaking;
    this.speaking = rest;
    const { [id]: __, ...links } = this.links;
    this.links = links;
    this.syncDuck();
  }

  private audio(): AudioContext {
    this.ctx ??= new AudioContext({ latencyHint: 'interactive' });
    if (this.ctx.state === 'suspended') void this.ctx.resume().catch(() => {});
    return this.ctx;
  }

  /**
   * Шумовые ворота: в собеседников уходит не сам микрофон, а он же через «ворота», которые открываются,
   * когда голос громче фона на 12 дБ (фон - медленно ползущий минимум). Открываются сразу, держатся 350 мс
   * после последнего слова и закрываются за 120 мс - начало и конец фраз не обрезаются.
   */
  private gate(mic: MediaStream): MediaStream {
    try {
      const ctx = this.audio();
      const src = ctx.createMediaStreamSource(mic);
      const an = ctx.createAnalyser();
      an.fftSize = 1024;
      const g = ctx.createGain();
      g.gain.value = 0;
      const dst = ctx.createMediaStreamDestination();
      src.connect(an);
      src.connect(g);
      g.connect(dst);
      const buf = new Float32Array(an.fftSize);
      let floor = -60;
      let open = false;
      let lastLoud = 0;
      const t = setInterval(() => {
        an.getFloatTimeDomainData(buf);
        let sum = 0;
        for (const v of buf) sum += v * v;
        const db = 10 * Math.log10(sum / buf.length + 1e-12);
        // Фон: быстро опускается, медленно поднимается (голос его не утаскивает вверх).
        floor = db < floor ? floor + (db - floor) * 0.3 : floor + (db - floor) * 0.004;
        const now = performance.now();
        const loud = db > Math.max(floor + 12, -58);
        if (loud) lastLoud = now;
        const want = loud || now - lastLoud < 350;
        if (want !== open) {
          open = want;
          const at = ctx.currentTime;
          g.gain.cancelScheduledValues(at);
          g.gain.setTargetAtTime(open ? 1 : 0, at, open ? 0.005 : 0.04);
        }
        const talking = open && !this.muted;
        if (!!this.speaking[this.me] !== talking) this.speaking = { ...this.speaking, [this.me]: talking };
      }, 20);
      this.gateStop = () => {
        clearInterval(t);
        src.disconnect();
        g.disconnect();
      };
      return dst.stream;
    } catch {
      // Web Audio недоступен - отправляем микрофон как есть.
      return mic;
    }
  }

  /** Говорит ли собеседник - громкость его звука раз в 100 мс (ворота у него уже отсекли фон). */
  private meter(id: number, s: MediaStream) {
    this.stops.get(id)?.();
    try {
      const ctx = this.audio();
      const src = ctx.createMediaStreamSource(s);
      const an = ctx.createAnalyser();
      an.fftSize = 512;
      src.connect(an);
      const buf = new Float32Array(an.fftSize);
      const t = setInterval(() => {
        an.getFloatTimeDomainData(buf);
        let sum = 0;
        for (const v of buf) sum += v * v;
        const on = 10 * Math.log10(sum / buf.length + 1e-12) > -50;
        if (!!this.speaking[id] !== on) {
          this.speaking = { ...this.speaking, [id]: on };
          this.syncDuck();
        }
      }, 100);
      this.stops.set(id, () => {
        clearInterval(t);
        src.disconnect();
      });
    } catch {
      /* без индикатора - голос всё равно идёт */
    }
  }

  /** Говорит кто-то из друзей - фильм тише; замолчали - через 700 мс громкость возвращается. */
  private syncDuck() {
    const talking = Object.entries(this.speaking).some(([id, on]) => on && Number(id) !== this.me);
    this.duck(talking);
  }

  private duck(on: boolean, now = false) {
    clearTimeout(this.duckTimer);
    if (on === this.ducked) return;
    const apply = () => {
      this.ducked = on;
      window.dispatchEvent(new CustomEvent('nova-voice-duck', { detail: { level: on ? DUCK : 1 } }));
    };
    if (on || now) apply();
    else this.duckTimer = setTimeout(apply, 700);
  }
}
