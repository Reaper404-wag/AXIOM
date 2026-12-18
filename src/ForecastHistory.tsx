import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { usd } from "./Director";
import type { T } from "./Studio";

type Report = {
  workers: {
    model: string;
    kind: string;
    suite: string;
    repair: boolean;
    count: number;
    passed: number;
    predicted: number;
    next: number;
    points: number;
    receipts: number;
    expected: number;
    actual: number;
    mae: number | null;
    solo: number[];
    team: number[];
  }[];
  quota: {
    recent: {
      role: string;
      profile: string;
      expected: number;
      actual: number | null;
      status: string;
      safe: boolean | null;
    }[];
    measured: number;
    absolute: number;
    known: number;
    safe: number;
    excluded: Record<string, number>;
    runs: number;
    complete: number;
    protected: number;
  };
};

export function ForecastHistory({
  path,
  t,
  tick = 0,
}: {
  path: string;
  t: T;
  tick?: number;
}) {
  const [open, expand] = useState(false),
    [report, set] = useState<Report | null>(),
    [failed, fail] = useState(false);
  useEffect(() => {
    if (!open) return;
    let valid = true;
    set(undefined);
    fail(false);
    invoke<Report | null>("forecast_history", { path })
      .then((r) => {
        if (valid) set(r);
      })
      .catch(() => {
        if (valid) fail(true);
      });
    return () => {
      valid = false;
    };
  }, [open, path, tick]);
  return (
    <details className="fh" onToggle={(e) => expand(e.currentTarget.open)}>
      <summary>{t("Точность прогнозов", "Forecast accuracy")}</summary>
      {open &&
        (failed ? (
          <small role="alert">
            {t(
              "Не удалось прочитать историю. Откройте сводку ещё раз.",
              "Could not load history. Reopen to retry.",
            )}
          </small>
        ) : report === undefined ? (
          <small>…</small>
        ) : report === null ? (
          <small>
            {t("Опыт проекта отключён.", "Project experience is off.")}
          </small>
        ) : (
          <ForecastSummary t={t} report={report} />
        ))}
    </details>
  );
}

export function ForecastSummary({ report, t }: { report: Report; t: T }) {
  const { workers, quota: q } = report;
  const pp = t("п.п.", "pp");
  const labels: Record<string, string> = {
    read: t("анализ", "analysis"),
    edit: t("правки", "edits"),
    code: t("код", "code"),
    docs: t("документация", "docs"),
    tests: t("тесты", "tests"),
    overlap: t("параллельные запросы", "overlapping calls"),
    missing: t("нет замера", "no reading"),
    reset: t("смена окна или неполные данные", "window change or partial data"),
    interrupted: t("прервано", "interrupted"),
  };
  return (
    <>
      <small>
        {t(
          "После трёх сопоставимых результатов AXIOM корректирует прогноз по последним 12 наблюдениям. Лимиты остаются прежними.",
          "After three comparable results AXIOM adjusts predictions using up to 12 recent observations. Limits stay unchanged.",
        )}
      </small>
      {workers.length === 0 && (
        <small>
          {t(
            "Пока нет проверенных шагов «Авто» с прогнозом.",
            "No checked Auto steps with predictions yet.",
          )}
        </small>
      )}
      {workers.map((w) => (
        <div
          className="fh-item"
          key={[w.model, w.kind, w.suite, w.repair].join("/")}
        >
          <b>
            {w.model} · {labels[w.kind] || w.kind} · {w.suite}
            {w.repair && t(" · исправление", " · repair")}
          </b>
          <span>
            {t("Прогноз успеха", "Predicted pass rate")} {w.predicted}% →{" "}
            {t("прошло", "passed")} {w.passed}/{w.count} (
            {Math.round((100 * w.passed) / w.count)}%)
          </span>
          <small>
            {w.count < 3
              ? t(
                  "Начальная оценка · ещё мало данных",
                  "Initial estimate · limited data",
                )
              : t("Следующий шаг", "Next step") +
                " " +
                w.next +
                "% · " +
                t("поправка", "adjustment") +
                " " +
                (w.points > 0 ? "+" : "") +
                w.points}
          </small>
          <small>
            {t("Один кандидат", "One candidate")} {w.solo.join("/")} ·{" "}
            {t("выбор из нескольких", "multiple candidates")} {w.team.join("/")}
          </small>
          {w.mae != null && (
            <span>
              API × {w.receipts} · {usd(w.expected)} → {usd(w.actual)} ·{" "}
              {t("средняя ошибка", "mean absolute error")} {usd(w.mae)}
            </span>
          )}
        </div>
      ))}
      {!!q.recent.length && (
        <div className="fh-item">
          <b>
            {t("Квота Codex · до 100 вызовов", "Codex quota · up to 100 calls")}
          </b>
          {q.measured > 0 && (
            <span>
              {t("Средняя абсолютная ошибка", "Mean absolute error")}{" "}
              {(q.absolute / q.measured).toFixed(1)} {pp} ·{" "}
              {t("замеров", "measured")} {q.measured}
            </span>
          )}
          {q.known > 0 && (
            <span>
              {t("Выше резерва", "Above reserve")} {q.safe}/{q.known}
            </span>
          )}
          {Object.entries(q.excluded).map(([k, n]) => (
            <small key={k}>
              {t("Исключено", "Excluded")} · {labels[k] || k} × {n}
            </small>
          ))}
          {q.recent.map((r, i) => (
            <div className="fh-row" key={i}>
              <span>
                {r.profile} · {labels[r.role] || r.role}
              </span>
              <span className={r.safe === false ? "qp-risk" : ""}>
                {r.expected} →{" "}
                {r.actual == null
                  ? labels[r.status] || "—"
                  : r.actual + " " + pp}
                {r.safe === false &&
                  t(" · достигнут резерв", " · reserve reached")}
              </span>
            </div>
          ))}
        </div>
      )}
    </>
  );
}
