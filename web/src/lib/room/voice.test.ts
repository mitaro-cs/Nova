import { describe, expect, it } from 'vitest';
import { tuneOpus } from './voice.svelte';

const SDP = 'v=0\r\nm=audio 9 UDP/TLS/RTP/SAVPF 111 63\r\na=rtpmap:111 opus/48000/2\r\na=fmtp:111 minptime=10;useinbandfec=1\r\na=rtpmap:63 red/48000/2\r\n';

describe('tuneOpus', () => {
  it('голос: FEC, DTX, моно, 40 кбит/с - и старые параметры сохраняются', () => {
    const out = tuneOpus(SDP);
    const fmtp = /a=fmtp:111 ([^\r\n]*)/.exec(out)![1];
    expect(fmtp).toContain('minptime=10');
    for (const p of ['useinbandfec=1', 'usedtx=1', 'stereo=0', 'sprop-stereo=0', 'maxaveragebitrate=40000']) expect(fmtp).toContain(p);
    expect(out.match(/a=fmtp:111/g)).toHaveLength(1);
  });
  it('нет строки fmtp - добавляет её после rtpmap', () => {
    const out = tuneOpus('v=0\r\na=rtpmap:109 opus/48000/2\r\na=sendrecv\r\n');
    expect(out).toMatch(/a=rtpmap:109 opus\/48000\/2\r\na=fmtp:109 useinbandfec=1;usedtx=1/);
  });
  it('без Opus - как было', () => expect(tuneOpus('v=0\r\n')).toBe('v=0\r\n'));
});
