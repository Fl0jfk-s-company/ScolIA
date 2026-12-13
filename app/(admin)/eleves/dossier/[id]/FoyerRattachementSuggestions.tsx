"use client";

import { useCallback, useEffect, useState } from "react";

type Suggestion = {
  foyerId: string;
  label: string;
  matchedEmails: string[];
  responsables: Array<{ prenom: string; nom: string; email: string | null; emailEnCommun: boolean }>;
  enfants: Array<{ id: string; prenom: string; nom: string; classe: string | null; status: string }>;
};

/**
 * Encart « Ce foyer existe déjà chez nous » : propose de rattacher l'élève
 * à un foyer qui partage un e-mail parent. Toujours sur confirmation :
 * rattacher donne aux adultes du foyer l'accès à cet enfant.
 */
export default function FoyerRattachementSuggestions(props: {
  eleveId: string;
  elevePrenom: string;
  onLinked: () => void;
}) {
  const { eleveId, elevePrenom, onLinked } = props;
  const [suggestions, setSuggestions] = useState<Suggestion[]>([]);
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [done, setDone] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const res = await fetch(`/api/eleves/${encodeURIComponent(eleveId)}/foyer-rattachement`, {
        cache: "no-store",
      });
      if (!res.ok) return;
      const json = (await res.json()) as { suggestions?: Suggestion[] };
      setSuggestions(Array.isArray(json.suggestions) ? json.suggestions : []);
    } catch {
      // Encart facultatif : silencieux si indisponible.
    }
  }, [eleveId]);

  useEffect(() => {
    void load();
  }, [load]);

  async function rattacher(foyerId: string) {
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/eleves/${encodeURIComponent(eleveId)}/foyer-rattachement`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ foyerId }),
      });
      const json = (await res.json().catch(() => ({}))) as {
        error?: string;
        doublonRetire?: boolean;
        ancienFoyerConserve?: boolean;
      };
      if (!res.ok) {
        setError(json.error || "Rattachement impossible.");
        return;
      }
      setConfirmId(null);
      const parts = [`${elevePrenom} est rattaché(e) au foyer.`];
      if (json.doublonRetire) parts.push("Le foyer en double créé à la préinscription n’est plus lié.");
      if (json.ancienFoyerConserve) {
        parts.push(
          "L’ancien foyer reste lié (il contient des informations propres : téléphone, adresse, facturation ou compte famille). Vérifiez-le ci-dessous.",
        );
      }
      setDone(parts.join(" "));
      await load();
      onLinked();
    } catch {
      setError("Rattachement impossible (réseau).");
    } finally {
      setBusy(false);
    }
  }

  if (!suggestions.length && !done) return null;

  return (
    <div className="rounded-3xl border border-amber-200 bg-amber-50 p-5 space-y-3">
      {done ? <p className="text-sm font-semibold text-emerald-700">{done}</p> : null}
      {suggestions.map((s) => {
        return (
          <div key={s.foyerId} className="space-y-2">
            <p className="text-sm font-bold text-amber-900">Famille déjà connue : {s.label}</p>
            <p className="text-xs text-amber-900">E-mail en commun : {s.matchedEmails.join(", ")}</p>
            {s.responsables.length ? (
              <ul className="text-xs text-amber-900 list-disc pl-5">
                {s.responsables.map((r, i) => (
                  <li key={i}>
                    {r.prenom} {r.nom.toUpperCase()} — {r.email || "sans e-mail"}
                    {r.emailEnCommun ? null : (
                      <span className="ml-1 font-bold text-rose-700">(pas en commun : verra aussi l’enfant)</span>
                    )}
                  </li>
                ))}
              </ul>
            ) : null}
            {s.enfants.length ? (
              <p className="text-xs text-amber-900">
                Enfants de ce foyer :{" "}
                {s.enfants
                  .map(
                    (k) =>
                      `${k.prenom} ${k.nom.toUpperCase()}${k.classe ? ` (${k.classe})` : ""}${
                        k.status === "preinscrit" ? " — préinscrit" : ""
                      }`,
                  )
                  .join(", ")}
              </p>
            ) : null}
            {confirmId === s.foyerId ? (
              <div className="space-y-2 rounded-2xl border border-amber-300 bg-white p-3">
                <p className="text-xs text-slate-700">
                  Tous les adultes de ce foyer pourront voir {elevePrenom} (portail familles, messagerie,
                  factures). Vérifiez qu’il s’agit bien de la même famille, surtout en cas de famille recomposée.
                </p>
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void rattacher(s.foyerId)}
                    className="rounded-xl bg-amber-600 px-4 py-2 text-xs font-bold text-white disabled:opacity-50"
                  >
                    {busy ? "Rattachement…" : "Oui, rattacher"}
                  </button>
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => setConfirmId(null)}
                    className="rounded-xl border border-slate-300 px-4 py-2 text-xs font-bold text-slate-700"
                  >
                    Annuler
                  </button>
                </div>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => {
                  setError(null);
                  setDone(null);
                  setConfirmId(s.foyerId);
                }}
                className="rounded-xl bg-amber-600 px-4 py-2 text-xs font-bold text-white"
              >
                Rattacher {elevePrenom} à ce foyer
              </button>
            )}
          </div>
        );
      })}
      {error ? <p className="text-xs font-semibold text-rose-700">{error}</p> : null}
    </div>
  );
}
