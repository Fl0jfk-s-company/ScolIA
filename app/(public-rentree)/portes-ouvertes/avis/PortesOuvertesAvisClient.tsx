"use client";

import { useEffect, useState } from "react";

type View = {
  firstName: string;
  title: string;
  schoolName: string;
  accent: string;
  score: number | null;
  comment: string;
  preinscriptionUrl: string | null;
};

function scoreBg(n: number, selected: boolean): string {
  if (selected) return "";
  if (n <= 6) return "bg-red-50 hover:bg-red-100";
  if (n <= 8) return "bg-amber-50 hover:bg-amber-100";
  return "bg-emerald-50 hover:bg-emerald-100";
}

/** La préinscription ne concerne que les élèves de l'extérieur ; les élèves du groupe scolaire se réinscrivent. */
function InterneNote() {
  return (
    <p className="rounded-xl bg-slate-50 px-3 py-2 text-left text-sm text-slate-600">
      <strong>Votre enfant est déjà scolarisé dans notre groupe scolaire</strong> (par exemple
      passage du CM2 à la 6e) ? Pas de préinscription : il suffit de faire sa{" "}
      <strong>réinscription</strong>, qui vous est déjà ouverte.
    </p>
  );
}

/**
 * La note cliquée dans le mail est pré-choisie ; rien n'est enregistré avant le clic sur « Envoyer »
 * (certaines messageries ouvrent les liens toutes seules).
 */
export default function PortesOuvertesAvisClient({
  token,
  initialScore,
}: {
  token: string;
  initialScore: number | null;
}) {
  const [view, setView] = useState<View | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [score, setScore] = useState<number | null>(initialScore);
  const [comment, setComment] = useState("");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);

  useEffect(() => {
    let alive = true;
    void (async () => {
      try {
        const res = await fetch("/api/portes-ouvertes/avis", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ action: "view", token }),
        });
        const j = (await res.json()) as { view?: View; error?: string };
        if (!res.ok || !j.view) throw new Error(j.error || "Ce lien n’est plus valable.");
        if (!alive) return;
        setView(j.view);
        setScore((cur) => (cur !== null ? cur : j.view!.score));
        setComment(j.view.comment || "");
      } catch (e) {
        if (alive) setError(e instanceof Error ? e.message : "Ce lien n’est plus valable.");
      }
    })();
    return () => {
      alive = false;
    };
  }, [token]);

  async function submit() {
    if (score === null) {
      setError("Choisissez une note de 0 à 10.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await fetch("/api/portes-ouvertes/avis", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "submit", token, score, comment }),
      });
      const j = (await res.json()) as { error?: string };
      if (!res.ok) throw new Error(j.error || "Envoi impossible.");
      setDone(true);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Envoi impossible.");
    } finally {
      setBusy(false);
    }
  }

  const accent = view?.accent || "#5b21b6";

  return (
    <main className="min-h-screen bg-slate-100 px-4 py-10">
      <div className="mx-auto max-w-xl overflow-hidden rounded-2xl border border-slate-200 bg-white shadow-sm">
        <div className="px-6 py-5 text-center text-xl font-extrabold text-white" style={{ background: accent }}>
          {view?.schoolName || "Portes ouvertes"}
        </div>
        <div className="space-y-5 p-6">
          {!view && !error ? <p className="text-slate-600">Chargement…</p> : null}
          {!view && error ? <p className="font-semibold text-slate-700">{error}</p> : null}

          {view && done ? (
            <div className="space-y-4 text-center">
              <p className="text-2xl font-extrabold text-slate-900">Merci !</p>
              <p className="text-slate-700">
                Votre avis a bien été enregistré. Il nous aide à améliorer l’accueil des familles.
              </p>
              {view.preinscriptionUrl ? (
                <>
                  <p className="text-sm text-slate-700">
                    Votre enfant <strong>vient d’un autre établissement</strong> ? Faites sa
                    préinscription :
                  </p>
                  <a
                    href={view.preinscriptionUrl}
                    rel="noreferrer noopener"
                    className="inline-block rounded-full px-7 py-3 font-bold text-white"
                    style={{ background: accent }}
                  >
                    Faire ma préinscription
                  </a>
                </>
              ) : null}
              <InterneNote />
              <p>
                <button
                  type="button"
                  className="text-sm font-semibold text-slate-500 underline"
                  onClick={() => setDone(false)}
                >
                  Modifier ma réponse
                </button>
              </p>
            </div>
          ) : null}

          {view && !done ? (
            <>
              <div>
                <p className="text-slate-800">
                  Bonjour{view.firstName ? ` ${view.firstName}` : ""},
                </p>
                <p className="mt-2 text-lg font-bold text-slate-900">
                  Comment s’est passée votre visite aux {view.title} ?
                </p>
              </div>
              <div>
                <div className="grid grid-cols-11 gap-1">
                  {Array.from({ length: 11 }, (_, n) => {
                    const selected = score === n;
                    return (
                      <button
                        key={n}
                        type="button"
                        aria-pressed={selected}
                        onClick={() => setScore(n)}
                        className={`aspect-square rounded-lg text-sm font-bold transition sm:text-base ${
                          selected ? "text-white" : `text-slate-900 ${scoreBg(n, false)}`
                        }`}
                        style={selected ? { background: accent } : undefined}
                      >
                        {n}
                      </button>
                    );
                  })}
                </div>
                <div className="mt-1 flex justify-between text-xs text-slate-400">
                  <span>Pas du tout satisfait</span>
                  <span>Très satisfait</span>
                </div>
              </div>
              <label className="block">
                <span className="text-sm font-semibold text-slate-700">
                  Un mot à nous dire ? <span className="font-normal text-slate-400">(facultatif)</span>
                </span>
                <textarea
                  className="mt-1 w-full rounded-xl border border-slate-200 px-3 py-2 text-sm"
                  rows={4}
                  maxLength={2000}
                  value={comment}
                  onChange={(e) => setComment(e.target.value)}
                />
              </label>
              {error ? <p className="text-sm font-semibold text-red-700">{error}</p> : null}
              <button
                type="button"
                disabled={busy || score === null}
                onClick={() => void submit()}
                className="w-full rounded-full py-3 font-bold text-white disabled:opacity-50"
                style={{ background: accent }}
              >
                {busy ? "Envoi…" : "Envoyer mon avis"}
              </button>
              {view.preinscriptionUrl ? (
                <p className="text-center text-sm text-slate-600">
                  Votre enfant vient d’un autre établissement ?{" "}
                  <a href={view.preinscriptionUrl} rel="noreferrer noopener" className="font-bold underline" style={{ color: accent }}>
                    Faire sa préinscription
                  </a>
                </p>
              ) : null}
              <InterneNote />
            </>
          ) : null}
        </div>
      </div>
    </main>
  );
}
