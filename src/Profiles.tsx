import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Copy, Plus, RefreshCw, Save, Trash2 } from "lucide-react";
import type { T } from "./Studio";
type Profile = {
  id: string;
  name: string;
  kind: string;
  enabled: boolean;
  status: string;
  margin: number;
  login: string;
  logout: string;
  open: string;
  meter?: {
    plan: string;
    windows: { left: number; minutes?: number; reset?: number }[];
  };
};
type Props = { project: string; t: T; reserve: number };

function CopyText({ text, label }: { text: string; label: string }) {
  const [done, set] = useState(false),
    [manual, show] = useState(false);
  return (
    <>
      <button
        onClick={async () => {
          try {
            await navigator.clipboard.writeText(text);
            set(true);
            setTimeout(() => set(false), 2000);
          } catch {
            show(true);
          }
        }}
      >
        {done ? <Check /> : <Copy />}
        {label}
      </button>
      {manual && <pre>{text}</pre>}
    </>
  );
}
export function Profiles({ project, t, reserve }: Props) {
  const [rows, set] = useState<Profile[]>([]),
    [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [name, write] = useState(""),
    [kind, choose] = useState("codex"),
    [remove, ask] = useState(""),
    [time, stamp] = useState("");
  async function act(op: string, id = "") {
    if (busy) return;
    wait(true);
    fail("");
    ask("");
    try {
      const next = await invoke<Profile[]>("profiles", {
        project,
        op,
        id,
        kind,
        name: name.trim(),
        reserve,
      });
      set(next);
      if (op === "add") write("");
      stamp(
        ["refresh", "enable", "disable"].includes(op)
          ? new Date().toLocaleTimeString()
          : "",
      );
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  useEffect(() => {
    void act("list");
  }, [project]);
  const status: Record<string, string> = {
    idle: t("Нет замера", "Not checked"),
    offline: t("Проверьте вход и CLI", "Check login and CLI"),
    changed: t(
      "Вход изменился. Отключите и разрешите заново.",
      "Account changed. Disable and enable again.",
    ),
    low: t("В резерве", "Reserved"),
    duplicate: t("Повтор входа", "Duplicate login"),
    unknown: t("Квота неизвестна", "Unknown quota"),
    monitor: t("Мониторинг", "Monitoring"),
    ready: t("Есть запас", "Headroom available"),
  };
  return (
    <div className="profiles">
      <div className="row">
        <b>{t("Подписки", "Subscriptions")}</b>
        <span className="grow" />
        <small>{time}</small>
        <button disabled={busy} onClick={() => act("refresh")}>
          <RefreshCw className={busy ? "rotor" : ""} />
          {t("Проверить квоты", "Check quotas")}
        </button>
      </div>
      <small>
        {project ||
          t(
            "Откройте проект, чтобы разрешить ему профили.",
            "Open a project to enable profiles.",
          )}
      </small>
      <p>
        {t(
          "AXIOM подбирает профиль Codex по типу задачи, расходу и доступной квоте. Резерв",
          "Codex routing considers task type, usage and available quota. Reserve",
        )}{" "}
        {reserve}%.{" "}
        {t(
          "Квота обновляется с задержкой. Указан дополнительный запас для правок.",
          "Updates can lag. Extra headroom shown for edits.",
        )}
      </p>
      {rows.map((p) => (
        <article key={p.id} className="profile-card">
          <div className="row">
            <b>{p.name}</b>
            <small>
              {p.kind === "codex" ? "ChatGPT" : "Claude Code"} ·{" "}
              {p.meter?.plan || "—"}
            </small>
            <span className="grow" />
            {p.kind === "codex" && (
              <label className="consent">
                <input
                  type="checkbox"
                  checked={p.enabled}
                  disabled={busy || !project}
                  onChange={() => act(p.enabled ? "disable" : "enable", p.id)}
                />
                {t("В проекте", "In project")}
              </label>
            )}
          </div>
          <div className="row">
            <small
              className={
                ["changed", "low", "duplicate", "offline"].includes(p.status)
                  ? "warning"
                  : ""
              }
            >
              {status[p.status]}
            </small>
            <span className="grow" />
            {p.kind === "codex" && (
              <small>
                +{p.margin} {t("п.п. запаса", "pp headroom")}
              </small>
            )}
          </div>
          {p.meter?.windows.map((w, i) => (
            <div className="quota-window" key={i}>
              <span>
                {w.minutes
                  ? w.minutes % 1440 === 0
                    ? w.minutes / 1440 + t(" д", " d")
                    : w.minutes % 60 === 0
                      ? w.minutes / 60 + t(" ч", " h")
                      : w.minutes + t(" мин", " min")
                  : "#" + (i + 1)}
              </span>
              <progress max={100} value={w.left} />
              <b>{w.left}%</b>
              <small>
                {w.reset
                  ? t("Сброс ", "Resets ") +
                    new Date(w.reset * 1000).toLocaleString()
                  : "—"}
              </small>
            </div>
          ))}
          <details>
            <summary>
              {t("Вход через PowerShell", "Sign in via PowerShell")}
            </summary>
            <p>
              {t(
                "Скопируйте команду, выполните в PowerShell и войдите в официальном клиенте. Проверьте квоты.",
                "Run the copied command in PowerShell, sign in with the official CLI and check quotas.",
              )}
            </p>
            <CopyText
              text={p.login}
              label={t("Команда входа", "Copy login command")}
            />
            {p.id !== "default" && (
              <CopyText
                text={p.logout}
                label={t("Команда выхода", "Copy logout command")}
              />
            )}
            {p.kind === "claude" && (
              <>
                <p>
                  {t(
                    "Для обновления квот запустите Claude Code этой командой из папки проекта. Данные доступны после ответа. Через пять минут без обновления показания скрываются. Исполнитель Claude в AXIOM использует отдельный API.",
                    "Launch Claude Code with this command from your project. Quotas appear after a response and expire after five minutes. The Claude worker uses a separate API.",
                  )}
                </p>
                <CopyText
                  text={p.open}
                  label={t(
                    "Команда запуска Claude",
                    "Copy Claude launch command",
                  )}
                />
              </>
            )}
            {p.id !== "default" &&
              (remove === p.id ? (
                <div className="warning">
                  {t(
                    "Отвязать от всех проектов? Локальные данные CLI сохранятся. Для выхода сначала выполните logout в клиенте.",
                    "Remove from all projects? CLI data stays on disk. Sign out in the client first to end the session.",
                  )}
                  <button disabled={busy} onClick={() => act("remove", p.id)}>
                    {t("Отвязать", "Unlink")}
                  </button>
                </div>
              ) : (
                <button disabled={busy} onClick={() => ask(p.id)}>
                  <Trash2 />
                  {t("Отвязать", "Unlink")}
                </button>
              ))}
          </details>
        </article>
      ))}
      <div className="row">
        <select value={kind} onChange={(e) => choose(e.target.value)}>
          <option value="codex">Codex</option>
          <option value="claude">Claude Code</option>
        </select>
        <input
          value={name}
          maxLength={36}
          placeholder={t("Метка профиля", "Profile name")}
          onChange={(e) => write(e.target.value)}
        />
        <button
          disabled={busy || !name.trim() || rows.length >= 9}
          onClick={() => act("add")}
        >
          <Plus />
          {t("Добавить", "Add")}
        </button>
      </div>
      {error && (
        <p role="alert" className="warning">
          {error}
        </p>
      )}
      <small>
        {t(
          "Профили используют отдельные каталоги клиента. Разрешайте доступ только доверенным аккаунтам. Тариф и остатки определяются по данным CLI.",
          "Profiles use separate CLI directories. Only allow trusted accounts. Plan and remaining quota come from the CLI.",
        )}
      </small>
    </div>
  );
}
type Turn = {
  task: string;
  state: string;
  base: string;
  mission?: number;
  missions?: number;
  verified?: number;
  step: number;
  check?: string;
  failed?: boolean;
  next?: string;
  clarifications: string[];
  report: string;
  files: string[];
};
type RecordSet = {
  note: string;
  share: boolean;
  enabled: boolean;
  turns: Turn[];
};
export function Handoff({ project, t }: Pick<Props, "project" | "t">) {
  const [data, set] = useState<RecordSet>(),
    [note, write] = useState(""),
    [share, toggle] = useState(false),
    [error, fail] = useState(""),
    [saved, ok] = useState(false),
    [confirm, ask] = useState(false);
  async function act(op: string) {
    fail("");
    ask(false);
    ok(false);
    try {
      const v = await invoke<RecordSet>("project_handoff", {
        project,
        op,
        note,
        share,
      });
      set(v);
      toggle(v.share);
      write(v.note);
      ok(op === "save");
    } catch (e) {
      fail(String(e));
    }
  }
  useEffect(() => {
    if (project) void act("load");
  }, [project]);
  if (!data) return <small>{error}</small>;
  const summary = [
    project,
    note,
    ...data.turns.map((r) =>
      [
        r.task,
        r.state + " · " + r.base,
        r.mission
          ? "#" + r.mission + "/" + r.missions + " · " + (r.verified || 0)
          : "",
        r.check,
        r.next,
        ...r.clarifications,
        r.report,
        r.files.join(", "),
      ]
        .filter(Boolean)
        .join("\n"),
    ),
  ]
    .filter(Boolean)
    .join("\n\n");
  return (
    <section className="profiles handoff">
      <h3>{t("Контекст диалога", "Conversation context")}</h3>
      <small>
        {t(
          "Внутри миссии цель и прогресс переходят между профилями автоматически. Для новых задач можно подключить последние три записи этого проекта.",
          "Goals and progress follow profile changes within a mission. You can also include the last three project entries in new tasks.",
        )}
      </small>
      {!data.enabled && (
        <div className="warning">
          {t(
            "Опыт проекта отключён. Передача диалога приостановлена.",
            "Project learning is off. Conversation sharing is paused.",
          )}
        </div>
      )}
      <textarea
        value={note}
        maxLength={1800}
        placeholder={t(
          "Что важно сохранить для следующей задачи? Без секретов.",
          "Notes for the next task. Avoid secrets.",
        )}
        onChange={(e) => {
          write(e.target.value);
          ok(false);
        }}
      />
      {data.turns.map((r, i) => (
        <details key={i}>
          <summary>
            {r.task.slice(0, 100)} · {r.state}
          </summary>
          <small>
            {r.base}{" "}
            {r.mission
              ? " · " + t("Миссия ", "Mission ") + r.mission + "/" + r.missions
              : ""}{" "}
            {r.verified != null &&
              " · " +
                t("Проверено шагов ", "Verified steps ") +
                r.verified}{" "}
            {r.check} {r.failed && t(" · сбой", " · failed")}
          </small>
          {r.next && (
            <div>
              {t("Далее", "Next")} · {r.next}
            </div>
          )}
          <div>{r.files.join(" · ")}</div>
          {r.clarifications.map((m, i) => (
            <p key={i}>{m}</p>
          ))}
          <p>{r.report}</p>
        </details>
      ))}
      <label className="consent">
        <input
          type="checkbox"
          checked={share}
          disabled={!data.enabled}
          onChange={() => {
            toggle(!share);
            ok(false);
          }}
        />
        {t(
          "Добавлять заметку и историю в новые запросы Codex этого проекта. Все разрешённые профили смогут их получить.",
          "Include notes and history in new Codex requests for this project. Any enabled profile may receive them.",
        )}
      </label>
      <div className="row">
        <button onClick={() => act("save")}>
          {saved ? <Check /> : <Save />}
          {t("Сохранить контекст", "Save context")}
        </button>
        <CopyText
          text={summary}
          label={t("Скопировать сводку", "Copy brief")}
        />
        <button onClick={() => (confirm ? act("clear") : ask(true))}>
          <Trash2 />
          {confirm
            ? t(
                "Очистить сводку? Задачи сохранятся",
                "Clear brief? Jobs remain",
              )
            : t("Очистить", "Clear")}
        </button>
      </div>
      {error && <div className="warning">{error}</div>}
    </section>
  );
}
