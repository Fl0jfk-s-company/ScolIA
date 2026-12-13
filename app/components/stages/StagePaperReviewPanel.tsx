"use client";

import { useState } from "react";
import StageConventionPdfPreview from "@/app/components/stages/StageConventionPdfPreview";
import type { StagePaperReviewItem } from "@/app/components/stages/stages-hub-types";

/** Encart « Signatures du tuteur à vérifier » : on regarde le document, puis on valide ou refuse. */
export default function StagePaperReviewPanel({
  items,
  onDone,
}: {
  items: StagePaperReviewItem[];
  onDone: () => void | Promise<void>;
}) {
  const [openId, setOpenId] = useState<string | null>(null);
  const [reason, setReason] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);

  if (!items.length && !message) return null;

  async function decide(item: StagePaperReviewItem, approved: boolean) {
    if (!approved && !reason.trim()) {
      setError("Indiquez le motif du refus : il sera envoyé au signataire.");
      return;
    }
    if (
      approved &&
      !window.confirm("Vous confirmez que le signataire a bien signé la bonne version de la convention ?")
    ) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${item.conventionId}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "review_paper_submission",
          signatureId: item.signatureId,
          submissionId: item.submissionId,
          approved,
          reason: reason.trim(),
        }),
      });
      const data = (await res.json()) as { error?: string; message?: string };
      if (!res.ok) throw new Error(data.error || "Erreur");
      setMessage(data.message || "Enregistré.");
      setOpenId(null);
      setReason("");
      await onDone();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="rounded-2xl border-2 border-violet-300 bg-violet-50 p-4 shadow-sm">
      <h2 className="text-sm font-black text-violet-950">
        Signatures du tuteur à vérifier ({items.length})
      </h2>
      <p className="mt-1 text-xs text-violet-900">
        Documents signés sur papier. La signature ne compte qu&apos;après votre validation.
      </p>
      {message ? <p className="mt-2 text-xs font-semibold text-emerald-800">{message}</p> : null}
      <ul className="mt-3 space-y-2">
        {items.map((item) => {
          const key = `${item.conventionId}:${item.submissionId}`;
          const open = openId === key;
          const url = `/api/stages/conventions/${item.conventionId}/paper-submission?signatureId=${encodeURIComponent(item.signatureId)}&v=${item.submissionId}`;
          return (
            <li key={key} className="rounded-xl border border-violet-200 bg-white p-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="text-xs text-stone-700">
                  <p className="text-sm font-bold text-stone-900">
                    {item.studentName} · {item.className}
                  </p>
                  <p>
                    {item.companyName} — {item.roleLabel} : {item.signerName || "—"}
                  </p>
                  <p>
                    Reçu le {new Date(item.receivedAt).toLocaleString("fr-FR")}{" "}
                    {item.channel === "email"
                      ? `par e-mail de ${item.fromEmail || "—"}`
                      : "sur la page de signature"}
                  </p>
                  {item.channel === "email" &&
                  item.fromEmail?.toLowerCase() !== (item.expectedEmail || "").toLowerCase() ? (
                    <p className="font-semibold text-amber-800">
                      Adresse différente de celle du destinataire ({item.expectedEmail || "—"}).
                    </p>
                  ) : null}
                </div>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setOpenId(open ? null : key);
                    setReason("");
                    setError(null);
                    setMessage(null);
                  }}
                  className="rounded-lg bg-violet-800 px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
                >
                  {open ? "Fermer" : "Vérifier"}
                </button>
              </div>
              {open ? (
                <div className="mt-3 space-y-3">
                  <p className="text-xs text-stone-600">
                    Vérifiez la signature, que toutes les pages sont là et que la référence en bas de
                    page est bien <strong>Réf. STG-{item.versionCode}</strong> (version actuelle). Un
                    document téléchargé sur le site ne porte pas de référence : comparez alors les
                    informations.
                  </p>
                  <div className="max-h-[70vh] overflow-y-auto rounded-lg border border-stone-200">
                    <StageConventionPdfPreview url={url} />
                  </div>
                  <a className="text-xs font-semibold text-violet-800 underline" href={url} target="_blank" rel="noreferrer">
                    Ouvrir le document dans un nouvel onglet
                  </a>
                  <label className="block text-xs font-semibold text-stone-700">
                    Motif (obligatoire pour refuser)
                    <input
                      className="mt-1 w-full rounded-lg border border-stone-300 px-3 py-2 text-sm font-normal"
                      value={reason}
                      maxLength={1000}
                      disabled={busy}
                      placeholder="Ex. pas signé, illisible, page manquante, ancienne version…"
                      onChange={(e) => setReason(e.target.value)}
                    />
                  </label>
                  {error ? <p className="text-xs text-rose-700">{error}</p> : null}
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void decide(item, true)}
                      className="rounded-lg bg-[#2F6B4A] px-4 py-2 text-xs font-bold text-white disabled:opacity-50"
                    >
                      {busy ? "Enregistrement…" : "Valider la signature"}
                    </button>
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void decide(item, false)}
                      className="rounded-lg border border-rose-300 bg-white px-4 py-2 text-xs font-semibold text-rose-800 disabled:opacity-50"
                    >
                      Refuser et redemander
                    </button>
                  </div>
                </div>
              ) : null}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
