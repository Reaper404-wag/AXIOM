import { ForecastHistory } from "./ForecastHistory";
import { Maintenance, useMaintenance } from "./Maintenance";
import { Profiles, Handoff } from "./Profiles";
import { AutoTask } from "./AutoTask";
import { AcceptanceConsent } from "./Acceptance";
import { workerKeys } from "./Authors";
import Studio, { Rich } from "./Studio";
import { Board, Feedback, Meta } from "./Board";
import { Tools, Accounts, models, Keys, cost } from "./Tools";
import {
  PanelsTopLeft,
  Network,
  Layers,
  Users,
  Book,
  Undo2,
  ArrowRight,
  RotateCcw,
} from "lucide-react";

import React, { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import {
  FolderOpen,
  FolderPlus,
  Folder,
  PanelLeft,
  PanelRight,
  ArrowUp,
  Plus,
  ChevronDown,
  SquarePen,
  Settings2,
  GitBranch,
  Play,
  Square,
  Workflow,
  FileCode2,
  Check,
  GitPullRequest,
  History,
  Command,
  BrainCircuit,
  ShieldCheck,
  X,
  MessageSquare,
  Wallet,
  CircleDot,
  Globe2,
  RefreshCw,
  TriangleAlert,
  ChevronRight,
} from "lucide-react";
import "@fontsource-variable/manrope";
import "./style.css";
import "./studio.css";

type Mode = "ask" | "plan" | "build" | "team" | "demo";
type Job = {
  id: string;
  project: string;
  task: string;
  mode: Mode | "mission" | "council" | "worker";
  metadata?: Meta;
  checkpoint: string;
  source: string;
  messages: string[];
  context: string;
  engine_model: string;
  elapsed: number;
  payout?: { model?: string };
  stage: string;
  created: number;
  base: string;
  work: string;
  answer: string;
  diff: string;
  review: string;
  error: string;
  tokens: number;
  cached: number;
  cost: number;
  held: number;
  commands: number;
  failed: number;
  remaining?: number;
  profile?: string;
  applied: boolean;
};
type Data = {
  cli?: string;
  projects: { path: string; memory: string }[];
  jobs: Job[];
  active: string | null;
  cost: number;
  held: number;
};
type Item = { job: Job; packet: string; estimate: number };
const blank = { projects: [], jobs: [], active: null, cost: 0, held: 0 };
const leaf = (p: string) => p.split(/[\\/]/).filter(Boolean).pop() || p;
const usd = (x: number) => "$" + (x / 1e6).toFixed(x % 10000 ? 4 : 2);
const modes = ["auto", "architect", "ask", "plan", "build", "team"] as const;
const names = {
  ask: "Ask",
  mission: "Mission",
  worker: "Codex",
  council: "Council",
  plan: "Plan",
  build: "Build",
  team: "Team",
  demo: "Demo",
};
const letters = [
  "0011100/0110110/1100011/1100011/1111111/1100011/1100011",
  "1100011/1100011/0110110/0011100/0110110/1100011/1100011",
  "111111/001100/001100/001100/001100/001100/111111",
  "0111110/1100011/1100011/1100011/1100011/1100011/0111110",
  "11000011/11100111/11111111/11011011/11000011/11000011/11000011",
].map((a) => a.split("/"));
const art = Array.from({ length: 7 }, (_, i) =>
  letters
    .map((l) => [...l[i]].map((bit) => (bit === "1" ? "██" : "  ")).join(""))
    .join("  "),
).join("\n");
function Logo() {
  return (
    <svg width="25" height="25" viewBox="0 0 32 32" fill="currentColor">
      <path d="M1 28 14 3h4l13 25h-6L16 10 7 28zM12 28l4-8 4 8z" />
    </svg>
  );
}
function App() {
  const service = useMaintenance();
  const [en, lang] = useState(localStorage.lang === "en");
  const t = (ru: string, eng: string) => (en ? eng : ru);
  const [data, setData] = useState<Data>(blank),
    [path, setPath] = useState(""),
    [item, select] = useState<Item>(),
    [mode, chooseMode] = useState<Mode | "architect" | "auto">("auto");
  const [draft, write] = useState(""),
    [modal, show] = useState(""),
    [menu, toggle] = useState(false),
    [side, left] = useState(true),
    [explore, right] = useState(false);
  const [query, search] = useState(""),
    [files, list] = useState<{
      files: string[];
      branch: string;
      base: string | null;
    }>(),
    [preview, peek] = useState({ name: "", text: "" });
  const [memory, edit] = useState(""),
    [keys, accounts] = useState<Keys>({}),
    [model, reviewModel] = useState("Claude"),
    [reserve, quota] = useState(Number(localStorage.reserve || 20)),
    [budget, money] = useState(localStorage.budget || "1.00");
  const [busy, working] = useState(""),
    [error, fail] = useState(""),
    [tab, view] = useState("all");
  const [studio, editCode] = useState(false),
    [mounted, mount] = useState(false),
    [dirty, unsaved] = useState(false),
    [selected, chooseFile] = useState(""),
    [excerpt, attach] = useState(""),
    [skillSet, skills] = useState<string[]>([]),
    [toolbox, tools] = useState(""),
    [amount, charge] = useState(""),
    [replayNote, setReplayNote] = useState(""),
    [confirmAcceptance, confirmReport] = useState(false),
    [restoreVerified, restore] = useState(false),
    [resumeStats, setResumeStats] = useState<{
      id: string;
      spent: number;
      held: number;
      launches: number;
    }>(),
    [rerunWorkers, rerun] = useState(false),
    [resumeCap, setResumeCap] = useState(""),
    [fromPlan, approvePlan] = useState(false);
  const key = keys[model] || "";
  function api(v: string) {
    accounts({ ...keys, [model]: v });
  }
  function ide(n = "") {
    if (!path) return show("project");
    chooseFile(n);
    mount(true);
    editCode(true);
    right(false);
  }
  function panel(v: string, plan = false) {
    if (!path && v !== "mission" && v !== "accounts") return show("project");
    approvePlan(plan);
    tools(v);
  }
  function context(s: string) {
    attach(s);
    if (j) {
      select(undefined);
      write("");
    }
  }
  useEffect(() => {
    void invoke("editor_dirty", { value: dirty });
  }, [dirty]);
  function protect(next: string) {
    if (next === path) return true;
    if (dirty) {
      fail(
        t(
          "Сначала сохраните или закройте изменённые файлы в IDE",
          "Save or close modified IDE tabs first",
        ),
      );
      return false;
    }
    mount(false);
    editCode(false);
    chooseFile("");
    skills([]);
    attach("");
    return true;
  }
  const input = useRef<HTMLTextAreaElement>(null);
  const treeSeq = useRef(0);
  const j = item?.job,
    road = j?.metadata?.spec?.road,
    intermediate = road && road.index + 1 < road.count,
    active = data.active || busy;
  const stages: Record<string, string> = {
    planning: t("Планирование", "Planning"),
    working: t("Исполнение", "Working"),
    integrating: t("Объединение", "Integrating"),
    verifying: t("Проверка", "Verifying"),
    reverted: t("Отменено", "Reverted"),
    paused: t("Приостановлено", "Paused"),
    starting: t("Подготовка", "Preparing"),
    codex: t("Codex работает", "Codex running"),
    ready: t("Патч готов", "Patch ready"),
    reviewing: t("Ревью модели", "Reviewing"),
    reviewed: t("Получено ревью", "Model reviewed"),
    done: t("Завершено", "Finished"),
    applied: t("Применено", "Applied"),
    error: t("Ошибка", "Error"),
    unknown: t("Расход не подтверждён", "Cost unknown"),
    interrupted: t("Прервано", "Interrupted"),
    stopped: t("Остановлено", "Stopped"),
    applying: t("Применение", "Applying"),
  };
  const modeName = (m: Mode | "architect" | "auto") =>
    m === "auto"
      ? t("Авто", "Auto")
      : m === "architect"
        ? t("ИИ-архитектор", "AI architect")
        : m === "plan"
          ? t("Текстовый план", "Text plan")
          : names[m];
  const labels = {
    auto: t(
      "План, команда и проверки по задаче",
      "Choose plan, team and checks",
    ),
    architect: t(
      "От цели к миссиям и проверке результата",
      "From a goal to missions and final assessment",
    ),
    ask: t("Вопрос по коду без изменений", "Ask about the code, read only"),
    plan: t(
      "Разобрать задачу и предложить план",
      "Investigate and propose a plan",
    ),
    build: t(
      "Внести изменения в отдельной копии",
      "Make changes in a separate worktree",
    ),
    team: t(
      "Codex пишет код, вторая модель проверяет патч",
      "Codex implements, a second model reviews",
    ),
  };
  const title = t("Новая задача", "New task");
  const message = (e: unknown) => fail(String(e));
  async function sync() {
    const result = await invoke<Data>("snapshot");
    setData(result);
    return result;
  }
  function reload(p: string) {
    const seq = ++treeSeq.current;
    if (p)
      invoke<NonNullable<typeof files>>("tree", { path: p })
        .then((f) => {
          if (seq === treeSeq.current) list(f);
        })
        .catch(message);
  }
  function project(p: string) {
    if (!protect(p)) return;
    setPath(p);
    list(undefined);
    search("");
    select(undefined);
    view("all");
    show("");
    toggle(false);
    right(false);
    write("");
    fail("");
    reload(p);
    input.current?.focus();
  }
  async function open(id: string) {
    const d = await invoke<Item>("detail", { id });
    list(undefined);
    if (!protect(d.job.project)) return;
    select(d);
    setPath(d.job.project);
    reload(d.job.project);
    view("all");
    show("");
    toggle(false);
    write("");
    fail("");
  }
  async function pick(create = false) {
    show("");
    const p = await invoke<string | null>("choose", { create });
    if (p) {
      await sync();
      project(p);
      write(draft);
    }
  }
  useEffect(() => {
    sync()
      .then((d) => {
        if (d.active) open(d.active).catch(message);
        else
          return invoke<{ id: string; project: string } | null>(
            "road_pending",
          ).then((r) => {
            if (r) {
              project(r.project);
              return perform("road:" + r.id, () =>
                invoke("road_run", { id: r.id, auto: true, arm: false }),
              );
            }
            if (d.projects.length) project(d.projects[0].path);
          });
      })
      .catch(message);
  }, []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && toolbox) {
        tools("");
        return;
      }
      if (studio || toolbox) return;
      if (e.ctrlKey && e.key.toLowerCase() === "e") {
        e.preventDefault();
        ide();
        return;
      }
      if (e.key === "Escape") {
        show("");
        toggle(false);
        fail("");
      }
      if (e.ctrlKey && e.key.toLowerCase() === "n" && !active) {
        e.preventDefault();
        project(path);
      }
      if (e.ctrlKey && e.key.toLowerCase() === "b") {
        e.preventDefault();
        left((s) => !s);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [path, active, studio, toolbox, dirty]);
  useEffect(() => {
    if (!active) return;
    let valid = true;
    const id = setInterval(async () => {
      try {
        const d = await invoke<Data>("snapshot");
        if (!valid) return;
        setData(d);
        if (d.active && d.jobs.some((x) => x.id === d.active)) {
          const v = await invoke<Item>("detail", { id: d.active });
          if (valid) select(v);
        }
      } catch (e) {
        if (valid) message(e);
      }
    }, 950);
    return () => {
      valid = false;
      clearInterval(id);
    };
  }, [active]);
  async function perform(id: string, fn: () => Promise<unknown>) {
    if (active) return;
    if (dirty) {
      return fail(
        t(
          "Сохраните изменения в редакторе",
          "Save pending edits in the editor",
        ),
      );
    }
    tools("");
    working(id);
    fail("");
    show("");
    toggle(false);
    try {
      const result = await fn();
      attach("");
      await open(
        id.startsWith("road:") && typeof result === "string" ? result : id,
      );
    } catch (e) {
      message(e);
    } finally {
      working("");
      await sync().catch(message);
    }
  }
  function start(m: Mode, approved = false) {
    if (dirty)
      return fail(t("Сохраните изменения в IDE", "Save pending edits"));
    const id = crypto.randomUUID();
    const task =
      m === "demo"
        ? t(
            "Исправить расчёт процентной скидки",
            "Fix percentage discount calculation",
          )
        : approved
          ? j!.task
          : draft.trim();
    const request = {
      id,
      task,
      mode: m,
      reserve,
      skills: skillSet,
      excerpt,
      source: approved ? j!.id : "",
      project: m === "demo" ? "" : path,
    };
    if (m !== "demo" && !path) {
      show("project");
      return;
    }
    if (m !== "demo" && !task) return;
    select(undefined);
    view("all");
    perform(id, () => invoke("start", { request }));
  }
  const memoryBox = () => {
    if (!path) {
      show("project");
      return;
    }
    edit(data.projects.find((x) => x.path === path)?.memory || "");
    show("memory");
  };
  function resume() {
    if (!j?.metadata) return;
    const spec = {
      ...j.metadata.spec,
      id: crypto.randomUUID(),
      origin: j.id,
      restore_verified: restoreVerified,
      accept_confirm:
        confirmAcceptance && !restoreVerified
          ? j.metadata.accept?.pending || ""
          : "",
      rerun_workers: rerunWorkers,
      replay_note: restoreVerified ? replayNote.trim() : "",
      run_limit: Math.floor(+resumeCap * 1e6),
      budget: Math.floor(+budget * 1e6),
    };
    perform(spec.id, () =>
      invoke("launch", {
        spec,
        keys: workerKeys(spec, keys),
      }),
    );
  }
  const display = {
    auto: t("План запуска", "Run plan"),
    undo: t("Отменить применённый патч?", "Reverse applied patch?"),
    resume: t("Возобновить с контрольной точки?", "Resume checkpoint?"),
    settle: t("Сверка расходов", "Reconcile charge"),
    revise: t("Вернуть замечания в Codex?", "Send feedback to Codex?"),
    project: t("Выберите проект", "Select project"),
    new: t("Создать проект", "Create project"),
    memory: t("Память проекта", "Project memory"),
    settings: t("Настройки", "Settings"),
    review: t("Ревью модели", "Model review"),
    apply: t("Применить изменения?", "Apply changes?"),
    file: preview.name,
    history: t("История задач", "Task history"),
    trust: t("Запуск Codex", "Run Codex"),
  };
  const projectBtn = (
    <button
      className="folder"
      disabled={!!active}
      onClick={() => show("project")}
    >
      <Folder size={15} />
      <span>{path ? leaf(path) : t("Проект", "Project")}</span>
      <ChevronDown size={12} />
    </button>
  );
  const actions = (
    <>
      <button onClick={() => show("new")}>
        <FolderPlus />
        {display.new}
      </button>
      <button onClick={() => pick().catch(message)}>
        <FolderOpen />
        {t("Открыть папку", "Open folder")}
      </button>
    </>
  );
  function sendTask() {
    if (!draft.trim()) return;
    if (!path) return show("project");
    if (mode === "auto") {
      if (dirty)
        return fail(
          t("Сначала сохраните файлы в IDE", "Save open edits first"),
        );
      toggle(false);
      return show("auto");
    }
    if (mode === "architect") return panel("architect");
    show("trust");
  }
  const composer = (
    <div className="composer">
      {(skillSet.length > 0 || excerpt) && (
        <div className="row tags">
          {skillSet.length > 0 && (
            <button onClick={() => panel("skills")}>
              <Book />
              {skillSet.length}
            </button>
          )}
          {excerpt && (
            <button title={excerpt.slice(0, 480)} onClick={() => attach("")}>
              <FileCode2 />
              {excerpt.length} {t("симв.", "chars")}
              <X />
            </button>
          )}
        </div>
      )}
      <textarea
        ref={input}
        value={draft}
        maxLength={12000}
        onChange={(e) => write(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            sendTask();
          }
        }}
        placeholder={t(
          "Опишите задачу или идею проекта…",
          "Describe a task or project idea…",
        )}
      />
      {mode === "auto" && (
        <small className="auto-caption">
          {t(
            "Enter — подготовить план. Для сложных задач Codex читает проект и использует квоту. Запуск после подтверждения.",
            "Enter to plan. For complex tasks Codex reads the project and uses quota. Confirm before execution.",
          )}
        </small>
      )}
      <div className="row controls">
        {projectBtn}
        <button title={t("Навыки", "Skills")} onClick={() => panel("skills")}>
          <Book />
        </button>
        <div className="mode">
          <button onClick={() => toggle(!menu)} className="pickmode">
            <Workflow />
            {modeName(mode)} <ChevronDown size={12} />
          </button>
          {menu && (
            <div className="menu">
              {modes.map((m) => (
                <button
                  key={m}
                  onClick={() => {
                    chooseMode(m);
                    toggle(false);
                  }}
                >
                  <div>
                    <b>{modeName(m)}</b>
                    <small>{labels[m]}</small>
                  </div>
                  {m === mode && <Check />}
                </button>
              ))}
            </div>
          )}
        </div>
        <div className="grow" />
        <button className="provider" onClick={() => show("settings")}>
          <Command />
          {mode === "auto"
            ? t("Модели", "Models")
            : mode === "team"
              ? "Codex + API"
              : "Codex"}
        </button>
        <button
          className="send"
          title={
            mode === "auto"
              ? t("Подготовить план", "Prepare plan")
              : t("Отправить", "Send")
          }
          disabled={!draft.trim()}
          onClick={sendTask}
        >
          <ArrowUp size={19} />
        </button>
      </div>
    </div>
  );
  const rows = (jobs: Job[]) =>
    jobs.map((h) => (
      <button
        key={h.id}
        disabled={!!active}
        className={"task " + (j?.id === h.id ? "current" : "")}
        onClick={() => open(h.id).catch(message)}
      >
        <MessageSquare />
        <span>{h.task}</span>
        <small>{names[h.mode]}</small>
      </button>
    ));
  return (
    <div
      className="frame"
      onClick={(e) => {
        if (!(e.target as HTMLElement).closest(".mode")) toggle(false);
      }}
    >
      <div className="layout">
        {side && (
          <aside>
            <div className="brand">
              <Logo />
              AXIOM <small>0.17</small>
            </div>
            <button
              className="new"
              disabled={!!active}
              onClick={() => project(path)}
            >
              <SquarePen />
              {title}
              <kbd>Ctrl N</kbd>
            </button>
            <button onClick={() => show("history")} disabled={!!active}>
              <History />
              {display.history}
            </button>
            <button disabled={!!active} onClick={() => panel("mission")}>
              <Network />
              {t("Миссия", "Mission")}
            </button>
            <button disabled={!!active} onClick={() => panel("road")}>
              <GitBranch />
              {t("Карта проекта", "Roadmap")}
            </button>
            <button disabled={!!active} onClick={() => panel("cycle")}>
              <Layers />
              {t("Цикл проекта", "Project cycle")}
            </button>
            <button disabled={!!active} onClick={() => panel("council")}>
              <Users />
              {t("Совет моделей", "Model council")}
            </button>
            <button onClick={() => ide()}>
              <PanelsTopLeft />
              {t("Редактор", "Editor")}
              <kbd>Ctrl E</kbd>
            </button>
            <div className="row section">
              {t("Проекты", "Projects")}
              <button
                title={display.project}
                disabled={!!active}
                onClick={() => show("project")}
              >
                <Plus />
              </button>
            </div>
            <div className="scroll grow">
              {data.projects.map((p) => (
                <React.Fragment key={p.path}>
                  <button
                    className={"project " + (p.path === path ? "chosen" : "")}
                    title={p.path}
                    disabled={!!active}
                    onClick={() => project(p.path)}
                  >
                    {p.path === path ? <FolderOpen /> : <Folder />}
                    <span>{leaf(p.path)}</span>
                  </button>
                  {p.path === path && (
                    <div className="recent">
                      {rows(
                        data.jobs
                          .filter(
                            (x) => x.project === p.path && x.id.length === 36,
                          )
                          .slice(0, 8),
                      )}
                    </div>
                  )}
                </React.Fragment>
              ))}
              {!data.projects.length && (
                <button className="empty" onClick={() => pick().catch(message)}>
                  <FolderOpen />
                  {t("Открыть проект", "Open project")}
                </button>
              )}
            </div>
            <div className="bottom">
              <button disabled={!!active} onClick={() => panel("context")}>
                <Layers />
                {t("Знания и инструменты", "Knowledge & tools")}
              </button>
              <button onClick={memoryBox}>
                <BrainCircuit />
                {display.memory}
              </button>
              <button onClick={() => show("settings")}>
                <Settings2 />
                {display.settings}
                <span className="locale">{en ? "EN" : "RU"}</span>
              </button>
            </div>
          </aside>
        )}
        <main>
          <header className="row">
            <button title="Ctrl B" onClick={() => left(!side)}>
              <PanelLeft />
            </button>
            <span className="crumb">
              {path ? leaf(path) : t("Рабочая область", "Workspace")}
            </span>
            <ChevronRight size={12} />
            <b>{j?.task || title}</b>
            <div className="grow" />
            {files?.branch && (
              <span className="row branch">
                <GitBranch />
                {files.branch}
              </span>
            )}
            <button
              title={t("Файлы", "Files")}
              className={explore ? "accent" : ""}
              disabled={!!active && !path}
              onClick={() => (path ? right(!explore) : show("project"))}
            >
              <PanelRight />
            </button>
            <button title="IDE" onClick={() => ide()}>
              <PanelsTopLeft /> IDE
            </button>
          </header>
          {!j && !active && (
            <section className="welcome">
              <div className="inner">
                <div className="art" aria-label="AXIOM">
                  <pre>{art}</pre>
                </div>
                <h1>{t("Что будем создавать?", "What shall we build?")}</h1>
                {composer}
                <div className="quick row">
                  {actions}
                  <button onClick={() => start("demo")}>
                    <Play />
                    {t("Демо без API", "Offline demo")}
                  </button>
                </div>
              </div>
            </section>
          )}
          {(j || active) && (
            <section className="result scroll">
              {j && (
                <>
                  <div className="row">
                    <span className="badge">{names[j.mode]}</span>
                    <span className="label">{stages[j.stage]}</span>
                    <div className="grow" />
                    <small>
                      {new Date(j.created).toLocaleString(
                        en ? "en-US" : "ru-RU",
                      )}
                    </small>
                  </div>
                  <h2>{j.task.slice(0, 520)}</h2>
                  {j.task.length > 520 && (
                    <details>
                      <summary>{t("Весь запрос", "Full request")}</summary>
                      <pre>{j.task}</pre>
                    </details>
                  )}
                  {j.metadata?.spec && (
                    <Board
                      key={j.id}
                      t={t}
                      board={j.metadata}
                      active={!!active}
                      cost={j.cost}
                      held={j.held}
                    />
                  )}
                  {active && j.stage === "codex" && (
                    <Feedback id={j.id} t={t} />
                  )}
                  {j.messages?.map((m, i) => (
                    <p key={i}>↳ {m}</p>
                  ))}
                  {j.context && (
                    <details>
                      <summary>
                        {t("Контекст задачи", "Task context")} ·{" "}
                        {j.context.length}
                      </summary>
                      <pre>{j.context}</pre>
                    </details>
                  )}
                  {j.payout && (
                    <details>
                      <summary>API · {usd(j.cost)}</summary>
                      <pre>{JSON.stringify(j.payout, null, 2)}</pre>
                    </details>
                  )}
                  {j.mode !== "demo" && j.mode !== "council" && (
                    <div className="tabs row">
                      {["all", "Codex", ...(j.review ? ["review"] : [])].map(
                        (v) => (
                          <button
                            className={tab === v ? "chosen" : ""}
                            key={v}
                            onClick={() => view(v)}
                          >
                            {v === "all"
                              ? t("Обзор", "Overview")
                              : v === "review"
                                ? j.payout?.model || "Review"
                                : j.mode === "mission"
                                  ? t("Исполнители", "Workers")
                                  : v}
                          </button>
                        ),
                      )}
                    </div>
                  )}
                  {j.answer && tab !== "review" && (
                    <article>
                      <b>
                        {j.mode === "demo"
                          ? t("Локальная демонстрация", "Local demo")
                          : j.mode === "council"
                            ? t("Независимые ответы", "Independent replies")
                            : j.mode === "mission"
                              ? t("Отчёты исполнителей", "Worker reports")
                              : j.engine_model || "Codex"}
                      </b>
                      <div className="answer">
                        {j.mode === "demo" ? (
                          t(
                            "Создан отдельный Git-проект. В тестовой копии исправлен расчёт скидки. Пример использует готовую правку и не вызывает модели.",
                            "A separate Git project was created. A preset patch fixes the discount calculation without calling a model.",
                          )
                        ) : (
                          <Rich value={j.answer} />
                        )}
                      </div>
                    </article>
                  )}
                  {j.error && (
                    <p className="warning">
                      {j.error}
                      {!!j.held &&
                        " · " +
                          t(
                            "Резерв сохранён. Проверьте счёт провайдера.",
                            "Reservation retained. Check provider billing.",
                          )}
                    </p>
                  )}
                  {j.review && tab !== "Codex" && (
                    <article>
                      <b>{j.payout?.model || "Claude"}</b>
                      <Rich value={j.review} />
                    </article>
                  )}
                  {j.commands > 0 && (
                    <small>
                      Codex · {t("Команд", "Commands")} {j.commands} ·{" "}
                      {t("С ненулевым кодом", "Nonzero exit")} {j.failed}
                    </small>
                  )}
                  {j.work && (
                    <details>
                      <summary>
                        {t("Рабочая копия", "Worktree")} · {j.base.slice(0, 8)}
                      </summary>
                      <code>{j.work}</code>
                    </details>
                  )}
                  {j.diff && tab === "all" && (
                    <div className="diff">
                      <div className="row">
                        <GitPullRequest />
                        {t("Изменения", "Changes")}
                        <div className="grow" />
                        <small>
                          +
                          {
                            j.diff
                              .split("\n")
                              .filter(
                                (l) =>
                                  l.startsWith("+") && !l.startsWith("+++"),
                              ).length
                          }{" "}
                          / −
                          {
                            j.diff
                              .split("\n")
                              .filter(
                                (l) =>
                                  l.startsWith("-") && !l.startsWith("---"),
                              ).length
                          }
                        </small>
                      </div>
                      <pre>
                        {j.diff
                          .trimEnd()
                          .split("\n")
                          .map((line, i) => (
                            <div
                              key={i}
                              className={
                                line.startsWith("+")
                                  ? "plus"
                                  : line.startsWith("-")
                                    ? "minus"
                                    : line.startsWith("@@")
                                      ? "at"
                                      : ""
                              }
                            >
                              {line || " "}
                            </div>
                          ))}
                      </pre>
                    </div>
                  )}
                  {!active && (
                    <div className="row buttons">
                      {road && (
                        <button onClick={() => panel("road")}>
                          <GitBranch />
                          {t("Карта проекта", "Roadmap")}
                        </button>
                      )}
                      {!road &&
                        j.mode === "mission" &&
                        ["stopped", "paused", "interrupted"].includes(
                          j.stage,
                        ) &&
                        !j.held &&
                        !j.metadata?.spec.demo && (
                          <button
                            onClick={() => {
                              setReplayNote("");
                              rerun(false);
                              setResumeStats(undefined);
                              invoke<{
                                spent: number;
                                held: number;
                                launches: number;
                              }>("mission_cost", { id: j.id })
                                .then((r) => setResumeStats({ ...r, id: j.id }))
                                .catch(message);
                              confirmReport(false);
                              restore(false);
                              setResumeCap(
                                String(
                                  (j.metadata?.spec.run_limit ?? 500000) / 1e6,
                                ),
                              );
                              show("resume");
                            }}
                          >
                            <RotateCcw />
                            {t("Продолжить", "Resume")}
                          </button>
                        )}
                      {j.held > 0 && (
                        <button
                          onClick={() => {
                            charge("");
                            show("settle");
                          }}
                        >
                          <Wallet />
                          {t("Сверить расходы", "Reconcile")}
                        </button>
                      )}
                      {j.stage === "applied" && j.checkpoint && (
                        <button onClick={() => show("undo")}>
                          <Undo2 />
                          {t("Откатить", "Revert")}
                        </button>
                      )}
                      {j.stage === "applied" && (
                        <button onClick={() => panel("context")}>
                          <BrainCircuit />
                          {t("Запомнить опыт", "Save lesson")}
                        </button>
                      )}
                      {j.work &&
                        ["stopped", "error", "interrupted"].includes(j.stage) &&
                        ["build", "team"].includes(j.mode) &&
                        !j.held && (
                          <button
                            onClick={() =>
                              perform(j.id, () =>
                                invoke("recover", { id: j.id }),
                              )
                            }
                          >
                            <RotateCcw />
                            {t("Извлечь патч", "Recover changes")}
                          </button>
                        )}
                      {j.mode === "plan" && j.stage === "done" && (
                        <>
                          <button
                            className="primary"
                            onClick={() => panel("router", true)}
                          >
                            <Network />
                            {t("Подобрать команду", "Choose team")}
                          </button>
                          <button onClick={() => panel("mission", true)}>
                            <Network />
                            {t("Настроить вручную", "Set up manually")}
                          </button>
                        </>
                      )}
                      {j.stage === "reviewed" && (
                        <button onClick={() => show("revise")}>
                          <Workflow />
                          {t("Доработать в Codex", "Revise in Codex")}
                        </button>
                      )}
                      {j.mode === "plan" && j.stage === "done" && (
                        <button
                          className="primary"
                          onClick={() => show("approve")}
                        >
                          <Play />
                          {t(
                            "Утвердить план и выполнить",
                            "Approve plan and build",
                          )}
                        </button>
                      )}
                      {!intermediate &&
                        j.stage === "ready" &&
                        j.mode !== "demo" &&
                        !j.metadata?.spec.demo && (
                          <button
                            className="primary"
                            onClick={() => show("review")}
                          >
                            <ShieldCheck />
                            {display.review}
                          </button>
                        )}
                      {!intermediate &&
                        (j.stage === "reviewed" ||
                          (j.stage === "ready" && j.mode !== "team")) && (
                          <button
                            className="primary"
                            onClick={() => show("apply")}
                          >
                            <Check />
                            {t("Применить патч", "Apply patch")}
                          </button>
                        )}
                      {j.answer && j.mode !== "demo" && (
                        <button
                          onClick={() => {
                            context(
                              (
                                j.task.slice(0, 1500) +
                                "\n" +
                                j.answer.slice(-4500)
                              ).slice(0, 6000),
                            );
                            chooseMode("ask");
                          }}
                        >
                          <ArrowRight />
                          {t("Уточнить", "Follow up")}
                        </button>
                      )}
                      <button onClick={() => project(path)}>
                        <Plus />
                        {title}
                      </button>
                    </div>
                  )}
                </>
              )}
              {active && (
                <div className="live row">
                  <CircleDot />
                  {t("Выполняется…", "Running…")}
                  <div className="grow" />
                  <button
                    onClick={() =>
                      invoke("stop", {
                        id: busy.startsWith("road:") ? busy.slice(5) : active,
                      }).catch(message)
                    }
                  >
                    <Square />
                    {t("Остановить", "Stop")}
                  </button>
                </div>
              )}
            </section>
          )}
        </main>
        {explore && path && (
          <aside className="explorer">
            <div className="section row">
              {t("Файлы", "Files")}
              <button onClick={() => reload(path)}>
                <RefreshCw />
              </button>
            </div>
            <input
              value={query}
              placeholder={t("Поиск по пути", "Find file")}
              onChange={(e) => search(e.target.value)}
            />
            <div className="scroll">
              {files?.files
                .filter((f) => f.toLowerCase().includes(query.toLowerCase()))
                .map((f) => (
                  <button
                    title={f}
                    key={f}
                    onClick={() =>
                      invoke<string>("file", { path, name: f })
                        .then((text) => {
                          ide(f);
                        })
                        .catch(message)
                    }
                  >
                    <FileCode2 />
                    <span>{f}</span>
                  </button>
                ))}
            </div>
          </aside>
        )}
      </div>
      <footer className="row">
        <i />
        {active
          ? t("В работе", "Running")
          : t("Локальная сессия", "Local session")}
        <div className="grow" />
        {j && j.mode !== "demo" && (
          <span>
            {j.tokens.toLocaleString()} {t("токенов", "tokens")} ·{" "}
            {t("кеш", "cached")} {j.cached.toLocaleString()}
          </span>
        )}
        <span>
          {j?.profile || "Codex"} ·{" "}
          {j?.remaining != null
            ? j.remaining + "%"
            : t("по подписке", "subscription")}
        </span>
        {service.session?.recording && (
          <button className="record-on" onClick={() => show("settings")}>
            ● {t("Запись", "Recording")}
          </button>
        )}
        {service.release?.pending && (
          <button
            className="maintenance-ready"
            onClick={() => show("settings")}
          >
            ↑ {service.release.pending}
          </button>
        )}
        <button onClick={() => show("settings")}>
          <Wallet />
          API {usd(data.cost)}
          {data.held ? " + " + usd(data.held) : ""}
        </button>
      </footer>

      {mounted && path && (
        <div
          className="studioHost"
          style={{ display: studio ? "block" : "none" }}
        >
          <Studio
            key={path}
            path={path}
            t={t}
            files={files?.files || []}
            selected={selected}
            hide={() => {
              editCode(false);
              chooseFile("");
            }}
            refresh={() => reload(path)}
            attach={context}
            dirty={unsaved}
          />
        </div>
      )}
      {toolbox && (
        <Tools
          files={files?.files || []}
          t={t}
          path={path}
          keys={keys}
          change={accounts}
          budget={budget}
          reserve={reserve}
          excerpt={excerpt}
          skills={skillSet}
          setSkills={skills}
          goal={fromPlan ? j?.task || "" : draft}
          initial={toolbox}
          source={j?.id || ""}
          applied={j?.stage === "applied"}
          close={() => tools("")}
          inspect={(id) => {
            tools("");
            open(id).catch(message);
          }}
          submit={(id, fn) => {
            if (dirty) {
              tools("");
              return fail(
                t("Сначала сохраните файлы", "Save open edits first"),
              );
            }
            select(undefined);
            view("all");
            perform(id, fn);
          }}
          attach={context}
          plan={fromPlan ? j?.answer : undefined}
        />
      )}
      {modal && (
        <div
          className="backdrop"
          onMouseDown={(e) => {
            if (e.target === e.currentTarget) show("");
          }}
        >
          <section
            role="dialog"
            className={
              "dialog " +
              (modal === "file"
                ? "wide"
                : modal === "auto" || modal === "settings" || modal === "memory"
                  ? "auto-dialog"
                  : "")
            }
          >
            <div className="row heading">
              <b>
                {display[modal as keyof typeof display] ||
                  t("План согласован?", "Approve plan?")}
              </b>
              <button onClick={() => show("")}>
                <X />
              </button>
            </div>
            {modal === "auto" && (
              <AutoTask
                t={t}
                project={path}
                goal={draft}
                budget={budget}
                skills={skillSet}
                excerpt={excerpt}
                reserve={reserve}
                keys={keys}
                cli={!!data.cli}
                close={() => show("")}
                open={(name) => {
                  if (name === "settings") show("settings");
                  else {
                    show("");
                    panel(name);
                  }
                }}
                submit={(id, fn) => {
                  select(undefined);
                  view("all");
                  void perform(id, fn);
                }}
              />
            )}
            {modal === "undo" && j && (
              <>
                <p>
                  {t(
                    "AXIOM сверит хеши файлов. После ручных правок откат блокируется.",
                    "AXIOM checks file hashes. Manual changes block reversal.",
                  )}
                </p>
                <button
                  className="primary"
                  onClick={() =>
                    perform(j.id, () => invoke("undo", { id: j.id }))
                  }
                >
                  {t("Подтвердить откат", "Confirm revert")}
                </button>
              </>
            )}
            {modal === "resume" && j?.metadata && (
              <>
                <p>
                  {t(
                    "Лимит учитывает все запуски этой миссии. При продолжении незавершённые шаги повторятся. Разрешаю передать выбранным моделям их файлы и контекст, при исправлении — категорию ошибки и расположение в файле. Подтверждаю повторные проверки и ревью.",
                    "The limit includes all runs of this mission. Restart incomplete steps. I authorize sending selected files, context and repair diagnostics to the configured models, running checks and review again.",
                  )}
                </p>
                {j.metadata.spec.acceptance && (
                  <section className="cadence">
                    <AcceptanceConsent
                      t={t}
                      policy={j.metadata.spec.acceptance}
                    />
                    {!!j.metadata.accept?.pending &&
                      !j.metadata.accept.dirty &&
                      !restoreVerified && (
                        <>
                          <p>
                            {t(
                              "У сохранённого патча остались неподтверждённые требования. Повторный запуск использует готовый отчёт. Если вы проверили патч самостоятельно, можно принять его вручную.",
                              "The saved patch has unconfirmed requirements. Resuming reuses the saved assessment. You can manually accept this patch after checking it.",
                            )}
                          </p>
                          <label className="consent">
                            <input
                              type="checkbox"
                              checked={confirmAcceptance}
                              onChange={(e) => confirmReport(e.target.checked)}
                            />
                            {t(
                              "Я проверил этот патч и принимаю его вручную. Остальные проверки и ревью сохраняются.",
                              "I reviewed this patch and accept it manually. Other checks and reviews still apply.",
                            )}
                          </label>
                        </>
                      )}
                  </section>
                )}
                {resumeStats && resumeStats.id === j.id && (
                  <section className="cadence">
                    <b>
                      {t("Запусков", "Runs")} {resumeStats.launches} ·{" "}
                      {t("потрачено", "spent")}{" "}
                      {"$" + (resumeStats.spent / 1e6).toFixed(6)}
                    </b>
                    {resumeStats.held > 0 ? (
                      <p className="warning">
                        {t(
                          "Сверьте расходы в истории продолжений",
                          "Resolve pending charges in mission history",
                        )}{" "}
                        · {"$" + (resumeStats.held / 1e6).toFixed(6)}
                      </p>
                    ) : (
                      <small>
                        {t(
                          "Остаток миссии с учётом всех продолжений",
                          "Remaining across all restarts",
                        )}{" "}
                        ·{" "}
                        {"$" +
                          (
                            Math.max(
                              0,
                              Math.floor(+resumeCap * 1e6) - resumeStats.spent,
                            ) / 1e6
                          ).toFixed(6)}{" "}
                        ·{" "}
                        {t(
                          "Действует и общий лимит API. Подписка Codex считается отдельно.",
                          "Global API limit also applies. Codex subscription is separate.",
                        )}
                      </small>
                    )}
                    {+resumeCap * 1e6 >
                      (j.metadata.spec.run_limit ?? 500000) && (
                      <small className="warning">
                        {t(
                          "Вы увеличиваете лимит миссии.",
                          "You are raising the mission limit.",
                        )}
                      </small>
                    )}
                  </section>
                )}
                {!restoreVerified && !!j.metadata.pending?.length && (
                  <label>
                    <span>
                      <input
                        type="checkbox"
                        checked={rerunWorkers}
                        onChange={(e) => rerun(e.target.checked)}
                      />{" "}
                      {t(
                        "Заново запустить всех на этом этапе",
                        "Restart every worker in this stage",
                      )}
                    </span>
                    <small>
                      {t(
                        "По умолчанию AXIOM проверит и использует сохранённые патчи завершённых шагов. Повторный запуск может расходовать лимит. Обычный кеш запросов действует отдельно.",
                        "By default AXIOM verifies and reuses saved patches from completed steps. Rerunning can consume quota. Request caching is separate.",
                      )}
                    </small>
                  </label>
                )}
                {!!j.metadata.safe_id &&
                  !!j.metadata.verified &&
                  (j.metadata.verified < j.metadata.cursor ||
                    j.metadata.accept?.dirty) && (
                    <label>
                      {j.metadata.accept?.dirty && (
                        <small>
                          {t(
                            "Проверенная точка вернёт патч до доработки. Повторная доработка не запускается.",
                            "Restoring the checkpoint retrieves the pre-correction patch. No additional correction will run.",
                          )}
                        </small>
                      )}
                      {t("Состояние для продолжения", "Resume from")}
                      <select
                        value={restoreVerified ? "verified" : "latest"}
                        onChange={(e) => restore(e.target.value === "verified")}
                      >
                        <option value="latest">
                          {t("Последняя копия", "Latest draft")} ·{" "}
                          {j.metadata.cursor}
                        </option>
                        <option value="verified">
                          {t(
                            "Последняя проверенная точка",
                            "Last passing checkpoint",
                          )}{" "}
                          · {j.metadata.verified}
                        </option>
                      </select>
                      <small>
                        {t(
                          "Проверенная точка повторит следующие этапы в новой копии. Предыдущий черновик останется в истории.",
                          "Restoring a checkpoint reruns later stages in a new copy. The previous draft stays in history.",
                        )}
                      </small>
                    </label>
                  )}
                {restoreVerified && !j.metadata.accept?.dirty && (
                  <label>
                    {t(
                      "Уточнение для исполнителей этапа",
                      "Clarification for workers at stage",
                    )}{" "}
                    {j.metadata.cursor}
                    <textarea
                      maxLength={1000}
                      value={replayNote}
                      onChange={(e) => setReplayNote(e.target.value)}
                    />
                    <small>
                      {t(
                        "При неизменном запросе кеш может вернуть ту же ошибку. Уточнение меняет запрос и может потребовать оплаты. Оба исполнителя параллельного этапа увидят текст.",
                        "An unchanged request may replay the same cached error. A clarification changes the request and may cost money. Both workers in a parallel stage see this text.",
                      )}
                    </small>
                  </label>
                )}
                <details>
                  <summary>
                    {t(
                      "Параметры и доступ моделей",
                      "Settings and model access",
                    )}
                  </summary>
                  <pre>{JSON.stringify(j.metadata.spec, null, 2)}</pre>
                </details>
                <label>
                  {t("Лимит всей миссии, USD", "Total mission limit, USD")}
                  <input
                    type="number"
                    step="0.01"
                    value={resumeCap}
                    min={0}
                    max={1000}
                    onChange={(e) => setResumeCap(e.target.value)}
                  />
                </label>
                <button
                  disabled={
                    !resumeStats ||
                    resumeStats.id !== j.id ||
                    resumeStats.held > 0 ||
                    !resumeCap ||
                    !(+resumeCap >= 0 && +resumeCap <= 1000)
                  }
                  className="primary"
                  onClick={resume}
                >
                  {t("Возобновить", "Resume")}
                </button>
              </>
            )}
            {modal === "settle" && j && (
              <>
                <p>
                  {t(
                    "Сверьте платёж у провайдера и укажите фактический расход USD. Повторный запрос не отправляется.",
                    "Check provider billing and enter the actual USD charge. No retry will be sent.",
                  )}
                </p>
                <input
                  type="number"
                  step="0.000001"
                  min="0"
                  value={amount}
                  onChange={(e) => charge(e.target.value)}
                />
                <button
                  className="primary"
                  disabled={!amount || !(+amount >= 0)}
                  onClick={() =>
                    perform(j.id, () =>
                      invoke("settle", {
                        id: j.id,
                        amount: Math.round(+amount * 1e6),
                      }),
                    )
                  }
                >
                  {t("Записать", "Record")}
                </button>
              </>
            )}
            {modal === "new" && (
              <>
                <p>
                  {t(
                    "Выберите пустую папку вне других репозиториев. AXIOM создаст в ней Git-репозиторий и начальный пустой коммит.",
                    "Select an empty folder outside another repository. AXIOM will initialize Git and an empty first commit.",
                  )}
                </p>
                <button
                  className="primary"
                  onClick={() => pick(true).catch(message)}
                >
                  <FolderPlus />
                  {t("Выбрать папку", "Select folder")}
                </button>
              </>
            )}
            {modal === "project" && (
              <div className="picker">
                {actions}
                {data.projects.map((p) => (
                  <button
                    key={p.path}
                    onClick={() => {
                      project(p.path);
                      write(draft);
                    }}
                  >
                    <Folder />
                    <span>{p.path}</span>
                  </button>
                ))}
              </div>
            )}
            {modal === "memory" && (
              <>
                <p>
                  {t(
                    "Эти правила будут переданы Codex при каждом запуске в проекте. Не добавляйте секреты.",
                    "These rules are sent to Codex for each task in this project. Keep secrets out.",
                  )}
                </p>
                <textarea
                  value={memory}
                  onChange={(e) => edit(e.target.value)}
                />
                <button
                  className="primary"
                  onClick={() =>
                    invoke("remember", { path, memory })
                      .then(() => {
                        show("");
                        return sync();
                      })
                      .catch(message)
                  }
                >
                  {t("Сохранить", "Save")}
                </button>
              </>
            )}
            {modal === "memory" && path && (
              <>
                <ForecastHistory key={path} path={path} t={t} />
                <Handoff project={path} t={t} />
              </>
            )}
            {modal === "history" && (
              <div className="picker">
                {!data.jobs.length && (
                  <p>
                    {t(
                      "Здесь появятся запущенные задачи.",
                      "Your tasks will appear here.",
                    )}
                  </p>
                )}
                {rows(data.jobs)}
              </div>
            )}
            {modal === "file" && <pre>{preview.text}</pre>}
            {modal === "settings" && (
              <>
                <div className="row line">
                  <Globe2 />
                  {t("Язык", "Language")}
                  <div className="grow" />
                  {["RU", "EN"].map((l) => (
                    <button
                      key={l}
                      className={(en ? "EN" : "RU") === l ? "chosen" : ""}
                      onClick={() => {
                        localStorage.lang = l.toLowerCase();
                        lang(l === "EN");
                      }}
                    >
                      {l}
                    </button>
                  ))}
                </div>
                <Maintenance service={service} t={t} />
                <h3>Codex CLI</h3>
                <pre>
                  {data.cli ||
                    t(
                      "CLI не найден. Укажите AXIOM_CODEX_PATH и перезапустите AXIOM.",
                      "CLI missing. Set AXIOM_CODEX_PATH and restart AXIOM.",
                    )}
                </pre>
                <p>
                  {t(
                    "Используется вход через ChatGPT в установленном Codex CLI. Запуск требует доступной квоты. Время одной задачи до 15 минут.",
                    "Uses ChatGPT sign-in in Codex CLI. Runs require available quota, up to 15 minutes per task.",
                  )}
                </p>
                <div className="row line">
                  {t("Резерв подписки", "Quota reserve")}
                  <input
                    type="range"
                    min="5"
                    max="90"
                    step="5"
                    value={reserve}
                    onChange={(e) => {
                      quota(+e.target.value);
                      localStorage.reserve = e.target.value;
                    }}
                  />
                  {reserve}%
                </div>
                <Profiles project={path} reserve={reserve} t={t} />
                <h3>API</h3>
                <p>
                  {t(
                    "Ключ хранится только до закрытия окна. Ревью запускается вручную после просмотра пакета.",
                    "Key kept in memory until closing this window. Confirm the review payload before sending.",
                  )}
                </p>
                <Accounts t={t} keys={keys} change={accounts} />
                <label>
                  {t("Общий лимит API в USD", "Lifetime API limit in USD")}
                  <input
                    type="number"
                    min="0"
                    max="1000"
                    step="0.1"
                    value={budget}
                    onChange={(e) => {
                      money(e.target.value);
                      localStorage.budget = e.target.value;
                    }}
                  />
                </label>
                <small>
                  {t("По оценке", "Estimated")} {usd(data.cost)} ·{" "}
                  {t("В резерве", "Reserved")} {usd(data.held)}
                </small>
              </>
            )}
            {modal === "apply" && j && (
              <>
                <p>
                  {t(
                    "Патч будет записан в исходную папку без коммита. Проверьте код и тесты перед применением.",
                    "Writes the patch to the original folder without a commit. Inspect the code and tests first.",
                  )}
                </p>
                <pre>{j.project}</pre>
                <button
                  className="primary"
                  onClick={() =>
                    perform(j.id, () => invoke("apply", { id: j.id }))
                  }
                >
                  {t("Применить", "Apply")}
                </button>
              </>
            )}
            {modal === "review" && item && j && (
              <>
                <select
                  value={model}
                  onChange={(e) => reviewModel(e.target.value)}
                >
                  {models.map((m) => (
                    <option key={m}>{m}</option>
                  ))}
                </select>
                <p>
                  {t(
                    "Сервис получит весь текст ниже. Убедитесь, что в нём нет секретов. Резерв по оценке",
                    "This service will receive the entire text below. Check for secrets. Estimated reservation",
                  )}{" "}
                  {usd(cost(model, item.packet))} · {t("Лимит", "Limit")}{" "}
                  {usd(+budget * 1e6)}
                </p>
                <pre>{item.packet}</pre>
                <input
                  type="password"
                  autoComplete="off"
                  placeholder={
                    model === "Ollama" ? "Local model" : model + " API key"
                  }
                  value={key}
                  onChange={(e) => api(e.target.value)}
                />
                <button
                  className="primary"
                  disabled={!key.trim() || !(+budget > 0) || +budget > 1000}
                  onClick={() =>
                    perform(j.id, () =>
                      invoke("review", {
                        id: j.id,
                        key,
                        model,
                        cache: localStorage.ax_cache !== "no",
                        limit: Math.floor(+budget * 1e6),
                      }),
                    )
                  }
                >
                  {t("Отправить в ", "Send to ") + model}
                </button>
              </>
            )}
            {(modal === "trust" ||
              modal === "approve" ||
              modal === "revise") && (
              <>
                <p>
                  {t(
                    "Запускайте только в доверенных проектах. Codex получит задачу и правила проекта, сможет читать код и выполнять локальные команды.",
                    "Only run in trusted projects. Codex receives the task and project rules, can read code and run local commands.",
                  )}
                </p>
                <pre>{path}</pre>
                <p>
                  {modal === "trust" && (mode === "plan" || mode === "ask")
                    ? t(
                        "Режим чтения. После получения плана можно разрешить реализацию.",
                        "Read-only. You can approve implementation after planning.",
                      )
                    : t(
                        "Запись в отдельной копии Git. Патч переносится вручную.",
                        "Writes to a separate Git worktree. Apply the patch manually.",
                      )}
                </p>
                {modal === "revise" && (
                  <p>
                    {t(
                      "В новую копию будет перенесён патч. Codex получит задачу и замечания ревьюера. Повторное ревью только по запросу.",
                      "The patch will be applied to a fresh copy. Codex receives the task and review feedback. Further review is optional.",
                    )}
                  </p>
                )}
                {modal === "trust" && mode === "team" && (
                  <p>
                    {t(
                      "Перед применением потребуется отдельное ревью модели с вашим подтверждением.",
                      "Applying requires a separately confirmed model review.",
                    )}
                  </p>
                )}
                {!data.cli ? (
                  <p className="warning">
                    {t(
                      "Codex CLI не найден. Проверьте настройки.",
                      "Codex CLI not found. Check settings.",
                    )}
                  </p>
                ) : !(
                    modal === "trust" &&
                    (mode === "plan" || mode === "ask")
                  ) && !files?.base ? (
                  <p className="warning">
                    {t(
                      "Откройте корень чистого Git-репозитория с начальным коммитом.",
                      "Open a clean Git root with at least one commit.",
                    )}
                  </p>
                ) : (
                  <button
                    className="primary"
                    onClick={() =>
                      modal !== "trust"
                        ? start("build", true)
                        : mode === "architect" || mode === "auto"
                          ? sendTask()
                          : start(mode)
                    }
                  >
                    <Play />
                    {t("Запустить", "Run")}
                  </button>
                )}
              </>
            )}
          </section>
        </div>
      )}
      {error && (
        <div role="alert" className="toast row">
          <TriangleAlert />
          {error}
          <button onClick={() => fail("")}>
            <X />
          </button>
        </div>
      )}
    </div>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
