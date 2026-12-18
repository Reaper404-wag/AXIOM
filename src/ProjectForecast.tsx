import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChartNoAxesCombined, RefreshCw } from "lucide-react";
import { usd } from "./Director";
import type { Keys } from "./Tools";
import type { T } from "./Studio";

type Step = {
  batch: number;
  phase: number;
  step: number;
  model: string;
  kind: string;
  api: number;
  expected?: number;
};
type Report = {
  at: number;
  total: number;
  covered: number;
  stress: number;
  reserve: number;
  codex: number;
  verified: number;
  api: number;
  available: number;
  expected?: number;
  cold: number;
  rounds: number;
  unavailable: number;
  blocked?: Step;
  profiles: {
    name: string;
    plan: string;
    left: number;
    held: number;
    cost: number;
    after: number;
    calls: number;
    reset?: number;
    demand: number;
  }[];
  rows: {
    work: Step;
    name?: string;
    cost?: number;
    left?: number;
    samples?: number;
  }[];
  stages: { batch: number; titles: string[]; count: number; api: number }[];
};
type Props = {
  project: string;
  t: T;
  target:
    | { scope: "auto"; plan: object }
    | { scope: "road"; id: string }
    | { scope: "cycle"; revision: number };
  keys: Keys;
  budget: number;
};

export function ProjectForecast({ project, t, target, keys, budget }: Props) {
  const [report, set] = useState<Report>(),
    [error, fail] = useState(""),
    [busy, wait] = useState(false);
  const serial = useRef(0);
  async function refresh() {
    const ticket = ++serial.current;
    set(undefined);
    wait(true);
    fail("");
    try {
      if (!Number.isSafeInteger(budget) || budget < 0)
        throw new Error(t("Проверьте лимит API", "Check API cap"));
      const data = await invoke<Report>("project_forecast", {
        project,
        target,
        keys,
        budget,
      });
      if (ticket === serial.current) set(data);
    } catch (e) {
      if (ticket === serial.current) fail(String(e));
    } finally {
      if (ticket === serial.current) wait(false);
    }
  }
  const signature = JSON.stringify([project, target, budget, keys]);
  useEffect(() => {
    set(undefined);
    fail("");
    wait(false);
    if (target.scope === "auto") void refresh();
    return () => {
      serial.current++;
    };
  }, [signature]);
  return (
    <section className="quota-plan">
      <div className="qp-head">
        <ChartNoAxesCombined size={17} />
        <b>
          {target.scope === "cycle"
            ? t("Прогноз всего проекта", "Project forecast")
            : t("Прогноз расхода", "Usage forecast")}
        </b>
        {report && <small>{new Date(report.at).toLocaleTimeString()}</small>}
        <button type="button" disabled={busy} onClick={refresh}>
          <RefreshCw size={14} className={busy ? "rotor" : ""} />
          {busy
            ? t("Считаю…", "Estimating…")
            : report
              ? t("Обновить", "Refresh")
              : t("Рассчитать", "Calculate")}
        </button>
      </div>
      {error && <div className="warning">{error}</div>}
      {!report && !error && (
        <small>
          {t(
            "Сверка квот через CLI. Без вызовов моделей.",
            "Checks CLI quotas without calling a model.",
          )}
        </small>
      )}
      {report && <ForecastResult t={t} r={report} />}
    </section>
  );
}

