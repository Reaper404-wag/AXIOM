import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Check,
  Play,
  Send,
  Network,
  Workflow,
  Clock3,
  ArrowRight,
} from "lucide-react";
import { Rich, T } from "./Studio";

export type Spec = {
  planner: string;
  project: string;
  task: string;
  steps: string;
  minutes: number;
  reserve: number;
  reviewer: string;
  check: string;
  budget: number;
  demo: boolean;
  parallel: boolean;
  retry: number;
};
export type Meta = {
  spec: Spec;
  events: string[];
  waves: string[][];
  agents: string[];
  cursor: number;
  verification: string;
  attempts: number;
};
type Agent = {
  id: string;
  stage: string;
  mode: string;
  task: string;
  answer: string;
  tokens: number;
  diff: string;
  cached: number;
  messages: string[];
  work: string;
  error: string;
};
export function Feedback({ id, t }: { id: string; t: T }) {
  const [text, set] = useState(""),
    [status, info] = useState("");
  return (
    <>
      <form
        className="row steer"
        onSubmit={(e) => {
          e.preventDefault();
          invoke("steer", { id, text })
            .then(() => {
              set("");
              info(t("В очереди на отправку", "Queued"));
            })
            .catch((e) => info(String(e)));
        }}
      >
        <input
          maxLength={2200}
          placeholder={t("Уточнить задачу агенту…", "Steer this agent…")}
          value={text}
          onChange={(e) => set(e.target.value)}
        />
        <button disabled={!text.trim()}>
          <Send />
        </button>
      </form>
      {status && <small>{status}</small>}
    </>
  );
}
function AgentRow({
  id,
  t,
  active,
  demo,
}: {
  demo: boolean;
  id: string;
  t: T;
  active: boolean;
}) {
  const [agent, set] = useState<Agent>(),
    [expanded, expand] = useState(false);
  useEffect(() => {
    let valid = true;
    const refresh = () =>
      invoke<{ job: Agent }>("detail", { id })
        .then((r) => {
          if (valid) set(r.job);
        })
        .catch(() => {});
    refresh();
    const timer = active ? setInterval(refresh, 1800) : undefined;
    return () => {
      valid = false;
      clearInterval(timer);
    };
  }, [id, active]);
  if (!agent) return null;
  return (
    <div className="agent">
      <button onClick={() => expand(!expanded)}>
        {agent.mode === "plan" ? <Workflow /> : <Network />}
        <b>
          {agent.mode === "plan"
            ? t("Координатор", "Planner")
            : (demo ? t("Демо ", "Demo ") : "Codex ") + id.slice(-2)}
        </b>
        <span>{agent.task}</span>
        <div className="grow" />
        <small>
          {!active && agent.stage === "codex" ? "interrupted" : agent.stage} ·{" "}
          {agent.tokens.toLocaleString()}
        </small>
      </button>
      {expanded && (
        <section>
          <p>{agent.task}</p>
          {active && agent.stage === "codex" && <Feedback id={id} t={t} />}
          {agent.messages?.map((s, i) => (
            <p key={i}>↳ {s}</p>
          ))}
          <Rich value={agent.answer} />
          {agent.error && <p className="warning">{agent.error}</p>}
          {agent.diff && <pre>{agent.diff}</pre>}
          <code>{agent.work}</code>
        </section>
      )}
    </div>
  );
}
export function Board({
  t,
  board,
  active,
}: {
  t: T;
  board: Meta;
  active: boolean;
}) {
  return (
    <section className="board">
      <div className="row">
        <Network />
        <b>{t("Команда", "Team")}</b>
        <div className="grow" />
        <small>
          {board.spec.check} · {board.attempts}/{board.spec.retry}{" "}
          {t("повторов", "retries")}
        </small>
        <Clock3 />
        {board.spec.minutes} min
      </div>
      {board.waves.map((group, i) => (
        <div
          className={
            "wave " +
            (i < board.cursor ? "past" : i === board.cursor ? "present" : "")
          }
          key={i}
        >
          <b>{i < board.cursor ? <Check /> : i + 1}</b>
          <span>{group.join("  /  ")}</span>
        </div>
      ))}
      {board.agents.map((id) => (
        <AgentRow
          demo={board.spec.demo}
          key={id}
          id={id}
          t={t}
          active={active}
        />
      ))}
      <details>
        <summary>
          {t("Журнал", "Log")} · {board.events.length}
        </summary>
        <pre>{board.events.join("\n")}</pre>
      </details>
      {board.verification && (
        <details open>
          <summary>{t("Проверка", "Verification")}</summary>
          <pre>{board.verification}</pre>
        </details>
      )}
    </section>
  );
}
