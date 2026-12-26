import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  House,
  History,
  Layers,
  ShieldCheck,
  Settings2,
  PanelLeft,
  PanelTop,
  Monitor,
  ArrowUp,
  ChevronRight,
  ArrowUpRight,
  Check,
  FilePenLine,
  Globe,
  Calculator,
  MousePointer2,
  Scan,
  Keyboard,
  X,
  RefreshCw,
  BookOpen,
  Square,
  Sun,
  Moon,
  Command,
  Cpu,
  AppWindow,
  Info,
  Minimize2,
  Maximize2,
  LoaderCircle,
  Trash2,
  TriangleAlert,
  FolderOpen,
  CheckCircle2,
} from "lucide-react";
import "@fontsource-variable/inter";
import "./style.css";
import Silk from "./Silk";
const desktop = isTauri();
type Target = { id: number; pid: number; app: string; title: string };
type Hardware = {
  cpu: string;
  ram: number;
  available: number;
  threads: number;
  keys: boolean[];
};
type Plan = {
  kind: "launch" | "browse" | "type" | "note" | "inspect" | "click" | "answer";
  text?: string;
  url?: string;
  label?: string;
  name?: string;
  app?: string;
};
type Entry = { title: string; detail: string; date: number };
const pages = {
  Home: House,
  Sessions: History,
  Commands: Command,
  Models: Layers,
  Permissions: ShieldCheck,
  Settings: Settings2,
};
type Page = keyof typeof pages;
const examples = [
  {
    icon: FilePenLine,
    title: "Create a note",
    cmd: "Note Introduction.txt: Defri helps you work across apps.",
    color: "sky",
  },
  {
    icon: Globe,
    title: "Open a website",
    cmd: "Open https://github.com/NittinChughani/Defri",
    color: "purple",
  },
  {
    icon: Calculator,
    title: "Launch Calculator",
    cmd: "Open Calculator",
    color: "orange",
  },
  {
    icon: Scan,
    title: "Find window controls",
    cmd: "Inspect window",
    color: "mint",
  },
  { icon: PanelTop, title: "Open Notepad", cmd: "Open Notepad", color: "sky" },
  {
    icon: Settings2,
    title: "Windows Settings",
    cmd: "Open Settings",
    color: "purple",
  },
  {
    icon: Keyboard,
    title: "Type in blank Notepad",
    cmd: "Type Hello from Defri",
    color: "mint",
  },
  {
    icon: MousePointer2,
    title: "Click a visible control",
    cmd: "Click Back",
    color: "orange",
  },
];
const logo = <img src="/touch.png" alt="" draggable={false} />;
const titles = {
  browse: "Open website",
  launch: "Launch app",
  type: "Type in Notepad",
  note: "Save a new note",
  inspect: "Read visible controls",
  click: "Click control",
  answer: "Guidance",
};
function pref<T>(key: string, initial: T) {
  const [value, set] = useState<T>(() => {
    try {
      return JSON.parse(localStorage.getItem(key) ?? "null") ?? initial;
    } catch {
      return initial;
    }
  });
  useEffect(() => {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {}
  }, [value]);
  return [value, set] as const;
}
function Switch({
  value,
  label,
  onChange,
}: {
  value: boolean;
  label: string;
  onChange: (v: boolean) => void;
}) {
  return (
    <button
      role="switch"
      aria-checked={value}
      aria-label={label}
      className="switch"
      onClick={() => onChange(!value)}
    >
      <i />
    </button>
  );
}
function App() {
  const [page, setPage] = useState<Page>("Home"),
    [mini, setMini] = useState(false),
    [thin, setThin] = pref("thin", false);
  const [theme, setTheme] = pref("theme", "dark"),
    [motion, setMotion] = pref("motion", true),
    [setup, setSetup] = pref("setup", false);
  const [model, setModel] = pref("model", ""),
    [options, setOptions] = useState<string[]>([]),
    [status, setStatus] = useState(""),
    [hw, setHW] = useState<Hardware>();
  const [allow, setAllow] = pref("allow", {
    launch: true,
    browse: true,
    note: true,
    inspect: true,
    click: true,
    type: true,
    answer: true,
  });
  const [target, attach] = useState<Target>(),
    [image, setImage] = useState(false),
    [targets, setTargets] = useState<Target[]>([]);
  const [finding, setFinding] = useState(false);
  const [snapshot, setSnapshot] = useState(false);
  const [modal, show] = useState<"" | "connect" | "welcome" | "keys">(""),
    dialog = useRef<HTMLDialogElement>(null);
  const [guide, setGuide] = useState(false),
    [draft, setDraft] = useState(""),
    input = useRef<HTMLTextAreaElement>(null);
  const [busy, setBusy] = useState(""),
    [plan, review] = useState<Plan>(),
    [error, fail] = useState(""),
    [result, display] = useState<Entry>(),
    [history, log] = useState<Entry[]>([]);
  const serial = useRef(0),
    token = useRef(0),
    compact = useRef(false);
  const locked = !!(plan || busy);
  async function refresh() {
    if (!desktop) {
      setStatus("Model discovery requires the Windows app.");
      return;
    }
    setStatus("Checking Ollama…");
    try {
      const list = await invoke<string[]>("models");
      setOptions(list);
      setStatus(
        list.length
          ? "Installed on this PC"
          : "No local models found. Add a model in Ollama.",
      );
    } catch (e) {
      setStatus(String(e));
      setOptions([]);
    }
  }
  function focus() {
    requestAnimationFrame(() => input.current?.focus());
  }
  function go(next: Page) {
    if (locked) return;
    fail("");
    setPage(next);
  }
  function choose(cmd: string) {
    go("Home");
    setGuide(false);
    display(undefined);
    setDraft(cmd);
    focus();
  }
  function detach() {
    setTargets([]);
    setSnapshot(false);
    attach(undefined);
    setImage(false);
  }
  function reset() {
    review(undefined);
    setBusy("");
    display(undefined);
    fail("");
  }
  function halt(native = true) {
    serial.current++;
    if (native && desktop) void invoke("stop");
    reset();
    fail("Stopped. Actions already sent may have taken effect.");
    detach();
  }
  async function toggle() {
    const next = !compact.current;
    try {
      if (desktop) await invoke("compact", { enable: next });
      compact.current = next;
      setMini(next);
      setPage("Home");
      focus();
    } catch (e) {
      fail(String(e));
    }
  }
  useEffect(() => {
    if (!desktop) return;
    void invoke<Hardware>("hardware")
      .then(setHW)
      .catch((e) => fail(String(e)));
    const hooks = [
      listen("summon", () => {
        if (dialog.current?.open) return;
        if (!compact.current) void toggle();
        else focus();
      }),
      listen("halt", () => halt(false)),
    ];
    return () => hooks.forEach((p) => void p.then((f) => f()));
  }, []);
  useEffect(() => {
    if (page === "Models") void refresh();
  }, [page]);
  useEffect(() => {
    if (modal) {
      dialog.current?.showModal();
    } else {
      dialog.current?.close();
      setTargets([]);
    }
  }, [modal]);
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if (modal) return;
      if (e.key === "Escape") {
        if (locked) halt();
        else if (result || error) reset();
        else if (mini) void toggle();
      }
      if (
        e.ctrlKey &&
        e.key === "Enter" &&
        !locked &&
        !result &&
        page === "Home"
      ) {
        e.preventDefault();
        void send();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  });
  async function connect() {
    if (!allow.inspect) {
      fail("Enable window access in Permissions first.");
      return;
    }
    setTargets([]);
    setFinding(desktop);
    setSnapshot(false);
    show("connect");
    if (desktop)
      try {
        setTargets(await invoke<Target[]>("windows"));
      } catch (e) {
        show("");
        fail(String(e));
      } finally {
        setFinding(false);
      }
  }
  function done(title: string, detail: string) {
    const item = { title, detail, date: Date.now() };
    log((h) => [item, ...h].slice(0, 25));
    display(item);
    review(undefined);
    setDraft("");
    setBusy("");
    detach();
  }
  async function send() {
    if (locked || !draft.trim()) return;
    fail("");
    if (!desktop) {
      fail(
        "This is an interface preview. Run Defri on Windows for desktop actions.",
      );
      return;
    }
    const current = ++serial.current;
    try {
      setBusy("Preparing your request");
      const id = await invoke<number>("begin");
      if (current !== serial.current) return;
      token.current = id;
      const action = await invoke<Plan>("plan", {
        id,
        prompt: draft.trim(),
        allow,
        model,
        target: target ?? null,
        image,
        guide,
      });
      if (current !== serial.current) return;
      if (!allow[action.kind])
        throw Error("This action is disabled in Permissions.");
      if (action.kind === "answer") {
        done("Guidance", action.text!);
        return;
      }
      review(action);
      setBusy("");
    } catch (e) {
      if (current === serial.current) {
        setBusy("");
        detach();
        fail(String(e));
      }
    }
  }
  async function approve() {
    if (!plan || busy) return;
    const current = serial.current;
    setBusy(plan.kind === "note" ? "Choose a destination" : "Working");
    try {
      const detail = await invoke<string>("approve", { id: token.current });
      if (current === serial.current) done(titles[plan.kind], detail);
    } catch (e) {
      if (current === serial.current) {
        reset();
        fail(String(e));
        detach();
      }
    }
  }
  const gb = (n: number) => (n / 1073741824).toFixed(1) + " GB";
  const home = (
    <div className={plan || result ? "home focused" : "home"}>
      {!mini && (
        <div className="hero">
          <Silk motion={motion} />
          <div className="symbol">{logo}</div>
          <h1>What can I do for you?</h1>
          <p>Give Defri a task or ask for guidance.</p>
        </div>
      )}
      <div className="work">
        {busy ? (
          <div className="card progress" role="status">
            <LoaderCircle className="spin" />
            <strong>{busy}…</strong>
            <button onClick={() => halt()}>
              <Square size={13} /> Stop
            </button>
          </div>
        ) : plan ? (
          <div className="card review" aria-live="polite">
            <h3>
              <ShieldCheck />
              Review action
            </h3>
            <strong>{titles[plan.kind]}</strong>
            <div className="detail">
              {[plan.app, plan.url, plan.label, plan.name, plan.text]
                .filter(Boolean)
                .join("\n")}
            </div>
            {target && (
              <small>
                {target.app} · {target.title}
              </small>
            )}
            {plan.kind === "click" && (
              <p>
                Clicking can submit forms, send data or change settings. Verify
                this control first.
              </p>
            )}
            {plan.kind === "note" && (
              <p>
                Defri will create a new text file, verify it and open it in
                Notepad.
              </p>
            )}
            <div className="row">
              <button
                onClick={() => {
                  serial.current++;
                  void invoke("stop");
                  reset();
                  focus();
                }}
              >
                Edit
              </button>
              <button className="primary" onClick={approve}>
                {plan.kind === "note" ? (
                  <>
                    <FolderOpen /> Choose folder & save
                  </>
                ) : (
                  "Approve once"
                )}
              </button>
            </div>
          </div>
        ) : result ? (
          <div className="card review" aria-live="polite">
            <h3>
              <CheckCircle2 />
              {result.title}
            </h3>
            <div className="detail">{result.detail}</div>
            <button
              onClick={() => {
                reset();
                focus();
              }}
            >
              New task
            </button>
          </div>
        ) : (
          <>
            <div className="composer">
              {target && (
                <div className="connection">
                  <AppWindow />
                  <span>
                    {target.title} ·{" "}
                    {image ? "Image and labels" : "Labels only"}
                  </span>
                  <button aria-label="Detach window" onClick={detach}>
                    <X />
                  </button>
                </div>
              )}
              <textarea
                ref={input}
                aria-label="Task"
                value={draft}
                onChange={(e) => setDraft(e.target.value)}
                maxLength={6000}
                onKeyDown={(e) => {
                  if (
                    e.key === "Enter" &&
                    !e.shiftKey &&
                    !e.ctrlKey &&
                    !e.nativeEvent.isComposing
                  ) {
                    e.preventDefault();
                    void send();
                  }
                }}
                placeholder={
                  guide ? "What would you like to learn?" : "Describe a task…"
                }
              />
              <div className="tools">
                <div className="seg">
                  <button aria-pressed={!guide} onClick={() => setGuide(false)}>
                    <MousePointer2 />
                    Control
                  </button>
                  <button aria-pressed={guide} onClick={() => setGuide(true)}>
                    <BookOpen />
                    Guide
                  </button>
                </div>
                <button
                  className="attach"
                  title="Attach window"
                  aria-label="Attach window"
                  onClick={connect}
                >
                  <Monitor />
                  <span>{target ? "Change window" : "Attach window"}</span>
                </button>
                <button
                  className="send"
                  aria-label="Submit task"
                  disabled={!draft.trim()}
                  onClick={send}
                >
                  <ArrowUp />
                </button>
              </div>
            </div>
            {target && (
              <small className="hint">
                Your next model request includes this window’s{" "}
                {image ? "image and controls" : "control labels"}. Avoid private
                content.
              </small>
            )}
            {guide && !model && (
              <button
                className="hint"
                onClick={() => {
                  if (mini) void toggle().then(() => setPage("Models"));
                  else go("Models");
                }}
              >
                Select a local model to use Guide <ChevronRight />
              </button>
            )}
          </>
        )}
        {error && (
          <div className="error" role="alert">
            <TriangleAlert />
            {error}
            <button aria-label="Dismiss" onClick={() => fail("")}>
              <X />
            </button>
          </div>
        )}
        {!locked && !result && !mini && (
          <div className="quick">
            <div className="line">
              <h3>Quick commands</h3>
              <button onClick={() => go("Commands")}>
                View all <ChevronRight />
              </button>
            </div>
            <div className="examples">
              {examples.slice(0, 4).map(({ icon: Icon, title, cmd, color }) => (
                <button
                  key={title}
                  aria-label={title}
                  onClick={() => choose(cmd)}
                >
                  <Icon className={color} />
                  {title}
                  <ArrowUpRight />
                </button>
              ))}
            </div>
          </div>
        )}
      </div>
    </div>
  );
  const header = (title: string, description: string) => (
    <>
      <h2>{title}</h2>
      <p>{description}</p>
    </>
  );
  function settings() {
    return (
      <div className="content">
        {page === "Commands" && (
          <>
            {header(
              "Commands",
              "Choose an example, edit the text and press Enter to review it. These commands run without a model.",
            )}
            <section>
              {examples.map(({ icon: Icon, title, cmd, color }) => (
                <button className="item" key={cmd} onClick={() => choose(cmd)}>
                  <Icon className={color} />
                  <span>
                    {title}
                    <small>{cmd}</small>
                  </span>
                  <ArrowUpRight />
                </button>
              ))}
            </section>
            <p>
              For inspection, clicks and typing, attach a window. Use the exact
              label from Inspect window. Notes need a simple .txt filename.
            </p>
          </>
        )}
        {page === "Sessions" && (
          <>
            {header(
              "Sessions",
              "The last 25 results stay in memory until you quit Defri.",
            )}
            {history.length ? (
              <>
                <section>
                  {history.map((x) => (
                    <button
                      key={x.date}
                      className="item"
                      onClick={() => {
                        display(x);
                        go("Home");
                      }}
                    >
                      <History />
                      <span>
                        {x.title}
                        <small>{new Date(x.date).toLocaleString()}</small>
                      </span>
                      <ChevronRight />
                    </button>
                  ))}
                </section>
                <button
                  onClick={() => {
                    log([]);
                    display(undefined);
                  }}
                >
                  <Trash2 /> Clear history
                </button>
              </>
            ) : (
              <div className="empty">
                <History />
                <h3>No sessions yet</h3>
                <button onClick={() => choose("")}>
                  Start a task <ArrowUpRight />
                </button>
              </div>
            )}
          </>
        )}
        {page === "Models" && (
          <>
            {header(
              "Local models",
              "Use an installed Ollama model for guidance, writing and natural language commands.",
            )}
            <section>
              <div className="item">
                <Cpu />
                <span>
                  {hw?.cpu || "Hardware"}
                  <small>
                    {hw
                      ? hw.threads +
                        " threads · " +
                        gb(hw.ram) +
                        " RAM · " +
                        gb(hw.available) +
                        " available"
                      : "Detected in the Windows app"}
                  </small>
                </span>
              </div>
            </section>
            <div className="line">
              <h3>On this computer</h3>
              <button onClick={refresh}>
                <RefreshCw /> Refresh
              </button>
            </div>
            <section>
              {[
                "",
                ...Array.from(new Set([...options, ...(model ? [model] : [])])),
              ].map((m) => (
                <button
                  className="item"
                  key={m}
                  aria-pressed={m === model}
                  onClick={() => setModel(m)}
                >
                  <Layers />
                  <span>
                    {m || "Quick commands only"}
                    <small>
                      {m
                        ? options.includes(m)
                          ? "Ollama · Local"
                          : "Unavailable · Refresh after starting Ollama"
                        : "No model required"}
                    </small>
                  </span>
                  {m === model && <Check className="sky" />}
                </button>
              ))}
            </section>
            <p role="status">{status}</p>
            {hw && (
              <div className="memory">
                <div className="line">
                  <h3>System memory</h3>
                  <small>{gb(hw.available)} free</small>
                </div>
                <meter
                  min={0}
                  max={hw.ram}
                  value={hw.ram - hw.available}
                  aria-label="Memory in use"
                />
                <p>
                  {hw.available < 4 * 1073741824
                    ? "Memory is tight. Try quick commands or close other apps before loading a model."
                    : hw.available < 8 * 1073741824
                      ? "Start with a small text model. Snapshots need a vision model and additional memory."
                      : "Try a compact vision model if you plan to attach snapshots."}
                </p>
              </div>
            )}
            <h3>Connect Ollama</h3>
            <p>
              Install Ollama for Windows from ollama.com, then download a local
              model. For snapshots choose a vision model. Keep Ollama running
              and select Refresh above. Defri connects only to 127.0.0.1 on port
              11434. Use a trusted local installation.
            </p>
            <button
              className="setup-link"
              disabled={!allow.browse}
              onClick={() => choose("Open https://ollama.com/download/windows")}
            >
              Get Ollama for Windows <ArrowUpRight />
            </button>
          </>
        )}
        {page === "Permissions" && (
          <>
            {header(
              "Permissions",
              "Choose what Defri can do. Every desktop action still needs your approval.",
            )}
            <section>
              {(
                [
                  "launch",
                  "browse",
                  "note",
                  "inspect",
                  "click",
                  "type",
                ] as const
              ).map((key) => (
                <div className="item" key={key}>
                  <span>
                    {key === "inspect" ? "Window access" : titles[key]}
                    <small>
                      {
                        {
                          launch: "Notepad, Calculator and Settings",
                          browse: "HTTPS links in your default browser",
                          note: "New .txt files in a folder you choose",
                          inspect:
                            "Choose one window per request. Images are optional.",
                          click:
                            "One named, visible control in the selected window",
                          type: "A blank Notepad editor only",
                        }[key]
                      }
                    </small>
                  </span>
                  <Switch
                    label={titles[key]}
                    value={allow[key]}
                    onChange={(v) => {
                      if (!v && key === "inspect") detach();
                      setAllow({ ...allow, [key]: v });
                    }}
                  />
                </div>
              ))}
            </section>
            <p>
              Only attach windows you trust. Screen images stay in memory during
              processing. Attached content goes to your configured Ollama
              service when a model is used.
            </p>
          </>
        )}
        {page === "Settings" && (
          <>
            {header("Settings", "Make Defri feel at home on your desktop.")}
            <section>
              <div className="item">
                <span>Appearance</span>
                <div className="seg">
                  {["dark", "light"].map((m, i) => (
                    <button
                      key={m}
                      aria-pressed={theme === m}
                      onClick={() => setTheme(m)}
                    >
                      {i ? <Sun /> : <Moon />}
                      {i ? "Light" : "Dark"}
                    </button>
                  ))}
                </div>
              </div>
              <div className="item">
                <span>
                  Motion<small>Animate the home screen and transitions</small>
                </span>
                <Switch label="Motion" value={motion} onChange={setMotion} />
              </div>
              <button className="item" onClick={() => show("keys")}>
                <Keyboard />
                <span>Keyboard shortcuts</span>
                <ChevronRight />
              </button>
              <button className="item" onClick={() => show("welcome")}>
                <Info />
                <span>Getting started</span>
                <ChevronRight />
              </button>
            </section>
            <p>Defri 0.1.0 · Windows desktop</p>
          </>
        )}
      </div>
    );
  }
  return (
    <div
      className={
        "app " +
        theme +
        (thin ? " thin" : "") +
        (mini ? " mini" : "") +
        (motion ? "" : " still")
      }
    >
      {!mini && (
        <aside>
          <div className="brand">
            {logo}
            <b>Defri</b>
          </div>
          <nav>
            {Object.entries(pages).map(([name, Icon]) => (
              <button
                key={name}
                title={name}
                aria-label={name}
                disabled={locked}
                className={page === name ? "active" : ""}
                onClick={() => go(name as Page)}
              >
                <Icon />
                <span>{name}</span>
              </button>
            ))}
          </nav>
          <div className="bottom">
            {!setup && (
              <button
                title="Getting started"
                disabled={locked}
                onClick={() => show("welcome")}
              >
                <BookOpen />
                <span>Getting started</span>
              </button>
            )}
            <button
              className="local"
              disabled={locked}
              title="Local processing"
              onClick={() => go("Models")}
            >
              <Cpu />
              <span>
                {model || "On device"}
                <small>{model ? "Selected model" : "Quick commands"}</small>
              </span>
              <ChevronRight />
            </button>
          </div>
        </aside>
      )}
      <main>
        <header>
          {!mini ? (
            <button title="Toggle sidebar" onClick={() => setThin(!thin)}>
              <PanelLeft />
            </button>
          ) : (
            logo
          )}
          <strong>{mini ? "Defri" : page}</strong>
          <div className="spacer" />
          {!desktop && <small>Preview</small>}
          {!mini && (
            <button
              className="keys"
              title="Keyboard shortcuts"
              disabled={locked}
              onClick={() => show("keys")}
            >
              <Keyboard />
            </button>
          )}
          <button
            className="float"
            aria-label={mini ? "Expand" : "Floating mode"}
            title={mini ? "Expand" : "Floating mode"}
            onClick={toggle}
          >
            {mini ? <Maximize2 /> : <Minimize2 />}
            {mini ? "Expand" : "Floating mode"}
          </button>
        </header>
        <div key={page} className="scroll">
          {page === "Home" ? home : settings()}
        </div>
      </main>
      <dialog
        ref={dialog}
        onCancel={() => show("")}
        aria-label={
          modal === "connect"
            ? "Attach window"
            : modal === "keys"
              ? "Shortcuts"
              : "Welcome"
        }
      >
        <button className="close" aria-label="Close" onClick={() => show("")}>
          <X />
        </button>
        {modal === "connect" ? (
          <>
            {header(
              "Attach a window",
              "Select one visible window from Notepad, Calculator, Edge, Firefox or Chrome. Access ends after the task.",
            )}
            <div className="item">
              <span>
                Include a snapshot
                <small>
                  Only for model requests. May include sensitive content.
                </small>
              </span>
              <Switch
                label="Include a snapshot"
                value={snapshot}
                onChange={setSnapshot}
              />
            </div>
            {targets.map((t) => (
              <button
                key={t.id}
                className="item"
                onClick={() => {
                  attach(t);
                  setImage(snapshot);
                  show("");
                  focus();
                }}
              >
                <Monitor />
                <span>
                  {t.app}
                  <small>{t.title}</small>
                </span>
                <ChevronRight />
              </button>
            ))}
            {finding && <p role="status">Looking for visible windows…</p>}
            {!finding && !targets.length && (
              <p>
                {desktop
                  ? "No supported window found yet."
                  : "Available in the Windows app."}
              </p>
            )}
            <button disabled={finding} onClick={connect}>
              <RefreshCw /> Refresh
            </button>
          </>
        ) : modal === "keys" ? (
          <>
            {header(
              "Keyboard shortcuts",
              "Global shortcuts work while Defri is running.",
            )}
            {[
              "Floating mode",
              "Emergency stop",
              "Submit task",
              "New line",
              "Cancel or return",
            ].map((label, i) => (
              <div className="item" key={label}>
                <span>{label}</span>
                <kbd>
                  {i < 2 && hw && !hw.keys[i]
                    ? "Unavailable"
                    : [
                        "Ctrl Shift Space",
                        "Ctrl Shift F12",
                        "Enter",
                        "Shift Enter",
                        "Esc",
                      ][i]}
                </kbd>
              </div>
            ))}
          </>
        ) : (
          <>
            {logo}
            {header(
              "Welcome to Defri",
              "Start with a quick command. You’ll see a preview before anything changes.",
            )}
            <p>
              Attach a window to inspect its controls. For free-form tasks,
              connect a local model in Models.
            </p>
            <p>
              Press Esc inside Defri or use the global stop shortcut to cancel
              pending work. Completed actions remain in place.
            </p>
            <button
              className="primary"
              onClick={() => {
                setSetup(true);
                show("");
                choose("Open Calculator");
              }}
            >
              Try a command <ArrowUpRight />
            </button>
          </>
        )}
      </dialog>
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
