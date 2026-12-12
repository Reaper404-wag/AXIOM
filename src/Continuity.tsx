import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  BookOpen,
  Check,
  Pause,
  Play,
  Pin,
  Trash2,
  ShieldCheck,
} from "lucide-react";
import type { T } from "./Studio";
import type { Meta } from "./Board";

type Entry = {
  job: string;
  updated: number;
  outcome: string;
  kind: string;
  check: string;
  repairs: number;
  models: string[];
  files: string[];
  symptoms: string[];
  lesson: string;
  pinned: boolean;
};
type Report = { enabled: boolean; count: number; items: Entry[] };
const tags: Record<string, string> = {
  dependencies: "зависимости",
  assertion: "проверка значения",
  types: "типы",
  syntax: "синтаксис",
  format: "формат",
  timeout: "тайм-аут",
  permissions: "доступ",
  check_failed: "ошибка проверки",
};

function RecordCard({
  row,
  t,
  modify,
}: {
  row: Entry;
  t: T;
  modify: (
    id: string,
    action: string,
    note: string,
    value: boolean,
  ) => Promise<void>;
}) {
  const [lesson, set] = useState(row.lesson),
    [pin, stick] = useState(row.pinned),
    [remove, ask] = useState(false);
  const status: Record<string, string> = {
    failed: t("Ошибка", "Failed"),
    verified: t("Проверено", "Checked"),
    applied: t("Применено", "Applied"),
  };
  return (
    <details className="record">
      <summary>
        <span className={row.outcome === "failed" ? "failed" : ""}>
          {row.pinned && <Pin />}
          {status[row.outcome]} ·{" "}
          {row.check === "git" ? t("формат Git", "Git format") : row.check}
        </span>
        <small>
          {row.files.slice(0, 3).join(", ")}
          {row.files.length > 3 ? " …" : ""}
        </small>
      </summary>
      <small>
        {new Date(row.updated).toLocaleString()} · {row.job.slice(0, 8)} ·{" "}
        {row.models.join(" + ") ||
          t("Кеш / без атрибуции", "Cache / unattributed")}
      </small>
      <pre>{row.files.join("\n")}</pre>
      <small>
        {t("Исправлений", "Repairs")} {row.repairs}{" "}
        {row.symptoms.map((k) => " · " + t(tags[k] || k, k))}
      </small>
      <label>
        {t("Вывод для будущих задач", "Lesson for future tasks")}
        <textarea
          maxLength={1050}
          value={lesson}
          onChange={(e) => set(e.target.value)}
          placeholder={t(
            "Что помогло и при каких условиях? Без ключей и секретов.",
            "What worked and when? Do not include secrets.",
          )}
        />
      </label>
      <label className="consent">
        <input
          type="checkbox"
          checked={pin}
          onChange={(e) => stick(e.target.checked)}
        />
        {t("Закрепить для задач этого проекта", "Pin for this project")}
      </label>
      <div className="row">
        <button
          className="chosen"
          disabled={lesson === row.lesson && pin === row.pinned}
          onClick={() => modify(row.job, "save", lesson, pin)}
        >
          <Check />
          {t("Сохранить", "Save")}
        </button>
        <div className="grow" />
        {remove && (
          <button onClick={() => ask(false)}>{t("Отмена", "Cancel")}</button>
        )}
        <button
          onClick={() =>
            remove ? modify(row.job, "forget", "", false) : ask(true)
          }
        >
          <Trash2 />
          {remove ? t("Подтвердить", "Confirm") : t("Забыть", "Forget")}
        </button>
      </div>
    </details>
  );
}
export function Experience({ t, path }: { t: T; path: string }) {
  const [report, set] = useState<Report>(),
    [query, search] = useState(""),
    [tick, refresh] = useState(0),
    [error, fail] = useState("");
  useEffect(() => {
    let valid = true;
    const timer = setTimeout(
      () =>
        invoke<Report>("experience", { path, query })
          .then((r) => {
            if (valid) set(r);
          })
          .catch((e) => {
            if (valid) fail(String(e));
          }),
      180,
    );
    return () => {
      valid = false;
      clearTimeout(timer);
    };
  }, [path, query, tick]);
  async function change(
    id: string,
    action: string,
    note: string,
    value: boolean,
  ) {
    fail("");
    try {
      await invoke("update_experience", { path, id, action, note, value });
      refresh((x) => x + 1);
    } catch (e) {
      fail(String(e));
    }
  }
  return (
    <section className="experience">
      <div className="row">
        <BookOpen />
        <b>{t("Опыт проекта", "Project experience")}</b>
        <div className="grow" />
        <small>{report?.count ?? 0}</small>
      </div>
      <label className="consent">
        <input
          type="checkbox"
          disabled={!report}
          checked={!!report?.enabled}
          onChange={(e) => change("", "enable", "", e.target.checked)}
        />
        {t(
          "Накапливать и использовать опыт проверок",
          "Remember and use check outcomes",
        )}
      </label>
      <small>
        {t(
          "AXIOM сохраняет пути к файлам и результаты проверок. В Codex могут попасть до четырёх связанных записей, включая ваши выводы. Отключение сохраняет архив. Забывание не удаляет исходную задачу.",
          "AXIOM saves paths and check outcomes. Codex may receive up to four relevant records including your notes. Disabling keeps the archive. Forgetting preserves the original task.",
        )}
      </small>
      {!!report?.count && (
        <input
          type="search"
          value={query}
          onChange={(e) => search(e.target.value)}
          placeholder={t(
            "Поиск по пути, модели или выводу",
            "Search paths, models or lessons",
          )}
        />
      )}
      {error && <p className="warning">{error}</p>}
      {report?.items.map((r) => (
        <RecordCard
          key={r.job + "-" + r.pinned + r.lesson}
          row={r}
          t={t}
          modify={change}
        />
      ))}
      {report && !report.items.length && (
        <p>
          {query
            ? t("Совпадений нет.", "No matches.")
            : t(
                "Здесь появятся результаты миссий. Демо не учитывается.",
                "Mission results appear here. Demo runs are excluded.",
              )}
        </p>
      )}
    </section>
  );
}

