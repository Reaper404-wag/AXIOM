import { ProjectCycle } from "./Cycle";
import { Roadmap } from "./Roadmap";
import { ReviewConsent, ReviewSettings } from "./Teamwork";
import { Experience, Cadence, RecoverySettings } from "./Continuity";
import { Routing } from "./Routing";
import { Writer, initialLane, workerKeys, Lane } from "./Authors";
import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Rich, T } from "./Studio";
import {
  Users,
  Plus,
  ChevronRight,
  Check,
  Pause,
  Play,
  Square,
  Send,
  Network,
  Layers,
  Book,
  BrainCircuit,
  GitBranch,
  ShieldCheck,
  FlaskConical,
  FileCode,
  RefreshCw,
  X,
  ArrowRight,
  Trash2,
  Settings2,
} from "lucide-react";
export const models = ["Claude", "Gemini", "DeepSeek", "Ollama"];
export type Keys = Record<string, string>;
const full: Keys = {
  Claude: "Claude Sonnet 4.6",
  Gemini: "Gemini 3.1 Flash-Lite",
  DeepSeek: "DeepSeek Flash",
  Ollama: "Ollama · localhost",
};
const price: Record<string, number[]> = {
  Claude: [3750, 15000],
  Gemini: [250, 1500],
  DeepSeek: [300, 1200],
  Ollama: [0, 0],
};
export const cost = (model: string, text: string) => {
  const [a, b] = price[model];
  return model === "Ollama"
    ? 0
    : Math.floor(
        (((new TextEncoder().encode(text).length + 1500) * a + 2048 * b) *
          110) /
          100000,
      ) + 1;
};
const usd = (u: number) => "$" + (u / 1e6).toFixed(4);
const local = (key: string, initial: string) =>
  localStorage.getItem("ax_" + key) || initial;
