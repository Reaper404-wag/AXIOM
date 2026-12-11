import React, { useEffect, useRef, useState, lazy, Suspense } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Code2,
  FolderTree,
  Search,
  GitBranch,
  History,
  TerminalSquare,
  Plus,
  X,
  FileCode,
  Save,
  RefreshCw,
  ChevronLeft,
  Send,
  GitCommitHorizontal,
  ArrowLeft,
  PanelLeft,
  FileText,
  Play,
} from "lucide-react";
import Markdown from "react-markdown";
import gfm from "remark-gfm";
const Code = lazy(() => import("./Code"));
const Shell = lazy(() => import("./Shell"));
export function Rich({ value }: { value: string }) {
  return (
    <div className="rich">
      <Markdown
        remarkPlugins={[gfm]}
        components={{
          img: () => null,
          a: ({ children, href }) => (
            <span title={href}>
              {children} {href && <code>{href}</code>}
            </span>
          ),
        }}
      >
        {value}
      </Markdown>
    </div>
  );
}
export type T = (ru: string, en: string) => string;
type Buffer = { value: string; base: string | null; rev: number };
type Props = {
  t: T;
  path: string;
  files: string[];
  selected: string;
  hide: () => void;
  refresh: () => void;
  attach: (s: string) => void;
  dirty: (d: boolean) => void;
};
export default function Studio({
  t,
  path,
  files,
  selected,
  hide,
  refresh,
  attach,
  dirty,
}: Props) {
  const [buffers, setBuffers] = useState<Record<string, Buffer>>({}),
    [name, pick] = useState(""),
    [tab, show] = useState("files"),
    [msg, info] = useState(""),
    [query, filter] = useState(""),
    [create, setCreate] = useState(false),
    [newName, setNew] = useState(""),
    [term, shell] = useState(false),
    [selection, select] = useState(""),
    [side, left] = useState(true),
    [preview, render] = useState(false);
  const [hits, results] = useState<
      { name: string; snippet: string; outline: string }[]
    >([]),
    [indexing, load] = useState(false),
    [stats, summary] = useState(""),
    [git, status] = useState<{ status: string; log: string; diff: string }>(),
    [message, setMessage] = useState(""),
    [versions, history] = useState<{ at: number; text: string }[]>([]);
  const [discard, ask] = useState(""),
    [saving, saveBusy] = useState(false);
  const current = buffers[name],
    pending = current && current.base !== current.value;
  const error = (e: unknown) => info(String(e));
  function focus(n: string) {
    pick(n);
    select("");
    render(false);
    info("");
    ask("");
  }
  async function open(n: string) {
    if (!n) return;
    if (!Object.hasOwn(buffers, n)) {
      const text = await invoke<string>("file", { path, name: n });
      setBuffers((all) =>
        Object.hasOwn(all, n)
          ? all
          : { ...all, [n]: { value: text, base: text, rev: 0 } },
      );
    }
    focus(n);
  }
  const edit = (value: string, bump = false) =>
    setBuffers((all) => ({
      ...all,
      [name]: { ...all[name], value, rev: all[name].rev + Number(bump) },
    }));
  function close(n: string) {
    if (buffers[n].base !== buffers[n].value && discard !== n) {
      ask(n);
      return;
    }
    const rest = { ...buffers };
    delete rest[n];
    setBuffers(rest);
    ask("");
    if (n === name) focus(Object.keys(rest)[0] || "");
  }
  function gitRefresh() {
    invoke<NonNullable<typeof git>>("git_info", { path })
      .then(status)
      .catch(error);
  }
  async function save() {
    if (!pending || saving) return;
    saveBusy(true);
    try {
      await invoke("save_file", {
        path,
        name,
        old: current.base,
        text: current.value,
      });
      setBuffers((all) => ({
        ...all,
        [name]: { ...all[name], base: current.value },
      }));
      info(t("Сохранено", "Saved"));
      refresh();
      if (tab === "git") gitRefresh();
      if (tab === "history") listVersions();
    } catch (e) {
      error(e);
    } finally {
      saveBusy(false);
    }
  }
  async function rebuild() {
    load(true);
    info("");
    try {
      const r = await invoke<{ files: number; hits: number; updated: number }>(
        "index",
        { path },
      );
      summary(
        t("Файлы", "Files") +
          " " +
          r.files +
          " · " +
          t("кеш", "cached") +
          " " +
          r.hits +
          " · Δ " +
          r.updated,
      );
      search();
    } catch (e) {
      error(e);
    } finally {
      load(false);
    }
  }
  function search() {
    invoke<typeof hits>("lookup", { path, query }).then(results).catch(error);
  }
  function listVersions() {
    history([]);
    if (name)
      invoke<typeof versions>("versions", { path, name })
        .then(history)
        .catch(error);
  }
  useEffect(() => {
    if (selected) open(selected).catch(error);
  }, [selected]);
  useEffect(() => {
    dirty(Object.values(buffers).some((b) => b.value !== b.base));
  }, [buffers]);
  useEffect(() => {
    if (tab === "history") listVersions();
    if (tab === "git") gitRefresh();
  }, [name, tab]);
  const tabs = [
    ["files", t("Файлы", "Files"), FolderTree],
    ["search", t("Индекс кода", "Code index"), Search],
    ["git", "Git", GitBranch],
    ["history", t("Версии", "Versions"), History],
  ] as const;
  return (
    <div className="studio">
      <div className="studiohead row">
        <button onClick={hide}>
          <ArrowLeft />
          {t("К задачам", "Tasks")}
        </button>
        <span className="path">{path}</span>
        <div className="grow" />
        <button onClick={() => shell(!term)} className={term ? "chosen" : ""}>
          <TerminalSquare />
          {t("Терминал", "Terminal")}
        </button>
        <button
          onClick={() => {
            attach(name + "\n" + (selection || current.value).slice(0, 6000));
            hide();
          }}
          disabled={!current}
        >
          <Send />
          {selection
            ? t("Передать выделение", "Send selection")
            : t("В контекст", "Attach code")}
        </button>
      </div>
      <div className="layout">
        <div className="rail">
          {tabs.map(([k, label, Icon]) => (
            <button
              key={k}
              className={tab === k && side ? "chosen" : ""}
              title={label}
              onClick={() => {
                if (tab === k) left(!side);
                else {
                  show(k);
                  left(true);
                }
              }}
            >
              <Icon />
            </button>
          ))}
        </div>
        {side && (
          <div className="filepane scroll">
            <div className="row">
              <b>{tabs.find((a) => a[0] === tab)?.[1]}</b>
              <div className="grow" />
              {tab === "files" && (
                <button
                  title={t("Новый файл", "New file")}
                  onClick={() => setCreate(!create)}
                >
                  <Plus />
                </button>
              )}
              <button
                onClick={() => {
                  refresh();
                  if (tab === "git") gitRefresh();
                  if (tab === "history") listVersions();
                  if (tab === "search") search();
                }}
              >
                <RefreshCw />
              </button>
            </div>
            {tab === "files" && (
              <>
                {create && (
                  <form
                    onSubmit={(e) => {
                      e.preventDefault();
                      const n = newName.trim();
                      if (
                        !n ||
                        files.includes(n) ||
                        Object.hasOwn(buffers, n) ||
                        n.includes("..") ||
                        n.includes(":")
                      )
                        return info(t("Недопустимый путь", "Invalid path"));
                      setBuffers({
                        ...buffers,
                        [n]: { value: "", base: null, rev: 0 },
                      });
                      focus(n);
                      setCreate(false);
                      setNew("");
                    }}
                  >
                    <input
                      autoFocus
                      value={newName}
                      placeholder="src/file.ts ↵"
                      onChange={(e) => setNew(e.target.value)}
                    />
                  </form>
                )}
                <input
                  placeholder={t("Поиск по пути", "Filter files")}
                  value={query}
                  onChange={(e) => filter(e.target.value)}
                />
                {files
                  .filter((f) => f.toLowerCase().includes(query.toLowerCase()))
                  .slice(0, 1200)
                  .map((f) => (
                    <button
                      title={f}
                      key={f}
                      className={name === f ? "chosen" : ""}
                      onClick={() => open(f).catch(error)}
                    >
                      <FileCode />
                      <span>{f}</span>
                    </button>
                  ))}
              </>
            )}
            {tab === "search" && (
              <>
                <p>
                  {t(
                    "Локальная копия текста и символов в SQLite. Обновляйте после изменений.",
                    "Local SQLite text and symbol index. Refresh after edits.",
                  )}
                </p>
                <button
                  disabled={indexing}
                  className="chosen"
                  onClick={rebuild}
                >
                  <RefreshCw />
                  {indexing ? "…" : t("Обновить индекс", "Reindex")}
                </button>
                <small>{stats}</small>
                <input
                  placeholder={t("Искать по коду ↵", "Search code ↵")}
                  value={query}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") search();
                  }}
                  onChange={(e) => filter(e.target.value)}
                />
                {hits.map((f) => (
                  <button
                    key={f.name}
                    className="hit"
                    onClick={() => open(f.name).catch(error)}
                  >
                    <b>{f.name}</b>
                    <small>{f.snippet}</small>
                  </button>
                ))}
              </>
            )}
            {tab === "history" && (
              <>
                <p>{name || t("Откройте файл", "Open file")}</p>
                {versions.length === 0 && (
                  <small>
                    {t(
                      "Здесь сохраняются 20 последних версий перед записью.",
                      "Up to 20 versions are kept before saving.",
                    )}
                  </small>
                )}
                {versions.map((v, i) => (
                  <button
                    key={i}
                    className="hit"
                    disabled={pending}
                    onClick={() => {
                      edit(v.text, true);
                      info(
                        t(
                          "Версия в редакторе. Сохраните для записи.",
                          "Version loaded. Save to persist.",
                        ),
                      );
                    }}
                  >
                    <b>{new Date(v.at).toLocaleString()}</b>
                    <small>{v.text.slice(0, 80)}</small>
                  </button>
                ))}
              </>
            )}
            {tab === "git" && (
              <>
                <pre>{git?.status}</pre>
                <pre>{git?.diff}</pre>
                <p>
                  {t(
                    "Коммит только открытого файла",
                    "Commit only active file",
                  )}
                </p>
                <code>{name}</code>
                <input
                  value={message}
                  onChange={(e) => setMessage(e.target.value)}
                  placeholder={t("Сообщение", "Commit message")}
                />
                <button
                  className="primary"
                  disabled={!message.trim() || pending || !current}
                  onClick={() =>
                    invoke<string>("commit_file", {
                      name,
                      text: current.value,
                      message,
                      path,
                    })
                      .then((r) => {
                        info(r);
                        setMessage("");
                        gitRefresh();
                        refresh();
                      })
                      .catch(error)
                  }
                >
                  <GitCommitHorizontal />
                  Commit
                </button>
                <pre>{git?.log}</pre>
              </>
            )}
          </div>
        )}
        <div className="editorpane">
          <div className="row editbar">
            <div className="row doclist grow">
              {Object.entries(buffers).map(([n, b]) => (
                <div
                  key={n}
                  className={"row doc " + (n === name ? "chosen" : "")}
                >
                  <button onClick={() => focus(n)} title={n}>
                    {b.base !== b.value ? "● " : ""}
                    {n.split("/").pop()}
                  </button>
                  <button disabled={saving} onClick={() => close(n)}>
                    <X />
                  </button>
                </div>
              ))}
            </div>
            {name.endsWith(".md") && (
              <button onClick={() => render(!preview)}>
                <FileText />
              </button>
            )}
            <button disabled={!pending || saving} title="Ctrl S" onClick={save}>
              <Save />
              {t("Сохранить", "Save")}
            </button>
          </div>
          {discard && (
            <div className="row alertline">
              {t("Закрыть без сохранения?", "Discard edits to")} {discard}
              <button onClick={() => close(discard)}>
                {t("Закрыть", "Close")}
              </button>
              <button onClick={() => ask("")}>{t("Отмена", "Cancel")}</button>
            </div>
          )}
          <div className="canvas">
            {current ? (
              preview ? (
                <div className="scroll reader">
                  <Rich value={current.value} />
                </div>
              ) : (
                <Suspense fallback="Monaco…">
                  <Code
                    key={name + current.rev}
                    name={name}
                    text={current.value}
                    change={edit}
                    select={select}
                    save={save}
                  />
                </Suspense>
              )
            ) : (
              <div className="codeempty">
                <Code2 size={40} />
                <h3>{t("Откройте файл из списка", "Choose a file")}</h3>
                <span>Ctrl S · Ctrl F · Ctrl Space</span>
              </div>
            )}
          </div>
          {msg && (
            <div className="alertline row">
              <span>{msg}</span>
              <button onClick={() => info("")}>
                <X />
              </button>
            </div>
          )}
          {term && (
            <div className="terminal">
              <div className="row">
                PowerShell ·{" "}
                {t("Команды выполняются на компьютере", "Local commands")}
                <div className="grow" />
                <button onClick={() => shell(false)}>
                  <X />
                </button>
              </div>
              <Suspense fallback="…">
                <Shell path={path} />
              </Suspense>
            </div>
          )}
          <div className="row strip">
            <span>{name || "AXIOM"}</span>
            <div className="grow" />
            UTF-8 · {current?.value.split("\n").length || 0}{" "}
            {t("строк", "lines")}
          </div>
        </div>
      </div>
    </div>
  );
}
