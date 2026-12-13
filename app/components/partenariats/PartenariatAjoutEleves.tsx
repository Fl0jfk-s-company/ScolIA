"use client";

import { useEffect, useState } from "react";

type Candidat = { id: string; nom: string; prenom: string; classe: string; dejaInscrit: boolean };

type Props = { offreId: string; onAdded: (message: string) => void };

/** Ajout direct d’élèves de l’établissement à l’offre (recherche par nom, prénom ou classe). */
export default function PartenariatAjoutEleves({ offreId, onAdded }: Props) {
  const [open, setOpen] = useState(false);
  const [q, setQ] = useState("");
  const [results, setResults] = useState<Candidat[]>([]);
  const [picked, setPicked] = useState<Map<string, Candidat>>(new Map());
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    const needle = q.trim();
    if (needle.length < 2) {
      setResults([]);
      return;
    }
    const ctrl = new AbortController();
    const t = window.setTimeout(async () => {
      setLoading(true);
      try {
        const res = await fetch(
          `/api/partenariats/offres/${offreId}/eleves?q=${encodeURIComponent(needle)}`,
          { cache: "no-store", signal: ctrl.signal },
        );
        const data = (await res.json()) as { eleves?: Candidat[]; error?: string };
        if (!res.ok) throw new Error(data.error || "Recherche impossible.");
        setResults(data.eleves || []);
        setError(null);
      } catch (e) {
        if (!ctrl.signal.aborted) setError(e instanceof Error ? e.message : String(e));
      } finally {
        if (!ctrl.signal.aborted) setLoading(false);
      }
    }, 250);
    return () => {
      ctrl.abort();
      window.clearTimeout(t);
    };
  }, [q, open, offreId]);

  function toggle(c: Candidat) {
    setPicked((prev) => {
      const next = new Map(prev);
      if (next.has(c.id)) next.delete(c.id);
      else next.set(c.id, c);
      return next;
    });
  }

  const libres = results.filter((r) => !r.dejaInscrit);
  const allPicked = libres.length > 0 && libres.every((r) => picked.has(r.id));

  function toggleAll() {
    setPicked((prev) => {
      const next = new Map(prev);
      for (const r of libres) {
        if (allPicked) next.delete(r.id);
        else next.set(r.id, r);
      }
      return next;
    });
  }

  async function add() {
    if (picked.size === 0) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/partenariats/offres/${offreId}/eleves`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ eleveIds: [...picked.keys()] }),
      });
      const data = (await res.json()) as { added?: number; skipped?: string[]; error?: string };
      if (!res.ok) throw new Error(data.error || "Ajout impossible.");
      const n = data.added || 0;
      const skipped = data.skipped || [];
      let msg = n === 1 ? "1 élève ajouté." : `${n} élèves ajoutés.`;
      if (skipped.length) msg += ` Déjà inscrit(s) : ${skipped.join(", ")}.`;
      setPicked(new Map());
      setResults([]);
      setQ("");
      setOpen(false);
      onAdded(msg);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(false);
    }
  }

  if (!open) {
    return (
      <button
        type="button"
        className="rounded-xl bg-slate-900 px-3 py-2 text-xs font-bold text-white"
        onClick={() => setOpen(true)}
      >
        + Ajouter des élèves de l’établissement
      </button>
    );
  }

  return (
    <div className="space-y-3 rounded-xl border border-slate-200 bg-slate-50 p-3">
      <div className="flex flex-wrap items-end gap-2">
        <label className="flex min-w-[240px] flex-1 flex-col gap-1 text-xs font-semibold text-slate-600">
          Rechercher un élève ou une classe
          <input
            autoFocus
            value={q}
            onChange={(e) => setQ(e.target.value)}
            placeholder="Ex. Martin, Léa, 3e B…"
            className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm font-medium text-slate-900"
          />
        </label>
        <button
          type="button"
          className="px-2 py-2 text-xs font-bold text-slate-500"
          onClick={() => {
            setOpen(false);
            setPicked(new Map());
            setQ("");
          }}
        >
          Fermer
        </button>
      </div>
      <p className="text-xs text-slate-500">
        Les élèves ajoutés sont inscrits directement (inscription validée). Le parent repris est le premier
        responsable de la fiche élève. Envoyez ensuite le lien du dossier depuis le suivi des familles.
      </p>

      {error ? <p className="text-xs font-semibold text-rose-700">{error}</p> : null}
      {loading ? <p className="text-xs text-slate-500">Recherche…</p> : null}

      {results.length > 0 ? (
        <div className="space-y-1">
          {libres.length > 1 ? (
            <button type="button" className="text-xs font-bold text-sky-700" onClick={toggleAll}>
              {allPicked ? "Tout décocher" : `Tout cocher (${libres.length})`}
            </button>
          ) : null}
          <ul className="max-h-72 divide-y divide-slate-100 overflow-y-auto rounded-xl bg-white ring-1 ring-slate-200">
            {results.map((r) => (
              <li key={r.id}>
                <label
                  className={`flex items-center gap-2 px-3 py-2 text-sm ${
                    r.dejaInscrit ? "text-slate-400" : "cursor-pointer text-slate-800"
                  }`}
                >
                  <input
                    type="checkbox"
                    disabled={r.dejaInscrit}
                    checked={r.dejaInscrit || picked.has(r.id)}
                    onChange={() => toggle(r)}
                  />
                  <span className="font-semibold">
                    {r.prenom} {r.nom}
                  </span>
                  <span className="text-xs text-slate-500">{r.classe || "—"}</span>
                  {r.dejaInscrit ? <span className="ml-auto text-xs">Déjà inscrit</span> : null}
                </label>
              </li>
            ))}
          </ul>
        </div>
      ) : q.trim().length >= 2 && !loading ? (
        <p className="text-xs text-slate-500">Aucun élève trouvé.</p>
      ) : null}

      {picked.size > 0 ? (
        <div className="flex flex-wrap items-center gap-2">
          {[...picked.values()].map((c) => (
            <span key={c.id} className="rounded-full bg-white px-2 py-1 text-xs font-semibold ring-1 ring-slate-200">
              {c.prenom} {c.nom}
              <button
                type="button"
                className="ml-1 text-slate-400"
                aria-label={`Retirer ${c.prenom} ${c.nom}`}
                onClick={() => toggle(c)}
              >
                ×
              </button>
            </span>
          ))}
          <button
            type="button"
            disabled={busy}
            className="rounded-xl bg-emerald-700 px-3 py-2 text-xs font-bold text-white disabled:opacity-50"
            onClick={() => void add()}
          >
            {busy ? "Ajout…" : picked.size === 1 ? "Ajouter 1 élève" : `Ajouter ${picked.size} élèves`}
          </button>
        </div>
      ) : null}
    </div>
  );
}
