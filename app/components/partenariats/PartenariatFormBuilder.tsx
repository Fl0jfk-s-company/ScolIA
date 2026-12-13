"use client";

import {
  PARTENARIAT_QUESTION_TYPES,
  PARTENARIAT_QUESTION_TYPE_LABELS,
  type PartenariatFormDocument,
  type PartenariatFormQuestion,
  type PartenariatQuestionType,
} from "@/app/lib/partenariats-types";

const field = "w-full rounded-xl border border-slate-200 px-3 py-2 text-sm font-medium text-slate-900";
const small = "text-[11px] font-semibold text-slate-500";

function newId(prefix: string, taken: string[]): string {
  let i = taken.length + 1;
  while (taken.includes(`${prefix}${i}`)) i += 1;
  return `${prefix}${i}`;
}

/** Questions et documents demandés aux familles lors de l’inscription en ligne. */
export default function PartenariatFormBuilder({
  questions,
  documents,
  onQuestions,
  onDocuments,
}: {
  questions: PartenariatFormQuestion[];
  documents: PartenariatFormDocument[];
  onQuestions: (q: PartenariatFormQuestion[]) => void;
  onDocuments: (d: PartenariatFormDocument[]) => void;
}) {
  const patchQ = (i: number, p: Partial<PartenariatFormQuestion>) =>
    onQuestions(questions.map((q, j) => (j === i ? { ...q, ...p } : q)));
  const patchD = (i: number, p: Partial<PartenariatFormDocument>) =>
    onDocuments(documents.map((d, j) => (j === i ? { ...d, ...p } : d)));
  const move = <T,>(list: T[], i: number, dir: -1 | 1): T[] => {
    const j = i + dir;
    if (j < 0 || j >= list.length) return list;
    const next = [...list];
    [next[i], next[j]] = [next[j], next[i]];
    return next;
  };

  return (
    <div className="space-y-5">
      <div className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-black text-slate-900">Questions posées aux familles</h3>
            <p className={small}>Ex. « Votre enfant a-t-il déjà volé ? », « Taille de t-shirt ».</p>
          </div>
          <button
            type="button"
            className="cursor-pointer rounded-xl border border-slate-300 px-3 py-1.5 text-xs font-bold text-slate-700 hover:bg-slate-50"
            onClick={() =>
              onQuestions([
                ...questions,
                {
                  id: newId("q", questions.map((q) => q.id)),
                  label: "",
                  help: "",
                  type: "texte",
                  choices: [],
                  required: false,
                },
              ])
            }
          >
            + Question
          </button>
        </div>
        {questions.length === 0 ? (
          <p className="text-xs italic text-slate-500">Aucune question en plus des informations de l’élève.</p>
        ) : null}
        {questions.map((q, i) => (
          <div key={q.id} className="space-y-2 rounded-xl border border-slate-200 bg-slate-50 p-3">
            <div className="grid gap-2 sm:grid-cols-[1fr_200px]">
              <input
                className={field}
                placeholder="Intitulé de la question"
                value={q.label}
                onChange={(e) => patchQ(i, { label: e.target.value })}
              />
              <select
                className={field}
                value={q.type}
                onChange={(e) => patchQ(i, { type: e.target.value as PartenariatQuestionType })}
              >
                {PARTENARIAT_QUESTION_TYPES.map((t) => (
                  <option key={t} value={t}>
                    {PARTENARIAT_QUESTION_TYPE_LABELS[t]}
                  </option>
                ))}
              </select>
            </div>
            <input
              className={field}
              placeholder="Aide (facultatif)"
              value={q.help}
              onChange={(e) => patchQ(i, { help: e.target.value })}
            />
            {q.type === "choix" ? (
              <input
                className={field}
                placeholder="Choix séparés par des points-virgules : S ; M ; L ; XL"
                defaultValue={q.choices.join(" ; ")}
                onBlur={(e) =>
                  patchQ(i, {
                    choices: e.target.value
                      .split(";")
                      .map((c) => c.trim())
                      .filter(Boolean),
                  })
                }
              />
            ) : null}
            <div className="flex flex-wrap items-center gap-3 text-xs font-semibold text-slate-700">
              <label className="inline-flex items-center gap-1.5">
                <input type="checkbox" checked={q.required} onChange={(e) => patchQ(i, { required: e.target.checked })} />
                Obligatoire
              </label>
              <span className="flex-1" />
              <button type="button" className="cursor-pointer hover:underline" onClick={() => onQuestions(move(questions, i, -1))}>
                ↑
              </button>
              <button type="button" className="cursor-pointer hover:underline" onClick={() => onQuestions(move(questions, i, 1))}>
                ↓
              </button>
              <button
                type="button"
                className="cursor-pointer text-rose-600 hover:underline"
                onClick={() => onQuestions(questions.filter((_, j) => j !== i))}
              >
                Retirer
              </button>
            </div>
          </div>
        ))}
      </div>

      <div className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <div>
            <h3 className="text-sm font-black text-slate-900">Documents demandés</h3>
            <p className={small}>PDF ou photo, 10 Mo maximum chacun. Ex. « Certificat médical », « Autorisation parentale ».</p>
          </div>
          <button
            type="button"
            className="cursor-pointer rounded-xl border border-slate-300 px-3 py-1.5 text-xs font-bold text-slate-700 hover:bg-slate-50"
            onClick={() =>
              onDocuments([
                ...documents,
                { id: newId("d", documents.map((d) => d.id)), label: "", help: "", required: true },
              ])
            }
          >
            + Document
          </button>
        </div>
        {documents.length === 0 ? <p className="text-xs italic text-slate-500">Aucun document demandé.</p> : null}
        {documents.map((d, i) => (
          <div key={d.id} className="space-y-2 rounded-xl border border-slate-200 bg-slate-50 p-3">
            <input
              className={field}
              placeholder="Nom du document"
              value={d.label}
              onChange={(e) => patchD(i, { label: e.target.value })}
            />
            <input
              className={field}
              placeholder="Aide (facultatif) : où le trouver, modèle à télécharger…"
              value={d.help}
              onChange={(e) => patchD(i, { help: e.target.value })}
            />
            <div className="flex flex-wrap items-center gap-3 text-xs font-semibold text-slate-700">
              <label className="inline-flex items-center gap-1.5">
                <input type="checkbox" checked={d.required} onChange={(e) => patchD(i, { required: e.target.checked })} />
                Obligatoire
              </label>
              <span className="flex-1" />
              <button type="button" className="cursor-pointer hover:underline" onClick={() => onDocuments(move(documents, i, -1))}>
                ↑
              </button>
              <button type="button" className="cursor-pointer hover:underline" onClick={() => onDocuments(move(documents, i, 1))}>
                ↓
              </button>
              <button
                type="button"
                className="cursor-pointer text-rose-600 hover:underline"
                onClick={() => onDocuments(documents.filter((_, j) => j !== i))}
              >
                Retirer
              </button>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
