"use client";

import { useState } from "react";
import AbsenceMakeupSlotsEditor from "@/app/components/absences/AbsenceMakeupSlotsEditor";
import {
  CONGE_EXCEPTIONNEL_SUBMOTIFS,
  emptyMakeupSlotDraft,
  formatMakeupSlotsText,
  NON_DISCRETIONARY_ABSENCE_REASONS,
  nonDiscretionaryTreatmentFromReason,
  type MakeupSlotDraft,
} from "@/app/lib/absence-hours-treatment";
import type { AbsenceItem } from "@/app/lib/absences-page-model";

type Props = {
  item: AbsenceItem;
  scope: "ogec" | "professeur";
  onSaved: () => void | Promise<void>;
};

const NON_DISCRETIONARY_VALUES = NON_DISCRETIONARY_ABSENCE_REASONS.map((o) => o.value as string);

/** Motif actuel → valeur de la liste déroulante (motif connu ou « autre »). */
function initialReasonSelect(item: AbsenceItem): { select: string; other: string } {
  const reason = String(item.data.reason || "").trim();
  const nd = nonDiscretionaryTreatmentFromReason(reason);
  if (nd) {
    const match = NON_DISCRETIONARY_ABSENCE_REASONS.find((o) => o.treatment === nd);
    return { select: match?.value ?? reason, other: "" };
  }
  if (reason.toLowerCase() === "retard") return { select: "Retard", other: "" };
  return { select: reason ? "__other__" : "", other: reason };
}

/**
 * Correction du motif et du traitement des heures d'une absence du personnel
 * par l'administratif / la direction, tant que la direction n'a pas validé.
 */
