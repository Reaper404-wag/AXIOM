import { needsRestart } from "./Lead";
import { Quality } from "./Quality";
import { Architect, type Design } from "./Architect";
import {
  DirectorSettings,
  Choices,
  usd,
  type Team,
  type Forecast,
} from "./Director";
import { ProjectForecast } from "./ProjectForecast";
import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowUp,
  ArrowDown,
  Plus,
  Trash2,
  Play,
  Save,
  Check,
  ArrowRight,
} from "lucide-react";
import type { Props } from "./Tools";

type Phase = { after?: number[]; title: string; steps: string; files?: string };
export type Plan = {
  design?: Design | null;
  team?: Team | null;
  goal: string;
  phases: Phase[];
  minutes: number;
  reserve: number;
  check: string;
  control?: string;
  lead?: boolean;
};
type Road = {
  fix_tests?: boolean;
  batch?: {
    ids: number[];
    base: string;
    retired: boolean;
    regression: boolean;
  };
  id: string;
  project: string;
  plan: Plan;
  base: string;
  deadline: number;
};
type Run = {
  lead?: string;
  pending?: string;
  id: string;
  index: number;
  stage: string;
  verified: number;
  error: string;
};
type Snapshot = {
  totals?: { spent: number; held: number };
  road: Road;
  jobs: Run[];
};
const fresh = (): Phase => ({ title: "", steps: "" });
const lines = (s: string) => s.split("\n").filter((x) => x.trim()).length;
const complete = (job?: Run) =>
  !!job && ["ready", "reviewed", "applied", "reverted"].includes(job.stage);

