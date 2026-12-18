import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDownToLine,
  Check,
  CircleDot,
  FileDown,
  RefreshCw,
  Square,
  Trash2,
} from "lucide-react";
import type { T } from "./Studio";
type Session = {
  recording: boolean;
  count: number;
  limit: number;
  failed: boolean;
};
type Update = { version: string; enabled: boolean; pending?: string };
const log = (op: string) => invoke<Session>("test_session", { op });
const software = (op: string) => invoke<Update>("software_update", { op });

export function useMaintenance() {
  const [session, set] = useState<Session>(),
    [release, display] = useState<Update>(),
    [checking, wait] = useState(false),
    [issue, warn] = useState(""),
    [checked, time] = useState("");
  const running = useRef(false);
  async function check(op: string) {
    if (running.current) return;
    running.current = true;
    wait(true);
    warn("");
    try {
      const result = await software(op);
      display(result);
      time(
        (op === "check" || op === "auto") && result.enabled
          ? new Date().toLocaleTimeString()
          : "",
      );
    } catch (e) {
      warn(String(e));
    } finally {
      running.current = false;
      wait(false);
    }
  }
  useEffect(() => {
    void log("status")
      .then(set)
      .catch(() => {});
    void software("status")
      .then(display)
      .catch((e) => warn(String(e)));
    const initial = setTimeout(() => void check("auto"), 3000);
    const periodic = setInterval(() => void check("auto"), 6 * 60 * 60 * 1000);
    return () => {
      clearTimeout(initial);
      clearInterval(periodic);
    };
  }, []);
  useEffect(() => {
    if (!session?.recording) return;
    let active = true;
    function signal(op: string) {
      void log(op)
        .then((v) => {
          if (active) set(v);
        })
        .catch(() => {});
    }
    const js = () => signal("ui_error"),
      promise = () => signal("ui_rejection");
    window.addEventListener("error", js);
    window.addEventListener("unhandledrejection", promise);
    const tick = setInterval(() => signal("status"), 2500);
    return () => {
      active = false;
      clearInterval(tick);
      window.removeEventListener("error", js);
      window.removeEventListener("unhandledrejection", promise);
    };
  }, [session?.recording]);
  return { session, set, release, checking, issue, checked, check };
}
type Service = ReturnType<typeof useMaintenance>;
export function Maintenance({ service, t }: { service: Service; t: T }) {
  const {
    session: s,
    set,
    release: r,
    checking,
    issue,
    checked,
    check,
  } = service;
  const [busy, wait] = useState(false),
    [error, fail] = useState(""),
    [saved, ok] = useState(false),
    [confirm, ask] = useState("");
  async function act(op: string) {
    if (busy) return;
    if ((op === "clear" || op === "replace") && confirm !== op) {
      ask(op);
      return;
    }
    wait(true);
    fail("");
    ok(false);
    ask("");
    try {
      if (op === "export") {
        ok(!!(await invoke("test_session", { op })));
      } else set(await log(op));
    } catch (e) {
      fail(String(e));
    } finally {
      wait(false);
    }
  }
  return (
    <div className="maintenance">
      <section>
        <div className="row">
          <ArrowDownToLine />
          <b>AXIOM {r?.version}</b>
          <span className="grow" />
          <button
            disabled={checking || !r?.enabled}
            onClick={() => check("check")}
          >
            <RefreshCw className={checking ? "rotor" : ""} />
            {checking
              ? t("Проверяю…", "Checking…")
              : t("Проверить обновления", "Check updates")}
          </button>
        </div>
        <label>
          <input
            type="checkbox"
            checked={r?.enabled ?? false}
            disabled={!r || checking}
            onChange={() => check(r?.enabled ? "disable" : "enable")}
          />
          {t(
            "Обновлять из GitHub автоматически",
            "Update automatically from GitHub",
          )}
        </label>
        {issue ? (
          <small className="warning">{issue}</small>
        ) : r?.pending ? (
          <div className="maintenance-ready">
            <Check />
            {t("Подпись проверена. Версия ", "Signature verified. Version ")}
            {r.pending}
            {t(
              " установится при следующем запуске.",
              " will install on next launch.",
            )}
          </div>
        ) : (
          checked && (
            <small>
              {t("Установлена актуальная версия", "Up to date")} · {checked}
            </small>
          )
        )}
        <small>
          {t(
            "Проверка при открытии и каждые 6 часов. Новая версия устанавливается после закрытия и повторного запуска. Данные и настройки сохраняются.",
            "Checks on launch and every 6 hours. Updates install when you close and reopen the app. Your data and settings stay in place.",
          )}
        </small>
      </section>
      <section>
        <div className="row">
          <CircleDot className={s?.recording ? "record-on" : ""} />
          <b>{t("Тестовая сессия", "Test session")}</b>
          <span className="grow" />
          {s && (
            <small>
              {s.recording
                ? t("Запись", "Recording")
                : s.count
                  ? t("Последняя сессия", "Last session")
                  : t("Выключено", "Off")}{" "}
              · {s.count} / {s.limit}
            </small>
          )}
        </div>
        <small>
          {t(
            "В отчёте будут этапы, время, проверки, токены и категории ошибок. Без кода, переписки, путей, имён аккаунтов и ключей. Файл остаётся на компьютере.",
            "Records stages, timings, checks, tokens and error categories. No code, chat, paths, account names or keys. The file stays on this device.",
          )}
        </small>
        <div className="row">
          {s?.recording ? (
            <button onClick={() => act("stop")} disabled={busy}>
              <Square />
              {t("Остановить запись", "Stop recording")}
            </button>
          ) : (
            <button
              className="primary"
              onClick={() => act(s?.count ? "replace" : "start")}
              disabled={!s || busy}
            >
              <CircleDot />
              {t("Начать запись", "Start recording")}
            </button>
          )}
          {!!s?.count && (
            <>
              <button disabled={busy} onClick={() => act("export")}>
                <FileDown />
                {t("Сохранить отчёт", "Save report")}
              </button>
              {!s.recording && (
                <button disabled={busy} onClick={() => act("clear")}>
                  <Trash2 />
                  {t("Очистить", "Clear")}
                </button>
              )}
            </>
          )}
        </div>
        {confirm && (
          <div className="row">
            <small>
              {confirm === "replace"
                ? t(
                    "Предыдущая запись будет заменена.",
                    "Replaces the last recording.",
                  )
                : t("Удалить локальную запись?", "Delete the local recording?")}
            </small>
            <button onClick={() => act(confirm)}>
              {t("Подтвердить", "Confirm")}
            </button>
            <button onClick={() => ask("")}>{t("Отмена", "Cancel")}</button>
          </div>
        )}
        {saved && (
          <small className="maintenance-ready">
            <Check />
            {t(
              "Отчёт сохранён. Перед отправкой его можно открыть в текстовом редакторе.",
              "Report saved. You can inspect the file in a text editor before sharing.",
            )}
          </small>
        )}
        {s?.failed && (
          <small className="warning">
            {t(
              "Запись остановлена. Проверьте место на диске.",
              "Recording stopped. Check disk space.",
            )}
          </small>
        )}
        {s && s.count >= s.limit && (
          <small className="warning">
            {t(
              "Достигнут предел записи. Сохраните отчёт.",
              "Recording limit reached. Save your report.",
            )}
          </small>
        )}
        {error && <small className="warning">{error}</small>}
      </section>
    </div>
  );
}
