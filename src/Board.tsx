import { LeadPanel, type LeadReport } from "./Lead";
import { Choices, type PickInfo } from "./Director";
import { AcceptancePanel, type Policy, type Progress } from "./Acceptance";
import { PlanChanges } from "./Decisions";
import { TaskGraph } from "./Architecture";
import { RunDetails } from "./Teamwork";
import { Checkpoints, Decisions, type Decision, type Gate } from "./Continuity";
import { RouteView, type Route } from "./Routing";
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
  road?: {
    id: string;
    index: number;
    count: number;
    control?: string;
    deadline: number;
  };
  id: string;
  interval?: number;
  route?: Route;
  graph?: boolean;
  replan?: boolean;
  acceptance?: Policy | null;
  authors?: import("./Authors").Author[];
  run_limit?: number;
  planner: string;
  project: string;
  task: string;
  steps: string;
  minutes: number;
  reserve: number;
  reviewer: string;
  peer?: string;
  alternates?: string[];
  compact?: boolean;
  check: string;
  budget: number;
  demo: boolean;
  parallel: boolean;
  retry: number;
};
export type Meta = {
  picks?: PickInfo[];
  lead?: LeadReport;
  control_result?: string;
  control_log?: string;
  adjusted?: Route;
  accept?: Progress;
  splits?: {
    wave: number;
    at: number;
    first: number;
    second: number;
    reason: string;
    via: string;
    discarded: string;
  }[];
  verified?: number;
  sent_bytes?: number;
  full_bytes?: number;
  switches?: {
    at: number;
    wave: number;
    slot: number;
    from: string;
    to: string;
    old_price: number;
    new_price: number;
  }[];
  receipts?: { model: string; cost: number; bytes: number; tokens: number }[];
  live?: string[][];
  prior_cost?: number;
  prior_runs?: number;
  pending?: string[];
  reused?: string[];
  tree_bytes?: number;
  free_bytes?: number;
  gates?: Gate[];
  decisions?: Decision[];
  baseline_passed?: boolean;
  safe_id?: string;
  spec: Spec;
  events: string[];
  waves: string[][];
  agents: string[];
  cursor: number;
  verification: string;
  attempts: number;
};
type Agent = {
  engine_model: string;
  payout?: { cost: number };
  metadata?: {
    files?: string[];
    cacheHit?: boolean;
    partial?: string[];
    original?: number;
    packed?: number;
  };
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
  const polling =
    active &&
    (!agent || !["done", "error", "interrupted"].includes(agent.stage));
  useEffect(() => {
    let valid = true;
    const refresh = () =>
      invoke<{ job: Agent }>("detail", { id })
        .then((r) => {
          if (valid) set(r.job);
        })
        .catch(() => {});
    refresh();
    const timer = polling ? setInterval(refresh, 1800) : undefined;
    return () => {
      valid = false;
      clearInterval(timer);
    };
  }, [id, polling]);
  if (!agent) return null;
  return (
    <div className="agent">
      <button onClick={() => expand(!expanded)}>
        {agent.mode === "plan" ? <Workflow /> : <Network />}
        <b>
          {agent.mode === "plan"
            ? t("План · ", "Plan · ") + (agent.engine_model || "Codex")
            : (demo
                ? t("Демо ", "Demo ")
                : (agent.engine_model || "Codex") + " ") + id.slice(-2)}
        </b>
        <span>{agent.task}</span>
        <div className="grow" />
        <small>
          {!active && agent.stage === "codex" ? "interrupted" : agent.stage} ·{" "}
          {agent.tokens.toLocaleString()}
          {agent.metadata?.cacheHit
            ? t(" · кеш", " · cached")
            : agent.payout?.cost != null
              ? " · $" + (agent.payout.cost / 1e6).toFixed(4)
              : ""}
        </small>
      </button>
      {expanded && (
        <section>
          <p>{agent.task}</p>
          {agent.metadata?.files && (
            <code>{agent.metadata.files.join(" · ")}</code>
          )}
          {!!agent.metadata?.partial?.length && (
            <p>
              {t("Фрагменты", "Excerpts")} · {agent.metadata.partial.join(", ")}{" "}
              · {agent.metadata.original} → {agent.metadata.packed} B
            </p>
          )}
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
  cost,
  held,
}: {
  t: T;
  cost: number;
  held: number;
  board: Meta;
  active: boolean;
}) {
  const [all, expand] = useState(false);
  const cumulative = cost + (board.prior_cost ?? 0);
  return (
    <section className="board">
      <div className="row">
        <Network />
        <b>
          {board.spec.road
            ? t("Миссия", "Mission") +
              " " +
              (board.spec.road.index + 1) +
              "/" +
              board.spec.road.count
            : t("Команда", "Team")}
        </b>
        <div className="grow" />
        <small>
          {board.spec.check} · {board.attempts}/{board.spec.retry}{" "}
          {t("повторов", "retries")}
        </small>
        <Clock3 />
        {board.spec.road
          ? t("до ", "until ") +
            new Date(board.spec.road.deadline).toLocaleTimeString()
          : board.spec.minutes + " min"}
      </div>
      {!!board.lead?.status && (
        <LeadPanel
          key={board.spec.id}
          t={t}
          active={active}
          path={board.spec.project}
          report={board.lead}
        />
      )}
      {board.control_result && (
        <details open={board.control_result !== "passed"}>
          <summary
            className={board.control_result !== "passed" ? "warning" : ""}
          >
            {t("Итоговая проверка", "Final check")} · {board.spec.road?.control}{" "}
            ·{" "}
            {board.control_result === "passed"
              ? "✓"
              : board.control_result === "failed"
                ? t("ошибка", "failed")
                : t("не подтверждена", "unconfirmed")}
          </summary>
          <pre>{board.control_log}</pre>
        </details>
      )}
      {!!board.picks?.length && (
        <div className="director">
          <b>{t("Решения оркестратора", "Orchestrator decisions")}</b>
          <Choices items={board.picks.map((pick) => ({ pick }))} t={t} />
        </div>
      )}
      {!board.spec.demo && board.spec.run_limit != null && (
        <div className="runmeter">
          <small>
            API · ${(cumulative / 1e6).toFixed(4)} / $
            {(board.spec.run_limit / 1e6).toFixed(2)}
            {held > 0 &&
              " · " + t("резерв", "held") + " $" + (held / 1e6).toFixed(4)}
          </small>
          <progress
            max={Math.max(1, board.spec.run_limit)}
            value={cumulative + held}
          />
        </div>
      )}
      {!!board.prior_runs && (
        <small>
          {t("До запуска", "Prior runs")} ·{" "}
          {"$" + ((board.prior_cost ?? 0) / 1e6).toFixed(4)} ·{" "}
          {t("этот запуск", "current run")} {"$" + (cost / 1e6).toFixed(4)}
        </small>
      )}
      {!!board.reused?.length && (
        <small>
          {t(
            "Готовых патчей без повторного вызова",
            "Patches reused without another request",
          )}{" "}
          · {board.reused.length}
        </small>
      )}
      {!board.spec.demo && !!board.free_bytes && (
        <details>
          <summary>
            {t("Рабочие копии", "Working copies")} · ≈{" "}
            {Math.ceil((board.tree_bytes ?? 0) / 1048576)} MiB{" "}
            {t("на копию", "per copy")}
          </summary>
          <small>
            {t("Свободно перед созданием копий", "Free before checkout")} ·{" "}
            {(board.free_bytes / 1073741824).toFixed(2)} GiB.{" "}
            {t(
              "Оценка по файлам Git без зависимостей и результатов сборки. Старые копии сохраняются.",
              "Estimate from tracked files, excluding dependencies and build output. Earlier copies are kept.",
            )}
          </small>
        </details>
      )}
      {!board.spec.demo && board.gates && (
        <Checkpoints t={t} active={active} board={board} />
      )}
      {!board.spec.demo && <Decisions board={board} t={t} active={active} />}
      <AcceptancePanel t={t} board={board} />
      <RunDetails t={t} board={board} />
      <PlanChanges t={t} board={board} />
      {board.spec.route?.graph && (
        <TaskGraph
          t={t}
          plan={board.adjusted ?? board.spec.route}
          board={board}
        />
      )}
      {board.spec.route && (
        <details>
          <summary>{t("Как выбрана команда", "Team selection")}</summary>
          <RouteView plan={board.spec.route} t={t} />
        </details>
      )}
      {board.waves.map((group, i) => (
        <div
          className={
            "wave " +
            (i < board.cursor ? "past" : i === board.cursor ? "present" : "")
          }
          key={i}
        >
          <b>{i < board.cursor ? <Check /> : i + 1}</b>
          <span>
            {group.map((step, k) => (
              <div key={k}>
                {board.spec.road && board.live?.[i]?.[k] ? (
                  <strong>{board.live[i][k]} · </strong>
                ) : board.spec.route ? (
                  <strong>
                    {board.live?.[i]?.[k] ??
                      (board.adjusted ?? board.spec.route).groups[i]?.[k]
                        ?.author.model}{" "}
                    ·{" "}
                  </strong>
                ) : (
                  board.spec.authors?.[k] && (
                    <strong>{board.spec.authors[k].model} · </strong>
                  )
                )}
                {step}
              </div>
            ))}
          </span>
        </div>
      ))}
      {board.agents.length > 6 && (
        <button onClick={() => expand(!all)}>
          {all
            ? t("Свернуть историю", "Collapse")
            : t("Все исполнители", "All workers") + " · " + board.agents.length}
        </button>
      )}
      {(all ? board.agents : board.agents.slice(-6)).map((id) => (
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
