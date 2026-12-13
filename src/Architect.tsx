import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Workflow, Square, RefreshCw } from "lucide-react";
import type { T } from "./Studio";
import type { Plan } from "./Roadmap";

export type Design = {
  base: string;
  policy: string;
  summary: string;
  criteria: string[];
  correct: boolean;
  tokens: number;
};

export function Architect({
  plan,
  path,
  t,
  skills,
  excerpt,
  locked,
  busy,
  wait,
  change,
}: {
  plan: Plan;
  path: string;
  t: T;
  skills: string[];
  excerpt: string;
  locked: boolean;
  busy: boolean;
  wait: (b: boolean) => void;
  change: (p: Partial<Plan>) => void;
}) {
  const [feedback, revise] = useState(""),
    [running, setRunning] = useState(""),
    [error, fail] = useState(""),
    [cached, hit] = useState(false);
  const current = useRef("");
  const design = plan.design;
  useEffect(
    () => () => {
      const id = current.current;
      current.current = "";
      if (id) void invoke("stop", { id }).catch(() => {});
    },
    [],
  );
  const generate = async () => {
    if (current.current) return;
    const id = crypto.randomUUID();
    current.current = id;
    setRunning(id);
    wait(true);
    fail("");
    try {
      const answer = await invoke<{ plan: Plan; cached: boolean }>(
        "architect_plan",
        {
          request: {
            id,
            project: path,
            goal: plan.goal,
            reserve: plan.reserve,
            skills,
            excerpt,
            feedback,
            prior: design && feedback.trim() ? plan : null,
          },
        },
      );
      if (current.current !== id) return;
      change({
        phases: answer.plan.phases,
        check: answer.plan.check,
        design: answer.plan.design,
      });
      revise("");
      hit(answer.cached);
    } catch (err) {
      if (current.current === id) fail(String(err));
    } finally {
      if (current.current === id) {
        current.current = "";
        setRunning("");
        wait(false);
      }
    }
  };
  if (locked && !design) return null;
  return (
    <article className="architect">
      <div className="row">
        <Workflow />
        <b>{t("ИИ-архитектор", "AI architect")}</b>
        <div className="grow" />
        <small>Codex · {t("только чтение", "read only")}</small>
      </div>
      {design && (
        <>
          <p>{design.summary}</p>
          <small>
            HEAD · {design.base.slice(0, 8)} ·{" "}
            {cached
              ? t("план из кэша", "cached plan")
              : design.tokens + " " + t("токенов", "tokens")}
          </small>
          {locked ? (
            <ol>
              {design.criteria.map((c, i) => (
                <li key={i}>{c}</li>
              ))}
            </ol>
          ) : (
            <>
              <label>
                {t(
                  "Критерии приёмки · по одному в строке",
                  "Acceptance criteria · one per line",
                )}
                <textarea
                  disabled={busy}
                  value={design.criteria.join("\n")}
                  onChange={(e) =>
                    change({
                      design: {
                        ...design,
                        criteria: e.target.value.split("\n"),
                      },
                    })
                  }
                />
              </label>
              <label className="consent">
                <input
                  type="checkbox"
                  disabled={busy}
                  checked={design.correct}
                  onChange={(e) =>
                    change({ design: { ...design, correct: e.target.checked } })
                  }
                />
                {t(
                  "Разрешить одну доработку по итогам приёмки и повторную проверку. Только для одного файла последней миссии.",
                  "Allow one follow-up and reassessment for a single file from the final mission.",
                )}
              </label>
              <input
                aria-label={t("Уточнение плана", "Plan feedback")}
                disabled={busy}
                value={feedback}
                onChange={(e) => revise(e.target.value)}
                placeholder={t(
                  "Что изменить в плане? Например, сохранить старый API",
                  "What should change? For example, keep the old API",
                )}
              />
            </>
          )}
          <small>
            {t(
              "В конце Codex проверит общий патч по этим критериям. Неподтверждённое требование остановит приёмку.",
              "Codex will assess the combined patch against these criteria. Unverified items pause acceptance.",
            )}
          </small>
        </>
      )}
      {!locked && (
        <>
          {!design && (
            <small>
              {t(
                "По вашей цели предложит миссии, зависимости, файлы и критерии приёмки. До запуска можно всё проверить.",
                "Get missions, dependencies, files and acceptance criteria for your goal. Review before running.",
              )}
            </small>
          )}
          <div className="row">
            {running ? (
              <button
                onClick={() =>
                  invoke("stop", { id: running }).catch((e) => fail(String(e)))
                }
              >
                <Square />
                {t("Остановить анализ", "Stop analysis")}
              </button>
            ) : (
              <button
                className={design ? "" : "primary"}
                disabled={busy || !plan.goal.trim()}
                onClick={generate}
              >
                {design && <RefreshCw />}
                {design
                  ? feedback.trim()
                    ? t("Уточнить план", "Revise plan")
                    : t("Обновить план", "Refresh plan")
                  : t("Составить план", "Create plan")}
              </button>
            )}
            <small>
              {running
                ? t("Изучаю проект…", "Inspecting project…")
                : t("Использует подписку Codex", "Uses Codex quota")}
            </small>
            {design && (
              <button
                disabled={busy}
                onClick={() => {
                  change({ design: null });
                  hit(false);
                  revise("");
                }}
              >
                {t("Убрать приёмку", "Remove audit")}
              </button>
            )}
          </div>
          {(design || plan.phases.some((p) => p.title || p.steps)) && (
            <small>
              {t(
                "Новый ответ заменит шаги и проверку в черновике. Сохранённая карта останется прежней до сохранения.",
                "A new response replaces draft steps and the check. The saved roadmap stays intact until saved.",
              )}
            </small>
          )}
          {error && (
            <div role="alert" className="warning">
              {error}
            </div>
          )}
        </>
      )}
    </article>
  );
}