export function Cadence({
  t,
  value,
  set,
  check,
}: {
  t: T;
  value: number;
  set: (v: number) => void;
  check: string;
}) {
  return (
    <section className="cadence">
      <div className="row">
        <ShieldCheck />
        <b>{t("Автономная работа", "Autonomous run")}</b>
      </div>
      <label>
        {t("Проверка и сохранение точки", "Verify and checkpoint")}
        <select value={value} onChange={(e) => set(+e.target.value)}>
          <option value={0}>{t("Только в конце", "At the end")}</option>
          <option value={1}>
            {t("После каждого этапа", "After every stage")}
          </option>
          {[2, 3, 5, 10].map((n) => (
            <option key={n} value={n}>
              {t(
                "Каждые " + n + (n < 5 ? " этапа" : " этапов") + " и в конце",
                "Every " + n + " stages and at the end",
              )}
            </option>
          ))}
        </select>
      </label>
      <small>
        {value > 0
          ? t(
              "До 60 шагов. После успешной проверки работа продолжится. Приложение должно оставаться открытым. Каждая копия занимает место на диске.",
              "Up to 60 steps. Continues after passing each check. Keep AXIOM open. Each worktree uses disk space.",
            )
          : ""}{" "}
        {check === "git" &&
          t(
            "Git проверяет формат патча. Для проверки логики выберите тесты.",
            "Git checks patch formatting. Choose tests to verify behavior.",
          )}
      </small>
    </section>
  );
}
export type Gate = {
  position: number;
  elapsed: number;
  cost: number;
  passed: boolean;
  symptom: string;
  digest: string;
};
export function Checkpoints({
  t,
  board,
  active,
}: {
  t: T;
  board: Meta;
  active: boolean;
}) {
  const [pending, change] = useState(false),
    [error, fail] = useState("");
  const verified = board.verified ?? 0;
  async function pause() {
    try {
      await invoke("pause_at_check", { id: board.spec.id, value: !pending });
      change(!pending);
      fail("");
    } catch (e) {
      fail(String(e));
    }
  }
  return (
    <section className="gate">
      <div className="row">
        <ShieldCheck />
        <b>
          {t("Проверено этапов", "Verified stages")} {verified} /{" "}
          {board.waves.length}
        </b>
        <div className="grow" />
        {active && board.cursor < board.waves.length && (
          <button onClick={pause}>
            {pending ? <Play /> : <Pause />}
            {pending
              ? t("Снять паузу", "Cancel pause")
              : t("Пауза после проверки", "Pause after check")}
          </button>
        )}
      </div>
      <progress max={Math.max(1, board.waves.length)} value={verified} />
      {error && <small>{error}</small>}
      {pending && active && (
        <small>
          {t(
            "Текущий этап завершится, затем AXIOM запустит проверку и остановится.",
            "Finish the current stage, check it and pause.",
          )}
        </small>
      )}
      {!!board.gates?.length && (
        <details>
          <summary>
            {t("Ход проверок", "Check history")} · {board.gates.length}
          </summary>
          {board.gates.map((g, i) => (
            <div key={i} className="row gateRow">
              <span className={g.passed ? "pass" : "failed"}>
                {g.passed ? "✓" : "×"} {g.position} ·{" "}
                {g.passed
                  ? board.spec.check
                  : t(tags[g.symptom] || g.symptom, g.symptom)}
              </span>
              <div className="grow" />
              <code>{g.digest}</code>
              <small>
                {Math.round(g.elapsed / 1000)} s · ${(g.cost / 1e6).toFixed(4)}
              </small>
            </div>
          ))}
        </details>
      )}
    </section>
  );
}
