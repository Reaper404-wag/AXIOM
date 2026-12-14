import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { usd } from "./Director";
import type { T } from "./Studio";

type Summary = {
  maps: number;
  accepted: number;
  first: number;
  manual: number;
  format: number;
  stopped: number;
  reverted: number;
  gaps: number;
  caught: number;
  controlled: number;
  retries: number;
  interventions: number;
  recovered: number;
  replays: number;
  spent: number;
  held: number;
  tokens: number;
  elapsed: number;
  per_result: number | null;
};
type Groups = Record<string, Summary>;
type Report = {
  all: Summary;
  groups: Groups;
  matched: Record<string, { solo: Summary; team: Summary }>;
  pairs: number;
};

function Comparison({ groups, t }: { groups: Groups; t: T }) {
  return (
    <div className="quality-table">
      <table>
        <thead>
          <tr>
            <th>{t("Назначения", "Assignments")}</th>
            <th>{t("Принято", "Accepted")}</th>
            <th>{t("Сразу", "First try")}</th>
            <th>{t("Время¹", "Time¹")}</th>
            <th>{t("API / итог", "API / result")}</th>
          </tr>
        </thead>
        <tbody>
          {Object.entries(groups).map(([name, s]) => (
            <tr key={name}>
              <td>
                {name === "team"
                  ? t("Команда", "Team")
                  : name === "none"
                    ? t("Без назначения", "Unassigned")
                    : name}
              </td>
              <td>
                {s.accepted}/{s.maps}
              </td>
              <td>{s.first}</td>
              <td>
                {Math.round(s.elapsed / s.maps / 1000)} {t("с", "s")}
              </td>
              <td>{s.per_result === null ? "—" : usd(s.per_result)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function Quality({ path, t }: { path: string; t: T }) {
  const [open, toggle] = useState(false),
    [data, set] = useState<Report | null>(),
    [error, fail] = useState("");
  useEffect(() => {
    if (!open) return;
    let live = true;
    fail("");
    set(undefined);
    invoke<Report | null>("team_quality", { project: path })
      .then((r) => {
        if (live) set(r);
      })
      .catch((e) => {
        if (live) fail(String(e));
      });
    return () => {
      live = false;
    };
  }, [path, open]);
  const s = data?.all;
  return (
    <details className="quality" onToggle={(e) => toggle(e.currentTarget.open)}>
      <summary>
        {t("Качество работы · этот проект", "Performance · this project")}
      </summary>
      {open &&
        (error ? (
          <p className="warning">{error}</p>
        ) : data === undefined ? (
          <small>{t("Считаю…", "Loading…")}</small>
        ) : data === null ? (
          <small>
            {t("Память проекта выключена.", "Project memory is disabled.")}
          </small>
        ) : !s?.maps ? (
          <small>
            {t(
              "Здесь появятся результаты карт, запущенных с версии 0.18.",
              "Run a roadmap in 0.18 or later to see results here.",
            )}
          </small>
        ) : (
          <div className="director">
            <div className="quality-main">
              <div>
                <strong>
                  {s.accepted}/{s.maps}
                </strong>
                {t("Принято", "Accepted")}
              </div>
              <div>
                <strong>{s.first}</strong>
                {t("С первой попытки", "First try")}
              </div>
              <div>
                <strong>
                  {s.per_result === null ? "—" : usd(s.per_result)}
                </strong>
                {t("API за результат", "API per result")}
              </div>
            </div>
            <small>
              {t(
                "Считаются карты с пройденными тестами и всеми выбранными проверками. Ручная приёмка, откат и один лишь формат исключены из успехов.",
                "Success requires tests and all configured checks. Manual approval, rollbacks and formatting alone do not count.",
              )}
            </small>
            <Comparison groups={data.groups} t={t} />
            <small>
              {t(
                "¹ Среднее время работы на карту. В цене учтены все попытки, включая остановки. Подписки и планирование не входят. Прочерк означает отсутствие результата или незакрытый резерв.",
                "¹ Mean run time per roadmap. Cost includes all attempts and stops, excluding subscriptions and planning. A dash means no accepted results or an unsettled reservation.",
              )}
            </small>
            <div className="quality-notes">
              {[
                [t("Повтор или доработка", "Retry or repair"), s.retries],
                [t("Разборы техлида", "Lead reviews"), s.interventions],
                [
                  t(
                    "Принято после правок техлида",
                    "Accepted after lead edits",
                  ),
                  s.recovered,
                ],
                [t("Кэш исполнителя", "Worker cache"), s.replays],
                [t("Пропуск требований", "Missed requirements"), s.gaps],
                [t("Итоговый тест пройден", "Final test passed"), s.controlled],
                [
                  t("Итоговый тест выявил ошибку", "Final test failures"),
                  s.caught,
                ],
                [t("Ручная приёмка", "Manual approvals"), s.manual],
                [t("Только формат", "Format only"), s.format],
                [t("Без завершения", "Unfinished"), s.stopped],
                [t("Откаты", "Rollbacks"), s.reverted],
                [
                  t("Токены миссий", "Mission tokens"),
                  s.tokens.toLocaleString(),
                ],
                ["API", usd(s.spent)],
                [t("Резерв", "Held"), usd(s.held)],
              ].map(([label, n]) => (
                <div key={label}>
                  {label} <b>{n}</b>
                </div>
              ))}
            </div>
            <b>
              {t("Одинаковые задачи", "Matched tasks")} · {data.pairs}
            </b>
            {Object.entries(data.matched).map(([name, pair]) => (
              <Comparison
                key={name}
                groups={{ [name]: pair.solo, team: pair.team }}
                t={t}
              />
            ))}
            <small>
              {t(
                "Для сравнения создайте копию карты на том же коммите. Сохраните настройки и поменяйте только состав участников, например на одного Codex или Claude. В каждой паре учтён последний запуск каждой стороны без кэша исполнителя и открытого резерва. Это наблюдение, история проекта и ответы моделей могут меняться.",
                "Copy a roadmap on the same commit, keep the settings and change only the providers, for example to Codex or Claude alone. Uses the latest run per group without worker cache hits or unsettled costs. Project history and responses may vary.",
              )}
            </small>
            <small>
              {t(
                "До 100 последних карт. Забытые и отключённые записи исключены.",
                "Up to 100 recent roadmaps. Forgotten and disabled records excluded.",
              )}
            </small>
          </div>
        ))}
    </details>
  );
}
