"use client";

import { useEffect, useState } from "react";
import type { InvitationPublicView } from "@/app/lib/remplacements-db";
import { fmtCreneau, fmtDate } from "./shared";

type VuePublique = Omit<InvitationPublicView, "issue" | "mesCreneauxIds"> & {
  issue?: "retenu" | "non_retenu" | "annule" | null;
  creneauxRetenus?: string[];
  mesCreneauxIds?: string[];
};

type Choix = Record<string, boolean | null>;

function initChoix(inv: VuePublique): Choix {
  const c: Choix = {};
  for (const k of inv.creneaux) c[k.id] = k.disponible;
  return c;
}

export default function RemplacementReponseClient({ token }: { token: string }) {
  const [inv, setInv] = useState<VuePublique | null>(null);
  const [invalid, setInvalid] = useState(false);
  const [loading, setLoading] = useState(true);
  const [choix, setChoix] = useState<Choix>({});
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [merci, setMerci] = useState(false);

  useEffect(() => {
    fetch(`/api/remplacements/public/${encodeURIComponent(token)}`, { cache: "no-store" })
      .then(async (r) => {
        const j = await r.json().catch(() => ({}));
        if (!r.ok || !j.invitation) throw new Error();
        setInv(j.invitation);
        setChoix(initChoix(j.invitation));
      })
      .catch(() => setInvalid(true))
      .finally(() => setLoading(false));
  }, [token]);

  async function envoyer(body: Record<string, unknown>) {
    setBusy(true);
    setError("");
    try {
      const r = await fetch(`/api/remplacements/public/${encodeURIComponent(token)}`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const j = await r.json().catch(() => ({}));
      if (!r.ok) {
        setError(j.error || "Envoi impossible. Réessayez.");
        return;
      }
      if (j.invitation) {
        setInv(j.invitation);
        setChoix(initChoix(j.invitation));
      }
      setMerci(true);
      window.scrollTo({ top: 0, behavior: "smooth" });
    } catch {
      setError("Connexion impossible. Réessayez.");
    } finally {
      setBusy(false);
    }
  }

  const shell = (children: React.ReactNode) => (
    <div className="min-h-screen bg-slate-50 pb-16" style={{ fontFamily: "var(--font-inter), Inter, system-ui, sans-serif" }}>
      <div className="mx-auto max-w-xl px-4 py-6">{children}</div>
    </div>
  );

  if (loading) return shell(<p className="py-16 text-center text-sm text-slate-500">Chargement…</p>);

  if (invalid || !inv) {
    return shell(
      <div className="rounded-2xl bg-white p-6 text-center shadow-sm ring-1 ring-slate-200">
        <h1 className="text-xl font-bold text-slate-900">Lien invalide ou expiré</h1>
        <p className="mt-3 text-sm leading-relaxed text-slate-600">
          Ce lien ne fonctionne pas (ou plus). Si vous pensez qu&apos;il s&apos;agit d&apos;une erreur, contactez la personne qui gère les remplacements.
        </p>
      </div>,
    );
  }

  const issue = inv.issue ?? (inv.etat === "annulee" ? "annule" : null);
  // Retenu(e) sur une demande encore ouverte : les créneaux confirmés sont figés, on peut répondre aux AUTRES.
  const retenuOuverte = issue === "retenu" && inv.etat === "ouverte";
  const ouverte = inv.etat === "ouverte" && (!issue || issue === "retenu");
  const retenus = inv.creneauxRetenus ?? inv.mesCreneauxIds ?? [];
  const aRenseigner = inv.creneaux.filter((c) => !retenus.includes(c.id));
  const nonRepondus = aRenseigner.filter((c) => choix[c.id] === null || choix[c.id] === undefined).length;
  const auMoinsUnOui = aRenseigner.some((c) => choix[c.id] === true);

  return shell(
    <>
      <h1 className="text-2xl font-bold text-slate-900">
        Remplacement du <span className="capitalize">{fmtDate(inv.date)}</span>
      </h1>
      <p className="mt-1 text-sm text-slate-600">Bonjour {inv.destinataireNom}.</p>
      {inv.remplaceLabel && <p className="mt-2 text-base text-slate-800">Remplace : <strong>{inv.remplaceLabel}</strong></p>}
      {inv.note && <p className="mt-2 whitespace-pre-line rounded-xl bg-white p-3 text-sm text-slate-700 ring-1 ring-slate-200">{inv.note}</p>}

      {issue === "retenu" && (
        <div className="mt-4 rounded-xl bg-emerald-50 px-4 py-3 text-base font-bold text-emerald-900 ring-1 ring-emerald-200">
          C&apos;est confirmé : vous faites
          <ul className="mt-1 space-y-0.5 font-semibold">
            {inv.creneaux
              .filter((c) => retenus.includes(c.id))
              .map((c) => (
                <li key={c.id}>
                  {fmtCreneau(c)}
                  {c.mission ? ` · ${c.mission}` : ""}
                  {c.lieu ? ` · ${c.lieu}` : ""}
                </li>
              ))}
          </ul>
        </div>
      )}
      {issue === "non_retenu" && (
        <div className="mt-4 rounded-xl bg-slate-100 px-4 py-3 text-base font-bold text-slate-800 ring-1 ring-slate-200">Le remplacement est pourvu, merci.</div>
      )}
      {issue === "annule" && (
        <div className="mt-4 rounded-xl bg-slate-200 px-4 py-3 text-base font-bold text-slate-800">Ce remplacement est annulé.</div>
      )}
      {!issue && inv.etat === "annulee" && (
        <div className="mt-4 rounded-xl bg-slate-200 px-4 py-3 text-base font-bold text-slate-800">Ce remplacement est annulé.</div>
      )}
      {!issue && inv.etat === "pourvue" && (
        <div className="mt-4 rounded-xl bg-slate-100 px-4 py-3 text-base font-bold text-slate-800 ring-1 ring-slate-200">Le remplacement est pourvu, merci.</div>
      )}
      {inv.etat === "expiree" && (
        <div className="mt-4 rounded-xl bg-amber-50 px-4 py-3 text-base font-bold text-amber-900 ring-1 ring-amber-200">Ce lien a expiré : les réponses ne sont plus possibles.</div>
      )}

      {merci && ouverte && (
        <div className="mt-4 rounded-xl bg-emerald-50 px-4 py-3 text-base font-bold text-emerald-900 ring-1 ring-emerald-200">
          Merci, réponse enregistrée. Vous pouvez la modifier jusqu&apos;à la décision.
        </div>
      )}
      {!merci && ouverte && inv.aRepondu && (
        <div className="mt-4 rounded-xl bg-sky-50 px-4 py-3 text-sm font-semibold text-sky-900 ring-1 ring-sky-200">
          {inv.refusTotal ? "Vous avez répondu que vous ne pouvez pas." : "Vous avez déjà répondu."} Vous pouvez modifier votre réponse jusqu&apos;à la décision.
        </div>
      )}

      {(issue === null || retenuOuverte) && aRenseigner.length > 0 && (
      <>
      {retenuOuverte && <p className="mt-5 text-sm font-semibold text-slate-700">Autres créneaux encore à pourvoir : pouvez-vous aussi ?</p>}
      <ul className={retenuOuverte ? "mt-2 space-y-3" : "mt-5 space-y-3"}>
        {aRenseigner.map((c) => {
          const v = choix[c.id] ?? null;
          return (
            <li key={c.id} className="rounded-2xl bg-white p-4 ring-1 ring-slate-200">
              <div className="text-lg font-bold text-slate-900">{fmtCreneau(c)}</div>
              {(c.mission || c.lieu) && <div className="text-sm text-slate-600">{[c.mission, c.lieu].filter(Boolean).join(" · ")}</div>}
              {ouverte && (
                <div className="mt-3 grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    aria-pressed={v === true}
                    onClick={() => setChoix((s) => ({ ...s, [c.id]: true }))}
                    className={`min-h-12 rounded-xl text-base font-bold ${v === true ? "bg-emerald-600 text-white" : "bg-slate-100 text-slate-800"}`}
                  >
                    Oui, je peux
                  </button>
                  <button
                    type="button"
                    aria-pressed={v === false}
                    onClick={() => setChoix((s) => ({ ...s, [c.id]: false }))}
                    className={`min-h-12 rounded-xl text-base font-bold ${v === false ? "bg-rose-600 text-white" : "bg-slate-100 text-slate-800"}`}
                  >
                    Non
                  </button>
                </div>
              )}
            </li>
          );
        })}
      </ul>
      </>
      )}

      {ouverte && aRenseigner.length > 0 && (
        <div className="mt-5 space-y-3">
          {error && <p className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-800">{error}</p>}
          <button
            type="button"
            disabled={busy || (!auMoinsUnOui && nonRepondus === aRenseigner.length)}
            onClick={() =>
              envoyer({
                reponses: aRenseigner.map((c) => ({ creneauId: c.id, disponible: choix[c.id] === true })),
              })
            }
            className="min-h-14 w-full rounded-2xl bg-slate-900 text-base font-bold text-white disabled:opacity-40"
          >
            {busy ? "Envoi…" : "Envoyer ma réponse"}
          </button>
          {nonRepondus > 0 && nonRepondus < aRenseigner.length && (
            <p className="text-center text-xs text-slate-500">Les créneaux sans choix seront comptés « Non ».</p>
          )}
          {!retenuOuverte && (
            <button
              type="button"
              disabled={busy}
              onClick={() => envoyer({ refusTotal: true })}
              className="min-h-14 w-full rounded-2xl bg-white text-base font-bold text-rose-700 ring-1 ring-rose-200 disabled:opacity-40"
            >
              Je ne peux pas du tout
            </button>
          )}
        </div>
      )}
    </>,
  );
}