export function Roadmap({
  path,
  t,
  goal,
  reserve,
  submit,
  inspect,
  keys,
  budget,
  files,
  skills,
  excerpt,
  initial,
  source,
  showCycle,
}: Props & { showCycle: () => void }) {
  const [data, setData] = useState<Snapshot | null>(),
    [busy, wait] = useState(false),
    [manual, expand] = useState(false),
    [forecast, predict] = useState<Forecast>(),
    [error, fail] = useState(""),
    [plan, edit] = useState<Plan>({
      goal,
      minutes: 60,
      reserve,
      check: "node",
      phases: [fresh(), fresh()],
    }),
    [copy, setCopy] = useState(false),
    [confirm, approve] = useState(false),
    [retry, setRetry] = useState(false),
    [arm, setArm] = useState(false),
    [agree, consent] = useState(false);
  useEffect(() => {
    if (!path) return;
    let live = true;
    invoke<Snapshot | null>("road_get", { project: path })
      .then((v) => {
        if (!live) return;
        setData(v);
        if (
          v &&
          initial === "architect" &&
          (!v.road.batch || v.road.batch.retired)
        ) {
          if (goal.trim() && goal.trim() !== v.road.plan.goal.trim())
            setCopy(true);
          else edit(v.road.plan);
        } else if (v) edit(v.road.plan);
      })
      .catch((e) => {
        if (live) fail(String(e));
      });
    return () => {
      live = false;
    };
  }, [path]);
  if (!path)
    return (
      <p>{t("Сначала откройте Git-проект.", "Open a Git project first.")}</p>
    );
  if (data === undefined) return <p>{error || t("Загрузка…", "Loading…")}</p>;
  const road = data?.road,
    jobs = copy ? [] : data?.jobs || [],
    batch = !copy ? road?.batch : undefined,
    frozen = (!!road?.base || !!batch) && !copy,
    saved = !copy && road && JSON.stringify(road.plan) === JSON.stringify(plan),
    count = plan.phases.reduce((n, p) => n + lines(p.steps), 0),
    latest = (i: number) => jobs.filter((j) => j.index === i).at(-1),
    done = plan.phases.filter((_, i) => complete(latest(i))).length,
    finished = done === plan.phases.length,
    team = plan.team,
    pending = latest(done)?.pending,
    leadReview = jobs.filter((j) => j.lead).at(-1),
    blocked = needsRestart(latest(done)?.lead),
    canLead = plan.check !== "git" || !!plan.control,
    quick = !!plan.design && !road && !saved,
    ready =
      !!plan.goal.trim() &&
      count <= 60 &&
      plan.phases.every((p) => p.title.trim() && p.steps.trim()),
    missing =
      !!team &&
      (!team.models.length ||
        team.models.some((m) => m !== "Codex" && !keys[m]?.trim())),
    access = {
      keys: Object.fromEntries(
        (team?.models || [])
          .filter((m) => m !== "Codex")
          .map((m) => [m, keys[m] || ""]),
      ),
      budget: Math.floor(+budget * 1e6),
    };
  async function preview() {
    wait(true);
    fail("");
    predict(undefined);
    try {
      predict(
        await invoke<Forecast>("road_preview", { id: road?.id, ...access }),
      );
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  function change(p: Partial<Plan>) {
    const next = { ...plan, ...p };
    if (next.check === next.control) delete next.control;
    if (next.check === "git" && !next.control) delete next.lead;
    edit(next);
    predict(undefined);
    consent(false);
    setRetry(false);
    approve(false);
    setArm(false);
    fail("");
  }
  function update(i: number, p: Partial<Phase>) {
    change({
      phases: plan.phases.map((v, k) => (k === i ? { ...v, ...p } : v)),
    });
  }
  function move(i: number, to: number) {
    const phases = [...plan.phases];
    [phases[i], phases[to]] = [phases[to], phases[i]];
    reorder(phases);
  }
  function reorder(phases: Phase[]) {
    const next = phases.map((p) => ({
      ...p,
      after: (p.after || [])
        .map((id) => phases.indexOf(plan.phases[id - 1]) + 1)
        .sort((a, b) => a - b),
    }));
    if (next.some((p, i) => p.after.some((n) => n < 1 || n > i))) {
      fail(
        t(
          "Сначала измените зависимости этой миссии.",
          "Update the prerequisites first.",
        ),
      );
      return;
    }
    change({ phases: next });
  }
  async function save() {
    wait(true);
    fail("");
    try {
      const result = await invoke<Road>("road_save", {
        project: path,
        plan,
        previous: road?.id || "",
      });
      setData({ road: result, jobs: [] });
      edit(result.plan);
      setCopy(false);
      return result;
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  const creating =
    initial === "architect" &&
    !manual &&
    !frozen &&
    !saved &&
    !plan.design &&
    !plan.phases.some((p) => p.title || p.steps);
  return (
    <section className="road">
      {batch && (
        <article className="director">
          <div className="row">
            <b>
              {t("Цикл проекта", "Project cycle")} ·{" "}
              {batch.ids.map((id) => "#" + id).join(" → ")}
            </b>
            <div className="grow" />
            <button onClick={showCycle}>{t("К очереди", "Backlog")}</button>
          </div>
          <small>
            {batch.retired
              ? t(
                  "Этап закрыт. Следующий план доступен в очереди.",
                  "Batch closed. See the backlog for the next plan.",
                )
              : t(
                  "После проверки примените патч, сохраните его отдельным коммитом и откройте цикл. AXIOM сверит изменения и обновит очередь.",
                  "Apply the reviewed patch, commit it separately, then open the project cycle to verify delivery and refresh the backlog.",
                )}
          </small>
          {!!plan.control && (
            <small>
              {t(
                "Дополнительные тесты после каждой миссии",
                "Regression suite after every mission",
              )}{" "}
              · {plan.control}
            </small>
          )}
        </article>
      )}
      {!creating && <Quality key={path} path={path} t={t} />}
      {!creating && (
        <>
          <div className="row">
            <b>
              {t("Миссии", "Missions")} · {done}/{plan.phases.length}
            </b>
            <div className="grow" />
            <small className={count > 60 ? "warning" : ""}>
              {t("Шаги", "Steps")} · {count}/60
            </small>
          </div>
          <progress max={plan.phases.length} value={done} />
        </>
      )}
      {frozen ? (
        <>
          <b>{plan.goal}</b>
          {road?.fix_tests && (
            <small>
              {t(
                "Разрешено исправление уже падающих тестов",
                "Repair of baseline test failures enabled",
              )}
            </small>
          )}
          <small>
            HEAD · {(road?.base || batch?.base)?.slice(0, 8)} · {plan.check}{" "}
            {plan.control && "→ " + plan.control} · {t("Резерв", "Reserve")}{" "}
            {plan.reserve}%
          </small>
        </>
      ) : (
        <label>
          {t("Общая цель", "Shared goal")}
          <textarea
            value={plan.goal}
            disabled={busy}
            placeholder={t(
              "Что должно работать после последней миссии?",
              "What should work at the end?",
            )}
            onChange={(e) => change({ goal: e.target.value })}
          />
        </label>
      )}
      <Architect
        plan={plan}
        path={path}
        t={t}
        excerpt={excerpt}
        skills={skills}
        locked={frozen}
        busy={busy}
        change={change}
        wait={wait}
      />
      {creating ? (
        <>
          <small>
            {t(
              "Codex прочитает код, правила проекта и выбранный контекст. Используйте только доверенные проекты.",
              "Codex reads code, project rules and selected context. Use trusted projects only.",
            )}{" "}
            · {t("Резерв", "Reserve")} {plan.reserve}%
          </small>
          <button disabled={busy} onClick={() => expand(true)}>
            {t("Составить карту вручную", "Plan manually")}
          </button>
        </>
      ) : (
        <>
          <DirectorSettings
            t={t}
            team={team}
            keys={keys}
            change={(team) => change({ team })}
            locked={frozen}
            busy={busy}
            spent={data?.totals?.spent || 0}
            held={data?.totals?.held || 0}
          />
          {(!frozen || plan.lead) && (
            <article className="director">
              <label className="consent">
                <input
                  type="checkbox"
                  checked={!!plan.lead}
                  disabled={busy || frozen || !canLead}
                  onChange={(e) =>
                    change({ lead: e.target.checked || undefined })
                  }
                />
                {t(
                  "Техлид · один раз за карту",
                  "Tech lead · once per roadmap",
                )}
              </label>
              {!canLead && (
                <small>
                  {t(
                    "Выберите тесты проекта или добавьте итоговую проверку.",
                    "Select project tests or a final test suite.",
                  )}
                </small>
              )}
              {plan.lead && (
                <small>
                  {t(
                    "При ошибке тестов Codex изучит рабочую копию в режиме чтения. Авторы смогут исправить до двух файлов текущей миссии с повторной проверкой. Изменения правил требуют вашего решения. Расходуются квота Codex и бюджет выбранных API.",
                    "On test failure Codex inspects the worktree read-only. Authors may revise up to two files in this mission with new checks. Rule changes require your approval. Uses Codex quota and the selected API budget.",
                  )}
                </small>
              )}
              {leadReview && (
                <button onClick={() => inspect(leadReview.id)}>
                  {t("Открыть отчёт техлида", "Open lead report")} ·{" "}
                  {leadReview.index + 1}
                  <ArrowRight />
                </button>
              )}
            </article>
          )}
          {!frozen && (
            <small>
              {t(
                "От 1 до 12 миссий. Каждый шаг с новой строки. Миссии выполняются по порядку.",
                "1–12 missions. One step per line. Missions run in order.",
              )}
            </small>
          )}
          {plan.phases.map((p, i) => {
            const job = latest(i);
            return (
              <article
                key={i}
                className={complete(job) ? "passed" : job ? "pending" : ""}
              >
                <div className="row">
                  <strong>
                    {complete(job) ? <Check /> : String(i + 1).padStart(2, "0")}
                  </strong>
                  {frozen ? (
                    <>
                      <b>{p.title}</b>
                      <div className="grow" />
                      {job && (
                        <button onClick={() => inspect(job.id)}>
                          {job.verified}/{lines(p.steps)} ·{" "}
                          {t("Открыть", "Open")}
                          <ArrowRight />
                        </button>
                      )}
                    </>
                  ) : (
                    <>
                      <input
                        aria-label={t("Название миссии", "Mission title")}
                        placeholder={t("Название миссии", "Mission title")}
                        disabled={busy}
                        value={p.title}
                        onChange={(e) => update(i, { title: e.target.value })}
                      />
                      <button
                        disabled={busy || !i}
                        title={t("Выше", "Up")}
                        onClick={() => move(i, i - 1)}
                      >
                        <ArrowUp />
                      </button>
                      <button
                        disabled={busy || i === plan.phases.length - 1}
                        title={t("Ниже", "Down")}
                        onClick={() => move(i, i + 1)}
                      >
                        <ArrowDown />
                      </button>
                      <button
                        disabled={
                          busy ||
                          plan.phases.length <= 1 ||
                          plan.phases.some((q) => q.after?.includes(i + 1))
                        }
                        title={t("Удалить", "Remove")}
                        onClick={() =>
                          reorder(plan.phases.filter((_, k) => k !== i))
                        }
                      >
                        <Trash2 />
                      </button>
                    </>
                  )}
                </div>
                {frozen ? (
                  <details open={i === done}>
                    <summary>
                      {job?.stage || t("В очереди", "Queued")} ·{" "}
                      {lines(p.steps)}
                    </summary>
                    <ol>
                      {p.steps
                        .split("\n")
                        .filter((x) => x.trim())
                        .map((step, k) => (
                          <li key={k}>
                            {k < (job?.verified || 0) ? "✓ " : ""}
                            {step}
                          </li>
                        ))}
                    </ol>
                  </details>
                ) : (
                  <textarea
                    disabled={busy}
                    value={p.steps}
                    onChange={(e) => update(i, { steps: e.target.value })}
                    aria-label={t("Шаги миссии", "Mission steps")}
                    placeholder={t(
                      "Опишите проверяемые изменения по шагам",
                      "Describe each testable change",
                    )}
                  />
                )}
                {i > 0 &&
                  (frozen ? (
                    p.after?.length ? (
                      <small>
                        {t("После", "After")} · {p.after.join(", ")}
                      </small>
                    ) : null
                  ) : (
                    <details className="prereqs">
                      <summary>
                        {t("Зависимости", "Prerequisites")} ·{" "}
                        {p.after?.join(", ") || t("нет", "none")}
                      </summary>
                      {plan.phases.slice(0, i).map((prior, j) => (
                        <label key={j}>
                          <input
                            type="checkbox"
                            disabled={busy}
                            checked={p.after?.includes(j + 1) || false}
                            onChange={(e) =>
                              update(i, {
                                after: e.target.checked
                                  ? [...(p.after || []), j + 1].sort(
                                      (a, b) => a - b,
                                    )
                                  : p.after?.filter((x) => x !== j + 1),
                              })
                            }
                          />
                          {j + 1} · {prior.title}
                        </label>
                      ))}
                    </details>
                  ))}
                {(team || plan.design) &&
                  (frozen ? (
                    <small>
                      {p.files?.trim()?.split("\n").join(" · ") || "Codex"}
                    </small>
                  ) : (
                    <>
                      <label>
                        {!team
                          ? t(
                              "Файлы в плане · у Codex есть доступ ко всей копии",
                              "Planned files · Codex has full worktree access",
                            )
                          : t(
                              "Файлы для API и Ollama · до 8, по одному пути в строке",
                              "API and Ollama files · up to 8, one path per line",
                            )}
                        <textarea
                          disabled={busy}
                          value={p.files || ""}
                          placeholder="src/price.ts"
                          onChange={(e) => update(i, { files: e.target.value })}
                        />
                      </label>
                      {!!files.length && (
                        <select
                          aria-label={t("Добавить файл", "Add file")}
                          disabled={busy || lines(p.files || "") >= 8}
                          value=""
                          onChange={(e) => {
                            if (e.target.value)
                              update(i, {
                                files: [p.files?.trim(), e.target.value]
                                  .filter(Boolean)
                                  .join("\n"),
                              });
                          }}
                        >
                          <option value="">
                            {t(
                              "＋ Выбрать из проекта",
                              "＋ Choose project file",
                            )}
                          </option>
                          {files
                            .filter(
                              (name) => !p.files?.split("\n").includes(name),
                            )
                            .map((name) => (
                              <option key={name}>{name}</option>
                            ))}
                        </select>
                      )}
                    </>
                  ))}
                {job?.error && <p className="warning">{job.error}</p>}
              </article>
            );
          })}
          {!frozen && (
            <>
              {plan.phases.length < 12 && (
                <button
                  disabled={busy}
                  onClick={() => change({ phases: [...plan.phases, fresh()] })}
                >
                  <Plus />
                  {t("Добавить миссию", "Add mission")}
                </button>
              )}
              <div className="formgrid">
                <label>
                  {t("Проверка каждого шага", "Check after every step")}
                  <select
                    disabled={busy}
                    value={plan.check}
                    onChange={(e) => change({ check: e.target.value })}
                  >
                    <option value="node">node --test</option>
                    <option value="cargo">cargo test --offline</option>
                    <option value="python">python -m unittest discover</option>
                    <option value="npm">npm test</option>
                    <option value="git">
                      git diff --check · {t("только формат", "format only")}
                    </option>
                  </select>
                </label>
                <label>
                  {t("На всю карту, мин", "Total minutes")}
                  <input
                    type="number"
                    disabled={busy}
                    min={1}
                    max={480}
                    value={plan.minutes || ""}
                    onChange={(e) => change({ minutes: +e.target.value })}
                  />
                </label>
                <label>
                  {t("Резерв Codex, %", "Codex reserve, %")}
                  <input
                    type="number"
                    disabled={busy}
                    min={5}
                    max={95}
                    value={plan.reserve || ""}
                    onChange={(e) => change({ reserve: +e.target.value })}
                  />
                </label>
              </div>
              <label>
                {t(
                  "Итоговая проверка общего патча",
                  "Final check of the combined patch",
                )}
                <select
                  disabled={busy}
                  value={plan.control || ""}
                  onChange={(e) =>
                    change({ control: e.target.value || undefined })
                  }
                >
                  <option value="">
                    {t("Без второго набора тестов", "No second suite")}
                  </option>
                  {Object.entries({
                    node: "node --test",
                    python: "python -m unittest discover",
                    cargo: "cargo test --offline",
                    npm: "npm test",
                  })
                    .filter(([id]) => id !== plan.check)
                    .map(([id, label]) => (
                      <option key={id} value={id}>
                        {label}
                      </option>
                    ))}
                </select>
              </label>
              {plan.control && (
                <small>
                  {t(
                    "Выберите отдельные тесты проекта. Ошибка остановит выдачу патча даже при ручной приёмке. Убедитесь, что команды проверяют разные сценарии.",
                    "Choose separate project tests. Failure blocks the patch even after manual acceptance. Check that the commands cover different scenarios.",
                  )}
                </small>
              )}
              {copy && (
                <p className="warning">
                  {t(
                    "Сохранение заменит текущую карту. Миссии останутся в истории. Новая карта начнётся с чистого HEAD без старого патча.",
                    "Saving replaces this roadmap. Jobs stay in history. A new roadmap starts from a clean HEAD without the prior patch.",
                  )}
                </p>
              )}
              {!saved && (
                <div className="row">
                  <button
                    className="primary"
                    disabled={
                      busy ||
                      count > 60 ||
                      !plan.goal.trim() ||
                      plan.phases.some(
                        (p) => !p.title.trim() || !p.steps.trim(),
                      )
                    }
                    onClick={save}
                  >
                    <Save />
                    {copy
                      ? t("Заменить карту", "Replace roadmap")
                      : t("Сохранить карту", "Save roadmap")}
                  </button>
                  {road && (
                    <button
                      disabled={busy}
                      onClick={() => {
                        setCopy(false);
                        change(road.plan);
                      }}
                    >
                      {t("Отмена", "Cancel")}
                    </button>
                  )}
                </div>
              )}
            </>
          )}
          {saved && road && !finished && !batch?.retired && (
            <ProjectForecast
              key={road.id + jobs.length}
              project={path}
              t={t}
              target={{ scope: "road", id: road.id }}
              keys={access.keys}
              budget={access.budget}
            />
          )}
          {saved && team && !road?.base && !batch?.retired && (
            <>
              <button disabled={busy || missing} onClick={preview}>
                {t(
                  "Рассчитать назначения без запросов к моделям",
                  "Preview assignments locally",
                )}
              </button>
              {forecast && (
                <article className="director">
                  <b>
                    {new Set(forecast.assignments.map((x) => x.pick.model))
                      .size === 1
                      ? t("Один исполнитель", "Solo worker")
                      : t("Команда", "Team")}{" "}
                    ·{" "}
                    {Array.from(
                      new Set(forecast.assignments.map((x) => x.pick.model)),
                    ).join(" + ")}
                  </b>
                  <b>
                    {t("Прогноз API", "API forecast")} ~
                    {usd(forecast.expected ?? forecast.estimate)} ·{" "}
                    {t("резерв", "reserved")} {usd(forecast.estimate)} /{" "}
                    {usd(forecast.available)}
                  </b>
                  <small>
                    {t(
                      "Расчёт по текущему HEAD без исправлений. После каждого шага оркестратор заново оценит файлы и лимиты.",
                      "Estimate from HEAD without repairs. Files and limits are reassessed after each step.",
                    )}
                  </small>
                  <Choices items={forecast.assignments} t={t} preview />
                </article>
              )}
            </>
          )}
          {error && <p className="warning">{error}</p>}
          {finished && (
            <button
              className="primary"
              onClick={() => inspect(jobs[jobs.length - 1].id)}
            >
              {t("Открыть общий патч", "Inspect combined patch")}
              <ArrowRight />
            </button>
          )}
          {((saved && road) || quick) && !finished && !batch?.retired && (
            <>
              <small>
                {quick
                  ? t(
                      "Просмотрите черновик. При запуске он сохранится как карта проекта.",
                      "Review this draft. Running saves it as the project roadmap.",
                    )
                  : t(
                      "Сохранено локально. Переход к следующей миссии только после проверки. Итоговый патч применяется вручную.",
                      "Saved locally. Each mission waits for verification. Apply the final patch manually.",
                    )}
              </small>
              {plan.check === "git" && !plan.control && (
                <p className="warning">
                  {t(
                    "Git проверит формат патча. Поведение программы останется без автоматических тестов.",
                    "Git checks formatting only. No behavioral tests will run.",
                  )}
                </p>
              )}
              {plan.design && (
                <small>
                  {t(
                    "Codex получит весь итоговый патч для приёмки. Расходуется подписка.",
                    "Codex receives the entire final patch for assessment. Uses subscription quota.",
                  )}
                </small>
              )}
              {blocked && !retry && (
                <p className="warning">
                  {t(
                    "Техлид остановил работу. Проверьте отчёт перед перезапуском миссии или созданием новой карты.",
                    "Tech lead stopped. Review the report before restarting this mission or creating a new roadmap.",
                  )}
                </p>
              )}
              {pending &&
                !blocked &&
                !retry &&
                (source === latest(done)?.id ? (
                  <label className="consent">
                    <input
                      type="checkbox"
                      checked={confirm}
                      onChange={(e) => {
                        approve(e.target.checked);
                        consent(false);
                      }}
                    />
                    {t(
                      "Я проверил патч и отчёт. Принимаю этот результат вручную, включая неподтверждённые пункты.",
                      "I reviewed the patch and report and manually accept this result including unverified items.",
                    )}
                  </label>
                ) : (
                  <button onClick={() => inspect(latest(done)!.id)}>
                    {t(
                      "Проверить патч и отчёт о приёмке",
                      "Inspect patch and acceptance report",
                    )}
                    <ArrowRight />
                  </button>
                ))}
              {latest(done) &&
                ["paused", "stopped", "error", "interrupted"].includes(
                  latest(done)!.stage,
                ) && (
                  <label className="consent">
                    <input
                      type="checkbox"
                      checked={retry}
                      onChange={(e) => {
                        setRetry(e.target.checked);
                        approve(false);
                        consent(false);
                      }}
                    />
                    {t(
                      "Выполнить текущую миссию заново. Предыдущие миссии сохранятся, шаги этой миссии снова потратят квоту.",
                      "Restart the current mission. Earlier missions stay intact. These steps will use quota again.",
                    )}
                  </label>
                )}
              {team ? (
                <small>
                  {t(
                    "Ключи остаются в памяти окна. После перезапуска подключите модели и продолжите вручную. Лимит карты учитывает предыдущие запуски.",
                    "Keys stay in window memory. Reconnect and resume manually after restart. Earlier runs count against the cap.",
                  )}
                </small>
              ) : (
                <label className="consent">
                  <input
                    type="checkbox"
                    checked={arm}
                    onChange={(e) => {
                      setArm(e.target.checked);
                      consent(false);
                    }}
                  />
                  {t(
                    "Один раз продолжить при открытии AXIOM после прерывания, пока не истечёт общий срок.",
                    "Resume once when AXIOM reopens after interruption, within the original deadline.",
                  )}
                </label>
              )}
              <label className="consent">
                <input
                  type="checkbox"
                  checked={agree}
                  onChange={(e) => consent(e.target.checked)}
                />
                {team
                  ? t(
                      "Доверяю проекту. Разрешаю передавать контекст выбранным моделям, менять рабочие копии и выполнять проверку. Расходуются квоты и бюджет API.",
                      "I trust this project. Allow the chosen models to receive context, edit working copies and run checks. Uses quota and API budget.",
                    )
                  : t(
                      "Доверяю проекту. Разрешаю Codex менять отдельные копии и запускать выбранную проверку. Расходуется подписка.",
                      "I trust this project. Allow Codex to edit isolated copies and run the selected check. Uses subscription quota.",
                    )}
              </label>
              <button
                className="primary"
                disabled={
                  !agree ||
                  missing ||
                  busy ||
                  !!data?.totals?.held ||
                  !ready ||
                  (blocked && !retry) ||
                  (!!pending && !confirm && !retry)
                }
                onClick={async () => {
                  const target = quick ? await save() : road;
                  if (target)
                    submit("road:" + target.id, () =>
                      invoke("road_run", {
                        id: target.id,
                        auto: false,
                        arm,
                        ...access,
                        confirm: confirm && !retry ? pending : null,
                        restart: retry ? latest(done)?.id : null,
                      }),
                    );
                }}
              >
                <Play />
                {quick
                  ? t("Сохранить и запустить", "Save and run")
                  : retry
                    ? t("Повторить миссию", "Restart mission")
                    : road?.base
                      ? t("Продолжить", "Continue")
                      : t("Запустить карту", "Run roadmap")}{" "}
                · {plan.minutes} {t("мин", "min")} · API {usd(team?.cap || 0)}
              </button>
            </>
          )}
          {frozen && (!batch || batch.retired) && (
            <button
              onClick={() => {
                setCopy(true);
                change(plan);
              }}
            >
              {t("Создать новую карту по этой", "Use as template")}
            </button>
          )}
        </>
      )}
    </section>
  );
}
