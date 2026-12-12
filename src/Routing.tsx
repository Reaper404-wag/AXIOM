import { AcceptanceSettings, AcceptanceConsent } from "./Acceptance";
import { RuleList, Decisions, Breakdown, type Rule } from "./Decisions";
import {
  Architecture,
  Dependencies,
  TaskGraph,
  type Graph,
} from "./Architecture";
import { ReviewConsent, ReviewSettings } from "./Teamwork";
import { Cadence, RecoverySettings } from "./Continuity";
import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Network,
  ArrowRight,
  FileCode,
  Play,
  RefreshCw,
  Layers,
  Check,
} from "lucide-react";
import { workerKeys, type Author } from "./Authors";
import type { T } from "./Studio";
import type { Props } from "./Tools";

type Choice = {
  model: string;
  price: number;
  cached: boolean;
  prior_ok: number;
  evidence_bonus?: number;
  prior_errors: number;
  score: number;
};
type Hit = {
  name: string;
  source: string;
  symbol: string;
  line: number;
  related: string[];
};
type Item = {
  task: string;
  author: Author;
  focus: Hit[];
  reason: string;
  options: Choice[];
  kind: string;
  serial: boolean;
};
export type Route = {
  base: string;
  reserve: number;
  available: number;
  acceptance_floor?: number;
  groups: Item[][];
  indexed: number;
  reused: number;
  fingerprint: string;
  graph?: Graph;
  rules?: Rule[];
};
const money = (n: number) => "$" + (n / 1e6).toFixed(4);

function Explanation({ item, t, path }: { item: Item; t: T; path?: string }) {
  const [view, setView] = useState<{ name: string; body: string }>();
  const option = item.options.find((c) => c.model === item.author.model)!;
  const why: Record<string, string> = {
    economy: t("Минимальный резерв API", "Lowest API reserve"),
    cache: t("Готовый ответ в кеше", "Exact cache hit"),
    workspace: t("Нужен доступ к проекту", "Project access needed"),
    budget: t("Вписывается в общий бюджет", "Fits the total budget"),
    local: t("Локальная модель", "Local model"),
    policy: t("По профилю и истории", "Policy and history"),
  };
  const kind: Record<string, string> = {
    code: t("Код", "Code"),
    docs: t("Документация", "Docs"),
    tests: t("Тесты", "Tests"),
  };
  return (
    <article className="assignment">
      <div className="row">
        <b>{item.author.model}</b>
        <small>{kind[item.kind]}</small>
        <div className="grow" />
        <small>
          {option.model === "Codex"
            ? t("подписка", "subscription")
            : money(option.price)}
        </small>
      </div>
      <div className="assignmentTitle">{item.task}</div>
      <small>
        {why[item.reason]}
        {item.serial &&
          t(
            " · последовательно из-за связей или неопределённости",
            " · serialized due to references or uncertainty",
          )}
      </small>
      {item.author.model === "Codex" ? (
        <div className="filetag">
          {t("Доступ ко всей рабочей копии", "Full worktree access")}
        </div>
      ) : (
        <div className="tags row">
          {item.author.files.map((name) => (
            <button
              key={name}
              disabled={!path}
              onClick={async () => {
                if (view?.name === name) {
                  setView(undefined);
                  return;
                }
                try {
                  setView({
                    name,
                    body: await invoke<string>("file", { path, name }),
                  });
                } catch (e) {
                  setView({ name, body: String(e) });
                }
              }}
            >
              <FileCode />
              {name}
            </button>
          ))}
        </div>
      )}
      {view && <pre>{view.name + "\n" + view.body}</pre>}
      <details>
        <summary>{t("Как выбрана модель", "Why this model")}</summary>
        <small>
          {t(
            "Резерв API · завершённые шаги / ошибки · баллы",
            "API reserve · completed steps / errors · score",
          )}
        </small>
        {item.options.map((c) => (
          <div key={c.model} className="row rank">
            {c.model === item.author.model ? <Check /> : <span />}
            {c.model}
            {!!c.evidence_bonus && (
              <small>
                {t("опыт", "checks")} {c.evidence_bonus > 0 ? "+" : ""}
                {c.evidence_bonus}
              </small>
            )}
            <div className="grow" />
            <code>
              {money(c.price)}  {c.prior_ok} / {c.prior_errors}  {c.score}
            </code>
          </div>
        ))}
        <small>
          {t(
            "Баллы отражают настройки и историю запуска. Успешный шаг может содержать ошибки в коде.",
            "Scores reflect preferences and execution history. A completed step can still contain defects.",
          )}
        </small>
        {item.focus.length > 0 && (
          <h4>{t("Подсказки индекса", "Index hints")}</h4>
        )}
        {item.focus.map((f) => (
          <div key={f.name} className="related">
            <code>
              {f.name}
              {f.line > 0 ? " · " + f.symbol + " L" + f.line : ""}
            </code>
            {f.related.map((link) => (
              <small key={link}>↳ {link}</small>
            ))}
          </div>
        ))}
      </details>
    </article>
  );
}

