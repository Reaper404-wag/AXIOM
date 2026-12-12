import React from "react";
import {
  ListChecks,
  CheckCircle2,
  AlertCircle,
  HelpCircle,
} from "lucide-react";
import type { T } from "./Studio";
import type { Meta } from "./Board";

export type Policy = { model: string; criteria: string[]; correct: boolean };
type Result = {
  id: number;
  path: string;
  line: number;
  status: "met" | "missing" | "uncertain";
  note: string;
  evidence: string;
};
type Report = {
  key: string;
  patch: string;
  model: string;
  items: Result[];
  cost: number;
  tokens: number;
  cached: number;
  invalid: boolean;
};
export type Progress = {
  reports: Report[];
  manual: string;
  pending: string;
  dirty: boolean;
  spent: boolean;
  strategy: string;
  path: string;
  worker: string;
  followup_cost: number;
};
const usd = (n: number) => "$" + (n / 1e6).toFixed(5);

export function AcceptanceSettings({
  t,
  model,
  select,
  text,
  edit,
  correct,
  change,
  options,
  steps,
  goal,
}: {
  t: T;
  model: string;
  select: (m: string) => void;
  text: string;
  edit: (s: string) => void;
  correct: boolean;
  change: (v: boolean) => void;
  options: string[];
  steps: string;
  goal: string;
}) {
  const count = text.split("\n").filter((x) => x.trim()).length;
  const source = (steps || goal)
    .split(/\r?\n/)
    .map((x) => x.trim().replace(/^\+?\s*(?:\[[\d,\s]+\])?\s*/, ""))
    .filter((x) => x && !x.startsWith("#"));
  const local = model === "Local";
  return (
    <section className="cadence acceptance">
      <div className="row">
        <ListChecks />
        <b>{t("Приёмка требований", "Acceptance criteria")}</b>
      </div>
      <label>
        {t("После проверки проекта", "After project checks")}
        <select
          value={model}
          onChange={(e) => {
            select(e.target.value);
            change(false);
          }}
        >
          <option value="">
            {t("Без дополнительной приёмки", "No additional assessment")}
          </option>
          <option value="Local">
            {t("Локально · поиск в патче", "Local · search patch")}
          </option>
          {["Codex", ...options].map((m) => (
            <option key={m} value={m}>
              {m}
            </option>
          ))}
        </select>
      </label>
      {!!model && (
        <>
          <small>
            {local
              ? t(
                  "В каждой строке укажите путь, пробелы вокруг :: и фрагмент от трёх символов. Поиск только в добавленных строках, с учётом регистра. Совпадение не доказывает корректность кода.",
                  "Use path :: snippet with at least three characters. Searches added lines only, case sensitive. A match does not establish correctness.",
                )
              : t(
                  "Модель оценит полный патч по каждому пункту. AXIOM сверит цитаты с добавленными строками. Модель может ошибиться, даже если цитата верна.",
                  "The model assesses each criterion against the full patch. AXIOM checks quotes against added lines. A matching quote does not guarantee a correct verdict.",
                )}
          </small>
          <label>
            {t("По одному требованию на строку", "One criterion per line")} ·{" "}
            {count} / 12
            <textarea
              value={text}
              onChange={(e) => edit(e.target.value)}
              placeholder={
                local
                  ? "src/price.js :: discountPercent / 100"
                  : t(
                      "Скидка 15% от 200 даёт 170\nНулевая скидка сохраняет исходную цену",
                      "15% off 200 yields 170\nZero discount preserves the original price",
                    )
              }
            />
          </label>
          {!local &&
            !text.trim() &&
            source.length > 0 &&
            source.length <= 12 && (
              <button onClick={() => edit(source.join("\n"))}>
                {t("Взять за основу шаги плана", "Use plan steps as a draft")}
              </button>
            )}
          {count > 12 && (
            <p className="warning">
              {t(
                "Оставьте до 12 ключевых требований.",
                "Keep up to 12 key criteria.",
              )}
            </p>
          )}
          <label className="consent">
            <input
              type="checkbox"
              checked={correct}
              onChange={(e) => change(e.target.checked)}
            />
            {t(
              "Разрешаю одну доработку с повторной приёмкой",
              "Allow one follow-up and reassessment",
            )}
          </label>
          <small>
            {correct
              ? t(
                  "Если все пробелы относятся к одному изменённому файлу реализации, его автор получит исходные требования. Тестовые файлы исключены. Повтор тратит лимиты. При сомнении миссия остановится.",
                  "If all gaps point to one modified implementation file, its author gets the original criteria. Test files are excluded. Retries consume quota. Ambiguity pauses the mission.",
                )
              : t(
                  "Неподтверждённые пункты остановят миссию до ручной приёмки.",
                  "Unconfirmed criteria pause the mission for manual review.",
                )}
          </small>
        </>
      )}
    </section>
  );
}

