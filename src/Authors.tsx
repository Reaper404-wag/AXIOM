import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Plus, X, FileCode, Check, LockKeyhole } from "lucide-react";
import type { T } from "./Studio";

export type Author = { model: string; files: string[] };
type Item = { name: string; bytes: number | null };
export type Lane = Author & { preview?: Item[] };
export const initialLane = (): Lane => ({ model: "Codex", files: [] });
export function workerKeys(
  spec: {
    authors?: Author[];
    acceptance?: { model: string } | null;
    reviewer: string;
    peer?: string;
    alternates?: string[];
    planner: string;
    route?: import("./Routing").Route;
  },
  keys: Record<string, string>,
) {
  return Object.fromEntries(
    [
      spec.reviewer,
      spec.acceptance?.model === "Local" ? "" : spec.acceptance?.model || "",
      spec.peer || "",
      ...(spec.alternates ?? []),
      spec.planner,
      ...(spec.authors || []).map((a) => a.model),
      ...(spec.route?.groups.flat().map((s) => s.author.model) ?? []),
    ]
      .filter((m) => m && m !== "Codex")
      .map((m) => [m, keys[m] || ""]),
  );
}
export function Writer({
  lane,
  update,
  path,
  files,
  slot,
  t,
  models,
}: {
  lane: Lane;
  update: (x: Lane) => void;
  path: string;
  files: string[];
  slot: number;
  t: T;
  models: string[];
}) {
  const [entry, edit] = useState(""),
    [error, fail] = useState(""),
    [preview, open] = useState<{ name: string; body: string }>();
  const scoped = lane.model !== "Codex";
  const list = lane.files;
  const name = entry.trim().replaceAll("\\", "/");
  const change = (next: string[]) => {
    edit("");
    open(undefined);
    update({ ...lane, files: next, preview: undefined });
  };
  const valid = name && !list.includes(name) && list.length < 8;
  const choices = files
    .filter(
      (f) => !list.includes(f) && f.toLowerCase().includes(name.toLowerCase()),
    )
    .slice(0, 50);
  useEffect(() => {
    fail("");
    if (!scoped || !list.length || lane.preview || !path) return;
    let cancelled = false;
    invoke<Item[]>("inspect_scope", { path, files: list })
      .then((result) => {
        if (!cancelled) update({ ...lane, preview: result });
      })
      .catch((e) => {
        if (!cancelled) fail(String(e));
      });
    return () => {
      cancelled = true;
    };
  }, [path, lane.model, list]);
  return (
    <section className="writer">
      <div className="row">
        <b>
          {slot
            ? t("Параллельная задача", "Parallel task")
            : t("Основной исполнитель", "Primary worker")}
        </b>
        <select
          aria-label={
            slot
              ? t("Второй исполнитель", "Second worker")
              : t("Основной исполнитель", "Primary worker")
          }
          value={lane.model}
          onChange={(e) => {
            open(undefined);
            edit("");
            update({ model: e.target.value, files: [] });
          }}
        >
          {["Codex", ...models].map((m) => (
            <option key={m}>{m}</option>
          ))}
        </select>
      </div>
      {!scoped ? (
        <small>
          {t(
            "Рабочая копия проекта · Codex CLI",
            "Project worktree · Codex CLI",
          )}
        </small>
      ) : (
        <>
          <small>
            <LockKeyhole />
            {t("Только выбранные файлы", "Selected files only")} · {list.length}
            /8 ·{" "}
            {lane.preview
              ? (
                  lane.preview.reduce((s, f) => s + (f.bytes || 0), 0) / 1000
                ).toFixed(1)
              : "—"}
            /64 KB
          </small>
          <div className="row fileadd">
            <input
              aria-label={t("Путь к файлу", "File path")}
              list={"paths-" + slot}
              placeholder={t(
                "Найти файл или ввести новый путь",
                "Search files or enter a new path",
              )}
              value={entry}
              onChange={(e) => edit(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && valid) {
                  e.preventDefault();
                  change([...list, name]);
                }
              }}
            />
            <datalist id={"paths-" + slot}>
              {choices.map((n) => (
                <option key={n} value={n} />
              ))}
            </datalist>
            <button disabled={!valid} onClick={() => change([...list, name])}>
              <Plus />
              {t("Добавить", "Add")}
            </button>
          </div>
          {list.map((n) => {
            const item = lane.preview?.find((f) => f.name === n);
            return (
              <div key={n} className="row scopefile">
                <button
                  disabled={item?.bytes == null}
                  onClick={() => {
                    if (preview?.name === n) {
                      open(undefined);
                      return;
                    }
                    invoke<string>("file", { path, name: n })
                      .then((body) => open({ name: n, body }))
                      .catch((e) => fail(String(e)));
                  }}
                >
                  <FileCode />
                  <span>{n}</span>
                </button>
                <div className="grow" />
                {item && (
                  <small>
                    <Check />
                    {item.bytes === null
                      ? t("создать", "new")
                      : item.bytes + " B"}
                  </small>
                )}
                <button
                  aria-label={t("Убрать ", "Remove ") + n}
                  onClick={() => change(list.filter((x) => x !== n))}
                >
                  <X />
                </button>
              </div>
            );
          })}
          {preview && <pre>{preview.name + "\n" + preview.body}</pre>}
          {error && <p className="warning">{error}</p>}
        </>
      )}
    </section>
  );
}
