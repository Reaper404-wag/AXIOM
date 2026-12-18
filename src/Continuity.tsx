import { ForecastHistory } from "./ForecastHistory";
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
  empty_suite: "нет тестов",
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
    gap: t("Не прошла приёмку", "Acceptance gap"),
    verified: t("Проверено", "Checked"),
    applied: t("Применено", "Applied"),
  };
  return (
    <details className="record">
      <summary>
        <span
          className={
            row.outcome === "failed" || row.outcome === "gap" ? "failed" : ""
          }
        >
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
      {report?.enabled && (
        <ForecastHistory key={path} path={path} t={t} tick={tick} />
      )}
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
  graph = false,
  t,
  value,
  set,
  check,
}: {
  t: T;
  value: number;
  graph?: boolean;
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
          <option value={0}>
            {graph
              ? t(
                  "Перед зависимыми этапами и в конце",
                  "Before dependent stages and at the end",
                )
              : t("Только в конце", "At the end")}
          </option>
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
        {graph &&
          value > 0 &&
          t(
            "Перед зависимыми этапами выполняется дополнительная проверка. ",
            "Extra checks run before dependent stages. ",
          )}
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

export function RecoverySettings({
  t,
  baseline,
  setBaseline,
  retry,
  setRetry,
  check,
}: {
  t: T;
  baseline: boolean;
  setBaseline: (v: boolean) => void;
  retry: string;
  setRetry: (v: string) => void;
  check: string;
}) {
  return (
    <section className="cadence">
      <div className="row">
        <ShieldCheck />
        <b>{t("При ошибке проверки", "Check failure policy")}</b>
      </div>
      {check !== "git" && (
        <label className="consent">
          <input
            type="checkbox"
            checked={baseline}
            onChange={(e) => setBaseline(e.target.checked)}
          />
          {t(
            "Запустить тесты до обращения к моделям",
            "Run tests before contacting models",
          )}
        </label>
      )}
      {baseline && check !== "git" && (
        <small>
          {t(
            "Если исходная версия не проходит тесты, работа остановится. Отключите для задач на исправление уже падающих тестов.",
            "A failing baseline pauses the run. Disable when fixing existing failures.",
          )}
        </small>
      )}
      <label>
        {t("Автоисправление", "Automatic repair")}
        <select value={retry} onChange={(e) => setRetry(e.target.value)}>
          <option value="0">{t("Остановить миссию", "Pause mission")}</option>
          <option value="1">{t("Одна попытка", "One attempt")}</option>
          <option value="2">
            {t("До двух разных ошибок", "Up to two distinct failures")}
          </option>
        </select>
      </label>
      {retry !== "0" && (
        <small>
          {t(
            "Автор изменения получит свой шаг, категорию ошибки, путь и номер строки, если он известен. AXIOM примет правку только этого файла. Журнал тестов в запрос не включается. Повторы расходуют лимит миссии.",
            "The original worker gets its step, failure category, path and available line number. Only this file may change. Test output is excluded. Repairs use your mission budget.",
          )}
        </small>
      )}
    </section>
  );
}

export type Decision = {
  position: number;
  symptom: string;
  model: string;
  path: string;
  line?: number;
  status: string;
  cost: number;
};
export function Decisions({
  board,
  t,
  active,
}: {
  board: Meta;
  t: T;
  active: boolean;
}) {
  const messages: Record<string, string> = {
    passed: t("Исправление прошло проверку", "Repair passed"),
    empty: t(
      "Тесты не найдены. Проверьте команду и каталог проекта",
      "No tests discovered. Check the command and project root",
    ),
    reverted: t(
      "После исправления патч пуст. Проверьте результат",
      "Repair left an empty patch. Inspect the result",
    ),
    failed: t("Проверка снова упала", "Check failed after repair"),
    preparing: t("Проверяю доступ и лимит", "Checking scope and budget"),
    working: t("Исправление в работе", "Repair in progress"),
    rechecking: t("Проверяю исправление", "Checking repair"),
    environment: t(
      "Проверьте зависимости, время и права доступа",
      "Check dependencies, time and permissions",
    ),
    ambiguous: t(
      "Не удалось выбрать один изменённый файл",
      "No unique changed source file",
    ),
    unknown: t(
      "Ошибка не распознана. Откройте журнал",
      "Unrecognized error. Inspect the log",
    ),
    repair_requested: t(
      "Ошибка воспроизведена до правок. Запрошено исправление",
      "Reproduced before edits. Repair requested",
    ),
    baseline: t(
      "Тесты падали до правок. Исполнители не запускались",
      "Baseline failed before workers started",
    ),
    modified: t(
      "Тесты изменили исходную копию",
      "Baseline modified the checkout",
    ),
    unavailable: t(
      "Проверьте команду и время выполнения",
      "Check the command and execution time",
    ),
    budget: t(
      "Недостаточно бюджета с учётом оставшихся шагов",
      "Budget insufficient after remaining steps",
    ),
    disabled: t("Пауза без автоисправления", "Paused without automatic repair"),
    limit: t("Лимит попыток исчерпан", "Repair limit reached"),
    repeated: t(
      "Та же ошибка в этом файле. Повтор остановлен",
      "Same failure in this file. Retry stopped",
    ),
    blocked: t(
      "Исправление не завершено. Проверьте журнал",
      "Repair incomplete. Inspect the log",
    ),
  };
  if (!board.baseline_passed && !board.decisions?.length) return null;
  return (
    <section className="gate">
      <div className="row">
        <ShieldCheck />
        <b>{t("Решения оркестратора", "Orchestrator decisions")}</b>
      </div>
      {board.baseline_passed && (
        <small>
          ✓ {t("Тесты до изменений прошли", "Baseline tests passed")}
        </small>
      )}
      {board.decisions?.map((d, i) => (
        <div key={i} className="decision">
          <small>
            {d.position
              ? t("Этап ", "Stage ") + d.position
              : t("До старта", "Preflight")}{" "}
            ·{" "}
            {d.symptom === "baseline"
              ? board.spec.check
              : t(tags[d.symptom] || d.symptom, d.symptom)}{" "}
            {d.model && " · " + d.model}
            {d.cost > 0 && " · $" + (d.cost / 1e6).toFixed(6)}
          </small>
          <span>
            {!active &&
            ["working", "rechecking", "preparing"].includes(d.status)
              ? t("Попытка прервана", "Attempt interrupted")
              : messages[d.status] || d.status}
          </span>
          {d.path && (
            <code>
              {d.path}
              {d.line ? ":" + d.line : ""}
            </code>
          )}
        </div>
      ))}
    </section>
  );
}
