import React from "react";
import type { T } from "./Studio";
import type { Meta } from "./Board";
import { GitCompare, FileText } from "lucide-react";

type ReviewProps = {
  t: T;
  choices: string[];
  reviewer: string;
  peer: string;
  review: (m: string) => void;
  pair: (m: string) => void;
  compact: boolean;
  pack: (v: boolean) => void;
};
export function ReviewSettings({
  t,
  choices,
  reviewer,
  peer,
  review,
  pair,
  compact,
  pack,
}: ReviewProps) {
  const pool = ["Codex", ...choices];
  return (
    <section className="cadence">
      <div className="row">
        <GitCompare />
        <b>{t("Финальное ревью", "Final review")}</b>
      </div>
      <div className="formgrid">
        <label>
          {t("Ревьюер", "Reviewer")}
          <select
            value={reviewer}
            onChange={(e) => {
              review(e.target.value);
              pair("");
            }}
          >
            <option value="">{t("Вручную", "Manual")}</option>
            {pool.map((m) => (
              <option key={m}>{m}</option>
            ))}
          </select>
        </label>
        {reviewer && (
          <label>
            {t("Второе мнение", "Second opinion")}
            <select value={peer} onChange={(e) => pair(e.target.value)}>
              <option value="">{t("Без второго", "None")}</option>
              {pool
                .filter((m) => m !== reviewer)
                .map((m) => (
                  <option key={m}>{m}</option>
                ))}
            </select>
          </label>
        )}
      </div>
      {peer && (
        <small>
          {t(
            "Ревьюеры работают независимо. Каждый получает изменения остальных участников, включая общие файлы. Если для ревьюера нет чужих правок, его вызов пропускается.",
            "Reviewers work independently. Each receives others’ changes, including shared files. Reviewers with no other changes are skipped.",
          )}
        </small>
      )}
      {(reviewer === "Codex" || peer === "Codex") && (
        <small>
          {t(
            "Codex может читать всю рабочую копию. Расходуется лимит подписки.",
            "Codex can read the entire worktree and uses subscription quota.",
          )}
        </small>
      )}
      <label className="consent">
        <input
          type="checkbox"
          checked={compact}
          onChange={(e) => pack(e.target.checked)}
        />
        {t("Сокращать контекст исполнителей", "Compact worker context")}
      </label>
      {compact && (
        <small>
          {t(
            "Для больших файлов AXIOM ищет строки по словам задачи. Модели через API и Ollama смогут менять только показанные фрагменты. Если совпадений мало, может потребоваться полный файл. Для Codex сокращается история шагов.",
            "Large files are matched against task terms. API and Ollama workers can only edit visible excerpts. AXIOM falls back to full files when needed. Codex receives shorter step history.",
          )}
        </small>
      )}
    </section>
  );
}

export function ReviewConsent({
  t,
  reviewer,
  peer,
}: {
  t: T;
  reviewer: string;
  peer: string;
}) {
  if (!reviewer) return null;
  return (
    <span>
      {peer
        ? t(
            "Разрешаю передать задачу и патчи других участников на независимое ревью в ",
            "Share the goal and other contributors’ changes for independent review with ",
          )
        : t(
            "Разрешаю передать задачу и весь патч на ревью в ",
            "Share the goal and full patch for review with ",
          )}
      {[reviewer, peer].filter(Boolean).join(" + ")}.{" "}
    </span>
  );
}
const amount = (v: number) => "$" + (v / 1e6).toFixed(5);
const size = (n: number) => (n / 1024).toFixed(1) + " KiB";
export function RunDetails({ board: b, t }: { board: Meta; t: T }) {
  if (!b.switches?.length && !b.receipts?.length && !b.full_bytes) return null;
  return (
    <section className="gate">
      {!!b.switches?.length && (
        <details open>
          <summary>
            {t("Изменения плана", "Plan changes")} · {b.switches.length}
          </summary>
          {b.switches.map((s, i) => (
            <div key={i} className="decision">
              <span>
                {t("Этап", "Stage")} {s.wave + 1}.{s.slot + 1} · {s.from} →{" "}
                {s.to}
              </span>
              <small>
                {t("Пересчёт перед этапом", "Updated before stage")} {s.at + 1}{" "}
                · {amount(s.old_price)} → {amount(s.new_price)}
              </small>
            </div>
          ))}
        </details>
      )}
      {!!b.full_bytes && (
        <div className="decision">
          <div className="row">
            <FileText />
            {t("Запросы исполнителей", "Worker requests")} ·{" "}
            {size(b.full_bytes)} → {size(b.sent_bytes ?? 0)}
          </div>
          <small>
            {t(
              "Текст запросов API и Ollama за запуск, без попаданий в кеш. Разница в байтах не равна экономии токенов.",
              "API and Ollama request text for this run, excluding cache hits. Byte reduction differs from token savings.",
            )}
          </small>
        </div>
      )}
      {b.receipts?.map((r) => (
        <div key={r.model} className="decision">
          <span>
            ✓ {t("Ревью", "Review")} · {r.model}
          </span>
          <small>
            {size(r.bytes)} · {r.tokens.toLocaleString()}{" "}
            {t("токенов", "tokens")} ·{" "}
            {r.model === "Codex"
              ? t("подписка", "subscription")
              : amount(r.cost)}
          </small>
        </div>
      ))}
    </section>
  );
}