function usePref(key: string, initial: string): [string, (v: string) => void] {
  const [v, set] = useState(local(key, initial));
  return [
    v,
    (s: string) => {
      localStorage.setItem("ax_" + key, s);
      set(s);
    },
  ];
}
export function Accounts({
  t,
  keys,
  change,
}: {
  t: T;
  keys: Keys;
  change: (k: Keys) => void;
}) {
  return (
    <>
      {models.map((m) => (
        <div key={m}>
          <label>
            {full[m]}
            <input
              autoComplete="off"
              type={m === "Ollama" ? "text" : "password"}
              placeholder={m === "Ollama" ? "qwen2.5-coder:7b" : m + " API key"}
              value={keys[m] || ""}
              onChange={(e) => change({ ...keys, [m]: e.target.value })}
            />
          </label>
        </div>
      ))}
    </>
  );
}
export type Props = {
  files: string[];
  t: T;
  path: string;
  keys: Keys;
  change: (k: Keys) => void;
  budget: string;
  reserve: number;
  excerpt: string;
  skills: string[];
  setSkills: (s: string[]) => void;
  goal: string;
  initial: string;
  source: string;
  applied: boolean;
  close: () => void;
  inspect: (id: string) => void;
  submit: (id: string, fn: () => Promise<unknown>) => void;
  attach: (s: string) => void;
  plan?: string;
};
export function Tools(p: Props) {
  const { t, path, keys, change, close, submit } = p;
  const [roadVersion, refreshRoad] = useState(0),
    [cycleOpened, visitCycle] = useState(p.initial === "cycle");
  const [roadOpened, visitRoad] = useState(
    ["road", "architect"].includes(p.initial),
  );
  const [tab, go] = useState(p.initial === "architect" ? "road" : p.initial),
    [goal, set] = useState(p.goal),
    [steps, split] = useState(() =>
      p.initial === "router" && p.plan
        ? p.plan
            .split(/\r?\n/)
            .map((line) =>
              line.match(/^\s*(?:[-*]\s*)?STEP:\s*(.+)$/i)?.[1]?.trim(),
            )
            .filter(Boolean)
            .join("\n")
        : "",
    ),
    [minutes, duration] = usePref("duration", "30"),
    [retry, retries] = usePref("retry", "1"),
    [check, test] = usePref("check", "git"),
    [parallel, both] = usePref("parallel", "yes"),
    [quality, level] = usePref("quality", "balanced"),
    [reviewer, review] = useState(""),
    [cache, memo] = usePref("cache", "yes");
  const [interval, cadence] = useState(0);
  const numbered = /^\s*\+*\s*\[\s*\d/m.test(steps);
  const [graph, setGraph] = useState(numbered);
  const [peer, pair] = useState(""),
    [compact, pack] = useState(false);
  const [baseline, setBaseline] = useState(false);
  const [planner, manage] = useState("Codex");
  const [members, team] = useState(["Claude"]),
    [consent, agree] = useState(false),
    [error, fail] = useState(""),
    [all, catalog] = useState<{ name: string; file: string; body: string }[]>(
      [],
    ),
    [notes, remember] = useState<
      { body: string; id: number; global: boolean; source: string }[]
    >([]),
    [note, write] = useState(""),
    [global, share] = useState(false),
    [index, stats] = useState(""),
    [busy, wait] = useState(false);
  const [program, exe] = usePref("server", ""),
    [args, argv] = useState("[]"),
    [name, tool] = useState(""),
    [argumentsText, params] = useState("{}"),
    [answer, respond] = useState(""),
    [calls, list] = useState<
      { name: string; description: string; inputSchema: object }[]
    >([]);
  const problem = (e: unknown) => fail(String(e));
  function refresh() {
    if (!path) return;
    invoke<typeof notes>("insights", { path }).then(remember).catch(problem);
    invoke<typeof all>("skills", { path }).then(catalog).catch(problem);
  }
  useEffect(refresh, [path]);
  const titles: Record<string, string> = {
    mission: t("Миссия", "Mission"),
    road: t("Карта проекта", "Roadmap"),
    cycle: t("Цикл проекта", "Project cycle"),
    router: t("Автоподбор", "Auto team"),
    council: t("Совет", "Council"),
    context: t("Знания", "Knowledge"),
    skills: t("Навыки", "Skills"),
    mcp: "MCP",
    accounts: t("Модели", "Models"),
  };
  const plan = p.plan
    ? "\n\n" + t("Утверждённый план", "Approved plan") + "\n" + p.plan
    : "";
  const request = goal + plan;
  const limit = Math.floor(+p.budget * 1e6);
  const paidPlan =
    planner !== "Codex" && quality !== "economy" && !steps.trim();
  const [lanes, assign] = useState<Lane[]>([initialLane(), initialLane()]);
  const [cap, setCap] = usePref("missionLimit", "0.50");
  const capValue = Math.floor(Number(cap) * 1e6);
  const two =
    parallel === "yes" &&
    (steps.trim()
      ? steps.split("\n").some((l) => l.trim().startsWith("+"))
      : quality !== "economy");
  const authors = lanes.slice(0, two ? 2 : 1);
  const scoped = authors.filter((a) => a.model !== "Codex");
  const required = [...new Set(scoped.map((a) => a.model))];
  const scopedFiles = scoped.flatMap((a) =>
    a.files.map((n) => n.toLowerCase()),
  );
  const overlap = new Set(scopedFiles).size !== scopedFiles.length;
  useEffect(
    () => agree(false),
    [
      quality,
      interval,
      goal,
      steps,
      reviewer,
      peer,
      compact,
      planner,
      parallel,
      minutes,
      check,
      baseline,
      retry,
      lanes,
      cap,
      cache,
      keys,
      path,
    ],
  );
  function spec(demo: boolean) {
    return {
      planner: !demo && paidPlan ? planner : "Codex",
      authors: demo
        ? []
        : authors.map(({ model, files }) => ({ model, files })),
      interval: demo ? 0 : interval,
      run_limit: demo ? 0 : capValue,
      id: crypto.randomUUID(),
      task: demo
        ? t("Два исполнителя · скидки", "Two workers · discount")
        : request,
      project: path,
      steps: demo ? "" : steps,
      parallel: parallel === "yes",
      minutes: +minutes,
      reserve: p.reserve,
      check,
      baseline: !demo && check !== "git" && baseline,
      retry: demo ? 0 : +retry,
      skills: demo ? [] : p.skills,
      excerpt: demo ? "" : p.excerpt,
      demo,
      quality,
      reviewer: demo ? "" : reviewer,
      peer: demo ? "" : peer,
      compact: !demo && compact,
      cache: cache === "yes",
      budget: limit,
    };
  }
  type Forecast = {
    reserve: number;
    available: number;
    rows: { model: string; reserve: number }[];
  };
  const [estimateGroup, forecast] = useState<Forecast | null>(null);
  const [estimateError, warn] = useState("");
  useEffect(() => {
    forecast(null);
    warn("");
    if (
      tab !== "mission" ||
      !path ||
      !goal.trim() ||
      (!steps.trim() && quality !== "economy") ||
      overlap ||
      scoped.some((a) => !a.preview?.length) ||
      !Number.isSafeInteger(capValue) ||
      capValue < 0 ||
      !Number.isSafeInteger(limit) ||
      limit < 0
    )
      return;
    let stale = false;
    const timer = setTimeout(() => {
      invoke<Forecast | null>("forecast_mission", { spec: spec(false) })
        .then((v) => {
          if (!stale) forecast(v);
        })
        .catch((e) => {
          if (!stale) warn(String(e));
        });
    }, 350);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  }, [
    tab,
    path,
    request,
    p.excerpt,
    steps,
    parallel,
    quality,
    lanes,
    capValue,
    compact,
    limit,
  ]);
  function launch(demo: boolean) {
    const s = spec(demo);
    submit(s.id, () =>
      invoke("launch", {
        spec: s,
        keys: workerKeys(s, keys),
      }),
    );
  }
  const body = goal + (p.excerpt ? "\n\n" + p.excerpt : "");
  const estimate = members.reduce((n, m) => n + cost(m, body), 0);
  function consult() {
    const id = crypto.randomUUID();
    submit(id, () =>
      invoke("consult", {
        path,
        id,
        task: body,
        members: members.map((model) => ({ model, key: keys[model] })),
        cache: cache === "yes",
        limit,
      }),
    );
  }
  async function callMcp() {
    fail("");
    wait(true);
    respond("");
    try {
      const result = await invoke<{ tools?: typeof calls }>("mcp", {
        path,
        program,
        args: JSON.parse(args),
        name,
        arguments: JSON.parse(argumentsText),
      });
      if (!name) list(result.tools || []);
      respond(JSON.stringify(result, null, 2));
    } catch (e) {
      problem(e);
    } finally {
      wait(false);
    }
  }
  const input = (
    <label>
      {t("Задача", "Task")}
      <textarea
        value={goal}
        onChange={(e) => set(e.target.value)}
        placeholder={t(
          "Опишите результат и как его проверить",
          "Describe the expected outcome and checks",
        )}
        maxLength={12000}
      />
    </label>
  );
  return (
    <div className="backdrop">
      <section className="toolpanel" role="dialog">
        <div className="nav">
          <strong>
            <Layers /> AXIOM
          </strong>
          {Object.entries(titles).map(([v, label]) => (
            <button
              key={v}
              className={v === tab ? "chosen" : ""}
              disabled={busy}
              onClick={() => {
                fail("");
                if (v === "road") visitRoad(true);
                if (v === "cycle") visitCycle(true);
                go(v);
                agree(false);
              }}
            >
              {v === "cycle" ? (
                <RefreshCw />
              ) : v === "road" ? (
                <GitBranch />
              ) : v === "router" ? (
                <Layers />
              ) : v === "mission" ? (
                <Network />
              ) : v === "council" ? (
                <Users />
              ) : v === "context" ? (
                <BrainCircuit />
              ) : v === "skills" ? (
                <Book />
              ) : v === "mcp" ? (
                <GitBranch />
              ) : (
                <Settings2 />
              )}
              {label}
            </button>
          ))}
          <div className="grow" />
          <small>{t("Бюджет API", "API budget")}</small>
          <b>{usd(limit)}</b>
        </div>
        <div className="toolcontent">
          <div className="row heading">
            <b>{titles[tab]}</b>
            <span>{path.split(/[\\/]/).pop()}</span>
            <div className="grow" />
            <button onClick={close}>
              <X />
            </button>
          </div>
          <div className="scroll toolkit">
            {roadOpened && (
              <div hidden={tab !== "road"}>
                <Roadmap
                  key={p.path + roadVersion}
                  {...p}
                  initial={roadVersion ? "road" : p.initial}
                  showCycle={() => {
                    visitCycle(true);
                    go("cycle");
                  }}
                />
              </div>
            )}
            {cycleOpened && (
              <div hidden={tab !== "cycle"}>
                <ProjectCycle
                  visible={tab === "cycle"}
                  key={path}
                  {...p}
                  changed={() => refreshRoad((v) => v + 1)}
                  showRoad={() => {
                    visitRoad(true);
                    go("road");
                  }}
                />
              </div>
            )}
            {tab === "router" && (
              <>
                {input}
                {p.plan && (
                  <details>
                    <summary>{t("Утверждённый план", "Approved plan")}</summary>
                    <Rich value={p.plan} />
                  </details>
                )}
                <Routing
                  p={p}
                  goal={goal}
                  steps={steps}
                  editSteps={split}
                  graph={graph}
                  setGraph={setGraph}
                  models={models}
                  connect={() => go("accounts")}
                />
              </>
            )}
            {tab === "mission" && (
              <>
                <div className="seg">
                  {[
                    ["economy", t("Экономия", "Economy")],
                    ["balanced", t("Баланс", "Balanced")],
                    ["quality", t("Качество", "Quality")],
                  ].map(([v, label]) => (
                    <button
                      key={v}
                      className={v === quality ? "chosen" : ""}
                      onClick={() => {
                        level(v);
                        both(v === "economy" ? "no" : "yes");
                        retries(
                          v === "economy" ? "0" : v === "quality" ? "2" : "1",
                        );
                        review(v === "quality" ? "Claude" : "");
                      }}
                    >
                      {label}
                    </button>
                  ))}
                </div>
                {input}
                <button
                  className="autoroute"
                  onClick={() => {
                    agree(false);
                    go("router");
                  }}
                >
                  <Layers />
                  {t(
                    "Подобрать модели и файлы для задачи",
                    "Suggest models and files",
                  )}
                  <div className="grow" />
                  <ArrowRight />
                </button>
                {quality !== "economy" && !steps.trim() && (
                  <label>
                    {t("Координатор", "Coordinator")}
                    <select
                      value={planner}
                      onChange={(e) => {
                        manage(e.target.value);
                        agree(false);
                      }}
                    >
                      <option>Codex</option>
                      {models.map((m) => (
                        <option key={m} value={m}>
                          {full[m]}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                {paidPlan && (
                  <p>
                    {t(
                      "Координатор получит задачу, фрагмент, одобренный план и список путей исполнителей.",
                      "Coordinator receives the goal, excerpt, approved plan and selected file paths.",
                    )}
                  </p>
                )}
                {p.plan && (
                  <details>
                    <summary>{t("Утверждённый план", "Approved plan")}</summary>
                    <Rich value={p.plan} />
                  </details>
                )}
                <label>
                  {t("Этапы · до 60 задач", "Steps · up to 60 tasks")}
                  <textarea
                    placeholder={t(
                      "Оставьте пустым для автоматического разбора или задайте по строке.\nРеализовать сервер\n+ Создать интерфейс параллельно\nСвязать клиент и API",
                      "Keep blank for automatic planning or enter one step per line.\nImplement server\n+ Build UI in parallel\nIntegrate client and API",
                    )}
                    value={steps}
                    onChange={(e) => split(e.target.value)}
                  />
                </label>
                {numbered && (
                  <button
                    onClick={() => {
                      setGraph(true);
                      go("router");
                    }}
                  >
                    {t(
                      "Настроить зависимости в автоподборе",
                      "Configure dependencies in team selection",
                    )}
                  </button>
                )}
                {authors.map((lane, i) => (
                  <Writer
                    key={i}
                    lane={lane}
                    slot={i}
                    path={path}
                    files={p.files}
                    t={t}
                    models={models}
                    update={(item) =>
                      assign((prev) =>
                        prev.map((current, k) => (k === i ? item : current)),
                      )
                    }
                  />
                ))}
                {overlap && (
                  <p className="warning">
                    {t(
                      "Выберите разные файлы для параллельных задач.",
                      "Select disjoint files for parallel tasks.",
                    )}
                  </p>
                )}
                {two && (
                  <small>
                    {t(
                      "Второй исполнитель берёт шаги с +. Последовательные шаги выполняет основной. Автоисправление получает автор изменения.",
                      "The second worker handles + steps. The primary handles sequential steps. Repairs go to the author of the change.",
                    )}
                  </small>
                )}
                <div className="formgrid">
                  <label>
                    {t(
                      "На миссию со всеми продолжениями, USD",
                      "Mission incl. restarts, USD",
                    )}
                    <input
                      type="number"
                      step="0.01"
                      min="0"
                      max="1000"
                      value={cap}
                      onChange={(e) => setCap(e.target.value)}
                    />
                  </label>
                  <small className="capnote">
                    {t("Общий лимит API", "Total API limit")} {usd(limit)}
                    <br />
                    {t(
                      "Ноль разрешает только кеш и модели без расходов API.",
                      "Zero allows cache hits and models without API charges.",
                    )}
                  </small>
                  <label>
                    {t("Проверка", "Verification")}
                    <select
                      value={check}
                      onChange={(e) => test(e.target.value)}
                    >
                      {[
                        ["git", "git diff --check"],
                        ["node", "node --test"],
                        ["cargo", "cargo test --offline"],
                        ["python", "python -m unittest discover"],
                        ["npm", "npm test"],
                      ].map(([v, s]) => (
                        <option key={v} value={v}>
                          {s}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label>
                    {t("Порядок работы", "Execution order")}
                    <select
                      value={parallel}
                      onChange={(e) => both(e.target.value)}
                    >
                      <option value="yes">
                        {t("До двух параллельно", "Two in parallel")}
                      </option>
                      <option value="no">
                        {t("По очереди", "Sequential")}
                      </option>
                    </select>
                  </label>
                  <label>
                    {t("Лимит времени, мин", "Time limit, min")}
                    <input
                      type="number"
                      min={1}
                      max={480}
                      value={minutes}
                      onChange={(e) => duration(e.target.value)}
                    />
                  </label>

                  <label>
                    {t("Повторное использование", "Reuse")}
                    <select
                      value={cache}
                      onChange={(e) => memo(e.target.value)}
                    >
                      <option value="yes">
                        {t("Кеш ответов", "Response cache")}
                      </option>
                      <option value="no">
                        {t("Свежий ответ", "Fresh response")}
                      </option>
                    </select>
                  </label>
                </div>
                <ReviewSettings
                  reviewer={reviewer}
                  peer={peer}
                  review={review}
                  pair={pair}
                  compact={compact}
                  pack={pack}
                  t={t}
                  choices={models}
                />
                <Cadence t={t} value={interval} set={cadence} check={check} />
                <RecoverySettings
                  t={t}
                  baseline={baseline}
                  setBaseline={setBaseline}
                  retry={retry}
                  setRetry={retries}
                  check={check}
                />
                <p>
                  {!steps.trim()
                    ? quality === "economy"
                      ? t(
                          "Один исполнитель без отдельного планирования.",
                          "One worker, no planning call.",
                        )
                      : t(
                          "Координатор распределит работу автоматически.",
                          "Coordinator will assign steps automatically.",
                        )
                    : t(
                        "Строка с + выполняется вместе с предыдущей при включённом параллелизме.",
                        "A line starting with + can run alongside the preceding step.",
                      )}{" "}
                  {t("Резерв Codex", "Codex reserve")} {p.reserve}%.{" "}
                  {t(
                    "Патч применяется только вручную.",
                    "Patches require manual application.",
                  )}
                </p>
                {estimateGroup && (
                  <section className="forecast">
                    <div className="row">
                      <b>{t("Первый этап", "First group")}</b>
                      <div className="grow" />
                      <small>
                        {t("Доступно по лимитам", "Available")}{" "}
                        {usd(estimateGroup.available)}
                      </small>
                    </div>
                    {estimateGroup.rows.map((r, i) => (
                      <div className="row" key={i}>
                        <span>{r.model}</span>
                        <div className="grow" />
                        <span>
                          {r.model === "Codex"
                            ? t("подписка", "subscription")
                            : usd(r.reserve)}
                        </span>
                      </div>
                    ))}
                    <div className="row">
                      <span>{t("Резерв без кеша", "Uncached reserve")}</span>
                      <div className="grow" />
                      <b>{usd(estimateGroup.reserve)}</b>
                    </div>
                    {estimateGroup.reserve > estimateGroup.available && (
                      <p className="warning">
                        {t(
                          "Бюджета хватит только при попадании в кеш.",
                          "Requires a cache hit to fit the budget.",
                        )}
                      </p>
                    )}
                    <small>
                      {t(
                        "Без следующих этапов, исправлений и ревью.",
                        "Excludes later steps, repairs and review.",
                      )}
                    </small>
                  </section>
                )}
                {estimateError && <p className="warning">{estimateError}</p>}
                {required
                  .filter(
                    (m) =>
                      !keys[m]?.trim() &&
                      m !== reviewer &&
                      m !== peer &&
                      !(paidPlan && m === planner),
                  )
                  .map((m) => (
                    <button
                      className="chosen"
                      key={m}
                      onClick={() => go("accounts")}
                    >
                      {t("Подключить", "Connect")} {m}
                    </button>
                  ))}
                {peer && peer !== "Codex" && !keys[peer]?.trim() && (
                  <button onClick={() => go("accounts")}>
                    {t("Подключить", "Connect")} {peer}
                    <ArrowRight />
                  </button>
                )}
                {paidPlan && !keys[planner] && (
                  <button className="chosen" onClick={() => go("accounts")}>
                    {t("Подключить", "Connect")} {planner}
                  </button>
                )}
                {reviewer && reviewer !== "Codex" && !keys[reviewer] && (
                  <button className="chosen" onClick={() => go("accounts")}>
                    {t("Подключить", "Connect")} {reviewer}
                    <ArrowRight />
                  </button>
                )}
                <label className="consent">
                  <input
                    type="checkbox"
                    checked={consent}
                    onChange={(e) => agree(e.target.checked)}
                  />
                  {t(
                    "Доверяю проекту и разрешаю работу выбранных моделей. Проверки могут запустить изменённый код с моими правами.",
                    "I authorize the selected models. Checks may execute generated code with my permissions.",
                  )}{" "}
                  {!!scoped.length && (
                    <span>
                      {t(
                        "Разрешаю передать задачу и фрагмент кода выбранным исполнителям (",
                        "I authorize sharing the task and excerpt with the selected workers (",
                      )}
                      {required.join(", ")}
                      {t(
                        "). Каждая модель получит свои файлы с изменениями предыдущих этапов. ",
                        "). Each receives its own files including previous edits. ",
                      )}
                    </span>
                  )}
                  {paidPlan &&
                    t("Разрешаю планирование через ", "Allow planning via ")}
                  {paidPlan && planner}{" "}
                  <ReviewConsent reviewer={reviewer} peer={peer} t={t} />
                </label>
                <div className="row launchbar">
                  <button
                    className="primary"
                    disabled={
                      numbered ||
                      !consent ||
                      !!estimateError ||
                      !cap.trim() ||
                      !Number.isSafeInteger(capValue) ||
                      capValue < 0 ||
                      capValue > 1000000000 ||
                      overlap ||
                      scoped.some(
                        (a) => !a.preview?.length || !keys[a.model]?.trim(),
                      ) ||
                      (paidPlan && !keys[planner]?.trim()) ||
                      !goal.trim() ||
                      [reviewer, peer].some(
                        (m) => !!m && m !== "Codex" && !keys[m]?.trim(),
                      ) ||
                      !(+minutes > 0 && +minutes <= 480) ||
                      !path ||
                      !Number.isFinite(limit) ||
                      limit < 0
                    }
                    onClick={() => launch(false)}
                  >
                    <Play />
                    {t("Запустить миссию", "Start mission")}
                  </button>
                  <button onClick={() => launch(true)}>
                    <FlaskConical />
                    {t("Демо · 2 роли", "Demo · 2 roles")}
                  </button>
                </div>
              </>
            )}
            {tab === "accounts" && (
              <>
                <p>
                  {t(
                    "Ключи живут до закрытия окна. Для Ollama укажите имя уже установленной модели на порту 11434. Для Gemini нужен API-ключ.",
                    "Keys remain in this window only. For Ollama enter an installed model on port 11434. Gemini requires an API key.",
                  )}
                </p>
                <Accounts t={t} keys={keys} change={change} />
              </>
            )}
            {tab === "council" && (
              <>
                <p>
                  {t(
                    "Запросите независимые решения. В выбранные сервисы уйдёт только показанный текст. Ответ можно передать исполнителю.",
                    "Compare independent proposals. Only the displayed text goes to each selected service. Attach the replies to a task.",
                  )}
                </p>
                {input}
                {p.excerpt && <pre>{p.excerpt}</pre>}
                {models.map((m) => (
                  <label key={m} className="consent">
                    <input
                      type="checkbox"
                      checked={members.includes(m)}
                      onChange={() =>
                        team(
                          members.includes(m)
                            ? members.filter((a) => a !== m)
                            : [...members, m],
                        )
                      }
                    />
                    {full[m]}
                    <div className="grow" />
                    <small>
                      {keys[m]
                        ? usd(cost(m, body))
                        : t("Не подключено", "Not connected")}
                    </small>
                  </label>
                ))}
                <label className="consent">
                  <input
                    type="checkbox"
                    checked={cache === "yes"}
                    onChange={(e) => memo(e.target.checked ? "yes" : "no")}
                  />
                  {t(
                    "Кешировать совпадающие ответы",
                    "Reuse identical answers",
                  )}
                </label>
                <button
                  className="primary"
                  disabled={
                    !members.length ||
                    !goal.trim() ||
                    members.some((m) => !keys[m]?.trim()) ||
                    !path ||
                    limit < estimate
                  }
                  onClick={consult}
                >
                  <Send />
                  {t("Отправить · резерв до", "Send · reserve up to")}{" "}
                  {usd(estimate)}
                </button>
              </>
            )}
            {tab === "context" && (
              <>
                <Experience t={t} path={path} />
                <p>
                  {t(
                    "Индекс хранит локальную копию исходных текстов. В подсказку Codex подставляются имена подходящих файлов и символов.",
                    "The local index stores source text. Codex receives relevant paths and symbol names.",
                  )}
                </p>
                <button
                  className="chosen"
                  disabled={busy}
                  onClick={() => {
                    wait(true);
                    invoke<{ files: number; hits: number; updated: number }>(
                      "index",
                      { path },
                    )
                      .then((d) =>
                        stats(
                          t("Файлы", "Files") +
                            " " +
                            d.files +
                            " · " +
                            t("кеш", "cached") +
                            " " +
                            d.hits +
                            " · Δ " +
                            d.updated,
                        ),
                      )
                      .catch(problem)
                      .finally(() => wait(false));
                  }}
                >
                  <RefreshCw />
                  {busy ? "…" : t("Обновить индекс", "Reindex")}
                </button>
                <p>{index}</p>
                <label>
                  {t("Опыт и решения", "Lessons and decisions")}
                  <textarea
                    maxLength={1400}
                    value={note}
                    onChange={(e) => write(e.target.value)}
                    placeholder={t(
                      "Что проверили и когда стоит повторить?",
                      "What worked and when should it be reused?",
                    )}
                  />
                </label>
                {p.applied && (
                  <label className="consent">
                    <input
                      type="checkbox"
                      checked={global}
                      onChange={(e) => share(e.target.checked)}
                    />
                    {t(
                      "Подтверждаю результат и разрешаю использовать эту заметку в других проектах",
                      "Verified. Share this note across projects.",
                    )}
                  </label>
                )}
                <button
                  disabled={!note.trim()}
                  className="primary"
                  onClick={() =>
                    invoke("learn", {
                      path,
                      source: p.applied ? p.source : "",
                      body: note,
                      global,
                    })
                      .then(() => {
                        write("");
                        refresh();
                      })
                      .catch(problem)
                  }
                >
                  {t("Сохранить", "Save")}
                </button>
                {notes.map((n) => (
                  <article key={n.id}>
                    <div className="row">
                      <small>
                        {n.global ? "Global" : "Project"} ·{" "}
                        {n.source.slice(0, 8)}
                      </small>
                      <div className="grow" />
                      <button
                        onClick={() =>
                          invoke("forget", { id: n.id })
                            .then(refresh)
                            .catch(problem)
                        }
                      >
                        <Trash2 />
                        {t("Удалить", "Delete")}
                      </button>
                    </div>
                    {n.body}
                  </article>
                ))}
              </>
            )}
            {tab === "skills" && (
              <>
                <p>
                  {t(
                    "Выберите до трёх инструкций для следующего запуска Codex. Скрипты навыков AXIOM не запускает. Загружаются первые 6000 символов.",
                    "Select up to three instructions for Codex. AXIOM does not run skill scripts. First 6000 characters only.",
                  )}
                </p>
                <pre>
                  .axiom/skills/name/SKILL.md{"\n"}.agents/skills/name/SKILL.md
                  {"\n"}.claude/skills/name/SKILL.md
                </pre>
                {all.map((s) => (
                  <article key={s.file}>
                    <label className="consent">
                      <input
                        type="checkbox"
                        disabled={
                          p.skills.length >= 3 && !p.skills.includes(s.file)
                        }
                        checked={p.skills.includes(s.file)}
                        onChange={() =>
                          p.setSkills(
                            p.skills.includes(s.file)
                              ? p.skills.filter((n) => n !== s.file)
                              : [...p.skills, s.file],
                          )
                        }
                      />
                      {s.name}
                    </label>
                    <details>
                      <summary>{s.file}</summary>
                      <pre>{s.body}</pre>
                    </details>
                  </article>
                ))}
                <button onClick={refresh}>
                  <RefreshCw />
                  {t("Обновить", "Refresh")}
                </button>
              </>
            )}
            {tab === "mcp" && (
              <>
                <p>
                  {t(
                    "Подключение stdio. Укажите полный путь к доверенному серверу. Каждый вызов запускает программу на компьютере с вашими правами. Параметры не сохраняются.",
                    "stdio. Use the absolute path of a trusted server. Each call starts a process with your permissions. Arguments are not saved.",
                  )}
                </p>
                <label>
                  Executable
                  <input
                    placeholder="C:\tools\server.exe"
                    value={program}
                    onChange={(e) => {
                      exe(e.target.value);
                      list([]);
                      tool("");
                    }}
                  />
                </label>
                <label>
                  Arguments · JSON
                  <input
                    value={args}
                    onChange={(e) => {
                      argv(e.target.value);
                      list([]);
                      tool("");
                    }}
                  />
                </label>
                {calls.length > 0 && (
                  <>
                    <select value={name} onChange={(e) => tool(e.target.value)}>
                      <option value="">tools/list</option>
                      {calls.map((c) => (
                        <option key={c.name}>{c.name}</option>
                      ))}
                    </select>
                    {name && (
                      <>
                        <pre>
                          {JSON.stringify(
                            calls.find((c) => c.name === name),
                            null,
                            2,
                          )}
                        </pre>
                        <textarea
                          value={argumentsText}
                          onChange={(e) => params(e.target.value)}
                        />
                      </>
                    )}
                  </>
                )}
                <div className="row">
                  <button
                    disabled={busy || !program}
                    className="primary"
                    onClick={callMcp}
                  >
                    <Play />
                    {busy ? "…" : name ? "tools/call · " + name : "tools/list"}
                  </button>
                  {!!answer && (
                    <button
                      onClick={() => {
                        p.attach(answer.slice(0, 6000));
                        close();
                      }}
                    >
                      {t("В контекст", "Attach")}
                    </button>
                  )}
                </div>
                {answer && <pre>{answer}</pre>}
              </>
            )}
            {error && <p className="warning">{error}</p>}
          </div>
        </div>
      </section>
    </div>
  );
}
