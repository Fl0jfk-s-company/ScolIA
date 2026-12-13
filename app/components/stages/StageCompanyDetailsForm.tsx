"use client";

import { useState } from "react";
import { STAGE_COMPANY_DETAIL_FIELDS, pickCompanyDetails } from "@/app/lib/stage-company-details";
import type { StageCompanyDetails } from "@/app/lib/stage-types";

/** Saisie des informations entreprise (secrétariat et lien tuteur / RH). */
export default function StageCompanyDetailsForm({
  initial,
  busy,
  submitLabel,
  withNote,
  onCancel,
  onSubmit,
}: {
  initial: StageCompanyDetails;
  busy?: boolean;
  submitLabel: string;
  /** Affiche un champ « Motif » (demande envoyée à l'établissement). */
  withNote?: boolean;
  onCancel: () => void;
  onSubmit: (details: StageCompanyDetails, note: string) => void | Promise<void>;
}) {
  const [values, setValues] = useState<StageCompanyDetails>(() => pickCompanyDetails(initial));
  const [note, setNote] = useState("");

  return (
    <div className="space-y-3">
      <div className="grid gap-3 sm:grid-cols-2">
        {STAGE_COMPANY_DETAIL_FIELDS.map(({ key, label, maxLength }) => (
          <label
            key={key}
            className={`block text-xs font-semibold text-stone-700 ${
              key === "name" || key === "address" || key === "activity" ? "sm:col-span-2" : ""
            }`}
          >
            {label}
            <input
              className="mt-1 w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
              value={values[key] || ""}
              maxLength={maxLength}
              disabled={busy}
              onChange={(e) => setValues((v) => ({ ...v, [key]: e.target.value }))}
            />
          </label>
        ))}
      </div>
      {withNote ? (
        <label className="block text-xs font-semibold text-stone-700">
          Motif (facultatif)
          <textarea
            className="mt-1 min-h-[56px] w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
            value={note}
            maxLength={1000}
            disabled={busy}
            onChange={(e) => setNote(e.target.value)}
          />
        </label>
      ) : null}
      <div className="flex flex-wrap gap-2">
        <button
          type="button"
          disabled={busy}
          onClick={onCancel}
          className="rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 disabled:opacity-50"
        >
          Annuler
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void onSubmit(values, note)}
          className="rounded-lg bg-[#2F6B4A] px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
        >
          {busy ? "Envoi…" : submitLabel}
        </button>
      </div>
    </div>
  );
}
