import { ProjectForecast } from "./ProjectForecast";
import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowRight,
  Plus,
  RefreshCw,
  Save,
  Square,
  Trash2,
  Workflow,
} from "lucide-react";
import { DirectorSettings, type Team, usd } from "./Director";
import type { Props } from "./Tools";

type Meta = { kind: string; priority: number; criterion: string };
type Phase = {
  title: string;
  steps: string;
  files: string;
  after: number[];
  meta: Meta;
};
type Item = { id: number; phase: Phase };
type Spec = {
  goal: string;
  size: number;
  items: Item[];
  minutes: number;
  reserve: number;
  lead: boolean;
  audit: boolean;
  team: Team | null;
  check: string;
  control: string;
};
type Delivery = {
  job: string;
  commit: string;
  tasks: [number, string][];
  at: number;
  manual: boolean;
  cost: number;
};
type Marker = { file: string; tag: string; line: number; commit: string };
type Snapshot = {
  project: {
    spec: Spec | null;
    revision: number;
    delivered: Delivery[];
    markers: Marker[];
  };
  next: { id: number; effective: number; unlocks: number }[];
  reconciled: boolean;
  status: string;
  road: string;
  ordinary: boolean;
  last?: string;
  spent: number;
  held: number;
};
const suites: Record<string, string> = {
  node: "node --test",
  python: "python -m unittest discover",
  cargo: "cargo test --offline",
  npm: "npm test",
};

