"""Local speech process. Only reads length-prefixed PCM from the parent."""
import json
import os
import struct
import sys
from pathlib import Path

os.environ.update(HF_HUB_OFFLINE="1", HF_HUB_DISABLE_TELEMETRY="1",
                  TOKENIZERS_PARALLELISM="false", OPENBLAS_NUM_THREADS="1",
                  MKL_NUM_THREADS="1")
import numpy as np
from faster_whisper import WhisperModel


class TurnModel(WhisperModel):
    # One thread serves a single <=28 s utterance. The upstream feature extractor
    # always zero-pads to 30 s. Skip only surplus padding, retaining at least a
    # second of context after ALL input, including pauses and the final syllable.
    frames = 3000

    def encode(self, features):
        return super().encode(np.ascontiguousarray(features[..., :self.frames]))


def load():
    root = Path(__file__).resolve().parent / "model"
    if not all((root / name).is_file() for name in
               ("model.bin", "config.json", "tokenizer.json", "preprocessor_config.json",
                "vocabulary.json")):
        raise RuntimeError("Incomplete speech model")
    return TurnModel(str(root), device="cpu", compute_type="int8",
                        cpu_threads=max(1, min(os.cpu_count() or 2, 6)),
                        num_workers=1, local_files_only=True)


def recognize(model, pcm, language):
    samples = np.frombuffer(pcm, dtype="<i2").astype(np.float32) / 32768
    samples -= samples.mean()
    peak = float(np.max(np.abs(samples)))
    rms = float(np.sqrt(np.mean(samples**2)))
    if peak < 0.004 or rms < 0.0007:
        return {"text": "", "review": True}
    # Bounded amplification of quiet recordings, with no clipping or trimming.
    samples *= min(5.0, 0.93 / peak)
    model.frames = min(3000, max(800, (len(samples) + 15999) // 16000 * 100 + 100))
    segments, info = model.transcribe(
        samples, task="transcribe", language=language, temperature=0.0,
        beam_size=3, length_penalty=0.25, condition_on_previous_text=False, without_timestamps=True,
        vad_filter=False, word_timestamps=False, no_speech_threshold=0.6,
    )
    pieces = list(segments)
    text = "".join(s.text for s in pieces).strip()
    if not text or all(s.no_speech_prob >= 0.85 for s in pieces):
        return {"text": "", "review": True}
    uncertain = (language is None and info.language_probability < 0.65
                 or any(s.avg_logprob < -0.75 or s.no_speech_prob > 0.45
                        or s.compression_ratio > 2.4 for s in pieces)
                 or np.mean(np.abs(np.frombuffer(pcm, dtype="<i2").astype(np.float32)) >= 32760) > .02)
    return {"text": text, "review": bool(uncertain)}


def serve(model):
    source, sink = sys.stdin.buffer, sys.stdout.buffer
    while True:
        header = source.read(5)
        if len(header) != 5:
            break
        size, code = struct.unpack("<IB", header)
        if not 6400 <= size <= 896000 or size % 2 or code > 2:
            break
        pcm = source.read(size)
        if len(pcm) != size:
            break
        result = recognize(model, pcm, ("en", "ur", None)[code])
        data = json.dumps(result, ensure_ascii=False).encode("utf-8")
        if len(data) > 32768:
            break
        sink.write(struct.pack("<I", len(data)) + data)
        sink.flush()
        del pcm, data, result


if __name__ == "__main__":
    engine = load()
    if sys.argv[1:] == ["--check"]:
        assert not recognize(engine, bytes(16000), "en")["text"]
        print("Verified offline speech model and silence rejection.")
    else:
        serve(engine)
