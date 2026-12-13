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

type Phase = { title: string; steps: string };
type Plan = {
  goal: string;
  phases: Phase[];
  minutes: number;
  reserve: number;
  check: string;
};
type Road = {
  id: string;
  project: string;
  plan: Plan;
  base: string;
  deadline: number;
};
type Run = {
  id: string;
  index: number;
  stage: string;
  verified: number;
  error: string;
};
type Snapshot = { road: Road; jobs: Run[] };
const fresh = (): Phase => ({ title: "", steps: "" });
const lines = (s: string) => s.split("\n").filter((x) => x.trim()).length;
const complete = (job?: Run) =>
  !!job && ["ready", "reviewed", "applied", "reverted"].includes(job.stage);

export function Roadmap({ path, t, goal, reserve, submit, inspect }: Props) {
  const [data, setData] = useState<Snapshot | null>(),
    [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [plan, edit] = useState<Plan>({
      goal,
      minutes: 60,
      reserve,
      check: "node",
      phases: [fresh(), fresh()],
    }),
    [copy, setCopy] = useState(false),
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
        if (v) edit(v.road.plan);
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
    frozen = !!road?.base && !copy,
    saved = !copy && road && JSON.stringify(road.plan) === JSON.stringify(plan),
    count = plan.phases.reduce((n, p) => n + lines(p.steps), 0),
    latest = (i: number) => jobs.filter((j) => j.index === i).at(-1),
    done = plan.phases.filter((_, i) => complete(latest(i))).length,
    finished = done === plan.phases.length;
  function change(p: Partial<Plan>) {
    edit({ ...plan, ...p });
    consent(false);
    setRetry(false);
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
    change({ phases });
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
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <section className="road">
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
      {frozen ? (
        <>
          <b>{plan.goal}</b>
          <small>
            HEAD · {road?.base.slice(0, 8)} · {plan.check} ·{" "}
            {t("Резерв", "Reserve")} {plan.reserve}%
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
      {!frozen && (
        <small>
          {t(
            "От 2 до 12 миссий. Каждый шаг с новой строки. Порядок задаёт зависимости.",
            "2–12 missions. One step per line. Order determines dependencies.",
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
                      {job.verified}/{lines(p.steps)} · {t("Открыть", "Open")}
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
                    disabled={busy || plan.phases.length <= 2}
                    title={t("Удалить", "Remove")}
                    onClick={() =>
                      change({ phases: plan.phases.filter((_, k) => k !== i) })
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
                  {job?.stage || t("В очереди", "Queued")} · {lines(p.steps)}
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
                  plan.phases.some((p) => !p.title.trim() || !p.steps.trim())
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
      {saved && !finished && road && (
        <>
          <small>
            {t(
              "Сохранено локально. Переход к следующей миссии только после проверки. Итоговый патч применяется вручную.",
              "Saved locally. Each mission waits for verification. Apply the final patch manually.",
            )}
          </small>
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
                    consent(false);
                  }}
                />
                {t(
                  "Выполнить текущую миссию заново. Предыдущие миссии сохранятся, шаги этой миссии снова потратят квоту.",
                  "Restart the current mission. Earlier missions stay intact. These steps will use quota again.",
                )}
              </label>
            )}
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
          <label className="consent">
            <input
              type="checkbox"
              checked={agree}
              onChange={(e) => consent(e.target.checked)}
            />
            {t(
              "Доверяю проекту. Разрешаю Codex менять отдельные копии и запускать выбранную проверку. Расходуется подписка.",
              "I trust this project. Allow Codex to edit isolated copies and run the selected check. Uses subscription quota.",
            )}
          </label>
          <button
            className="primary"
            disabled={!agree}
            onClick={() =>
              submit("road:" + road.id, () =>
                invoke("road_run", {
                  id: road.id,
                  auto: false,
                  arm,
                  restart: retry ? latest(done)?.id : null,
                }),
              )
            }
          >
            <Play />
            {retry
              ? t("Повторить миссию", "Restart mission")
              : frozen
                ? t("Продолжить", "Continue")
                : t("Запустить карту", "Run roadmap")}{" "}
            · {plan.minutes} {t("мин", "min")} · API $0
          </button>
        </>
      )}
      {frozen && (
        <button
          onClick={() => {
            setCopy(true);
            change(plan);
          }}
        >
          {t("Создать новую карту по этой", "Use as template")}
        </button>
      )}
    </section>
  );
}