export function RouteView({
  plan,
  t,
  path,
}: {
  plan: Route;
  t: T;
  path?: string;
}) {
  return (
    <section className="routeview">
      <div className="row">
        <Layers />
        <b>
          {t("План", "Plan")} · {plan.base.slice(0, 7)}
        </b>
        <div className="grow" />
        <small>
          API {money(plan.reserve)} / {money(plan.available)}
        </small>
      </div>
      <small>
        {t("В индексе", "Indexed")} {plan.indexed} ·{" "}
        {t("Без изменений", "Unchanged")} {plan.reused}
      </small>
      {!!plan.acceptance_floor && (
        <p
          className={
            plan.reserve + plan.acceptance_floor > plan.available
              ? "warning"
              : ""
          }
        >
          {t(
            "На приёмку через API отдельно заложено от",
            "Additional API assessment allowance starts at",
          )}{" "}
          {money(plan.acceptance_floor)}.{" "}
          {t(
            "Размер патча увеличит резерв. При нехватке средств подойдёт только готовый ответ из кеша.",
            "Patch size increases the reserve. If funds run short only a cached answer fits.",
          )}
        </p>
      )}
      <RuleList rules={plan.rules} t={t} />
      {path && plan.graph && <TaskGraph t={t} plan={plan} />}
      {plan.groups.map((group, i) => (
        <div className="group" key={i}>
          <small>
            {t("Этап", "Stage")} {i + 1}
            {group.length === 2 ? t(" · параллельно", " · parallel") : ""}
          </small>
          {group.map((item, k) => (
            <Explanation key={k} item={item} path={path} t={t} />
          ))}
        </div>
      ))}
    </section>
  );
}

