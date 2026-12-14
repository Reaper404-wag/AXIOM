import React, { useState } from "react";
import { GitPullRequest } from "lucide-react";
import { Decisions } from "./Decisions";
import { usd } from "./Director";
import type { T } from "./Studio";

export type LeadReport = {
  status: string;
  suite: string;
  symptom: string;
  position: number;
  cause: string;
  decision: number;
  replacement: string;
  edits: {
    model: string;
    path: string;
    line: number;
    tactic: string;
    rationale: string;
  }[];
  completed: number;
  estimate: number;
  cost: number;
  tokens: number;
};

export function needsRestart(status?: string) {
  return [
    "analyzing",
    "editing",
    "blocked",
    "budget",
    "stop",
    "decision",
    "failed",
  ].includes(status || "");
}

export function LeadPanel({
  report: r,
  path,
  active,
  t,
}: {
  report: LeadReport;
  path: string;
  active: boolean;
  t: T;
}) {
  const [review, toggle] = useState(false);
  const status: Record<string, string> = {
    analyzing: t("Разбирает сбой", "Investigating"),
    editing: t("Вносит правки", "Revising"),
    checking: t("Повторная проверка", "Rechecking"),
    tested: t("Основные тесты пройдены", "Primary checks passed"),
    resolved: t("Миссия прошла проверки", "Mission checks passed"),
    stop: t("Нужен разбор", "Review needed"),
    decision: t("Конфликт с решением", "Decision conflict"),
    failed: t("Повторная проверка не прошла", "Recheck failed"),
    budget: t("Недостаточно бюджета", "Over budget"),
    blocked: t("План остановлен", "Plan blocked"),
  };
  const tactics: Record<string, string> = {
    contract: t("Контракт", "Contract"),
    boundary: t("Границы", "Boundaries"),
    state: t("Состояние", "State"),
    algorithm: t("Алгоритм", "Algorithm"),
    compatibility: t("Совместимость", "Compatibility"),
  };
  const interrupted = !active && ["analyzing", "editing"].includes(r.status);
  return (
    <section className="lead-report">
      <div className="row">
        <GitPullRequest />
        <b>
          {t("Техлид", "Tech lead")} ·{" "}
          {interrupted
            ? t("Прервано", "Interrupted")
            : status[r.status] || r.status}
        </b>
      </div>
      <small>
        {t("Шаг", "Step")} {r.position} · {r.suite} · {r.symptom} · Codex{" "}
        {r.tokens.toLocaleString()} {t("токенов разбора", "diagnosis tokens")}
      </small>
      {r.cause && <div>{r.cause}</div>}
      {r.edits.map((edit, i) => (
        <div className="lead-edit" key={edit.path}>
          <b>
            {i < r.completed ? "✓" : i + 1 + "."} {tactics[edit.tactic]} ·{" "}
            {edit.model}
          </b>
          <code>
            {edit.path}:{edit.line}
          </code>
          <span>{edit.rationale}</span>
        </div>
      ))}
      {!!r.estimate && (
        <small>
          {t("Расход API на правки", "Edit API spend")} {usd(r.cost)} ·{" "}
          {t("оценка", "estimate")} {usd(r.estimate)}
        </small>
      )}
      {r.status === "decision" && (
        <>
          <strong>
            {t("Предложение для решения", "Proposal for decision")} #
            {r.decision}
          </strong>
          <span>{r.replacement}</span>
          <small>
            {t(
              "Действующее правило сохранено. Если утвердите новую версию, потребуется новая карта.",
              "The current rule remains active. Approving a new version requires a new roadmap.",
            )}
          </small>
          {!active && !review && (
            <button onClick={() => toggle(true)}>
              {t("Сравнить с текущим правилом", "Compare with current rule")}
            </button>
          )}
          {review && !active && (
            <Decisions
              path={path}
              t={t}
              suggestion={r}
              invalidate={() => toggle(false)}
            />
          )}
        </>
      )}
      {!active && needsRestart(r.status) && (
        <small className="warning">
          {t(
            "Продолжение остановлено. После проверки отчёта создайте новую карту или перезапустите миссию с прежними правилами. Лимит разбора этой карты уже использован.",
            "Resume blocked. Review the report and create a new roadmap or restart this mission under the existing rules. The lead review has been used.",
          )}
        </small>
      )}
    </section>
  );
}
