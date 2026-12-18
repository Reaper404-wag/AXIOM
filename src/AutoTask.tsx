import { ProjectForecast } from "./ProjectForecast";
import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  CheckCheck,
  Clock3,
  Layers,
  LoaderCircle,
  Play,
  Square,
  Workflow,
} from "lucide-react";
import { Choices, usd, type Forecast, type Team } from "./Director";
import type { Keys } from "./Tools";
import type { T } from "./Studio";

type Phase = { title: string; steps: string; files: string; after: number[] };
type Draft = {
  project: string;
  base: string;
  previous: string;
  budget: number;
  plan: {
    goal: string;
    phases: Phase[];
    minutes: number;
    reserve: number;
    check: string;
    control?: string;
    lead?: boolean;
    team: Team | null;
    design: { summary: string; criteria: string[] } | null;
  };
};
type Proposal = {
  draft: Draft;
  token: string;
  quote: Forecast | null;
  cached: boolean;
  replace: string;
  baseline: boolean;
  fix_tests: boolean;
  fallback: boolean;
};
type Props = {
  t: T;
  project: string;
  goal: string;
  keys: Keys;
  reserve: number;
  budget: string;
  skills: string[];
  excerpt: string;
  cli: boolean;
  submit: (id: string, fn: () => Promise<unknown>) => void;
  close: () => void;
  open: (name: string) => void;
};
const suites: Record<string, string> = {
  git: "git diff --check",
  node: "node --test",
  python: "python -m unittest discover",
  cargo: "cargo test --offline",
  npm: "npm test",
};

