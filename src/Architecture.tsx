import React, { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { GitBranch, RefreshCw, Plus, Check, LockKeyhole } from "lucide-react";
import type { T } from "./Studio";
import type { Route } from "./Routing";
import type { Meta } from "./Board";

type FileMap = {
  name: string;
  paths: [string, number, number][];
  symbols: [string, number][];
  uses: [string, string][];
  impact: { path: string; via: string; depth: number; symbol: string }[];
};
type Edge = {
  from: number;
  to: number;
  reason: "manual" | "file" | "symbol" | "unknown" | "collision" | "repair";
  via: string;
};
export type Graph = { order: number[][]; edges: Edge[]; critical: number[] };

export function Architecture({
  t,
  path,
  add,
}: {
  t: T;
  path: string;
  add: (s: string) => void;
}) {
  const [view, set] = useState<FileMap>(),
    [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [query, filter] = useState("");
  const [limit, more] = useState(12);
  async function load(name?: string) {
    wait(true);
    fail("");
    try {
      const next = await invoke<FileMap>("architecture", {
        path,
        name: name ?? null,
        refresh: !name,
      });
      set(next);
      more(12);
      filter("");
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  const matches =
    view?.paths.filter(([n]) =>
      n.toLowerCase().includes(query.trim().toLowerCase()),
    ) ?? [];
  const incoming = view?.impact.filter((x) => x.depth === 1).length ?? 0;
  return (
    <details
      className="cadence architecture"
      onToggle={(e) => {
        if (e.currentTarget.open && !view && !busy) load();
      }}
    >
      <summary>{t("Карта проекта", "Project map")}</summary>
      <p>
        {t(
          "Локальная оценка по именам в коде. Совпадения могут быть случайными, а часть связей может отсутствовать.",
          "Local estimate based on identifiers. Some references can be missing or ambiguous.",
        )}
      </p>
      <div className="row">
        <input
          type="search"
          value={query}
          placeholder={t("Найти файл", "Find a file")}
          onChange={(e) => filter(e.target.value)}
        />
        <button disabled={busy} onClick={() => load()}>
          <RefreshCw />
          {busy ? t("Читаю…", "Loading…") : t("Обновить", "Refresh")}
        </button>
      </div>
      {error && <p className="warning">{error}</p>}
      {view && (
        <>
          <small>
            {t("Файлы", "Files")} · {matches.length} / {view.paths.length}　
            {t("Входящие / исходящие", "In / out")}
          </small>
          <select
            aria-label={t("Файлы проекта", "Project files")}
            disabled={busy}
            value={view.name}
            size={Math.min(5, Math.max(2, matches.length))}
            onChange={(e) => load(e.target.value)}
          >
            {matches.map(([n, i, o]) => (
              <option key={n} value={n}>
                {n}　 {i} / {o}
              </option>
            ))}
          </select>
          {view.name && (
            <>
              <div className="row mapTitle">
                <code>{view.name}</code>
                <button disabled={busy} onClick={() => add(view.name)}>
                  <Plus />
                  {t("В план", "Add step")}
                </button>
              </div>
              {!!view.symbols.length && (
                <details>
                  <summary>
                    {t("Объявления", "Declarations")} · {view.symbols.length}
                  </summary>
                  <div className="mapList">
                    {view.symbols.map(([symbol, line], i) => (
                      <code key={i}>
                        {symbol} · L{line}
                      </code>
                    ))}
                  </div>
                </details>
              )}
              <h4>
                {t("Использует", "Uses")} · {view.uses.length}
              </h4>
              <div className="mapList">
                {view.uses.map(([n, s]) => (
                  <button key={n} disabled={busy} onClick={() => load(n)}>
                    → {n} <small>{s}</small>
                  </button>
                ))}
              </div>
              <h4>
                {t("Могут зависеть", "Potential consumers")} · {incoming}{" "}
                {t("напрямую", "direct")} · {view.impact.length - incoming}{" "}
                {t("косвенно", "indirect")}
              </h4>
              <div className="mapList">
                {view.impact.slice(0, limit).map((x) => (
                  <button
                    key={x.path}
                    disabled={busy}
                    onClick={() => load(x.path)}
                  >
                    ← {x.path}
                    <small>
                      {x.depth === 1
                        ? x.symbol
                        : t("через ", "via ") + x.via + " · " + x.symbol}
                    </small>
                  </button>
                ))}
                {view.impact.length > limit && (
                  <button onClick={() => more(limit + 40)}>
                    {t("Показать ещё", "Show more")}
                  </button>
                )}
              </div>
            </>
          )}
        </>
      )}
    </details>
  );
}

export function Dependencies({
  t,
  steps,
  edit,
}: {
  t: T;
  steps: string;
  edit: (s: string) => void;
}) {
  const lines = steps
    .split("\n")
    .map((l) => l.trim().replace(/^\++\s*/, ""))
    .filter(Boolean);
  const [selected, pick] = useState(0);
  const index = Math.min(selected, lines.length - 1);
  const current = lines[index] ?? "";
  const prefix = /^\[([\d, ]+)\]\s*/;
  const deps = (current.match(prefix)?.[1] ?? "")
    .split(",")
    .map(Number)
    .filter(Boolean);
  function update(id: number) {
    const next = deps.includes(id)
      ? deps.filter((n) => n !== id)
      : [...deps, id];
    lines[index] =
      (next.length ? "[" + next.sort((a, b) => a - b).join(", ") + "] " : "") +
      current.replace(prefix, "");
    edit(lines.join("\n"));
  }
  return (
    <div className="graphEdit">
      <small>
        {t(
          "Номера считаются по непустым строкам. [1, 2] перед шагом означает, что он ждёт шаги 1 и 2. При перестановке строк проверьте номера. Знак + игнорируется.",
          "[1, 2] waits for steps 1 and 2. Only nonempty lines count. Check numbers after reordering. The + marker is ignored.",
        )}
      </small>
      {lines.length > 1 && lines.length <= 60 && (
        <>
          <label>
            {t("Выберите шаг", "Select step")}
            <select value={index} onChange={(e) => pick(+e.target.value)}>
              {lines.map((l, i) => (
                <option key={i} value={i}>
                  #{i + 1} · {l.slice(0, 100)}
                </option>
              ))}
            </select>
          </label>
          <small>{t("Дождаться выполнения", "Wait for")}</small>
          <div className="row roster">
            {lines.map(
              (l, i) =>
                i !== index && (
                  <button
                    key={i}
                    title={l}
                    aria-label={"#" + (i + 1) + " " + l}
                    aria-pressed={deps.includes(i + 1)}
                    className={deps.includes(i + 1) ? "chosen" : ""}
                    onClick={() => update(i + 1)}
                  >
                    {deps.includes(i + 1) && <Check />}#{i + 1}
                  </button>
                ),
            )}
          </div>
        </>
      )}
    </div>
  );
}

export function TaskGraph({
  t,
  plan,
  board,
}: {
  t: T;
  plan: Route;
  board?: Meta;
}) {
  const g = plan.graph!;
  const [picked, select] = useState<number>();
  const pos = (id: number) => g.order.findIndex((row) => row.includes(id));
  const active =
    picked && pos(picked) >= 0
      ? picked
      : g.order[Math.min(board?.cursor ?? 0, g.order.length - 1)][0];
  const status = (id: number) => {
    const i = pos(id);
    if (!board) return "";
    if (i < (board.verified ?? 0)) return t("Проверено", "Verified");
    if (i < board.cursor) return t("Без успешной проверки", "Not yet verified");
    if (
      g.edges.some((e) => e.to === id && pos(e.from) >= (board.verified ?? 0))
    )
      return t("Ждёт проверки", "Blocked");
    return i === board.cursor
      ? t("Текущий этап", "Current stage")
      : t("В очереди", "Queued");
  };
  const reasons = {
    collision: t("Пересечение правок", "Overlapping edits"),
    repair: t("После исправления", "After repair"),
    manual: t("Вручную", "Manual"),
    symbol: t("Общее имя", "Reference"),
    file: t("Общий файл", "Same file"),
    unknown: t("Файлы не определены", "Unknown scope"),
  };
  const links = g.edges.filter((e) => e.from === active || e.to === active);
  const stage = pos(active),
    slot = g.order[stage].indexOf(active);
  const item = plan.groups[stage][slot];
  return (
    <section className="cadence taskGraph">
      <div className="row">
        <GitBranch />
        <b>{t("Граф задач", "Task graph")}</b>
        <div className="grow" />
        <small>
          {g.order.length} {t("этапов", "stages")}
        </small>
      </div>
      <small>
        {t("Самая длинная цепочка", "Longest chain")} ·{" "}
        {g.critical.map((id) => "#" + id).join(" → ")}
      </small>
      <div className="graphRows">
        {g.order.map((ids, i) => (
          <div className="row" key={i}>
            <small>{String(i + 1).padStart(2, "0")}</small>
            {ids.map((id, k) => {
              const step = plan.groups[i][k];
              const blocked =
                !!board &&
                g.edges.some(
                  (e) => e.to === id && pos(e.from) >= (board.verified ?? 0),
                );
              return (
                <button
                  key={id}
                  title={step.task + " " + status(id)}
                  aria-pressed={id === active}
                  onClick={() => select(id)}
                  className={
                    (id === active ? "chosen " : "") +
                    (g.critical.includes(id) ? "chain" : "")
                  }
                >
                  {i < (board?.verified ?? 0) ? (
                    <Check />
                  ) : blocked ? (
                    <LockKeyhole />
                  ) : null}
                  <b>#{id}</b>
                  <span>{step.task}</span>
                </button>
              );
            })}
          </div>
        ))}
      </div>
      <div className="nodeInfo">
        <small>
          #{active} · {board?.live?.[stage]?.[slot] ?? item.author.model}{" "}
          {status(active)}
        </small>
        <div>{item.task}</div>
        {!links.length && (
          <small>{t("Нет зависимостей", "No dependencies")}</small>
        )}
        {links.map((e) => (
          <button
            key={e.from + "-" + e.to}
            onClick={() => select(e.from === active ? e.to : e.from)}
          >
            <code>
              #{e.from} → #{e.to}
            </code>{" "}
            {reasons[e.reason]} {e.via}
          </button>
        ))}
      </div>
    </section>
  );
}
