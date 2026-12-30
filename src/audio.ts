// Microphone access is limited to a permission check or a visible listening turn.
export async function microphone(device = "", processed = true) {
  if (!navigator.mediaDevices?.getUserMedia)
    throw Error("Microphone access requires the Windows app.");
  return navigator.mediaDevices.getUserMedia({
    audio: {
      channelCount: 1,
      ...(device ? { deviceId: { exact: device } } : {}),
      echoCancellation: processed,
      noiseSuppression: processed,
      autoGainControl: processed,
    },
    video: false,
  });
}
export function release(stream: MediaStream) {
  stream.getTracks().forEach((track) => track.stop());
}
function encode(samples: Int16Array, n: number) {
  const bytes = new Uint8Array(samples.buffer, 0, n * 2);
  let text = "";
  for (let i = 0; i < bytes.length; i += 16384)
    text += String.fromCharCode(...bytes.subarray(i, i + 16384));
  return btoa(text);
}
export type Recorder = { stop: () => void; cancel: () => void };
type Events = {
  meter: (peak: number) => void;
  chunk?: (audio: string) => void;
  hold: boolean;
  device: string;
  processed: boolean;
  unfinished: () => boolean;
  done: (audio: () => string) => void;
  error: (message: string) => void;
};
export function record(events: Events): Recorder {
  let closed = false,
    stream: MediaStream | undefined,
    ctx: AudioContext | undefined,
    node: AudioWorkletNode | undefined;
  let size = 0,
    voice = 0,
    quiet = 0,
    sent = 0,
    noise = 0.002,
    lastBlock = performance.now();
  const floor: number[] = [];
  const heartbeat = window.setInterval(() => {
    if (!closed && node && performance.now() - lastBlock > 2100) {
      dispose();
      events.error("Microphone stopped sending audio. Reconnect it and retry.");
    }
  }, 500);
  const pcm = new Int16Array(16000 * 28);
  const timeout = window.setTimeout(() => {
    if (!closed) {
      dispose();
      events.error("Capture timed out. Please use a shorter request.");
    }
  }, 31000);
  function dispose() {
    closed = true;
    window.clearTimeout(timeout);
    window.clearInterval(heartbeat);
    if (stream) release(stream);
    if (node) {
      node.port.onmessage = null;
      node.disconnect();
    }
    if (ctx) void ctx.close();
  }
  function finish() {
    if (closed) return;
    dispose();
    if (voice < 3)
      events.error("I didn’t catch that. Check the microphone and try again.");
    else {
      if (events.chunk && size > sent) {
        const tail = pcm.slice(sent, size);
        events.chunk(encode(tail, tail.length));
      }
      // Only encode a complete turn for multilingual recognition or recovery.
      events.done(() => encode(pcm, size));
    }
  }
  async function start() {
    try {
      ctx = new AudioContext({ sampleRate: 16000 });
      await ctx.resume();
      if (closed) return;
      stream = await microphone(events.device, events.processed);
      if (closed) {
        release(stream);
        return;
      }
      stream.getAudioTracks()[0].onended = () => {
        if (!closed) {
          dispose();
          events.error("Microphone disconnected.");
        }
      };
      await ctx.audioWorklet.addModule("/pcm.js");
      if (closed) return;
      node = new AudioWorkletNode(ctx, "defri-input");
      lastBlock = performance.now();
      node.onprocessorerror = () => {
        if (closed) return;
        dispose();
        events.error("Audio capture stopped. Please retry.");
      };
      node.port.onmessage = ({ data }: { data: Int16Array }) => {
        if (closed) return;
        lastBlock = performance.now();
        let sum = 0;
        for (const x of data) sum += x * x;
        const rms = Math.sqrt(sum / data.length) / 32768;
        events.meter(Math.min(1, rms * 12));
        // Estimate the quiet floor over the last two seconds. Keep the
        // first syllable and avoid learning a long vowel as background noise.
        floor.push(rms);
        if (floor.length > 32) floor.shift();
        if (floor.length >= 8) {
          const low = [...floor].sort((a, b) => a - b)[
            Math.floor(floor.length * 0.15)
          ];
          noise = 0.8 * noise + 0.2 * Math.min(low, 0.009);
        }
        if (rms > Math.max(0.005, noise * (quiet ? 2.4 : 1.75))) {
          voice++;
          quiet = 0;
        } else {
          quiet++;
        }
        if (size + data.length > pcm.length) {
          dispose();
          events.error(
            "The recording reached 28 seconds. Please split the request.",
          );
          return;
        }
        pcm.set(data, size);
        size += data.length;
        if (
          (!events.hold &&
            quiet >= (events.chunk ? (events.unfinished() ? 12 : 6) : 11) &&
            voice >= 3) ||
          (voice < 3 && size >= 160000)
        ) {
          finish();
          return;
        }
        // Transfer each sample once, in 128 ms blocks. No accumulating WAV.
        if (events.chunk && size - sent >= 2048) {
          const block = pcm.slice(sent, size);
          sent = size;
          events.chunk(encode(block, block.length));
        }
      };
      ctx.createMediaStreamSource(stream).connect(node);
      node.connect(ctx.destination);
    } catch {
      if (!closed) {
        dispose();
        events.error(
          "Microphone unavailable. Check Windows privacy settings, then retry.",
        );
      }
    }
  }
  void start();
  return { stop: finish, cancel: dispose };
}