export function AutoTask({
  t,
  project,
  goal,
  keys,
  reserve,
  budget,
  skills,
  excerpt,
  cli,
  submit,
  close,
  open,
}: Props) {
  const [result, set] = useState<Proposal>(),
    [pending, wait] = useState(true),
    [error, fail] = useState(""),
    [replace, confirm] = useState(false),
    [saving, lock] = useState(false);
  const current = useRef(""),
    alive = useRef(false),
    committing = useRef(false);
  const [solo, only] = useState(false),
    [architect, force] = useState(false);
  async function prepare(codex = solo, design = architect) {
    if (current.current || committing.current) return;
    const id = crypto.randomUUID();
    current.current = id;
    set(undefined);
    wait(true);
    fail("");
    confirm(false);
    only(codex);
    force(design);
    try {
      const cap = Math.floor(Number(budget) * 1e6);
      if (!Number.isFinite(cap) || cap < 0 || cap > 1e9)
        throw new Error(
          t(
            "Проверьте общий лимит API в настройках.",
            "Check the API limit in settings.",
          ),
        );
      const data = await invoke<Proposal>("auto_plan", {
        request: {
          id,
          project,
          goal: goal.trim(),
          skills,
          excerpt,
          reserve,
          budget: cap,
          solo: codex,
          architect: design,
        },
        keys: codex ? {} : keys,
      });
      if (current.current === id) set(data);
    } catch (e) {
      if (current.current === id) fail(String(e));
    } finally {
      if (current.current === id) {
        current.current = "";
        wait(false);
      }
    }
  }
  function stop() {
    const id = current.current;
    current.current = "";
    if (id) void invoke("stop", { id }).catch(() => {});
  }
  useEffect(() => {
    alive.current = true;
    void prepare();
    return () => {
      alive.current = false;
      stop();
    };
  }, []);
  async function run() {
    if (!result || committing.current || pending) return;
    committing.current = true;
    lock(true);
    fail("");
    const { draft, token } = result;
    const allowed = Object.fromEntries(
      (draft.plan.team?.models || [])
        .filter((m) => m !== "Codex")
        .map((m) => [m, keys[m]]),
    );
    try {
      const id = await invoke<string>("auto_save", {
        draft,
        token,
        keys: allowed,
        replace,
      });
      if (alive.current)
        submit("road:" + id, () =>
          invoke("road_run", {
            id,
            auto: false,
            arm: false,
            keys: allowed,
            budget: draft.budget,
          }),
        );
    } catch (e) {
      if (alive.current) {
        fail(String(e));
        lock(false);
        committing.current = false;
      }
    }
  }
  if (pending)
    return (
      <div className="auto-wait">
        <LoaderCircle className="rotor" />
        <div>
          <b>{t("Подбираю план и проверки", "Selecting a plan and checks")}</b>
          <p>
            {t(
              "Сверяю файлы и тесты проекта. Для декомпозиции Codex может изучить проект в режиме чтения.",
              "Checking files and test suites. Codex may inspect the project read-only to plan the work.",
            )}
          </p>
        </div>
        <button
          onClick={() => {
            stop();
            close();
          }}
        >
          <Square />
          {t("Остановить", "Stop")}
        </button>
      </div>
    );
  if (!result)
    return (
      <div className="auto-failure">
        <p role="alert" className="warning">
          {error}
        </p>
        <div className="row">
          <button onClick={close}>{t("К задаче", "Edit task")}</button>
          <button onClick={() => open("cycle")}>
            {t("Цикл проекта", "Project cycle")}
          </button>
          <button onClick={() => open("settings")}>
            {t("Настройки", "Settings")}
          </button>
          <button className="primary" onClick={() => prepare()}>
            {t("Повторить", "Retry")}
          </button>
        </div>
      </div>
    );
  const { draft, quote, cached, baseline } = result;
  const { plan } = draft;
  const pool = plan.team?.models || ["Codex"];
  const selected = Array.from(
    new Set(quote?.assignments.map((a) => a.pick.model) || pool),
  );
  const steps = plan.phases.reduce(
    (n, p) => n + p.steps.split("\n").filter((s) => s.trim()).length,
    0,
  );
  const warnings = plan.check === "git";
  const strategy = result.fix_tests
    ? t("Исправление падающих тестов", "Repair failing tests")
    : !plan.design
      ? t("Прямая правка", "Direct edit")
      : plan.phases.length === 1
        ? t("Одна миссия", "Single mission")
        : t("Поэтапная разработка", "Phased development");
  return (
    <div className="auto-review">
      <div className="row auto-summary">
        <Workflow />
        <b>{strategy}</b>
        <span>
          · {steps} {t("шаг.", "steps")}
        </span>
        <div className="grow" />
        <Clock3 />
        {plan.minutes} {t("мин", "min")}
      </div>
      <div className="auto-description">
        {plan.design?.summary || plan.goal}
      </div>
      <small>
        {project} · {draft.base.slice(0, 8)} ·{" "}
        {plan.design
          ? cached
            ? t("План из кэша", "Cached plan")
            : t("План Codex", "Codex plan")
          : t("План без вызова модели", "Planned locally")}
      </small>
      <div className="auto-stats">
        <div>
          <small>{t("Исполнители по прогнозу", "Expected workers")}</small>
          <b>{selected.join(" + ")}</b>
        </div>
        <div>
          <small>{t("API · прогноз / лимит", "API · forecast / cap")}</small>
          <b>
            {usd(quote?.expected ?? quote?.estimate ?? 0)} /{" "}
            {usd(plan.team?.cap || 0)}
          </b>
          {!!quote?.estimate && (
            <small>
              {t("Резерв", "Reserved")} {usd(quote.estimate)}
            </small>
          )}
        </div>
        <div>
          <small>{t("Проверка каждого шага", "After each step")}</small>
          <code>{suites[plan.check]}</code>
        </div>
      </div>
      <ProjectForecast
        project={project}
        t={t}
        target={{ scope: "auto", plan }}
        keys={solo ? {} : keys}
        budget={draft.budget}
      />
      <div className="auto-phases">
        {plan.phases.map((p, i) => {
          const assigned =
            quote?.assignments.filter((a) => a.index === i) || [];
          return (
            <details key={i} open={plan.phases.length === 1}>
              <summary>
                <span>{String(i + 1).padStart(2, "0")}</span> {p.title}{" "}
                <small>
                  {Array.from(new Set(assigned.map((a) => a.pick.model))).join(
                    " + ",
                  ) || "Codex"}
                </small>
              </summary>
              <ol>
                {p.steps
                  .split("\n")
                  .filter((s) => s.trim())
                  .map((s, k) => (
                    <li key={k}>{s}</li>
                  ))}
              </ol>
              {!!p.after.length && (
                <small>
                  {t("После миссий", "Requires")} · {p.after.join(", ")}
                </small>
              )}
              <div className="auto-files">
                {p.files
                  .split("\n")
                  .filter(Boolean)
                  .map((f) => (
                    <code key={f}>{f}</code>
                  ))}
              </div>
            </details>
          );
        })}
      </div>
      <div className="auto-checks">
        {baseline && (
          <span>
            <CheckCheck />
            {t("Проверка до правок", "Baseline tests")}
          </span>
        )}
        {plan.control && (
          <span>
            <CheckCheck />
            {t("В конце", "Final")} · {suites[plan.control]}
          </span>
        )}
        {plan.team?.repair && (
          <span>
            <CheckCheck />
            {t("До одной доработки на миссию", "One repair per mission")}
          </span>
        )}
        {plan.lead && (
          <span>
            <CheckCheck />
            {t("Техлид при сбое", "Tech lead on failure")}
          </span>
        )}
      </div>
      {result.fix_tests && (
        <small>
          {t(
            "При ошибке утверждения, типов или синтаксиса AXIOM начнёт исправление и снова запустит тесты.",
            "Assertion, type and syntax failures allow repair. Tests run again after each edit.",
          )}
        </small>
      )}
      {warnings ? (
        <div className="warning">
          {t(
            "Тесты не найдены. Git проверит только формат патча.",
            "No tests detected. Git only checks patch formatting.",
          )}
        </div>
      ) : (
        !baseline && (
          <div className="warning">
            {t(
              "Набор тестов предложен архитектором. Первый запуск после правки.",
              "The architect proposed this suite. First run after editing.",
            )}
          </div>
        )
      )}
      {plan.design && (
        <details>
          <summary>
            {t("Приёмка Codex по критериям", "Codex acceptance criteria")} ·{" "}
            {plan.design.criteria.length}
          </summary>
          <ol>
            {plan.design.criteria.map((s, i) => (
              <li key={i}>{s}</li>
            ))}
          </ol>
        </details>
      )}
      {quote && (
        <details>
          <summary>
            {t("Почему выбраны эти модели", "Why these models")} ·{" "}
            {pool.join(", ")}
          </summary>
          <Choices items={quote.assignments} t={t} preview />
        </details>
      )}
      {result.fallback && (
        <div className="warning">
          {t(
            "Не удалось рассчитать назначения с API. Предлагается только Codex.",
            "API planning was unavailable. The proposed worker is Codex only.",
          )}
        </div>
      )}
      {pool.some((m) => m !== "Codex") && (
        <div className="auto-access">
          <b>
            {t("Доступ к контексту", "Context access")} ·{" "}
            {pool.filter((m) => m !== "Codex").join(", ")}
          </b>
          <div>
            {t(
              "При назначении эти модели получат цель, инструкции и файлы своей миссии. Выбор может измениться после каждого шага.",
              "When assigned, these models receive the goal, instructions and files of their mission. Assignments may change after each step.",
            )}
          </div>
          <div className="auto-files">
            {Array.from(
              new Set(
                plan.phases.flatMap((p) => p.files.split("\n").filter(Boolean)),
              ),
            ).map((f) => (
              <code key={f}>{f}</code>
            ))}
          </div>
        </div>
      )}
      {pool.includes("Codex") && (
        <small>
          {t(
            "Codex видит рабочую копию. Расходуется квота подписки. Резерв",
            "Codex sees the working copy and uses subscription quota. Reserve",
          )}{" "}
          {plan.reserve}%.
        </small>
      )}
      {result.replace && (
        <label className="consent">
          <input
            type="checkbox"
            checked={replace}
            onChange={(e) => confirm(e.target.checked)}
          />
          {t(
            "Заменить текущую карту. Результаты останутся в истории",
            "Replace current roadmap. Results remain in history",
          )}{" "}
          · {result.replace.slice(0, 140)}
        </label>
      )}
      <small>
        {t(
          "Запускайте только в доверенном проекте. Модели смогут изменять рабочие копии и выполнять команды. Итоговый патч применяется вручную.",
          "Only run in a trusted project. Models can edit working copies and run commands. Apply the final patch manually.",
        )}
      </small>
      {error && (
        <div className="warning" role="alert">
          {error}
          <button onClick={() => prepare()}>
            {t("Пересчитать", "Refresh plan")}
          </button>
        </div>
      )}
      <div className="row auto-actions">
        <button disabled={saving} onClick={close}>
          {t("К задаче", "Edit task")}
        </button>
        {cli && !plan.design && (
          <button disabled={saving} onClick={() => prepare(solo, true)}>
            <Layers />
            {t("Через архитектора", "Use architect")}
          </button>
        )}
        {cli && pool.length > 1 && (
          <button disabled={saving} onClick={() => prepare(true)}>
            {t("Только Codex", "Codex only")}
          </button>
        )}
        <div className="grow" />
        <button
          className="primary"
          disabled={saving || !!error || (!!result.replace && !replace)}
          onClick={run}
        >
          <Play />
          {t("Запустить", "Run")}
          <ArrowRight />
        </button>
      </div>
    </div>
  );
}
