import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { GitPullRequest, Plus, LockKeyhole, ListTree } from "lucide-react";
import type { T } from "./Studio";
import type { Meta } from "./Board";

export type Rule = { id: number; text: string; protect: string };
type Entry = Rule & {
  why: string;
  previous: number;
  retired: boolean;
  created: number;
};
const blank = { previous: 0, text: "", protect: "", why: "", retired: false };

export function RuleList({ rules, t }: { rules?: Rule[]; t: T }) {
  if (!rules?.length) return null;
  return (
    <section className="cadence rules">
      <b>
        {t("Решения для команды", "Decisions shared with the team")} ·{" "}
        {rules.length}
      </b>
      {rules.map((r) => (
        <div key={r.id} className="record">
          <span>
            #{r.id} · {r.text}
          </span>
          {r.protect && (
            <code>
              <LockKeyhole />
              {r.protect}
            </code>
          )}
        </div>
      ))}
    </section>
  );
}

export function Decisions({
  path,
  t,
  invalidate,
  suggestion,
}: {
  path: string;
  t: T;
  invalidate: () => void;
  suggestion?: { decision: number; replacement: string; cause: string };
}) {
  const [rows, show] = useState<Entry[]>([]),
    [error, fail] = useState(""),
    [busy, wait] = useState(false),
    [form, set] = useState(blank),
    [editing, edit] = useState(false);
  const replaced = new Set(rows.map((r) => r.previous));
  const active = rows.filter((r) => !r.retired && !replaced.has(r.id));
  useEffect(() => {
    let alive = true;
    invoke<Entry[]>("decisions", { path, edit: null })
      .then((v) => {
        if (alive) show(v);
      })
      .catch((e) => {
        if (alive) fail(String(e));
      });
    return () => {
      alive = false;
    };
  }, [path]);
  function open(r?: Entry, retired = false) {
    set(
      r
        ? {
            previous: r.id,
            text: r.text,
            protect: r.protect,
            why: retired ? "" : r.why,
            retired,
          }
        : blank,
    );
    edit(true);
    fail("");
  }
  async function save() {
    wait(true);
    fail("");
    try {
      const updated = await invoke<Entry[]>("decisions", { path, edit: form });
      show(updated);
      edit(false);
      set(blank);
      invalidate();
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <details className="cadence rules" open={suggestion ? true : undefined}>
      <summary>
        {t("Архитектурные решения", "Architecture decisions")} · {active.length}
        {error ? " !" : ""}
      </summary>
      <p>
        {t(
          "Активные правила и пути получат Codex при декомпозиции и команда в автоподборе. Причины остаются в локальном журнале. Изменение правил требует нового подбора команды.",
          "Active rules and paths go to Codex for decomposition and to the routed team. Reasons stay in the local log. Changes require a fresh team plan.",
        )}
      </p>
      <small>
        {t(
          "Запрет пути блокирует патчи AXIOM во всём проекте. Он не ограничивает чтение, ручное редактирование и терминал.",
          "Protected paths block AXIOM patches project-wide. They allow reading, manual edits and terminal access.",
        )}
      </small>
      {suggestion && !active.some((r) => r.id === suggestion.decision) && (
        <small>
          {t(
            "Версия уже изменилась. Предложение устарело.",
            "The decision has changed. Proposal expired.",
          )}
        </small>
      )}
      {active
        .filter((r) => !suggestion || r.id === suggestion.decision)
        .map((r) => (
          <div key={r.id} className="record">
            <b>#{r.id}</b> {r.text}
            {r.protect && (
              <code>
                <LockKeyhole />
                {r.protect}
              </code>
            )}
            {r.why && <small>{r.why}</small>}
            {suggestion ? (
              <button
                disabled={editing}
                onClick={() => {
                  set({
                    previous: r.id,
                    why: suggestion.cause,
                    protect: r.protect,
                    text: suggestion.replacement,
                    retired: false,
                  });
                  edit(true);
                }}
              >
                {t(
                  "Открыть предложение как черновик",
                  "Open proposal as a draft",
                )}
              </button>
            ) : (
              <div className="row">
                <button disabled={editing} onClick={() => open(r)}>
                  {t("Изменить", "Revise")}
                </button>
                <button disabled={editing} onClick={() => open(r, true)}>
                  {t("В архив", "Archive")}
                </button>
              </div>
            )}
          </div>
        ))}
      {!editing ? (
        suggestion ? null : (
          <button onClick={() => open()}>
            <Plus />
            {t("Добавить решение", "Add decision")}
          </button>
        )
      ) : (
        <div className="record">
          {form.retired ? (
            <p>
              {t("Отправить в архив решение", "Archive decision")} #
              {form.previous} · {form.text}
            </p>
          ) : (
            <>
              <label>
                {t("Правило для команды", "Team rule")}
                <textarea
                  value={form.text}
                  onChange={(e) => set({ ...form, text: e.target.value })}
                  placeholder={t(
                    "Сохранять совместимость публичного API",
                    "Keep the public API backward compatible",
                  )}
                />
              </label>
              <label>
                {t(
                  "Защитить файл или каталог · необязательно",
                  "Protect a file or folder · optional",
                )}
                <input
                  readOnly={!!suggestion}
                  value={form.protect}
                  onChange={(e) => set({ ...form, protect: e.target.value })}
                  placeholder="src/contracts"
                />
              </label>
            </>
          )}
          <label>
            {t("Причина · только локально", "Reason · local only")}
            <input
              value={form.why}
              onChange={(e) => set({ ...form, why: e.target.value })}
            />
          </label>
          <div className="row">
            <button
              disabled={busy || !form.text.trim()}
              className="primary"
              onClick={save}
            >
              {form.retired
                ? t("Архивировать", "Archive")
                : t("Сохранить версию", "Save version")}
            </button>
            <button disabled={busy} onClick={() => edit(false)}>
              {t("Отмена", "Cancel")}
            </button>
          </div>
        </div>
      )}
      {error && <p className="warning">{error}</p>}
      {!suggestion && !!rows.length && (
        <details className="record">
          <summary>
            {t("Журнал решений", "Decision history")} · {rows.length}
          </summary>
          <div className="historyRows">
            {rows.map((r) => (
              <div key={r.id} className="record">
                <small>
                  #{r.id} {r.previous ? "← #" + r.previous : ""} ·{" "}
                  {new Date(r.created).toLocaleString()}{" "}
                  {r.retired ? t("· Архив", "· Archived") : ""}
                </small>
                <span>{r.text}</span>
                {r.protect && <code>{r.protect}</code>}
                {r.why && <small>{r.why}</small>}
                {r.retired && !replaced.has(r.id) && (
                  <button disabled={editing} onClick={() => open(r)}>
                    {t("Восстановить", "Restore")}
                  </button>
                )}
              </div>
            ))}
          </div>
        </details>
      )}
    </details>
  );
}

export function Breakdown({
  t,
  goal,
  path,
  accept,
}: {
  t: T;
  goal: string;
  path: string;
  accept: (s: string) => void;
}) {
  const [tests, include] = useState(true),
    [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [preview, set] = useState<{ goal: string; tests: boolean; text: string }>();
  const draft =
    preview?.goal === goal && preview.tests === tests ? preview.text : "";
  async function generate() {
    wait(true);
    fail("");
    set(undefined);
    try {
      const text = await invoke<string>("decompose", { path, goal, tests });
      set({ goal, tests, text });
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <details className="cadence rules">
      <summary>
        {t("Разбить цель на этапы локально", "Split a brief locally")}
      </summary>
      <p>
        {t(
          "Каждая непустая строка цели станет задачей. Заголовки с ## разделяют этапы. Следующий раздел дождётся предыдущего. Выполненные пункты [x] пропускаются.",
          "Each nonempty goal line becomes a task. Separate milestones with ## headings. Each waits for the previous one. Completed [x] tasks are skipped.",
        )}
      </p>
      <pre>
        {t(
          "## Расчёт\nИсправить цену в price.js\nДобавить проверку веса в shipping.js\n## Интерфейс\nПоказать итог в cart.tsx",
          "## Pricing\nFix price.js\nValidate weight in shipping.js\n## UI\nShow the total in cart.tsx",
        )}
      </pre>
      <label className="consent">
        <input
          type="checkbox"
          checked={tests}
          onChange={(e) => include(e.target.checked)}
        />
        {t(
          "Добавить шаги для связанных тестовых файлов из индекса",
          "Include steps for related test files from the index",
        )}
      </label>
      <button disabled={busy || !goal.trim()} onClick={generate}>
        <ListTree />
        {busy
          ? t("Анализирую…", "Planning…")
          : t("Составить черновик", "Draft steps")}
      </button>
      {error && <p className="warning">{error}</p>}
      {draft && (
        <>
          <pre>
            {draft
              .split("\n")
              .map((l, i) => "#" + (i + 1) + "  " + l)
              .join("\n")}
          </pre>
          {draft.split("\n").length === 1 && (
            <p>
              {t(
                "Получился один шаг. Для свободного описания используйте планирование через Codex.",
                "One step found. Use Codex for an unstructured goal.",
              )}
            </p>
          )}
          <button className="primary" onClick={() => accept(draft)}>
            {t("Перенести в граф", "Use in graph")}
          </button>
        </>
      )}
    </details>
  );
}

export function PlanChanges({ board, t }: { board: Meta; t: T }) {
  if (!board.splits?.length) return null;
  return (
    <section className="gate rules">
      <div className="row">
        <GitPullRequest />
        <b>{t("Автономное перепланирование", "Automatic replanning")}</b>
      </div>
      {board.splits.map((x) => (
        <div className="record" key={x.first}>
          <b>
            #{x.first} → #{x.second}
          </b>{" "}
          ·{" "}
          {x.reason === "collision"
            ? t("Пересечение правок", "Overlapping edits")
            : t("Изоляция после исправления", "Isolation after repair")}
          <code>{x.via}</code>
          {x.discarded && (
            <small>
              {t(
                "Второй патч отложен. Шаг назначен заново, расход уже учтён.",
                "Second patch excluded. Step rescheduled, prior usage counted.",
              )}{" "}
              · {x.discarded.slice(-6)}
            </small>
          )}
        </div>
      ))}
    </section>
  );
}