export function AcceptanceConsent({
  t,
  policy,
}: {
  t: T;
  policy?: Policy | null;
}) {
  if (!policy) return null;
  return (
    <span>
      {" "}
      {t(
        "Команда получит критерии приёмки.",
        "The team receives the criteria.",
      )}{" "}
      {policy.model === "Local"
        ? t("Поиск по патчу выполняется локально.", "Patch search is local.")
        : policy.model +
          " " +
          t(
            "получит цель, правила, критерии, название проверки и полный патч. Расходуется лимит модели.",
            "receives the goal, rules, criteria, check name and full diff. Model usage applies.",
          )}{" "}
      {policy.correct &&
        t(
          "Разрешена одна доработка за всю миссию.",
          "One correction is permitted across all runs.",
        )}
    </span>
  );
}

function Findings({
  t,
  report,
  policy,
}: {
  t: T;
  report: Report;
  policy: Policy;
}) {
  const names = {
    met: t("Подтверждено", "Confirmed"),
    missing: t("Не выполнено", "Missing"),
    uncertain: t("Недостаточно данных", "Uncertain"),
  };
  return (
    <>
      <small>
        {report.model === "Local"
          ? t("Поиск по патчу", "Patch search")
          : report.model}{" "}
        · {report.patch.slice(0, 9)} · {usd(report.cost)}{" "}
        {report.tokens > 0 &&
          " · " +
            report.tokens +
            " " +
            t("токенов", "tokens") +
            " · " +
            t("кеш", "cached") +
            " " +
            report.cached}
      </small>
      {report.invalid && (
        <p className="warning">
          {t(
            "Ответ модели не прошёл проверку формата. Результат не засчитан.",
            "The answer failed validation. No approval granted.",
          )}
        </p>
      )}
      {report.items.map((r) => (
        <div key={r.id} className={"criterion " + r.status}>
          <div className="row">
            {r.status === "met" ? (
              <CheckCircle2 />
            ) : r.status === "missing" ? (
              <AlertCircle />
            ) : (
              <HelpCircle />
            )}
            <b>
              #{r.id} · {names[r.status]}
            </b>
          </div>
          <div>{policy.criteria[r.id - 1]}</div>
          {!!r.path && (
            <code>
              {r.path}
              {r.line > 0 ? " L" + r.line : ""}
            </code>
          )}
          {!!r.evidence && <pre>{r.evidence}</pre>}
          {!!r.note && <small>{r.note}</small>}
        </div>
      ))}
    </>
  );
}
export function AcceptancePanel({ t, board }: { t: T; board: Meta }) {
  const p = board.spec.acceptance,
    a = board.accept;
  if (!p || !a) return null;
  const last = a.reports[a.reports.length - 1];
  const passed = last?.items.filter((i) => i.status === "met").length ?? 0;
  const status: Record<string, string> = {
    audit_budget: t(
      "Не хватает бюджета на приёмку",
      "Insufficient assessment budget",
    ),
    audit_blocked: t("Приёмка прервалась", "Assessment interrupted"),
    passed: t("Приёмка пройдена", "Acceptance passed"),
    manual: t("Принято пользователем вручную", "Manually accepted by user"),
    report: t("Нужна ручная проверка", "Manual review needed"),
    uncertain: t(
      "Нет однозначной доработки одного файла",
      "No unambiguous single-file follow-up",
    ),
    limit: t("Доработка уже использована", "Correction limit reached"),
    blocked: t("Доработка прервалась", "Follow-up interrupted"),
    budget: t(
      "Недостаточно бюджета для доработки и приёмки",
      "Insufficient budget for correction and reassessment",
    ),
    correcting: t("Автор дорабатывает файл", "Author revising file"),
    unchanged: t("Доработка не изменила патч", "Correction produced no change"),
    checking: t("Ожидается повторная проверка", "Recheck pending"),
    invalid: t("Требуется ручная оценка", "Manual assessment needed"),
  };
  return (
    <section className="gate acceptance">
      <div className="row">
        <ListChecks />
        <b>{t("Приёмка требований", "Acceptance criteria")}</b>
        <div className="grow" />
        {last && (
          <strong>
            {passed} / {p.criteria.length}
          </strong>
        )}
      </div>
      <p>
        {status[a.strategy] ??
          t("После проверок проекта", "After project checks")}
      </p>
      {!!a.path && (
        <small>
          {a.worker} · {a.path} · {usd(a.followup_cost)}
        </small>
      )}
      {a.dirty && (
        <p className="warning">
          {t(
            "Изменения после доработки ещё не прошли проверку. Ниже отчёт о предыдущем патче.",
            "The correction has not passed verification. The report below covers the previous patch.",
          )}
        </p>
      )}
      {(!last || last.invalid) && (
        <ol>
          {p.criteria.map((s, i) => (
            <li key={i}>{s}</li>
          ))}
        </ol>
      )}
      {last && <Findings t={t} policy={p} report={last} />}
      {a.reports.slice(0, -1).map((r, i) => (
        <details key={r.key}>
          <summary>
            {t("Предыдущая оценка", "Previous assessment")} · {i + 1}
          </summary>
          <Findings t={t} policy={p} report={r} />
        </details>
      ))}
    </section>
  );
}
