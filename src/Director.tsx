import React from "react";
import type { T } from "./Studio";
import type { Keys } from "./Tools";
import { Workflow } from "lucide-react";

export type Team = {
  models: string[];
  quality: string;
  repair: boolean;
  cap: number;
};
export type PickInfo = {
  wave: number;
  kind: string;
  model: string;
  repair: boolean;
  cached: boolean;
  price: number;
  available: number;
  verdict: string;
  baseline?: string;
  paid?: number;
  context?: { suite: string };
  options: {
    model: string;
    price: number;
    score: number;
    gaps?: number;
    continuity?: number;
    prediction?: {
      samples: number;
      receipts: number;
      points: number;
      success: number;
      expected: number;
    };
    signal?: {
      exact: boolean;
      passed: number;
      failed: number;
      gaps: number;
      recent_failures: boolean;
      per_pass: number | null;
      fit: number;
      economy: number;
    };
    passed: number;
    failed: number;
    cached: boolean;
  }[];
};
export type Forecast = {
  expected?: number;
  estimate: number;
  available: number;
  assignments: { index: number; pick: PickInfo }[];
};
export const usd = (v: number) => "$" + (v / 1e6).toFixed(4);
const providers = ["Codex", "Claude", "Gemini", "DeepSeek", "Ollama"];
export function DirectorSettings({
  t,
  team,
  keys,
  change,
  locked,
  busy,
  spent,
  held,
  cycle = false,
}: {
  t: T;
  team?: Team | null;
  keys: Keys;
  change: (team: Team | null) => void;
  locked: boolean;
  busy: boolean;
  spent: number;
  held: number;
  cycle?: boolean;
}) {
  if (locked && !team) return null;
  const disabled = locked || busy;
  return (
    <article className="director">
      <div className="row">
        <Workflow />
        <b>{t("Оркестратор", "Orchestrator")}</b>
        <div className="grow" />
        {!locked && (
          <button
            className={team ? "chosen" : ""}
            disabled={disabled}
            onClick={() =>
              change(
                team
                  ? null
                  : {
                      models: ["Codex"],
                      quality: "auto",
                      repair: false,
                      cap: 250000,
                    },
              )
            }
          >
            {team ? t("Отключить", "Disable") : t("Настроить", "Configure")}
          </button>
        )}
      </div>
      {!team ? (
        <small>
          {t(
            "Сейчас все шаги выполняет Codex. Подключите команду для подбора исполнителя перед каждым шагом.",
            "Codex handles all steps. Enable a team to choose a worker for each step.",
          )}
        </small>
      ) : (
        <>
          <div className="pool">
            {providers.map((m) => (
              <label key={m}>
                <input
                  type="checkbox"
                  checked={team.models.includes(m)}
                  disabled={disabled}
                  onChange={(e) =>
                    change({
                      ...team,
                      models: e.target.checked
                        ? [...team.models, m]
                        : team.models.filter((x) => x !== m),
                    })
                  }
                />
                {m}
              </label>
            ))}
          </div>
          <div className="formgrid">
            <label>
              {t("Стратегия", "Strategy")}
              <select
                disabled={disabled}
                value={team.quality}
                onChange={(e) => change({ ...team, quality: e.target.value })}
              >
                <option value="auto">
                  {t("Авто · один или команда", "Auto · solo or team")}
                </option>
                <option value="balanced">{t("Баланс", "Balanced")}</option>
                <option value="economy">
                  {t("Экономия API", "API savings")}
                </option>
                <option value="quality">{t("Качество", "Quality")}</option>
              </select>
            </label>
            <label>
              {cycle
                ? t("Общий лимит API на цикл, $", "Project cycle API cap, $")
                : t("Лимит API на всю карту, $", "Roadmap API cap, $")}
              <input
                type="number"
                disabled={disabled}
                min="0"
                max="1000"
                step="0.01"
                value={team.cap / 1e6}
                onChange={(e) =>
                  change({ ...team, cap: Math.round(+e.target.value * 1e6) })
                }
              />
            </label>
          </div>
          {team.quality === "auto" && (
            <small>
              {t(
                "Авто учитывает опыт проекта после трёх похожих задач. При близких оценках сохраняет исполнителя. После шага без изменений отдаёт предпочтение другому.",
                "Auto uses project experience after three similar tasks. Close scores favor the current worker. A step without edits favors switching workers.",
              )}
            </small>
          )}
          <label className="consent">
            <input
              type="checkbox"
              disabled={disabled}
              checked={team.repair}
              onChange={(e) => change({ ...team, repair: e.target.checked })}
            />
            {t(
              "Разрешить одно исправление за миссию, в том числе другой моделью, с повторной проверкой.",
              "Allow one repair per mission, including another model, followed by verification.",
            )}
          </label>
          <small>
            {t(
              "Codex видит рабочую копию. Остальным моделям доступны цель, архитектурные решения, шаг и указанные для миссии файлы. Без файлов работает только Codex.",
              "Codex sees the working copy. Other models see the goal, architecture decisions, step and listed files. Empty lists require Codex.",
            )}
          </small>
          {locked && (
            <b>
              API · {usd(spent)} / {usd(team.cap)}{" "}
              {held > 0 && " · " + t("резерв", "held") + " " + usd(held)}
            </b>
          )}
          {team.models
            .filter((m) => m !== "Codex" && !keys[m]?.trim())
            .map((m) => (
              <small className="warning" key={m}>
                {m} ·{" "}
                {t(
                  "подключите в разделе «Модели» до запуска",
                  "connect in Models before running",
                )}
              </small>
            ))}
        </>
      )}
    </article>
  );
}
export function Choices({
  items,
  t,
  preview = false,
}: {
  items: { index?: number; pick: PickInfo }[];
  t: T;
  preview?: boolean;
}) {
  const kinds: Record<string, string> = {
    code: t("код", "code"),
    docs: t("документация", "docs"),
    tests: t("тесты", "tests"),
  };
  const status: Record<string, string> = {
    passed: t("тесты пройдены", "tests passed"),
    failed: t("ошибка тестов", "tests failed"),
    format: t("формат в порядке", "format OK"),
    invalid: t("ошибка формата", "format failed"),
    control: t("ошибка итоговой проверки", "final check failed"),
    gap: t("пробел при приёмке", "acceptance gap"),
    unrated: t("без оценки", "unrated"),
    unchanged: t("без изменений", "unchanged"),
    pending: t("нет проверки", "unchecked"),
  };
  return (
    <div className="choices">
      {items.map(({ pick: p, index }, i) => (
        <details key={i}>
          <summary>
            {index != null ? index + 1 + "." : ""}
            {p.wave + 1} ·{" "}
            {p.repair ? t("исправление", "repair") : kinds[p.kind]} ·{" "}
            <b>{p.model}</b> ·{" "}
            {p.cached
              ? t("кэш", "cache")
              : p.model === "Codex"
                ? t("подписка", "subscription")
                : usd(p.price)}
            {!preview && " · " + status[p.verdict]}
            {p.baseline && p.baseline !== p.model && (
              <span className="adjusted">
                {" "}
                · {t("выбор изменён", "pick changed")}
              </span>
            )}
          </summary>
          <small>
            {t("Доступно", "Available")} {usd(p.available)} ·{" "}
            {t(
              "Баллы учитывают роль, проверенные изменения, кэш и бюджет. Выше — лучше.",
              "Higher scores favor role fit, verified edits, cache hits and budget.",
            )}
          </small>
          {p.baseline && (
            <div className="choice-reason">
              <b>
                {t("Опыт проекта", "Project experience")} · {p.context?.suite}
              </b>
              <div>
                {p.baseline === p.model
                  ? t("Выбор сохранился", "Selection unchanged")
                  : t("Без поправки на похожие задачи", "Before adjustment") +
                    " · " +
                    p.baseline +
                    " → " +
                    p.model}
              </div>
              <span>
                {t(
                  "Учитываются до 12 недавних задач на исполнителя с тем же набором тестов. Исправления оцениваются отдельно.",
                  "Based on up to 12 recent tasks per worker with the same test suite. Repairs are evaluated separately.",
                )}
              </span>
            </div>
          )}
          {!preview && p.paid != null && (
            <small>
              {t("Фактический расход API за шаг", "Actual API spend for step")}{" "}
              · {usd(p.paid)}
            </small>
          )}
          {p.options.map((o) => (
            <div key={o.model} className="choice-worker">
              <div className="row">
                <strong>{o.model}</strong>
                <span>
                  ✓ {o.passed} · × {o.failed}
                  {!!o.gaps && (
                    <>
                      {" "}
                      · {t("пробелы", "gaps")} {o.gaps}
                    </>
                  )}
                </span>
                <div className="grow" />
                <span>
                  {o.score} {t("балл.", "pts")}
                  {!!o.continuity &&
                    o.continuity > 0 &&
                    o.continuity !== 14 && (
                      <small>
                        {t(" · по парным сравнениям", " · matched history")}
                      </small>
                    )}
                  {!!o.continuity &&
                    (o.continuity > 0
                      ? t(" (сохранить +", " (keep +") + o.continuity + ")"
                      : t(" (простой −55)", " (idle −55)"))}
                </span>
                <span className={o.price > p.available ? "warning" : ""}>
                  {o.price > p.available
                    ? t("сверх лимита", "over cap")
                    : o.cached
                      ? t("кэш", "cached")
                      : usd(o.price)}
                </span>
              </div>
              {o.prediction && (
                <div className="choice-detail">
                  <span>
                    {o.prediction.samples < 3
                      ? t("Начальная оценка", "Initial estimate")
                      : t("Прогноз успеха", "Pass forecast")}{" "}
                    {o.prediction.success}% · n={o.prediction.samples}
                  </span>
                  {o.prediction.points !== 0 && (
                    <span>
                      {t("Поправка", "Adjustment")}{" "}
                      {o.prediction.points > 0 ? "+" : ""}
                      {o.prediction.points}
                    </span>
                  )}
                  {o.price > 0 && (
                    <span>
                      API ~{usd(o.prediction.expected)} ·{" "}
                      {o.prediction.receipts < 3
                        ? t("половина резерва", "half reserve")
                        : t("по расходу", "based on spend") +
                          " × " +
                          o.prediction.receipts}
                    </span>
                  )}
                </div>
              )}
              {o.signal && (
                <div className="choice-detail">
                  <span>
                    {o.signal.exact
                      ? t("Те же файлы", "Same files")
                      : t("Те же типы файлов", "Same file types")}{" "}
                    · {t("успешно", "passed")} {o.signal.passed}/
                    {o.signal.passed + o.signal.failed + o.signal.gaps}
                  </span>
                  {!!o.signal.gaps && (
                    <span>
                      {t("Пробелы", "Gaps")} {o.signal.gaps}
                    </span>
                  )}
                  {o.signal.recent_failures && (
                    <span className="warning">
                      {t(
                        "Две последние проверки провалены",
                        "Last two checks failed",
                      )}
                    </span>
                  )}
                  <span>
                    {t("Поправка за результат", "Outcome adjustment")}{" "}
                    {o.signal.fit > 0 ? "+" : ""}
                    {o.signal.fit}
                  </span>
                  {o.signal.per_pass != null && (
                    <span>
                      {t("API за успешный шаг", "API per passing step")}{" "}
                      {usd(o.signal.per_pass)}
                    </span>
                  )}
                  {o.signal.economy > 0 && (
                    <span className="adjusted">
                      {t("За экономию", "Cost bonus")} +{o.signal.economy}
                    </span>
                  )}
                </div>
              )}
            </div>
          ))}
        </details>
      ))}
    </div>
  );
}
