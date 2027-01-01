import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowUp,
  ArrowRight,
  ArrowLeft,
  Mic,
  MicOff,
  Keyboard,
  Settings2,
  Monitor,
  X,
  Check,
  ShieldCheck,
  Power,
  AudioLines,
  Pause,
  History,
  RefreshCw,
  Eye,
  ChevronRight,
  Command,
  LoaderCircle,
  BookOpen,
  Square,
  Sun,
  Moon,
  StopCircle,
  Trash2,
  LockKeyhole,
  FolderOpen,
} from "lucide-react";
import "@fontsource-variable/inter";
import "./style.css";
import Silk from "./Silk";
import { microphone, record, release, type Recorder } from "./audio";
const native = isTauri();
type Target = { id: number; pid: number; app: string; title: string };
type Hardware = {
  cpu: string;
  ram: number;
  available: number;
  threads: number;
  keys: boolean[];
  timings?: { stage: string; ms: number; ok: boolean }[];
};
// A partial is only a veto signal. It can never authorize an action.
function spokenIntent(words: string) {
  const text = words
    .trim()
    .toLowerCase()
    .replace(/[.,!?]+$/g, "")
    .replace(
      /^(?:(?:hey defri|defri|can you|could you|please|just)[ ,]+)+/,
      "",
    );
  if (
    /^(?:type |(?:take |write |create |make )?a? ?note |open notepad (?:and |then |and then )type )/.test(
      text,
    )
  )
    return "dictation";
  if (
    /^(?:stop|cancel|no|instead)\b/.test(text) ||
    /\b(?:do not|don['’]?t|never|not|cancel|instead)\b/.test(text) ||
    /(?:^|\s)(?:نہیں|مت)(?:[۔،.!?\s]|$)/u.test(text)
  )
    return "negative";
  if (/^(?:open|launch|search|visit|start|go to)\b/.test(text)) return "launch";
  if (/^(?:how|why|when|what|which|where|explain)\b/.test(text))
    return "question";
  return (
    /^(minimi[sz]e|maximi[sz]e|restore|close|press|click|type|scroll|drag|hold|move|switch|snap)\b/
      .exec(text)?.[1]
      .replace("ise", "ize") ?? ""
  );
}
function needsClarification(message: string) {
  return /which (?:visible |one|control|command)|several controls|two different|readings disagree|different action|more than one search/i.test(
    message,
  );
}
// A WebView IPC promise can outlive a cancelled turn. The caller also checks
// its generation after every await, before updating a caption or dispatching.
async function within<T>(work: Promise<T>, ms: number): Promise<T> {
  let timer = 0;
  try {
    return await Promise.race([
      work,
      new Promise<never>((_, reject) => {
        timer = window.setTimeout(
          () =>
            reject(Error("Speech took too long. Retry or edit your request.")),
          ms,
        );
      }),
    ]);
  } finally {
    window.clearTimeout(timer);
  }
}

function timings(rows: Hardware["timings"] = []) {
  const names: Record<string, string> = {
    capture: "Microphone",
    queue: "Queue full",
    caption: "Live caption",
    finish: "Caption check",
    recovery: "Full speech turn",
    cancel: "Cancellation",
    spawn: "Speech process",
    integrity: "Model verification",
    write: "Audio transfer",
    decode: "Recognition output",
    deadline: "Interface timeout",
    lost: "Microphone interrupted",
    startup: "Speech startup",
    speech: "Caption decoder",
    verification: "Final transcript",
    plan: "Planning",
    execute: "Action",
  };
  return Object.entries(names).map(([key, label]) => {
    const samples = rows.filter((r) => r.stage === key);
    if (!samples.length) return null;
    const times = samples
      .filter((r) => r.ok)
      .map((r) => r.ms)
      .sort((a, b) => a - b);
    const percentile = (p: number) => times[Math.ceil(p * times.length) - 1];
    return (
      <p className="caption" key={key}>
        {label} ·{" "}
        {times.length
          ? "median " +
            percentile(0.5) +
            " ms · p95 " +
            percentile(0.95) +
            " ms"
          : "No successes"}{" "}
        · {times.length}/{samples.length} OK
      </p>
    );
  });
}

const titles = {
  input: "Desktop input",
  window: "Window control",
  switch: "Switch to app",
  launch: "Launch app",
  installed: "Open installed app",
  browse: "Open website",
  browser: "Open in browser",
  type: "Type in a blank document or search field",
  searchfield: "Browser search field",
  note: "Create a new note",
  inspect: "Inspect controls",
  focus: "Highlight control",
  click: "Click control",
  answer: "Guidance",
};
type Outcome = {
  outcome: "uncertain";
  detail: string;
  task: number;
  step: number;
};
type Checkpoint = { task: number; step: number; stage: string; status: string };
type Plan = {
  preview?: boolean;
  progress?: string;
  effect?: string;
  step?: number;
  kind: keyof typeof titles;
  op?: string;
  instant?: boolean;
  text?: string;
  url?: string;
  label?: string;
  name?: string;
  app?: string;
};
type Screen =
  | "setup"
  | "settings"
  | "idle"
  | "listen"
  | "receipt"
  | "waiting"
  | "review"
  | "result"
  | "type"
  | "window"
  | "history"
  | "commands"
  | "error";
type Entry = { title: string; detail: string; time: number };
const defaults = {
  ready: false,
  mic: false,
  window: false,
  voice: true,
  speed: 100,
  instant: true,
  preview: false,
  batch: 256,
  processed: true,
  device: "",
  language: "en",
  rate: 0,
  light: false,
  motion: true,
  guide: false,
  hold: false,
  allow: {
    inspect: true,
    launch: true,
    browse: true,
    click: true,
    note: true,
    type: true,
  },
};
const commands = [
  ["Launch an app", "Open Calculator"],
  ["Write a note", "Take a note Call home tomorrow."],
  ["Window controls", "Minimize the window"],
  ["Restore a window", "Restore the window"],
  ["Arrange windows", "Snap left"],
  ["Scroll a page", "Scroll down"],
  ["Switch browser tabs", "Next tab"],
  ["Switch to an open app", "Switch to Chrome"],
  ["Visit a website", "Open https://github.com/NittinChughani/Defri"],
  ["See available controls", "Inspect window"],
  ["Highlight a button", "Highlight Back"],
  ["Use a control", "Click Back"],
  ["Open and write", "Open Notepad and type Hello from Defri"],
  ["Move pointer", "Move the pointer to Back"],
  ["Use a keyboard shortcut", "Press Shift Tab"],
  ["Dictate in blank Notepad", "Type Hello from Defri"],
];
const icon = <img className="logo" src="/touch.png" alt="" draggable={false} />;
function Toggle({
  value,
  onChange,
  label,
  disabled = false,
}: {
  value: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      role="switch"
      aria-checked={value}
      aria-label={label}
      disabled={disabled}
      onClick={() => onChange(!value)}
    >
      <i />
    </button>
  );
}
function Wave({ active = false }: { active?: boolean }) {
  return (
    <div aria-hidden className={"bars " + (active ? "active" : "")}>
      {Array.from({ length: 19 }, (_, i) => (
        <i
          key={i}
          style={
            {
              "--n": i,
              "--h":
                (Math.sin(i * 2.78) ** 2 * 0.74 + 0.26) *
                Math.sin(((i + 1) * Math.PI) / 20),
            } as React.CSSProperties
          }
        />
      ))}
    </div>
  );
}
function App() {
  const [prefs, set] = useState<typeof defaults>(() => {
    try {
      const stored = JSON.parse(localStorage.getItem("defri2") || "null");
      if (!stored) return defaults;
      return {
        ...defaults,
        ...stored,
        allow: { ...defaults.allow, ...stored.allow },
        // Previously granted access was limited to manually attached windows.
        window: stored.instant === undefined ? false : stored.window,
        instant: stored.instant ?? true,
      };
    } catch {
      return defaults;
    }
  });
  const patch = (v: Partial<typeof defaults>) =>
    set((prev) => ({ ...prev, ...v }));
  const [screen, view] = useState<Screen>(prefs.ready ? "idle" : "setup");
  const [tab, tabTo] = useState("Voice"),
    [hw, hardware] = useState<Hardware>();
  const [packs, setPacks] = useState<boolean[]>([]),
    [downloading, setDownload] = useState(-1),
    [progress, setProgress] = useState(0);
  async function install(index: number) {
    setDownload(index);
    setProgress(0);
    warn("");
    try {
      await invoke("install_pack", { index });
      setPacks(await invoke<boolean[]>("pack_status"));
    } catch (e) {
      warn(String(e));
    } finally {
      setDownload(-1);
    }
  }
  const samples = useRef<NonNullable<Hardware["timings"]>>([]);
  const stopped = useRef(Promise.resolve());
  function sampleStage(stage: string, start: number, ok = true) {
    samples.current = [
      ...samples.current,
      { stage, ms: Math.round(performance.now() - start), ok },
    ].slice(-32);
  }
  function halt() {
    if (!native) return;
    const start = performance.now();
    stopped.current = invoke("stop")
      .then(() => sampleStage("cancel", start))
      .catch(() => sampleStage("cancel", start, false));
  }
  async function beginTurn(generation: number) {
    await within(stopped.current, 2400);
    if (generation !== seq.current) throw Error("Stopped");
    return within(
      invoke<number>("begin", { window: prefs.window && !prefs.guide }),
      3000,
    );
  }
  const unverified = useRef(false);
  const checkpoint = useRef<Checkpoint | null>(null);
  const [jobs, setJobs] = useState<{ prompt: string; note: string }[]>([]);
  const [devices, setDevices] = useState<MediaDeviceInfo[]>([]);
  const calibration = useRef<{ key: string; floor: number } | null>(null);
  const inputKey = JSON.stringify([prefs.device, prefs.processed]);
  const [testing, setTesting] = useState(false);
  const [testReport, setTestReport] = useState("");
  const permissions = {
    ...prefs.allow,
    inspect: prefs.window,
    window: prefs.window,
  };
  function keepTask(prompt: string, note: string) {
    if (prompt.trim())
      setJobs((list) => [...list, { prompt, note }].slice(-12));
  }
  function pauseTask() {
    const step = checkpoint.current;
    keepTask(
      draft,
      step
        ? "Paused at step " +
            (step.step + 1) +
            " · " +
            step.stage +
            ". Check prior changes."
        : "Paused · Check prior changes.",
    );
    cancel();
  }
  function uncertain(result: Outcome, instant = false) {
    stopLoop();
    off();
    write("");
    const item = {
      title: "Check the result",
      detail: result.detail,
      time: Date.now(),
    };
    history((list) => [item, ...list].slice(0, 25));
    if (instant) {
      unverified.current = true;
      const now = seq.current;
      say(result.detail);
      view("receipt");
      window.setTimeout(() => {
        if (seq.current === now) view("idle");
      }, 2900);
      return;
    }
    display(item);
    view("result");
  }
  const [granting, ask] = useState(false),
    [warning, warn] = useState("");
  const [draft, write] = useState(""),
    [status, say] = useState(""),
    [plan, propose] = useState<Plan>(),
    [result, display] = useState<Entry>(),
    [entries, history] = useState<Entry[]>([]);
  const [talking, speaking] = useState(false),
    [loop, repeat] = useState(false);
  const [targets, list] = useState<Target[]>([]),
    [target, attach] = useState<Target>(),
    [finding, find] = useState(false);
  const [image, snapshot] = useState(false),
    [watch, observe] = useState(false),
    [changes, changed] = useState(0);
  const selected = useRef<{ window: Target; expires: number } | null>(null);
  const [area, crop] = useState("whole");
  const [picture, include] = useState(false),
    [track, follow] = useState(false);
  const seq = useRef(0),
    id = useRef(0),
    rec = useRef<Recorder | null>(null),
    keys = useRef(false),
    root = useRef<HTMLDivElement>(null),
    queue = useRef(Promise.resolve());
  const text = useRef<HTMLTextAreaElement>(null),
    looping = useRef(false);
  const mode =
    screen === "setup" || screen === "settings"
      ? screen
      : screen === "idle"
        ? "bar"
        : screen === "listen" || screen === "waiting" || screen === "receipt"
          ? "listen"
          : screen === "window" || screen === "commands" || screen === "history"
            ? "tools"
            : "task";
  const tools = mode === "tools" || mode === "task";
  const summon = useRef(() => {}),
    up = useRef(() => {}),
    panic = useRef(() => {});
  useEffect(() => {
    if (native && screen === "idle") halt();
  }, [screen]);
  function stopLoop() {
    repeat(false);
    looping.current = false;
  }
  function off() {
    selected.current = null;
    attach(undefined);
    snapshot(false);
    observe(false);
    changed(0);
  }
  function invalidate() {
    setTesting(false);
    setTestReport("");
    seq.current++;
    unverified.current = false;
    checkpoint.current = null;
    id.current = 0;
    rec.current?.cancel();
    rec.current = null;
    keys.current = false;
    speaking(false);
    propose(undefined);
    say("");
    warn("");
    halt();
  }
  function cancel() {
    invalidate();
    off();
    stopLoop();
    write("");
    view(prefs.ready ? "idle" : "setup");
  }
  function error(message: unknown) {
    invalidate();
    stopLoop();
    // Keep the explicitly attached labels for a correction, without a
    // running watcher, snapshot or renewed lifetime.
    if (
      needsClarification(String(message)) &&
      selected.current &&
      selected.current.expires > Date.now()
    ) {
      observe(false);
      snapshot(false);
    } else off();
    say(String(message));
    view("error");
  }
  function settings() {
    invalidate();
    stopLoop();
    off();
    if (native)
      void invoke<Hardware>("hardware")
        .then(hardware)
        .catch(() => {});
    tabTo("Voice");
    view("settings");
  }
  function back() {
    stopTest();
    warn("");
    view(prefs.ready ? "idle" : "setup");
  }
  function input(value = "") {
    invalidate();
    stopLoop();
    write(value);
    view("type");
  }
  function start() {
    patch({ ready: true });
    warn("");
    view("idle");
  }
  function stopTest() {
    if (testing) invalidate();
    setTestReport("");
  }
  async function testMic() {
    if (testing) {
      stopTest();
      return;
    }
    if (!native || !prefs.mic || !packs[0]) return;
    invalidate();
    const now = seq.current;
    setTesting(true);
    setTestReport("Starting microphone…");
    const finish = (message: string) => {
      if (now !== seq.current) return;
      invalidate();
      setTestReport(message);
    };
    try {
      await within(stopped.current, 2400);
      if (now !== seq.current) return;
      const token = await within(
        invoke<number>("begin", { window: false }),
        3000,
      );
      if (now !== seq.current) return;
      id.current = token;
      void invoke("prepare_speech", {
        id: token,
        language: prefs.language,
      }).catch(() => {});
      let floor = 0,
        peak = 0;
      rec.current = record({
        hold: false,
        device: prefs.device,
        processed: prefs.processed,
        ready: () => setTestReport("Stay quiet for one second…"),
        calibrate: (value) => {
          floor = value;
          setTestReport("Speak now. Try “Don’t minimize the window.”");
        },
        meter: (v) => {
          peak = Math.max(peak, v);
        },
        unfinished: () => true,
        error: finish,
        done: async (audio) => {
          if (now !== seq.current) return;
          rec.current = null;
          setTestReport("Checking the recording…");
          try {
            const final = await within(
              invoke<{ text: string; review: boolean }>("transcribe", {
                id: token,
                audio: audio(),
                language: prefs.language,
                first: null,
              }),
              30000,
            );
            if (now !== seq.current) return;
            if (floor && peak > floor * 24 && !final.review)
              calibration.current = { key: inputKey, floor };
            const message =
              peak <= floor * 24
                ? "Low signal. Move closer or change inputs."
                : final.review
                  ? "Unclear words. Try another input or turn voice processing off."
                  : "Microphone calibrated for this session.";
            finish(message + " Heard “" + final.text + "”");
          } catch (e) {
            finish(String(e));
          }
        },
      });
    } catch (e) {
      finish(String(e));
    }
  }
  async function permission() {
    if (granting) return;
    ask(true);
    warn("");
    const now = seq.current;
    try {
      if (!native) throw Error();
      const s = await microphone(prefs.device, prefs.processed);
      release(s);
      if (now === seq.current) patch({ mic: true });
    } catch {
      if (now === seq.current) {
        patch({ mic: false });
        warn(
          native
            ? "Microphone unavailable. Allow desktop microphone access in Windows and try again."
            : "Microphone access is available in the Windows app.",
        );
      }
    } finally {
      ask(false);
    }
  }
  useEffect(() => {
    try {
      localStorage.setItem("defri2", JSON.stringify(prefs));
    } catch {}
  }, [prefs]);
  useEffect(() => {
    if (!native) return;
    void invoke<Hardware>("hardware")
      .then(hardware)
      .catch((e) => warn(String(e)));
    void invoke<boolean[]>("pack_status")
      .then((p) => setPacks(p ?? []))
      .catch(() => {});
    const hooks = [
      listen<Checkpoint>("task", ({ payload: t }) => {
        if (t.task !== id.current) return;
        checkpoint.current = t;
        if (t.stage === "checking") say("Checking the result");
        else if (t.stage === "acting") say("Working on step " + (t.step + 1));
      }),
      listen<number>("download", (e) => setProgress(e.payload)),
      listen("summon", () => summon.current()),
      listen("release", () => up.current()),
      listen("halt", () => panic.current()),
    ];
    return () => hooks.forEach((p) => void p.then((f) => f()));
  }, []);
  useEffect(() => {
    if (!native) return;
    queue.current = queue.current
      .then(async () => {
        await invoke("position", { mode });
      })
      .catch((e) => warn(String(e)));
  }, [mode]);
  useEffect(() => {
    if (native && prefs.mic && prefs.language === "en") {
      void invoke("stream_audio", { id: null, audio: "", end: false }).catch(
        (e) =>
          warn(
            "Live captions unavailable. Final speech recognition still works.",
          ),
      );
    }
  }, [prefs.mic, prefs.language]);
  useEffect(() => {
    if (screen === "type") text.current?.focus();
    if (screen === "settings" && navigator.mediaDevices?.enumerateDevices) {
      let live = true;
      const refresh = () =>
        void navigator.mediaDevices
          .enumerateDevices()
          .then((devices) => {
            if (live)
              setDevices(
                devices.filter(
                  (d) =>
                    d.kind === "audioinput" &&
                    d.deviceId &&
                    d.deviceId !== "default",
                ),
              );
          })
          .catch(() => {});
      refresh();
      const changed = () => {
        calibration.current = null;
        refresh();
      };
      navigator.mediaDevices.addEventListener("devicechange", changed);
      return () => {
        live = false;
        navigator.mediaDevices.removeEventListener("devicechange", changed);
      };
    }
  }, [screen]);
  useEffect(() => {
    if (!watch || !target || !native) return;
    let live = true,
      last = "",
      pending = false;
    const until = selected.current?.expires ?? 0;
    async function sample() {
      if (pending || !live) return;
      if (Date.now() >= until) {
        cancel();
        return;
      }
      pending = true;
      try {
        const mark = await invoke<string>("sample", { target, area });
        if (live && last && last !== mark) changed((n) => n + 1);
        last = mark;
      } catch {
        if (live) cancel();
      } finally {
        pending = false;
      }
    }
    void sample();
    const timer = setInterval(sample, 500);
    return () => {
      live = false;
      clearInterval(timer);
    };
  }, [watch, target, area]);
  function next(now: number) {
    if (looping.current && now === seq.current)
      window.setTimeout(() => {
        if (looping.current && now === seq.current) void listenNow(false, true);
      }, 280);
  }
  async function done(
    title: string,
    detail: string,
    now: number,
    answer = false,
  ) {
    if (seq.current !== now) return;
    const item = { title, detail, time: Date.now() };
    history((h) => [item, ...h].slice(0, 25));
    display(item);
    if (!watch) off();
    write("");
    view("result");
    if (prefs.voice && native) {
      speaking(true);
      try {
        await invoke("speech", {
          id: id.current,
          text: answer ? detail : title + " request finished.",
          rate: prefs.rate,
        });
      } catch {
        if (now === seq.current)
          warn("Voice output unavailable. Check your audio device.");
      }
      if (now !== seq.current) return;
      speaking(false);
    }
    next(now);
  }
  async function submit(value: string, expected?: number, recovered = false) {
    if (!value.trim() || (expected !== undefined && seq.current !== expected))
      return;
    if (!native) {
      error("Desktop actions are available in the Windows app.");
      return;
    }
    if (expected === undefined) invalidate();
    const now = seq.current;
    if (/^turn off guide (mode|only)[.!]?$/i.test(value.trim())) {
      stopLoop();
      patch({ guide: false });
      say("Guide only is off");
      write("");
      view("receipt");
      window.setTimeout(() => {
        if (seq.current === now) view("idle");
      }, 1050);
      return;
    }
    write(value);
    say(prefs.guide ? "Looking for an answer" : "Working on it");
    view("waiting");
    try {
      const token = expected === undefined ? await beginTurn(now) : id.current;
      if (now !== seq.current) return;
      id.current = token;
      // A hands-free callback can outlive the original attachment.
      if (selected.current && Date.now() >= selected.current.expires) {
        cancel();
        return;
      }
      const action = await invoke<Plan>("plan", {
        id: token,
        prompt: value,
        preview: prefs.preview,
        guide: prefs.guide,
        allow: { ...prefs.allow, inspect: prefs.window, window: prefs.window },
        target: selected.current?.window ?? null,
        area,
        image: !!selected.current && image,
      });
      if (now !== seq.current) return;
      if (action.kind === "answer") {
        void done("Guidance", action.text!, now, true);
        return;
      }
      if (prefs.preview || action.preview) {
        stopLoop();
        propose({ ...action, preview: true });
        view("review");
        return;
      }
      if (action.instant && !recovered && prefs.instant) {
        const detail = await invoke<string | Outcome>("approve", {
          allow: permissions,
          batch: prefs.batch,
          id: token,
          speed: prefs.motion ? prefs.speed : 0,
        });
        if (now !== seq.current) return;
        if (typeof detail !== "string") {
          uncertain(detail, true);
          return;
        }
        if (action.kind === "inspect" || action.kind === "focus") {
          void done(titles[action.kind], detail, now);
          return;
        }
        history((h) =>
          [
            { title: detail, detail: titles[action.kind], time: Date.now() },
            ...h,
          ].slice(0, 25),
        );
        if (!watch || action.op === "minimize") off();
        say(detail);
        write("");
        view("receipt");
        window.setTimeout(
          () => {
            if (now !== seq.current) return;
            if (looping.current) void listenNow(false, true);
            else view("idle");
          },
          looping.current ? 240 : 980,
        );
        return;
      }
      stopLoop();
      propose(action);
      view("review");
    } catch (e) {
      if (now === seq.current) error(e);
    }
  }
  async function approve() {
    if (!plan) return;
    const now = seq.current;
    view("waiting");
    say(plan.kind === "note" ? "Choose a folder" : "Finishing your task");
    try {
      const detail = await invoke<string | Plan | Outcome>("approve", {
        allow: permissions,
        batch: prefs.batch,
        id: id.current,
        step: plan.step ?? 0,
        speed: prefs.motion ? prefs.speed : 0,
      });
      if (now !== seq.current) return;
      if (typeof detail !== "string") {
        if ("outcome" in detail) {
          uncertain(detail);
          return;
        }
        propose(detail);
        view("review");
        return;
      }
      void done(titles[plan.kind], detail, now);
    } catch (e) {
      if (now === seq.current) error(e);
    }
  }
  async function listenNow(hold = false, again = false) {
    if (!prefs.mic) {
      settings();
      warn("Enable the microphone to speak to Defri.");
      return;
    }
    if (packs[0] === false) {
      settings();
      if (native)
        void invoke<Hardware>("hardware")
          .then(hardware)
          .catch(() => {});
      tabTo("Voice");
      warn("Repair the speech model in Downloads before using voice.");
      return;
    }
    if (!again) stopLoop();
    invalidate();
    keys.current = hold;
    const now = seq.current;
    view("listen");
    write("");
    say("Starting microphone…");
    let pending = Promise.resolve();
    let queued = 0;
    const streaming = prefs.language === "en";
    let streamFailed = false;
    try {
      const token = await beginTurn(now);
      if (now !== seq.current) return;
      id.current = token;
      if (hold && !keys.current) {
        cancel();
        return;
      }
      void invoke("prepare_speech", {
        id: token,
        language: prefs.language,
      }).catch(() => {});
      let partial = "";
      const hints = new Set<string>();
      const captureStart = performance.now();
      rec.current = record({
        hold,
        ready: () => {
          if (now === seq.current) say("Listening");
        },
        floor:
          calibration.current?.key === inputKey
            ? calibration.current.floor
            : undefined,
        device: prefs.device,
        processed: prefs.processed,
        unfinished: () =>
          /\b(open|launch|start|go to|on|in|using|and|then|for|the|with|to|search|click|switch|not|don.t|never|please|do|can you|type|press|close|minimi[sz]e|maximi[sz]e)$/i.test(
            partial,
          ),
        meter: (v) => root.current?.style.setProperty("--level", String(v)),
        chunk: streaming
          ? (audio) => {
              if (streamFailed || now !== seq.current) return;
              // Drop delayed captions after ~1.5 seconds. Final recognition
              // always has the separate complete PCM buffer.
              if (queued >= 12) {
                sampleStage("queue", captureStart, false);
                streamFailed = true;
                return;
              }
              queued++;
              pending = pending
                .then(async () => {
                  if (now !== seq.current || streamFailed) return;
                  const captionStart = performance.now();
                  const caption = await within(
                    invoke<string>("stream_audio", {
                      id: token,
                      audio,
                      end: false,
                    }),
                    2400,
                  );
                  if (
                    now === seq.current &&
                    !streamFailed &&
                    caption &&
                    caption !== partial
                  ) {
                    if (!partial) sampleStage("caption", captionStart);
                    const hint = spokenIntent(caption);
                    if (hint) hints.add(hint);
                    partial = caption;
                    write(caption);
                  }
                })
                .catch((e) => {
                  if (now !== seq.current) return;
                  sampleStage("caption", captureStart, false);
                  streamFailed = true;
                })
                .finally(() => {
                  queued--;
                });
            }
          : undefined,
        done: async (audio) => {
          if (now !== seq.current) return;
          rec.current = null;
          keys.current = false;
          sampleStage("capture", captureStart);
          const finishStart = performance.now();
          say("Checking the words");
          view("waiting");
          try {
            let first: string | null = null;
            if (streaming && !streamFailed) {
              try {
                // Give live captions a short chance to flag conflicts. They
                // cannot block full-turn recognition or approve a command.
                const caption = await within(
                  pending.then(async () => {
                    if (streamFailed || now !== seq.current) return null;
                    return invoke<{ text: string; retry: boolean }>(
                      "stream_audio",
                      {
                        id: token,
                        audio: "",
                        end: true,
                      },
                    );
                  }),
                  420,
                );
                if (now !== seq.current) return;
                if (caption?.text) {
                  first = caption.text;
                  write(first);
                  const hint = spokenIntent(first);
                  if (hint) hints.add(hint);
                } else streamFailed = true;
                sampleStage("finish", finishStart, !!first);
              } catch {
                streamFailed = true;
                sampleStage("finish", finishStart, false);
              }
            }
            if (now !== seq.current) return;
            const pcm = audio();
            const seconds = Math.min(
              15,
              Math.ceil((pcm.length * 0.75) / 32000),
            );
            const final = await within(
              invoke<{ text: string; review: boolean; conflict: boolean }>(
                "transcribe",
                {
                  id: token,
                  audio: pcm,
                  language: prefs.language,
                  first,
                },
              ),
              15000 + seconds * 1000,
            );
            if (now !== seq.current) return;
            sampleStage("recovery", finishStart);
            const phrase = final.text;
            write(phrase);
            if (
              /^(cancel|stop|never mind|nevermind)[.!]?$/i.test(phrase.trim())
            ) {
              cancel();
              return;
            }
            if (!phrase.trim())
              throw Error("No final words arrived. Retry the request.");
            const finalIntent = spokenIntent(phrase);
            if (
              final.conflict ||
              (finalIntent &&
                [...hints].some(
                  (h) =>
                    h !== "question" &&
                    h !== finalIntent &&
                    !(
                      h === "launch" &&
                      finalIntent === "dictation" &&
                      /^open notepad /i.test(phrase)
                    ),
                )) ||
              (hints.has("negative") && finalIntent !== "negative")
            ) {
              write(phrase);
              throw Error(
                "I heard a different action at the end. Which command did you mean?",
              );
            }
            if (finalIntent === "negative") {
              throw Error(
                "I heard a negative instruction. Nothing was run. Which command did you mean?",
              );
            }
            await submit(
              phrase,
              now,
              streamFailed ||
                final.review ||
                (hints.has("question") && finalIntent !== "question"),
            );
          } catch (e) {
            if (now === seq.current) {
              sampleStage(
                String(e).includes("edit your request.")
                  ? "deadline"
                  : "recovery",
                finishStart,
                false,
              );
              error(e);
            }
          }
        },
        error: (message) => {
          if (now === seq.current) {
            sampleStage("lost", captureStart, false);
            error(message);
          }
        },
      });
    } catch (e) {
      if (now === seq.current) error(e);
    }
  }
  summon.current = () => {
    if (!prefs.ready || screen === "settings" || screen === "window") return;
    if (screen === "listen") {
      if (!keys.current) rec.current?.stop();
      return;
    }
    if (!prefs.mic) input(draft);
    else void listenNow(prefs.hold);
  };
  up.current = () => {
    if (keys.current) {
      keys.current = false;
      rec.current?.stop();
    }
  };
  panic.current = () => cancel();
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape" && screen !== "setup") {
        e.preventDefault();
        cancel();
      }
      if (
        e.ctrlKey &&
        e.key.toLowerCase() === "k" &&
        prefs.ready &&
        screen === "idle"
      ) {
        e.preventDefault();
        input();
      }
    };
    window.addEventListener("keydown", key);
    return () => window.removeEventListener("keydown", key);
  });
  async function pick() {
    if (!prefs.window) {
      settings();
      tabTo("Access");
      warn("Enable window access to choose a window.");
      return;
    }
    off();
    include(false);
    follow(false);
    crop("whole");
    view("window");
    list([]);
    find(true);
    try {
      if (native) list(await invoke<Target[]>("windows"));
    } catch (e) {
      warn(String(e));
    } finally {
      find(false);
    }
  }
  const exit = () => {
    invalidate();
    if (native) void invoke("quit");
    else {
      patch({ ready: false });
      view("setup");
    }
  };
  const intro = screen === "setup";
  function row(title: string, detail: string, control: React.ReactNode) {
    return (
      <div className="row">
        <div>
          <b>{title}</b>
          {detail && <small>{detail}</small>}
        </div>
        {control}
      </div>
    );
  }
  const sw = (
    key: "window" | "mic" | "voice" | "motion" | "guide" | "hold" | "instant",
    label: string,
  ) => (
    <Toggle
      label={label}
      value={prefs[key]}
      onChange={(v) => {
        if (key === "mic" && v) void permission();
        else {
          if (key === "mic") stopTest();
          patch({ [key]: v });
          if (key === "window" && !v) off();
        }
      }}
      disabled={granting}
    />
  );
  const gear = (
    <button
      title="Settings"
      aria-label="Settings"
      onClick={settings}
      disabled={granting}
    >
      <Settings2 />
    </button>
  );
  const close = (
    <button title="Close" aria-label="Close" onClick={cancel}>
      <X />
    </button>
  );
  const alert = warning && (
    <p role="alert" className="warning">
      {warning}
    </p>
  );
  const introPanel = (
    <div className="intro">
      <div className="top">
        <button aria-label="Quit Defri" title="Quit Defri" onClick={exit}>
          <X />
        </button>
        <div />
        {gear}
      </div>
      <div className="art">
        <Silk motion={prefs.motion} />
        {icon}
      </div>
      <h1>Meet Defri</h1>
      <p>Your voice assistant, at the top of your screen.</p>
      <section>
        {row(
          "Microphone",
          "Active when the listening bar is visible.",
          <button
            className={prefs.mic ? "granted" : "enable"}
            disabled={granting}
            onClick={() =>
              prefs.mic ? patch({ mic: false }) : void permission()
            }
          >
            {prefs.mic ? (
              <>
                <Check />
                Allowed
              </>
            ) : granting ? (
              "Checking…"
            ) : (
              "Allow"
            )}
          </button>,
        )}
        {row(
          "Window access",
          "Allow instant window controls and snapshots you select.",
          sw("window", "Window access"),
        )}
        {row(
          "Spoken replies",
          "Read answers aloud on this device.",
          sw("voice", "Spoken replies"),
        )}
      </section>
      {alert || (
        <small className="privacy">
          <LockKeyhole />
          Voice and screen processing stay on this PC.
        </small>
      )}
      <button
        className="primary wide"
        disabled={!prefs.mic || granting}
        onClick={start}
      >
        Start Defri <ArrowRight />
      </button>
      <button
        className="subtle"
        disabled={granting}
        onClick={() => {
          patch({ mic: false });
          start();
        }}
      >
        Continue with keyboard only
      </button>
    </div>
  );
  const settingsPanel = (
    <div className="preferences">
      <div className="heading">
        <button aria-label="Back" onClick={back} disabled={granting}>
          <ArrowLeft />
        </button>
        <h2>Settings</h2>
        {icon}
      </div>
      <div className="tabs">
        {[
          "Voice",
          "Access",
          "Display",
          ...(packs.some((p) => !p) ? ["Downloads"] : []),
        ].map((t) => (
          <button
            key={t}
            aria-pressed={tab === t}
            onClick={() => {
              stopTest();
              tabTo(t);
              warn("");
            }}
          >
            {t}
          </button>
        ))}
      </div>
      {alert}
      <div className="scroll" key={tab}>
        {tab === "Voice" ? (
          <>
            <section>
              {row(
                "Microphone",
                "Release the microphone between turns.",
                sw("mic", "Microphone"),
              )}
              {row(
                "Speech language",
                "English shows live captions. All languages use local recognition.",
                <select
                  disabled={testing}
                  aria-label="Speech language"
                  value={prefs.language}
                  onChange={(e) => {
                    stopTest();
                    patch({ language: e.target.value });
                  }}
                >
                  <option value="en">English</option>
                  <option disabled={!packs[0]} value="ur">
                    اردو
                  </option>
                  <option disabled={!packs[0]} value="auto">
                    Automatic
                  </option>
                </select>,
              )}
              {row(
                "Hold shortcut to talk",
                "Release the keys to finish.",
                sw("hold", "Hold shortcut to talk"),
              )}
              {row(
                "Spoken replies",
                "Uses the installed Windows voice.",
                sw("voice", "Spoken replies"),
              )}
              {row(
                "Speaking speed",
                "",
                <input
                  aria-label="Speaking speed"
                  type="range"
                  min="-3"
                  max="4"
                  value={prefs.rate}
                  onChange={(e) => patch({ rate: +e.target.value })}
                />,
              )}
            </section>
            {prefs.mic && (
              <section>
                {row(
                  "Test microphone",
                  "Check the words without running any command.",
                  <button disabled={!packs[0]} onClick={() => void testMic()}>
                    {testing ? "Stop test" : "Calibrate"}
                  </button>,
                )}
                {testReport && (
                  <p role="status" dir="auto" className="caption">
                    {testReport}
                  </p>
                )}
              </section>
            )}
            <details>
              <summary>Microphone options</summary>
              <p className="caption">
                {!packs.length
                  ? "Verifying local models…"
                  : packs[0]
                    ? "Offline speech verified"
                    : "Speech missing or damaged. Check Downloads."}
              </p>
              <section>
                {row(
                  "Input device",
                  prefs.device &&
                    !devices.some((d) => d.deviceId === prefs.device)
                    ? "Selected input is disconnected."
                    : "Use the Windows default or pick a microphone.",
                  <select
                    disabled={testing}
                    aria-label="Input device"
                    value={prefs.device}
                    onChange={(e) => {
                      stopTest();
                      patch({ device: e.target.value });
                    }}
                  >
                    <option value="">Windows default</option>
                    {prefs.device &&
                      !devices.some((d) => d.deviceId === prefs.device) && (
                        <option value={prefs.device} disabled>
                          Unavailable
                        </option>
                      )}
                    {devices.map((d, i) => (
                      <option key={d.deviceId} value={d.deviceId}>
                        {d.label || "Microphone " + (i + 1)}
                      </option>
                    ))}
                  </select>,
                )}
                {row(
                  "Voice processing",
                  "Echo cancellation, noise suppression and automatic gain.",
                  <Toggle
                    disabled={testing}
                    label="Voice processing"
                    value={prefs.processed}
                    onChange={(processed) => {
                      stopTest();
                      patch({ processed });
                    }}
                  />,
                )}
              </section>
            </details>
            <p className="caption">
              Tap the waveform or press Ctrl + Shift + Space. Defri stops at a
              pause or after 28 seconds. Enable hands-free mode in the bar menu
              to listen again after a reply.
            </p>
          </>
        ) : tab === "Access" ? (
          <>
            <section>
              {row(
                "Window access",
                "Control the active app or attach one window.",
                sw("window", "Window access"),
              )}
              {row(
                "Instant actions",
                "Open apps, folders, sites and searches. Move windows and scroll.",
                sw("instant", "Instant actions"),
              )}
            </section>
            <details>
              <summary>Individual permissions</summary>
              {row(
                "Preview only",
                "See the next action without running it.",
                <Toggle
                  label="Preview only"
                  value={prefs.preview}
                  onChange={(preview) => patch({ preview })}
                />,
              )}
              {row(
                "Text entry",
                "Verified batches for an empty Notepad document.",
                <select
                  aria-label="Text entry"
                  value={prefs.batch}
                  onChange={(e) => patch({ batch: Number(e.target.value) })}
                >
                  <option value={32}>Small batches</option>
                  <option value={256}>Fast</option>
                  <option value={512}>Fastest</option>
                </select>,
              )}
              <section>
                {(["launch", "browse", "note", "type", "click"] as const).map(
                  (k) => (
                    <React.Fragment key={k}>
                      {row(
                        titles[k],
                        "",
                        <Toggle
                          label={titles[k]}
                          value={prefs.allow[k]}
                          onChange={(v) =>
                            patch({ allow: { ...prefs.allow, [k]: v } })
                          }
                        />,
                      )}
                    </React.Fragment>
                  ),
                )}
              </section>
            </details>
            <p className="caption">
              Searches go to the chosen website. Defri asks before closing
              windows, clicking, writing or running a suggested plan. Press Esc
              to stop.
            </p>
          </>
        ) : tab === "Downloads" ? (
          <>
            <section>
              {row("Live English", "Included with Defri", <Check />)}
              {["Multilingual speech", "Guidance", "Vision"].map((label, i) => (
                <React.Fragment key={label}>
                  {row(
                    label,
                    downloading === i
                      ? progress === 100
                        ? "Verifying…"
                        : progress + "% downloaded"
                      : [
                          "782 MiB · mukowaty · MIT",
                          "508 MiB · Unsloth · Apache 2.0",
                          "196 MiB · Unsloth · Apache 2.0",
                        ][i],
                    packs[i] ? (
                      <Check />
                    ) : downloading === i ? (
                      <button onClick={() => void invoke("cancel_pack")}>
                        Cancel
                      </button>
                    ) : (
                      <button
                        className="chip"
                        disabled={
                          !native ||
                          downloading !== -1 ||
                          (i === 2 && !packs[1])
                        }
                        onClick={() => void install(i)}
                      >
                        Add
                      </button>
                    ),
                  )}
                </React.Fragment>
              ))}
            </section>
            <p className="caption">
              Optional downloads come from Hugging Face and are verified before
              use. Your audio and screen stay on this PC.
            </p>
          </>
        ) : (
          <>
            <section>
              {row(
                "Pointer speed",
                prefs.speed + "% · Move the mouse to take over",
                <input
                  aria-label="Pointer speed"
                  type="range"
                  min="50"
                  max="200"
                  step="10"
                  value={prefs.speed}
                  onChange={(e) => patch({ speed: +e.target.value })}
                />,
              )}
              {row(
                "Appearance",
                "",
                <button
                  className="chip"
                  onClick={() => patch({ light: !prefs.light })}
                >
                  {prefs.light ? (
                    <>
                      <Sun />
                      Light
                    </>
                  ) : (
                    <>
                      <Moon />
                      Dark
                    </>
                  )}
                </button>,
              )}
              {row(
                "Motion",
                "Animate the waveform and transitions.",
                sw("motion", "Motion"),
              )}
            </section>
            <section>
              {row(
                "Voice shortcut",
                hw && !hw.keys[0]
                  ? "Unavailable · Already in use"
                  : "Ctrl + Shift + Space",
                <Keyboard />,
              )}
              {row(
                "Emergency stop",
                hw && !hw.keys[1]
                  ? "Unavailable · Use Esc in Defri"
                  : "Ctrl + Shift + F12",
                <StopCircle />,
              )}
            </section>
            <details>
              <summary>Local performance</summary>
              <p className="caption">
                Defri 0.8 · {prefs.language} ·{" "}
                {prefs.processed ? "Processed" : "Raw"} ·{" "}
                {devices.find((d) => d.deviceId === prefs.device)?.label ||
                  "Windows default"}
                . Timings stay in memory without audio or command text.
              </p>
              {timings([...(hw?.timings || []), ...samples.current])}
              <button
                onClick={() => {
                  samples.current = [];
                  void invoke<Hardware>("hardware", { clear: true })
                    .then(hardware)
                    .catch(() => {});
                }}
              >
                Clear measurements
              </button>
            </details>
          </>
        )}
      </div>
      <div className="footer">
        <button onClick={exit}>
          <Power /> Quit Defri
        </button>
        <button className="primary" onClick={back} disabled={granting}>
          Done
        </button>
      </div>
    </div>
  );
  const dock = (
    <div className="dock">
      <button
        className="identity"
        aria-label="Assistant menu"
        title="Assistant menu"
        onClick={() => view("commands")}
      >
        {icon}
      </button>
      <button
        className="talk"
        aria-label={prefs.mic ? "Talk to Defri" : "Enable microphone"}
        title={prefs.mic ? "Talk · Ctrl + Shift + Space" : "Enable microphone"}
        onClick={() => void listenNow()}
      >
        {prefs.mic ? <Wave /> : <MicOff />}
        <b>{prefs.guide ? "Guide" : "Defri"}</b>
      </button>
      <div className="divider" />
      <button
        className={target ? "chosen" : ""}
        aria-label={target ? "Detach window" : "Attach window"}
        title={
          target
            ? (watch ? "Watching · " : "Attached · ") +
              target.title +
              " · Click to detach"
            : "Attach window"
        }
        onClick={() => (target ? off() : void pick())}
      >
        {watch ? <Eye /> : <Monitor />}
        {watch && <sup>{changes || "•"}</sup>}
      </button>
      <button
        aria-label="Keyboard"
        title="Keyboard · Ctrl + K"
        onClick={() => input()}
      >
        <Keyboard />
      </button>
      {gear}
    </div>
  );
  const live = screen === "listen";
  const listening =
    screen === "receipt" ? (
      <div className="receipt" role="status">
        {unverified.current ? <Eye /> : <Check />}
        <b title={status}>{status}</b>
      </div>
    ) : (
      <div className="listening">
        <div className="livebar">
          {live ? (
            <button
              className="recording"
              aria-label="Finish speaking"
              onClick={() => rec.current?.stop()}
            >
              <Square fill="currentColor" />
            </button>
          ) : (
            <LoaderCircle className="spin" />
          )}
          <div>
            <b>{status}</b>
            {live && loop && <small>Hands-free</small>}
            {live && !loop && draft && <small>Live preview</small>}
          </div>
          {live && <Wave active />}
          {screen === "waiting" && draft && (
            <button aria-label="Pause task" onClick={pauseTask}>
              <Pause />
            </button>
          )}
          <div className="grow" />
          <button aria-label="Stop" onClick={cancel}>
            <X />
          </button>
        </div>
        <small dir="auto" className="heard">
          {draft ||
            (live
              ? status === "Listening"
                ? "Speak now. Pause to finish."
                : "Wait for Listening before you speak."
              : "Press Esc to stop.")}
        </small>
      </div>
    );
  const heading = {
    type: "Keyboard",
    window: "Choose a window",
    commands: "Defri",
    history: "Recent activity",
    review: "Review action",
    result: result?.title,
    error: needsClarification(status) ? "Please clarify" : "Couldn’t finish",
  }[
    screen as
      "type" | "window" | "commands" | "history" | "review" | "result" | "error"
  ];
  const task = (
    <div className="panel">
      <div className="heading">
        {icon}
        <h2>{heading}</h2>
        {loop && <small>Hands-free</small>}
        {close}
      </div>
      {alert}
      {target && (
        <button
          className="link connected"
          onClick={() => {
            if (screen === "review" || loop) cancel();
            else off();
          }}
        >
          {watch ? <Eye /> : <Monitor />}
          <span>
            {target.title} ·{" "}
            {watch ? changes + " changes" : image ? "Snapshot" : "Labels"}
          </span>
          <X />
        </button>
      )}
      <div className="scroll">
        {screen === "commands" && (
          <>
            <div className="actions">
              <button
                disabled={!prefs.mic}
                onClick={() => {
                  looping.current = true;
                  repeat(true);
                  void listenNow(false, true);
                }}
              >
                <AudioLines />
                Hands-free
              </button>
              <button
                aria-pressed={prefs.guide}
                onClick={() => patch({ guide: !prefs.guide })}
              >
                <BookOpen />
                {prefs.guide ? "Guide on" : "Guide only"}
              </button>
              <button
                aria-label="Recent activity"
                onClick={() => view("history")}
              >
                <History />
                Activity
              </button>
            </div>
            <section>
              {commands.map(([title, example]) => (
                <button
                  key={title}
                  aria-label={title}
                  className="item"
                  onClick={() => input(example)}
                >
                  <div>
                    {title}
                    <small>{example}</small>
                  </div>
                  <ChevronRight />
                </button>
              ))}
            </section>
          </>
        )}
        {screen === "history" && (
          <>
            <p className="caption">
              The last 25 results stay in memory until you quit.
            </p>
            {jobs.length > 0 && (
              <section>
                {jobs.map((job, i) => (
                  <button
                    key={i}
                    className="item"
                    onClick={() => {
                      setJobs((list) => list.filter((_, n) => n !== i));
                      input(job.prompt);
                    }}
                  >
                    <div>
                      <span>{job.note}</span>
                      <small>{job.prompt.slice(0, 65)}</small>
                    </div>
                    <ChevronRight />
                  </button>
                ))}
              </section>
            )}
            {jobs.length > 0 && (
              <button onClick={() => setJobs([])}>
                Clear queued and paused tasks
              </button>
            )}
            {entries.length ? (
              <>
                <section>
                  {entries.map((item, i) => (
                    <button
                      key={i}
                      className="item"
                      onClick={() => {
                        display(item);
                        view("result");
                      }}
                    >
                      <div>
                        {item.title}
                        <small>
                          {new Date(item.time).toLocaleTimeString()}
                        </small>
                      </div>
                      <ChevronRight />
                    </button>
                  ))}
                </section>
                <button
                  onClick={() => {
                    history([]);
                    display(undefined);
                  }}
                >
                  <Trash2 />
                  Clear activity
                </button>
              </>
            ) : (
              <p>No recent activity</p>
            )}
          </>
        )}
        {screen === "type" && (
          <>
            <textarea
              placeholder={
                prefs.guide ? "Ask for guidance…" : "Type one request…"
              }
              ref={text}
              value={draft}
              maxLength={5000}
              aria-label="Task"
              onChange={(e) => write(e.target.value)}
              onKeyDown={(e) => {
                if (
                  e.key === "Enter" &&
                  !e.shiftKey &&
                  !e.nativeEvent.isComposing
                ) {
                  e.preventDefault();
                  void submit(draft);
                }
              }}
            />
            <div className="buttons">
              <button
                aria-label="Queue task"
                disabled={!draft.trim()}
                onClick={() => {
                  keepTask(draft, "Queued");
                  write("");
                  view("history");
                }}
              >
                <History />
                Queue
              </button>
              <button onClick={() => view("commands")}>
                <Command />
                Examples
              </button>
              <button
                aria-pressed={prefs.guide}
                onClick={() => patch({ guide: !prefs.guide })}
              >
                <BookOpen />
                Guide
              </button>
              <button
                className="primary"
                aria-label="Submit task"
                disabled={!draft.trim()}
                onClick={() => void submit(draft)}
              >
                <ArrowUp />
              </button>
            </div>
          </>
        )}
        {screen === "window" && (
          <>
            <p className="caption">
              Choose a visible window. Hide private content first.
            </p>
            <section>
              {row(
                "Include a snapshot",
                "Also read visible text for guidance.",
                <Toggle
                  label="Include a snapshot"
                  value={picture}
                  onChange={(v) => {
                    include(v);
                    if (!v) {
                      follow(false);
                      crop("whole");
                    }
                  }}
                />,
              )}
              {picture &&
                row(
                  "Image area",
                  "Crop the image and OCR input.",
                  <select
                    aria-label="Image area"
                    value={area}
                    onChange={(e) => crop(e.target.value)}
                  >
                    <option value="whole">Full window</option>
                    <option value="top">Top half</option>
                    <option value="bottom">Bottom half</option>
                    <option value="left">Left half</option>
                    <option value="right">Right half</option>
                  </select>,
                )}
              {row(
                "Watch for changes",
                "Sample this window twice per second for 90 seconds.",
                <Toggle
                  label="Watch for changes"
                  value={track}
                  onChange={(v) => {
                    follow(v);
                    if (v) include(true);
                  }}
                />,
              )}
            </section>
            <section>
              {targets.map((t) => (
                <button
                  className="item"
                  key={t.id}
                  onClick={() => {
                    selected.current = {
                      window: t,
                      expires: track ? Date.now() + 90000 : Infinity,
                    };
                    attach(t);
                    snapshot(picture);
                    observe(track);
                    list([]);
                    back();
                  }}
                >
                  <Monitor />
                  <div>
                    {t.app}
                    <small>{t.title}</small>
                  </div>
                  <ChevronRight />
                </button>
              ))}
            </section>
            {!targets.length && (
              <p>
                {finding
                  ? "Checking windows…"
                  : "Open Notepad, Calculator, Chrome, Edge or Firefox."}
              </p>
            )}
            <button disabled={finding} onClick={() => void pick()}>
              <RefreshCw />
              Refresh
            </button>
          </>
        )}
        {screen === "review" && plan && (
          <>
            <b className="actionTitle">
              <ShieldCheck />
              {plan.op
                ? ((
                    {
                      shrink: "Resize window",
                      zoomin: "Zoom in",
                      zoomout: "Zoom out",
                      zoomreset: "Reset zoom",
                      top: "Top of page",
                      bottom: "Bottom of page",
                      reload: "Reload page",
                      reopen: "Reopen tab",
                      close: "Close window",
                      minimize: "Minimize window",
                      maximize: "Maximize window",
                      restore: "Restore window",
                      left: "Snap left",
                      right: "Snap right",
                      center: "Center window",
                      up: "Scroll up",
                      down: "Scroll down",
                      back: "Go back",
                      forward: "Go forward",
                      nexttab: "Next tab",
                      previoustab: "Previous tab",
                      newtab: "New tab",
                      addressbar: "Focus address bar",
                      find: "Find on page",
                    } as Record<string, string>
                  )[plan.op] ?? plan.op)
                : titles[plan.kind]}
            </b>
            <div className="detail" dir="auto">
              {[
                plan.preview ? "Preview only" : undefined,
                plan.progress,
                plan.app,
                plan.name,
                plan.url,
                plan.label,
                plan.text,
                plan.effect,
              ]
                .filter(Boolean)
                .join("\n")}
            </div>
            {plan.kind === "click" && !plan.effect && (
              <small>
                This may submit data or change settings. Verify the selected
                control.
              </small>
            )}
            {plan.kind === "note" && (
              <small>Save and verify a new file in a folder you choose.</small>
            )}
            <div className="buttons">
              <button onClick={() => input(draft)}>Edit</button>
              {prefs.mic && (
                <button onClick={() => void listenNow()}>
                  <Mic />
                  Correct
                </button>
              )}
              {plan.preview ? (
                <button className="primary" onClick={cancel}>
                  Done
                </button>
              ) : (
                <button className="primary" onClick={() => void approve()}>
                  {plan.kind === "note" ? (
                    <>
                      <FolderOpen />
                      Choose folder
                    </>
                  ) : (
                    "Approve once"
                  )}
                </button>
              )}
            </div>
          </>
        )}
        {screen === "result" && result && (
          <>
            <div dir="auto" className="detail">
              {result.detail}
            </div>
            <div className="buttons">
              {talking && (
                <button
                  onClick={() => {
                    stopLoop();
                    invalidate();
                  }}
                >
                  <Pause />
                  Stop audio
                </button>
              )}
              {loop && (
                <button onClick={cancel}>
                  <MicOff />
                  Mute
                </button>
              )}
              <button
                className="primary"
                onClick={() => {
                  if (watch) {
                    invalidate();
                    stopLoop();
                    view("idle");
                  } else cancel();
                }}
              >
                Done
              </button>
            </div>
          </>
        )}
        {screen === "error" && (
          <>
            <p role="alert">{status}</p>
            {draft && <small dir="auto">Heard “{draft}”</small>}
            <div className="buttons">
              <button
                onClick={() => {
                  settings();
                  if (status.includes("Downloads")) tabTo("Downloads");
                  else if (status.includes("Window access")) tabTo("Access");
                }}
              >
                Settings
              </button>
              {prefs.mic && (
                <button onClick={() => void listenNow()}>
                  <Mic /> Retry
                </button>
              )}
              <button className="primary" onClick={() => input(draft)}>
                Edit request
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
  return (
    <div
      ref={root}
      className={
        "app " +
        (prefs.light ? "light " : "") +
        (prefs.motion ? "" : "still ") +
        mode
      }
    >
      <div className="surface" key={screen}>
        {intro
          ? introPanel
          : screen === "settings"
            ? settingsPanel
            : screen === "idle"
              ? dock
              : tools
                ? task
                : listening}
      </div>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