export function ForecastResult({ t, r }: { t: T; r: Report }) {
  const [page, show] = useState(0);
  if (!r.total)
    return (
      <small>
        {t(
          "Все запланированные шаги проверены.",
          "All scheduled steps have been verified.",
        )}
      </small>
    );
  const blocked = r.blocked;
  const title = (s: Step) =>
    r.stages.find((b) => b.batch === s.batch)?.titles[s.phase - 1] || "";
  const stage = r.stages[page] || r.stages[0];
  const roles: Record<string, string> = {
    read: t("Приёмка", "Acceptance"),
    tests: t("Тесты", "Tests"),
    docs: t("Документация", "Docs"),
    edit: t("Код", "Code"),
  };
  const selected = r.rows
    .map((v, i) => ({ ...v, i }))
    .filter((v) => v.work.batch === stage.batch);
  return (
    <>
      <div className="qp-metrics">
        <div>
          <small>{t("Доступно сейчас", "Within limits")}</small>
          <b className={blocked ? "qp-risk" : ""}>
            {r.covered} / {r.total}
          </b>
        </div>
        <div>
          <small>{t("При высоком расходе", "High usage")}</small>
          <b>
            {r.stress} / {r.total}
          </b>
        </div>
        <div>
          <small>
            {t("API · резерв / доступно", "API · reserved / available")}
          </small>
          <b className={r.api > r.available ? "qp-risk" : ""}>
            {usd(r.api)} / {usd(r.available)}
          </b>
          {!!r.api && (
            <small>
              {t("Прогноз", "Forecast")} ~{usd(r.expected ?? r.api)}
            </small>
          )}
        </div>
      </div>
      {r.verified > 0 && (
        <small>
          {t(
            "Уже проверено и исключено из расчёта ",
            "Already verified and excluded ",
          )}
          {r.verified}
        </small>
      )}
      {blocked && (
        <div className="qp-alert">
          <b>
            {blocked.model === "Codex"
              ? t(
                  "Не хватает доступной квоты Codex",
                  "Insufficient available Codex quota",
                )
              : t("Не хватает бюджета API", "Insufficient API budget")}
          </b>
          <div>
            {t("Этап ", "Batch ")}
            {blocked.batch} · {title(blocked)} ·{" "}
            {blocked.step ? t("шаг ", "step ") + blocked.step : roles.read}
          </div>
          {blocked.model === "Codex" && !r.profiles.length && (
            <small>
              {t(
                "Проверьте вход и разрешения в Настройки → Подписки.",
                "Check login and access in Settings → Subscriptions.",
              )}
            </small>
          )}
        </div>
      )}
      {r.profiles.length > 0 && (
        <>
          <small>
            {t(
              "Остаток сейчас → после доступных шагов. Резерв",
              "Now → after covered steps. Reserve",
            )}{" "}
            {r.reserve}%
          </small>
          {r.profiles.map((p) => (
            <div className="qp-account" key={p.name}>
              <div className="qp-head">
                <b>{p.name}</b>
                <small>
                  {p.plan || "Codex"} · {t("вызовов ", "calls ")}
                  {p.calls}
                </small>
                <code>
                  {p.left}% → {Math.max(0, p.after)}%
                </code>
              </div>
              <div className="qp-bar" aria-hidden="true">
                <i style={{ width: Math.max(0, p.after) + "%" }} />
                <em style={{ width: p.cost + "%" }} />
                <span style={{ left: r.reserve + "%" }} />
              </div>
              <small>
                {t("Расход", "Usage")} ~{p.cost} {t("п.п.", "pp")}
                {p.held > 0 && " · " + t("занято ", "held ") + p.held}
                {p.reset
                  ? " · " +
                    t("Сброс окна ", "Window resets ") +
                    new Date(p.reset * 1000).toLocaleString()
                  : ""}
              </small>
            </div>
          ))}
        </>
      )}
      {!!r.unavailable && (
        <small className="qp-risk">
          {t(
            "Исключено профилей без подтверждённых данных или с повторным входом ",
            "Unavailable or duplicate profiles ",
          )}
          {r.unavailable}
        </small>
      )}
      {!!r.cold && (
        <small>
          {t(
            "Стартовая оценка применяется там, где ещё нет трёх замеров.",
            "Some calls have fewer than three samples and use initial estimates.",
          )}
        </small>
      )}
      {r.rounds > 0 && r.rows.length === r.total && (
        <small>
          {t(
            "Полных обновлений всех квот для остатка очереди ≈ ",
            "Estimated full simultaneous refills for the entire queue ",
          )}
          {r.rounds}.{" "}
          {r.profiles
            .filter((p) => p.demand > 0)
            .map((p) => p.name + " ~" + p.demand + t(" п.п.", " pp"))
            .join(" · ")}
        </small>
      )}
      <details className="qp-detail">
        <summary>
          {t("Распределение по шагам", "Step assignments")} · {r.codex} Codex
        </summary>
        {r.stages.length > 1 && (
          <select
            aria-label={t("Этап", "Batch")}
            value={page}
            onChange={(e) => show(+e.target.value)}
          >
            {r.stages.map((s, i) => (
              <option key={s.batch} value={i}>
                {t("Этап ", "Batch ")}
                {s.batch} · {s.titles[0].slice(0, 55)} · {s.count} ·{" "}
                {usd(s.api)}
              </option>
            ))}
          </select>
        )}
        {selected.map(({ work: w, i, cost, name, samples }) => (
          <div className={"qp-step" + (i >= r.covered ? " later" : "")} key={i}>
            <span>
              {w.phase}.{w.step || "✓"}
            </span>
            <div>
              {title(w)}
              <small>
                {roles[w.kind]}
                {i >= r.covered
                  ? " · " + t("вне лимита", "outside limits")
                  : ""}
              </small>
            </div>
            <div>
              {name || w.model}
              <small>
                {cost
                  ? "~" +
                    cost +
                    t(" п.п.", " pp") +
                    (samples != null && samples < 3 ? " *" : "")
                  : usd(w.expected ?? w.api)}
              </small>
            </div>
          </div>
        ))}
        {selected.length < stage.count && (
          <small>
            {t(
              "Для части шагов нет доступных профилей даже при полной квоте.",
              "Some steps have no eligible profiles even at full quota.",
            )}
          </small>
        )}
        <small>
          {t(
            "Звёздочкой отмечены стартовые оценки. Высокий расход рассчитан по защитному запасу каждого вызова. Перед запуском AXIOM пересчитывает назначения. Повторы, техлид и дополнительные ревью не включены.",
            "An asterisk marks initial estimates. High usage assumes each call uses its safety margin. Picks are rechecked at execution. Retries, tech lead and extra reviews are excluded.",
          )}
        </small>
      </details>
    </>
  );
}