export function ProjectCycle({
  path,
  goal,
  t,
  reserve,
  budget,
  keys,
  excerpt,
  skills,
  inspect,
  showRoad,
  changed,
  visible,
}: Props & { visible: boolean; showRoad: () => void; changed: () => void }) {
  const [snapshot, receive] = useState<Snapshot>(),
    [spec, set] = useState<Spec>({
      goal,
      items: [],
      size: 4,
      minutes: 60,
      reserve,
      lead: false,
      audit: false,
      team: null,
      check: "node",
      control: "",
    }),
    [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [running, run] = useState(""),
    [confirm, ask] = useState(false),
    [marker, link] = useState<number>(),
    [expanded, expand] = useState<number>(),
    [note, say] = useState("");
  const request = useRef("");
  const draft = JSON.stringify(spec) !== JSON.stringify(snapshot?.project.spec);
  const active = !!snapshot?.status;
  const locked = busy || active;
  const history = snapshot?.project.delivered || [];
  const done = history.reduce((sum, d) => sum + d.tasks.length, 0);
  const nextId =
    1 +
    Math.max(
      0,
      ...history.flatMap((d) => d.tasks.map(([id]) => id)),
      ...spec.items.map((i) => i.id),
    );
  const kinds: Record<string, string> = {
    feature: t("Функция", "Feature"),
    debt: t("Техдолг", "Debt"),
    regression: t("Регрессия", "Regression"),
  };
  const priorities = [
    t("Критичный", "Critical"),
    t("Обычный", "Normal"),
    t("Позже", "Later"),
  ];
  function change(p: Partial<Spec>) {
    set({ ...spec, ...p });
    fail("");
    ask(false);
    say("");
  }
  function modify(id: number, p: Partial<Phase>) {
    change({
      items: spec.items.map((i) =>
        i.id === id ? { id, phase: { ...i.phase, ...p } } : i,
      ),
    });
  }
  function add(m?: Marker, index?: number) {
    const title = m
      ? t("Проверить", "Inspect") + " " + m.tag + " · " + m.file + ":" + m.line
      : "";
    const phase = {
      title,
      steps: "",
      files: m?.file || "",
      after: [],
      meta: { priority: 2, kind: m ? "debt" : "feature", criterion: "" },
    };
    if (m) link(index);
    change({ items: [...spec.items, { id: nextId, phase }] });
    expand(nextId);
  }
  function accept(data: Snapshot) {
    receive(data);
    if (data.project.spec) set(data.project.spec);
    link(undefined);
    ask(false);
    expand(undefined);
  }
  async function action(op: string) {
    if (busy) return;
    wait(true);
    fail("");
    say("");
    try {
      const data = await invoke<Snapshot>("project_cycle", {
        project: path,
        op,
        revision: snapshot?.project.revision || 0,
        previous: snapshot?.road || "",
        spec: op === "save" ? spec : null,
        marker: marker ?? null,
      });
      accept(data);
      if (
        op === "prepare" ||
        op === "abandon" ||
        data.reconciled ||
        active !== !!data.status
      )
        changed();
      if (op === "prepare") showRoad();
      if (op === "save")
        say(
          t(
            "Очередь сохранена. План пересчитан.",
            "Backlog saved and schedule updated.",
          ),
        );
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    if (!path) return;
    let live = true;
    invoke<Snapshot>("project_cycle", {
      project: path,
      op: "load",
      revision: 0,
      previous: "",
      spec: null,
      marker: null,
    })
      .then((data) => {
        if (live) {
          accept(data);
          if (data.reconciled) changed();
        }
      })
      .catch((e) => {
        if (live) fail(String(e));
      });
    return () => {
      live = false;
      const id = request.current;
      request.current = "";
      if (id) void invoke("stop", { id }).catch(() => {});
    };
  }, [path]);
  useEffect(() => {
    // Returning from the roadmap should reflect new jobs without discarding edits.
    if (visible && snapshot && !busy && !draft) void action("load");
  }, [visible]);
  async function design() {
    if (request.current || locked) return;
    const id = crypto.randomUUID();
    request.current = id;
    run(id);
    wait(true);
    fail("");
    say("");
    try {
      const answer = await invoke<{
        plan: { phases: Phase[]; check: string };
        cached: boolean;
      }>("architect_plan", {
        request: {
          id,
          cycle: true,
          project: path,
          goal: spec.goal,
          reserve: spec.reserve,
          skills,
          excerpt,
        },
      });
      if (request.current !== id) return;
      const items = answer.plan.phases.map((p, i) => ({
        id: nextId + i,
        phase: { ...p, after: p.after.map((n) => nextId + n - 1) },
      }));
      const check =
        answer.plan.check === "git" ? spec.check : answer.plan.check;
      change({
        items,
        check,
        control: spec.control === check ? "" : spec.control,
        audit: true,
      });
      say(
        (answer.cached ? t("План из кэша. ", "Cached draft. ") : "") +
          t(
            "Проверьте задачи, критерии и набор тестов. Приёмка Codex включена в черновике.",
            "Review the tasks, outcomes and test suite. Codex acceptance is enabled in the draft.",
          ),
      );
    } catch (e) {
      if (request.current === id) fail(String(e));
    } finally {
      if (request.current === id) {
        request.current = "";
        run("");
        wait(false);
      }
    }
  }
  if (!path)
    return (
      <p>{t("Сначала откройте Git-проект.", "Open a Git project first.")}</p>
    );
  if (!snapshot)
    return (
      <section className="road">
        <small>{error || t("Загрузка…", "Loading…")}</small>
        {error && (
          <button disabled={busy} onClick={() => action("load")}>
            {t("Повторить", "Retry")}
          </button>
        )}
      </section>
    );
  const status: Record<string, string> = {
    planned: t(
      "Карта этапа готова. Проверьте назначения и подтвердите запуск.",
      "Review assignments and confirm this batch in the roadmap.",
    ),
    pending: t(
      "Этап не завершён. Откройте карту, чтобы проверить остановку и продолжить.",
      "Batch unfinished. Inspect the roadmap to resume.",
    ),
    review: t(
      "Проверки пройдены. Просмотрите общий патч и примените его.",
      "Checks passed. Review and apply the combined patch.",
    ),
    commit: t(
      "Сохраните применённый патч отдельным коммитом без посторонних изменений. Затем обновите цикл.",
      "Commit the applied patch separately, without unrelated changes. Then refresh the cycle.",
    ),
    mismatch: t(
      "Коммит не совпадает с проверенным патчем. Задачи остаются открытыми.",
      "Commit differs from the tested patch. Tasks remain open.",
    ),
    reverted: t(
      "Патч отменён. Верните задачи в очередь.",
      "Patch reverted. Return the tasks to the backlog.",
    ),
  };
  const complete = !draft && !spec.items.length && !!done;
  return (
    <section className="road cycle">
      <div className="row">
        <b>
          {t("Завершено", "Delivered")} · {done}/{done + spec.items.length}
        </b>
        <div className="grow" />
        <small>
          {t("Техдолг", "Debt")} ·{" "}
          {spec.items.filter((i) => i.phase.meta.kind === "debt").length}
        </small>
        <button
          disabled={busy || (draft && !!snapshot.project.spec && !error)}
          onClick={() => action("load")}
          title={t("Сверить с Git", "Check Git history")}
        >
          <RefreshCw />
          {t("Обновить", "Refresh")}
        </button>
      </div>
      <progress max={Math.max(1, done + spec.items.length)} value={done} />
      <small>
        API · {usd(snapshot.spent)}
        {spec.team ? " / " + usd(spec.team.cap) : ""}
        {snapshot.held > 0 &&
          " · " + t("резерв", "held") + " " + usd(snapshot.held)}{" "}
        · {t("все этапы проекта", "all project batches")}
      </small>
      {!draft && visible && spec.items.length > 0 && (
        <ProjectForecast
          key={snapshot.road + snapshot.status + snapshot.last}
          project={path}
          t={t}
          target={{ scope: "cycle", revision: snapshot.project.revision }}
          keys={keys}
          budget={Math.floor(+budget * 1e6)}
        />
      )}
      {complete && (
        <b className="cycle-done">
          {t(
            "Все задачи вошли в Git. Можно начать следующий этап.",
            "All tasks are in Git. You can plan the next batch.",
          )}
        </b>
      )}
      {active && (
        <article className="director pending">
          <b>{status[snapshot.status]}</b>
          <div className="row">
            <button className="primary" onClick={showRoad}>
              {t("Карта этапа", "Open roadmap")}
              <ArrowRight />
            </button>
            {snapshot.last && (
              <button onClick={() => inspect(snapshot.last!)}>
                {t("Открыть результат", "Inspect result")}
              </button>
            )}
          </div>
          <details>
            <summary>
              {t("Вернуть задачи в очередь", "Return tasks to backlog")}
            </summary>
            <p>
              {t(
                "Текущая карта закроется. Её патч больше нельзя будет применить через AXIOM. Файлы проекта и расходы останутся без изменений.",
                "Closes the current roadmap and disables applying its patch. Project files and accrued charges stay unchanged.",
              )}
            </p>
            <button
              disabled={busy || !!snapshot.held}
              onClick={() => action("abandon")}
            >
              {t("Закрыть этап без зачёта", "Close without delivery")}
            </button>
          </details>
        </article>
      )}
      <label>
        {t("Техническое задание", "Project brief")}
        <textarea
          disabled={locked}
          value={spec.goal}
          onChange={(e) => change({ goal: e.target.value })}
          placeholder={t(
            "Что должен уметь продукт? Для кого и как проверить результат?",
            "What should the product do, for whom, and how will you verify it?",
          )}
        />
      </label>
      {!active && !spec.items.length && (
        <>
          {running ? (
            <button onClick={() => void invoke("stop", { id: running })}>
              <Square />
              {t("Остановить планирование", "Stop planning")}
            </button>
          ) : (
            <button
              className="primary"
              disabled={busy || !spec.goal.trim()}
              onClick={design}
            >
              <Workflow />
              {t("Разложить на задачи с Codex", "Plan with Codex")}
            </button>
          )}
          <small>
            {t(
              "Codex прочитает проект, правила и выбранный контекст. Используется квота подписки. Можно заполнить очередь вручную.",
              "Codex reads the project, rules and selected context using subscription quota. You can also add tasks manually.",
            )}
          </small>
        </>
      )}
      {note && <small>{note}</small>}
      {!draft && !!snapshot.next.length && (
        <article className="director pending">
          <b>
            {active
              ? t("В работе", "Current batch")
              : t("Следующий этап", "Next batch")}{" "}
            · {snapshot.next.length}
          </b>
          {snapshot.next.map((s, i) => {
            const task = spec.items.find((item) => item.id === s.id)!;
            return (
              <div key={s.id}>
                <strong>
                  {i + 1} · #{s.id}
                </strong>{" "}
                {task.phase.title}
                <small>
                  {" "}
                  · P{s.effective}
                  {s.effective < task.phase.meta.priority &&
                    t(" ↑ по зависимости", " ↑ prerequisite")}
                  {s.unlocks > 0 &&
                    " · " + t("открывает", "unlocks") + " " + s.unlocks}
                </small>
              </div>
            );
          })}
          {!active && (
            <>
              {snapshot.ordinary && (
                <label className="consent">
                  <input
                    type="checkbox"
                    checked={confirm}
                    onChange={(e) => ask(e.target.checked)}
                  />
                  {t(
                    "Заменить текущую карту этапом из очереди. Миссии сохранятся в истории.",
                    "Replace the current roadmap with this batch. Mission history is retained.",
                  )}
                </label>
              )}
              <button
                className="primary"
                disabled={
                  busy || !!snapshot.held || (snapshot.ordinary && !confirm)
                }
                onClick={() => action("prepare")}
              >
                {t("Подготовить карту этапа", "Prepare roadmap")}
                <ArrowRight />
              </button>
              <small>
                {t(
                  "Без обращения к моделям. После запуска миссии выполнятся по очереди до первого сбоя или общего патча.",
                  "No model calls. Once launched, missions run in order until a stop or a combined patch.",
                )}
              </small>
            </>
          )}
        </article>
      )}
      {!!snapshot.project.markers.length && (
        <details>
          <summary>
            {t("Метки техдолга из патчей", "Debt markers from patches")} ·{" "}
            {snapshot.project.markers.length}
          </summary>
          {snapshot.project.markers.map((m, i) => (
            <div className="row" key={i}>
              <code>
                {m.tag} · {m.file}:{m.line} · {m.commit.slice(0, 7)}
              </code>
              <div className="grow" />
              <button
                disabled={
                  locked || marker !== undefined || spec.items.length >= 100
                }
                onClick={() => add(m, i)}
              >
                {t("В черновик", "Draft task")}
              </button>
            </div>
          ))}
        </details>
      )}
      <b>
        {t("Очередь", "Backlog")} · {spec.items.length}/100
      </b>
      {spec.items.map(({ id, phase: p }) => (
        <details
          key={id}
          className="cycle-item"
          open={expanded === id}
          onToggle={(e) => {
            if (e.currentTarget.open) expand(id);
            else expand((x) => (x === id ? undefined : x));
          }}
        >
          <summary>
            <strong>
              #{id} · P{p.meta.priority}
            </strong>{" "}
            · {kinds[p.meta.kind]} · {p.title || t("Новая задача", "New task")}
          </summary>
          <fieldset disabled={locked}>
            <input
              placeholder={t("Название", "Title")}
              value={p.title}
              onChange={(e) => modify(id, { title: e.target.value })}
            />
            <div className="formgrid">
              <label>
                {t("Тип", "Type")}
                <select
                  value={p.meta.kind}
                  onChange={(e) =>
                    modify(id, { meta: { ...p.meta, kind: e.target.value } })
                  }
                >
                  {Object.entries(kinds).map(([v, label]) => (
                    <option key={v} value={v}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
              <label>
                {t("Приоритет", "Priority")}
                <select
                  value={p.meta.priority}
                  onChange={(e) =>
                    modify(id, {
                      meta: { ...p.meta, priority: +e.target.value },
                    })
                  }
                >
                  {priorities.map((text, i) => (
                    <option key={i} value={i + 1}>
                      P{i + 1} · {text}
                    </option>
                  ))}
                </select>
              </label>
            </div>
            <label>
              {t("Критерий готовности", "Acceptance criterion")}
              <input
                value={p.meta.criterion}
                onChange={(e) =>
                  modify(id, { meta: { ...p.meta, criterion: e.target.value } })
                }
              />
            </label>
            <label>
              {t("Шаги, по одному в строке", "Steps, one per line")}
              <textarea
                value={p.steps}
                onChange={(e) => modify(id, { steps: e.target.value })}
              />
            </label>
            <label>
              {t("Файлы, по одному пути в строке", "Files, one path per line")}
              <textarea
                value={p.files}
                onChange={(e) => modify(id, { files: e.target.value })}
              />
            </label>
            {spec.items.length > 1 && (
              <details>
                <summary>
                  {t("Зависит от", "Depends on")} ·{" "}
                  {p.after.map((i) => "#" + i).join(", ") || "—"}
                </summary>
                {expanded === id &&
                  spec.items
                    .filter((other) => other.id !== id)
                    .map((o) => (
                      <label key={o.id} className="consent">
                        <input
                          type="checkbox"
                          checked={p.after.includes(o.id)}
                          onChange={(e) =>
                            modify(id, {
                              after: e.target.checked
                                ? [...p.after, o.id]
                                : p.after.filter((k) => k !== o.id),
                            })
                          }
                        />
                        #{o.id} {o.phase.title}
                      </label>
                    ))}
              </details>
            )}
            {!active && (
              <button
                disabled={
                  marker !== undefined ||
                  spec.items.some((i) => i.phase.after.includes(id))
                }
                onClick={() =>
                  change({ items: spec.items.filter((i) => i.id !== id) })
                }
              >
                <Trash2 />
                {t("Удалить задачу", "Remove task")}
              </button>
            )}
          </fieldset>
        </details>
      ))}
      {!active && (
        <>
          <button
            disabled={busy || spec.items.length >= 100}
            onClick={() => add()}
          >
            <Plus />
            {t("Добавить задачу", "Add task")}
          </button>
          <div className="formgrid">
            <label>
              {t("Задач за этап", "Tasks per batch")}
              <input
                type="number"
                disabled={busy}
                min="1"
                max="12"
                value={spec.size || ""}
                onChange={(e) => change({ size: +e.target.value })}
              />
            </label>
            <label>
              {t("Минут на этап", "Minutes per batch")}
              <input
                type="number"
                disabled={busy}
                min="1"
                max="480"
                value={spec.minutes || ""}
                onChange={(e) => change({ minutes: +e.target.value })}
              />
            </label>
            <label>
              {t("Резерв Codex, %", "Codex reserve, %")}
              <input
                type="number"
                disabled={busy}
                min="5"
                max="95"
                value={spec.reserve || ""}
                onChange={(e) => change({ reserve: +e.target.value })}
              />
            </label>
          </div>
          <label>
            {t("Тесты после каждого шага", "Suite after each step")}
            <select
              disabled={busy}
              value={spec.check}
              onChange={(e) =>
                change({
                  check: e.target.value,
                  control: e.target.value === spec.control ? "" : spec.control,
                })
              }
            >
              {Object.entries(suites).map(([k, v]) => (
                <option key={k} value={k}>
                  {v}
                </option>
              ))}
            </select>
          </label>
          <label>
            {t(
              "Дополнительные тесты после каждой миссии",
              "Second suite after every mission",
            )}
            <select
              disabled={busy}
              value={spec.control}
              onChange={(e) => change({ control: e.target.value })}
            >
              <option value="">{t("Отключены", "Off")}</option>
              {Object.entries(suites)
                .filter(([k]) => k !== spec.check)
                .map(([k, v]) => (
                  <option key={k} value={k}>
                    {v}
                  </option>
                ))}
            </select>
          </label>
          <label className="consent">
            <input
              disabled={busy}
              type="checkbox"
              checked={spec.audit}
              onChange={(e) => change({ audit: e.target.checked })}
            />
            {t(
              "Передать общий патч Codex для приёмки по критериям этапа",
              "Send the combined patch to Codex for assessment against batch criteria",
            )}
          </label>
          <label className="consent">
            <input
              disabled={busy}
              type="checkbox"
              checked={spec.lead}
              onChange={(e) => change({ lead: e.target.checked })}
            />
            {t(
              "Техлид Codex · один раз за этап",
              "Codex tech lead · once per batch",
            )}
          </label>
          <DirectorSettings
            cycle
            t={t}
            team={spec.team}
            keys={keys}
            busy={busy}
            locked={false}
            spent={snapshot.spent}
            held={snapshot.held}
            change={(team) => change({ team })}
          />
          {draft && (
            <div className="row">
              <button
                className="primary"
                disabled={busy || !spec.goal.trim()}
                onClick={() => action("save")}
              >
                <Save />
                {t("Сохранить и рассчитать этап", "Save and schedule")}
              </button>
              {snapshot.project.spec && (
                <button
                  disabled={busy}
                  onClick={() => {
                    accept(snapshot);
                    fail("");
                    say("");
                  }}
                >
                  {t("Отменить правки", "Discard edits")}
                </button>
              )}
            </div>
          )}
        </>
      )}
      {error && (
        <p role="alert" className="warning">
          {error}
        </p>
      )}
      {!!history.length && (
        <details>
          <summary>
            {t("История поставки", "Delivery history")} · {history.length}
          </summary>
          {[...history].reverse().map((d) => (
            <article key={d.job}>
              <b>{d.commit.slice(0, 8)}</b> ·{" "}
              {new Date(d.at).toLocaleDateString()} · {usd(d.cost)}{" "}
              {d.manual && t("· ручная приёмка", "· manual acceptance")}
              {d.tasks.map(([id, title]) => (
                <div key={id}>
                  #{id} {title}
                </div>
              ))}
              <button onClick={() => inspect(d.job)}>
                {t("Результат", "Inspect")}
              </button>
            </article>
          ))}
        </details>
      )}
    </section>
  );
}