export function Routing({
  p,
  goal,
  steps,
  editSteps,
  graph,
  setGraph,
  models,
  connect,
}: {
  p: Props;
  goal: string;
  steps: string;
  editSteps: (s: string) => void;
  graph: boolean;
  setGraph: (b: boolean) => void;
  models: string[];
  connect: () => void;
}) {
  const { t, path, keys } = p;
  const [enabled, toggle] = useState([
    "Codex",
    ...models.filter((m) => keys[m]?.trim()),
  ]);
  const [judge, selectJudge] = useState(""),
    [criteria, editCriteria] = useState(""),
    [correct, allowCorrection] = useState(false);
  const acceptance = judge
    ? {
        model: judge,
        criteria: criteria
          .split(/\r?\n/)
          .map((x) => x.trim())
          .filter(Boolean),
        correct,
      }
    : null;
  const [automatic, adaptGraph] = useState(false);
  const [interval, cadence] = useState(0);
  const [peer, pair] = useState(""),
    [compact, pack] = useState(false);
  const [baseline, setBaseline] = useState(false);
  const [retry, retries] = useState("0");
  const [policy, setPolicy] = useState("balanced"),
    [parallel, both] = useState(false),
    [cap, limit] = useState("0.50"),
    [minutes, duration] = useState("30"),
    [check, test] = useState("git"),
    [cache, reuse] = useState(true);
  const [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [consent, agree] = useState(false),
    [reviewer, review] = useState("");
  const [proposal, show] = useState<{ stamp: string; plan: Route }>();
  const [adaptive, adapt] = useState(false);
  const candidates = enabled.filter((m) => m !== "Codex" && keys[m]?.trim());
  const replan = graph && parallel && automatic;
  const spec = {
    project: path,
    task: goal,
    steps,
    graph,
    quality: policy,
    parallel,
    minutes: +minutes,
    reserve: p.reserve,
    check,
    cache,
    retry: +retry,
    baseline: check !== "git" && baseline,
    interval: replan ? 1 : interval,
    replan,
    acceptance,
    authors: [],
    reviewer,
    peer,
    compact,
    alternates: adaptive && candidates.length > 1 ? candidates : [],
    planner: "",
    demo: false,
    excerpt: p.excerpt,
    skills: p.skills,
    budget: Math.floor(+p.budget * 1e6),
    run_limit: Math.floor(+cap * 1e6),
  };
  const stamp = JSON.stringify([
    spec,
    enabled,
    keys.Ollama,
    models.map((m) => !!keys[m]?.trim()),
  ]);
  const plan = proposal?.stamp === stamp ? proposal.plan : undefined;
  useEffect(() => {
    agree(false);
    fail("");
  }, [stamp, keys]);
  const pool = enabled.filter((m) => m === "Codex" || keys[m]?.trim());
  const valid =
    !!path &&
    !!goal.trim() &&
    (graph ? !!steps.trim() : !/^\s*\+*\s*\[\s*\d/m.test(steps)) &&
    !!cap &&
    +cap >= 0 &&
    +cap <= 1000 &&
    Number.isInteger(+minutes) &&
    +minutes >= 1 &&
    +minutes <= 480 &&
    pool.length > 0 &&
    (!acceptance ||
      (acceptance.criteria.length > 0 &&
        acceptance.criteria.length <= 12 &&
        (["Codex", "Local"].includes(judge) || !!keys[judge]?.trim()))) &&
    ![reviewer, peer].some((m) => !!m && m !== "Codex" && !keys[m]?.trim()) &&
    Number.isSafeInteger(spec.budget) &&
    spec.budget >= 0;
  async function calculate() {
    wait(true);
    fail("");
    agree(false);
    show(undefined);
    try {
      const plan = await invoke<Route>("route_mission", {
        spec,
        models: pool,
        localModel: keys.Ollama || "",
      });
      show({ stamp, plan });
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  function askPlanner() {
    const id = crypto.randomUUID();
    p.submit(id, () =>
      invoke("start", {
        request: {
          id,
          mode: "plan",
          breakdown: true,
          task: goal,
          project: path,
          reserve: p.reserve,
          skills: p.skills,
          excerpt: p.excerpt,
          source: "",
        },
      }),
    );
  }
  function launch() {
    if (!plan || !consent || !valid) return;
    const final = { ...spec, id: crypto.randomUUID(), route: plan };
    p.submit(final.id, () =>
      invoke("launch", { spec: final, keys: workerKeys(final, keys) }),
    );
  }
  return (
    <>
      {path && (
        <Decisions
          key={path + "-rules"}
          path={path}
          t={t}
          invalidate={() => {
            show(undefined);
            agree(false);
          }}
        />
      )}
      {path && !steps.trim() && (
        <Breakdown
          key={path + "-breakdown"}
          t={t}
          path={path}
          goal={goal}
          accept={(draft) => {
            editSteps(draft);
            setGraph(true);
          }}
        />
      )}
      {path && (
        <Architecture
          key={path}
          path={path}
          t={t}
          add={(name) =>
            editSteps(
              (steps.trimEnd() ? steps.trimEnd() + "\n" : "") +
                t("Обновить ", "Update ") +
                name,
            )
          }
        />
      )}
      <label>
        {t("Шаги · по одному на строку", "Steps · one per line")}
        <textarea
          placeholder={t(
            "Исправить calculatePrice в src/price.ts\nОбновить README.md",
            "Fix calculatePrice in src/price.ts\nUpdate README.md",
          )}
          value={steps}
          onChange={(e) => editSteps(e.target.value)}
        />
      </label>
      <small>
        {t(
          "Без шагов AXIOM подберёт одного исполнителя. Укажите точные имена файлов или функций. Подбор обновит локальный индекс, без вызова моделей.",
          "Leave blank for one worker. Use exact paths or symbols. Planning refreshes the local index without model calls.",
        )}
      </small>
      <section className="cadence">
        <label className="consent">
          <input
            type="checkbox"
            checked={graph}
            onChange={(e) => setGraph(e.target.checked)}
          />
          {t("Граф задач", "Task graph")}
        </label>
        <small>
          {t(
            "AXIOM может менять порядок шагов. Общие файлы, вероятные связи по именам и неопределённые пути добавляют зависимости. Перед зависимым этапом AXIOM проверит результат.",
            "AXIOM may reorder steps. Shared files, likely references and unknown scopes add dependencies. AXIOM verifies changes before starting dependent stages.",
          )}
        </small>
        {graph && <Dependencies t={t} steps={steps} edit={editSteps} />}
        {!graph && /^\s*\+*\s*\[\s*\d/m.test(steps) && (
          <p className="warning">
            {t(
              "Включите граф для обработки номеров зависимостей.",
              "Enable the graph to process dependency numbers.",
            )}
          </p>
        )}
      </section>
      {!steps.trim() &&
        !p.plan &&
        path &&
        goal.trim() &&
        enabled.includes("Codex") && (
          <details className="splitGoal">
            <summary>
              {t("Разбить задачу через Codex", "Plan with Codex")}
            </summary>
            <p>
              {t(
                "Codex прочитает проект и активные правила. Он предложит до 60 шагов с зависимостями и критериями приёмки. Расходуется лимит подписки. Для возврата к выбору моделей нажмите «Подобрать команду» под готовым планом.",
                "Codex will read the project and active rules using your subscription, proposing up to 60 tasks with dependencies and acceptance checks. Click Choose team below its response to import the steps.",
              )}
            </p>
            <button disabled={busy} onClick={askPlanner}>
              <Network />
              {t("Запросить план у Codex", "Request a Codex plan")}
            </button>
          </details>
        )}
      <div className="row roster">
        {["Codex", ...models].map((m) => {
          const ready = m === "Codex" || !!keys[m]?.trim();
          return (
            <button
              key={m}
              className={pool.includes(m) ? "chosen" : ""}
              aria-pressed={pool.includes(m)}
              onClick={() =>
                ready
                  ? toggle((prev) =>
                      prev.includes(m)
                        ? prev.filter((x) => x !== m)
                        : [...prev, m],
                    )
                  : connect()
              }
            >
              {pool.includes(m) && <Check />}
              {m}
              {!ready && <ArrowRight />}
            </button>
          );
        })}
      </div>
      <div className="formgrid">
        <label>
          {t("Приоритет", "Policy")}
          <select value={policy} onChange={(e) => setPolicy(e.target.value)}>
            <option value="balanced">{t("По типу задачи", "Task type")}</option>
            <option value="economy">{t("Экономия", "Economy")}</option>
            <option value="quality">
              {t("Приоритет Codex и Claude", "Prefer Codex and Claude")}
            </option>
          </select>
        </label>
        <label>
          {t(
            "На миссию со всеми продолжениями, USD",
            "Mission incl. restarts, USD",
          )}
          <input
            type="number"
            min={0}
            step="0.01"
            value={cap}
            onChange={(e) => limit(e.target.value)}
          />
        </label>
        <label>
          {t("Время, мин", "Minutes")}
          <input
            type="number"
            min={1}
            max={480}
            value={minutes}
            onChange={(e) => duration(e.target.value)}
          />
        </label>
        <label>
          {t("Проверка", "Check")}
          <select value={check} onChange={(e) => test(e.target.value)}>
            {Object.entries({
              git: "git diff --check",
              node: "node --test",
              npm: "npm test",
              cargo: "cargo test --offline",
              python: "python -m unittest discover",
            }).map(([v, n]) => (
              <option key={v} value={v}>
                {n}
              </option>
            ))}
          </select>
        </label>

        <label>
          {t("Кеш ответов", "Response cache")}
          <select
            value={cache ? "yes" : "no"}
            onChange={(e) => reuse(e.target.value === "yes")}
          >
            <option value="yes">{t("Использовать", "Reuse")}</option>
            <option value="no">{t("Пропустить", "Skip")}</option>
          </select>
        </label>
      </div>
      {candidates.length > 1 && (
        <section className="cadence">
          <label className="consent">
            <input
              type="checkbox"
              checked={adaptive}
              onChange={(e) => adapt(e.target.checked)}
            />
            {t(
              "Перераспределять шаги при нехватке бюджета",
              "Reassign steps if the budget runs short",
            )}
          </label>
          <small>
            {t(
              "Разрешаю этим моделям получать задачу, фрагмент и файлы заменяемого исполнителя",
              "These models may receive the task, excerpt and assigned files",
            )}{" "}
            · {candidates.join(", ")}.{" "}
            {t(
              "Назначения Codex фиксированы.",
              "Codex assignments stay fixed.",
            )}
          </small>
        </section>
      )}
      <AcceptanceSettings
        t={t}
        model={judge}
        select={selectJudge}
        text={criteria}
        edit={editCriteria}
        correct={correct}
        change={allowCorrection}
        steps={steps}
        goal={goal}
        options={models.filter((m) => keys[m]?.trim())}
      />
      <ReviewSettings
        reviewer={reviewer}
        peer={peer}
        review={review}
        pair={pair}
        compact={compact}
        pack={pack}
        t={t}
        choices={models.filter((m) => keys[m]?.trim())}
      />
      {[reviewer, peer].some(
        (m) => !!m && m !== "Codex" && !keys[m]?.trim(),
      ) && (
        <button onClick={connect}>
          {t("Подключить ревьюера", "Connect reviewer")}
        </button>
      )}
      {!replan && (
        <Cadence
          graph={graph}
          t={t}
          value={interval}
          set={cadence}
          check={check}
        />
      )}
      <RecoverySettings
        t={t}
        baseline={baseline}
        setBaseline={setBaseline}
        retry={retry}
        setRetry={retries}
        check={check}
      />
      <label className="consent">
        <input
          type="checkbox"
          checked={parallel}
          onChange={(e) => both(e.target.checked)}
        />
        {graph
          ? t(
              "Разрешаю выполнять до двух независимых шагов одновременно.",
              "Allow up to two independent steps at a time.",
            )
          : t(
              "Разрешаю объединять соседние независимые шаги в пары. По умолчанию шаги идут по очереди.",
              "Pair adjacent independent steps. By default all steps run in order.",
            )}
      </label>
      {graph && parallel && (
        <section className="cadence">
          <label className="consent">
            <input
              type="checkbox"
              checked={automatic}
              onChange={(e) => adaptGraph(e.target.checked)}
            />
            {t(
              "Разрешаю автономное перепланирование",
              "Allow automatic replanning",
            )}
          </label>
          <small>
            {t(
              "Проверка после каждого этапа. Если два исполнителя изменят один файл, AXIOM проверит первый патч и повторит второй шаг на обновлённой копии. До двух дополнительных запусков на миссию с учётом продолжений. Они расходуют лимиты. После успешного автоисправления следующая пара выполнится по очереди.",
              "Verify every stage. On overlapping edits AXIOM checks the first patch and repeats the second step on the updated copy. Up to two extra runs across restarts consume quota. After a successful repair the next pair runs sequentially.",
            )}
          </small>
          {replan && check === "git" && (
            <p className="warning">
              {t(
                "Git проверит только формат патча. Для проверки логики выберите тесты.",
                "Git checks formatting only. Choose a test suite for behavior.",
              )}
            </p>
          )}
        </section>
      )}
      {!path && (
        <p>{t("Сначала откройте Git-проект.", "Open a Git project first.")}</p>
      )}
      {error && <p className="warning">{error}</p>}
      {plan && (
        <>
          <RouteView t={t} path={path} plan={plan} />
          <p>
            {t(
              "Резерв рассчитан по текущим файлам без приёмки, ревью и исправлений. Перед каждым запросом AXIOM сверяет бюджет.",
              "Estimate uses current files and excludes acceptance, review and repairs. AXIOM checks the budget before each request.",
            )}
          </p>
          {p.excerpt && (
            <details>
              <summary>{t("Общий фрагмент", "Shared excerpt")}</summary>
              <pre>{p.excerpt}</pre>
            </details>
          )}
          <label className="consent">
            <input
              type="checkbox"
              checked={consent}
              onChange={(e) => agree(e.target.checked)}
            />
            {t(
              "Подтверждаю план. Модели получат активные правила, общую задачу, фрагмент и назначенные файлы с предыдущими правками. Codex имеет доступ ко всей копии. Проверки могут выполнить изменённый код с моими правами.",
              "Approve plan. Models receive active rules, the shared goal, excerpt and assigned files including earlier edits. Codex can inspect the whole copy. Checks may execute generated code with my permissions.",
            )}{" "}
            <AcceptanceConsent t={t} policy={acceptance} />
            <ReviewConsent reviewer={reviewer} peer={peer} t={t} />
            {!!spec.alternates.length && (
              <span>
                {" "}
                {t(
                  "Разрешаю замены в пределах выбранных файлов",
                  "Allow substitutions within the selected files",
                )}{" "}
                · {spec.alternates.join(", ")}.
              </span>
            )}
          </label>
        </>
      )}
      <div className="row launchbar">
        <button
          className={plan ? "" : "primary"}
          disabled={!valid || busy}
          onClick={calculate}
        >
          {busy ? <RefreshCw /> : <Network />}
          {busy
            ? t("Индексирую…", "Indexing…")
            : plan
              ? t("Пересчитать", "Recalculate")
              : t("Подобрать команду", "Choose team")}
        </button>
        {plan && (
          <button
            disabled={!valid || busy || !consent}
            className="primary"
            onClick={launch}
          >
            <Play />
            {t("Запустить план", "Run plan")}
          </button>
        )}
      </div>
    </>
  );
}