export default function AbsenceMotifEditor({ item, scope, onSaved }: Props) {
  const init = initialReasonSelect(item);
  const [open, setOpen] = useState(false);
  const [reasonSelect, setReasonSelect] = useState(init.select);
  const [reasonOther, setReasonOther] = useState(init.other);
  const [congeCode, setCongeCode] = useState(item.data.congeExceptionnelCode || "");
  const nonDiscInit = Boolean(nonDiscretionaryTreatmentFromReason(item.data.reason));
  const [preferred, setPreferred] = useState(nonDiscInit ? "" : item.staffPreferredTreatment || "");
  const [slots, setSlots] = useState<MakeupSlotDraft[]>([emptyMakeupSlotDraft()]);
  const [slotsText, setSlotsText] = useState(item.staffPreferredMakeupSlots || "");
  const [note, setNote] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const reason = reasonSelect === "__other__" ? reasonOther.trim() : reasonSelect.trim();
  const nonDisc = nonDiscretionaryTreatmentFromReason(reason);
  const isRattrapage = preferred === "RATTRAPAGE" || preferred === "RATTRAPAGE_INTERNE";

  const reset = () => {
    const again = initialReasonSelect(item);
    setReasonSelect(again.select);
    setReasonOther(again.other);
    setCongeCode(item.data.congeExceptionnelCode || "");
    setPreferred(nonDiscInit ? "" : item.staffPreferredTreatment || "");
    setSlots([emptyMakeupSlotDraft()]);
    setSlotsText(item.staffPreferredMakeupSlots || "");
    setNote("");
    setError(null);
  };

  const save = async () => {
    setError(null);
    if (!reason) {
      setError("Merci de choisir un motif.");
      return;
    }
    if (nonDisc === "CONGE_EXCEPTIONNEL" && !congeCode) {
      setError("Merci de préciser le type de congé exceptionnel.");
      return;
    }
    const newSlots = formatMakeupSlotsText(slots).trim();
    const makeup = isRattrapage ? [slotsText.trim(), newSlots].filter(Boolean).join(" ; ") : "";
    setSaving(true);
    try {
      const res = await fetch("/api/absences", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          id: item.id,
          action: "MODIFIER_MOTIF",
          reason,
          congeExceptionnelCode: nonDisc === "CONGE_EXCEPTIONNEL" ? congeCode : null,
          staffPreferredTreatment: nonDisc ? null : preferred || null,
          staffPreferredMakeupSlots: makeup || null,
          managerNote: note.trim(),
        }),
      });
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(payload?.error || "Modification impossible.");
      setOpen(false);
      setNote("");
      await onSaved();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Modification impossible.");
    } finally {
      setSaving(false);
    }
  };

  if (!open) {
    return (
      <button
        type="button"
        onClick={() => {
          reset();
          setOpen(true);
        }}
        className="px-3 py-1.5 rounded-lg border border-indigo-200 bg-white hover:bg-indigo-50 text-indigo-700 font-bold text-xs"
      >
        Corriger le motif / le traitement
      </button>
    );
  }

  return (
    <div className="rounded-xl border border-indigo-200 bg-indigo-50/60 px-3 py-3 space-y-3">
      <div>
        <p className="text-[11px] font-black uppercase tracking-wider text-indigo-700">
          Corriger la demande (avant validation direction)
        </p>
        <p className="text-xs text-slate-600 mt-1">
          La modification est notée dans l&apos;historique. La direction verra la demande corrigée.
        </p>
      </div>
      <div>
        <label className="text-[10px] font-black uppercase tracking-wider text-slate-500 block mb-1">
          Motif
        </label>
        <select
          value={reasonSelect}
          onChange={(e) => {
            const next = e.target.value;
            setReasonSelect(next);
            if (nonDiscretionaryTreatmentFromReason(next)) setPreferred("");
            if (next !== "Congé exceptionnel") setCongeCode("");
          }}
          className="w-full rounded-lg border border-slate-200 px-2 py-1.5 text-sm bg-white"
        >
          <option value="">— Choisir un motif —</option>
          <option value="Retard">Retard</option>
          {NON_DISCRETIONARY_ABSENCE_REASONS.map((o) => (
            <option key={o.value} value={o.value}>
              {o.label}
            </option>
          ))}
          <option value="__other__">Autre motif (autorisation d&apos;absence)…</option>
        </select>
        {reasonSelect === "__other__" ? (
          <input
            value={reasonOther}
            onChange={(e) => setReasonOther(e.target.value)}
            type="text"
            placeholder="Ex : rendez-vous médical, formation…"
            className="w-full rounded-lg border border-slate-200 px-2 py-1.5 text-sm mt-2 bg-white"
          />
        ) : null}
        {nonDisc === "CONGE_EXCEPTIONNEL" ? (
          <select
            value={congeCode}
            onChange={(e) => setCongeCode(e.target.value)}
            className="w-full rounded-lg border border-slate-200 px-2 py-1.5 text-sm mt-2 bg-white"
          >
            <option value="">— Type d&apos;événement —</option>
            {CONGE_EXCEPTIONNEL_SUBMOTIFS.map((sub) => (
              <option key={sub.code} value={sub.code}>
                {sub.label}
                {sub.joursOuvrables != null ? ` (${sub.joursOuvrables} j.)` : ""}
              </option>
            ))}
          </select>
        ) : null}
        {nonDisc ? (
          <p className="text-xs text-slate-500 mt-1">
            Arrêt de travail, enfant malade ou congé exceptionnel : heures déclarées, sans
            rattrapage.
          </p>
        ) : null}
      </div>
      {!nonDisc && !NON_DISCRETIONARY_VALUES.includes(reasonSelect) ? (
        <div>
          <label className="text-[10px] font-black uppercase tracking-wider text-slate-500 block mb-1">
            Traitement des heures souhaité
          </label>
          <select
            value={preferred}
            onChange={(e) => setPreferred(e.target.value)}
            className="w-full rounded-lg border border-slate-200 px-2 py-1.5 text-sm bg-white"
          >
            <option value="">— Aucune préférence —</option>
            {scope === "ogec" ? (
              <>
                <option value="RATTRAPAGE">Un rattrapage des heures</option>
                <option value="DEDUCTION_SALAIRE">Une déduction / perte de rémunération</option>
              </>
            ) : (
              <>
                <option value="RATTRAPAGE_INTERNE">Un rattrapage des heures</option>
                <option value="DECLARATION_INSTANCE">
                  Sans rattrapage (déclaration au rectorat / instance)
                </option>
              </>
            )}
          </select>
          {isRattrapage ? (
            <div className="mt-2 space-y-2">
              <label className="text-[10px] font-black uppercase tracking-wider text-slate-500 block">
                Quand les heures seront rattrapées (optionnel)
              </label>
              {slotsText ? (
                <textarea
                  value={slotsText}
                  onChange={(e) => setSlotsText(e.target.value)}
                  rows={2}
                  className="w-full rounded-lg border border-slate-200 px-2 py-1.5 text-sm bg-white"
                />
              ) : null}
              <AbsenceMakeupSlotsEditor
                idPrefix={`motif-makeup-${item.id}`}
                slots={slots}
                onChange={setSlots}
              />
            </div>
          ) : null}
        </div>
      ) : null}
      <div>
        <label className="text-[10px] font-black uppercase tracking-wider text-slate-500 block mb-1">
          Raison de la correction (optionnel, visible dans l&apos;historique)
        </label>
        <input
          value={note}
          onChange={(e) => setNote(e.target.value)}
          type="text"
          placeholder="Ex : erreur de saisie, elle rattrape ses heures"
          className="w-full rounded-lg border border-slate-200 px-2 py-1.5 text-sm bg-white"
        />
      </div>
      {error ? (
        <p className="text-xs text-rose-700 bg-rose-50 border border-rose-100 rounded-lg px-2 py-1.5">
          {error}
        </p>
      ) : null}
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          onClick={save}
          disabled={saving}
          className="px-3 py-1.5 rounded-lg bg-indigo-600 hover:bg-indigo-700 text-white font-bold text-xs disabled:opacity-60"
        >
          {saving ? "Enregistrement…" : "Enregistrer la correction"}
        </button>
        <button
          type="button"
          onClick={() => setOpen(false)}
          disabled={saving}
          className="px-3 py-1.5 rounded-lg border border-slate-300 bg-white hover:bg-slate-100 text-slate-700 font-bold text-xs"
        >
          Annuler
        </button>
      </div>
    </div>
  );
}
