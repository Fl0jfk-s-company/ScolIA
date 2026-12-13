"use client";

import { useMemo, useState } from "react";
import type { SpeEleveCreneau, SpeEleveDossier } from "@/app/lib/spe-choix-db";

const TZ = "Europe/Paris";
const hm = (iso: string) =>
  new Date(iso).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit", timeZone: TZ }).replace(":", "h");
const dayLabel = (iso: string) =>
  new Date(iso).toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", timeZone: TZ });
const dayKey = (iso: string) => new Date(iso).toLocaleDateString("fr-CA", { timeZone: TZ });

export default function SpeChoixEleveClient({ token, initial }: { token: string; initial: SpeEleveDossier }) {
  const [d, setD] = useState(initial);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState("");
  const c = d.campagne;

  async function act(body: Record<string, string>, key: string) {
    setBusy(key);
    setError("");
    try {
      const r = await fetch(`/api/spe-choix/public/${encodeURIComponent(token)}`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
      });
      const j = await r.json().catch(() => ({}));
      if (!r.ok) {
        setError(j.error || "Action impossible.");
        // Recharge l'état réel (places prises entre-temps…).
        const g = await fetch(`/api/spe-choix/public/${encodeURIComponent(token)}`, { cache: "no-store" });
        if (g.ok) setD((await g.json()).dossier);
      } else if (j.dossier) setD(j.dossier);
    } catch {
      setError("Connexion impossible. Réessaie.");
    } finally {
      setBusy(null);
    }
  }

  const mine = useMemo(
    () => d.creneaux.filter((x) => x.choisi).sort((a, b) => a.startsAt.localeCompare(b.startsAt)),
    [d.creneaux],
  );
  const days = useMemo(() => {
    const m = new Map<string, SpeEleveCreneau[]>();
    for (const x of d.creneaux) (m.get(dayKey(x.startsAt)) ?? m.set(dayKey(x.startsAt), []).get(dayKey(x.startsAt))!).push(x);
    return [...m.entries()].sort(([a], [b]) => a.localeCompare(b));
  }, [d.creneaux]);
  const canValidate = d.nbChoix >= c.minChoix && d.nbChoix <= c.maxChoix;
  const need = c.minChoix === c.maxChoix ? `${c.minChoix}` : `${c.minChoix} à ${c.maxChoix}`;

  return (
    <div className="min-h-screen bg-slate-50 pb-24">
      <div className="mx-auto max-w-2xl px-4 py-6">
        <h1 className="text-xl font-bold text-slate-900">{c.title}</h1>
        <p className="mt-1 text-sm text-slate-600">
          Bonjour {d.eleve.prenom}
          {d.eleve.classe ? ` (${d.eleve.classe})` : ""}. Choisis {need} spécialités différentes, sur des horaires
          qui ne se chevauchent pas.
        </p>
        {c.eventDate && (
          <p className="mt-2 text-sm font-bold capitalize text-slate-800">
            📅 {new Date(`${c.eventDate}T12:00:00Z`).toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long", year: "numeric", timeZone: TZ })}
          </p>
        )}
        {c.description && <p className="mt-2 whitespace-pre-line text-sm text-slate-600">{c.description}</p>}
        {c.deadline && (
          <p className="mt-2 text-xs font-semibold text-slate-500">
            Modifiable jusqu&apos;au{" "}
            {new Date(c.deadline).toLocaleString("fr-FR", { dateStyle: "long", timeStyle: "short", timeZone: TZ })}
          </p>
        )}

        {c.status === "brouillon" && (
          <div className="mt-4 rounded-xl bg-amber-50 px-4 py-3 text-sm font-semibold text-amber-900 ring-1 ring-amber-200">
            Ton QR code fonctionne, mais les choix ne sont pas encore ouverts. Garde-le et reviens plus tard.
          </div>
        )}
        {!c.editable && c.status !== "brouillon" && (
          <div className="mt-4 rounded-xl bg-slate-200 px-4 py-3 text-sm font-semibold text-slate-700">
            Les choix sont fermés. Voici ton planning.
          </div>
        )}

        {c.status !== "brouillon" && <div
          className={`mt-4 rounded-2xl p-4 ring-1 ${d.valide ? "bg-emerald-50 ring-emerald-200" : "bg-white ring-slate-200"}`}
        >
          <div className="flex items-center justify-between">
            <div className="text-sm font-bold text-slate-900">
              {d.valide ? "✔ Choix validés" : `Mes choix : ${d.nbChoix} / ${c.maxChoix}`}
            </div>
            {c.editable &&
              (d.valide ? (
                <button
                  type="button"
                  disabled={busy !== null}
                  onClick={() => act({ action: "rouvrir" }, "rouvrir")}
                  className="rounded-lg px-3 py-1.5 text-xs font-bold text-slate-700 ring-1 ring-slate-300 disabled:opacity-50"
                >
                  Modifier
                </button>
              ) : (
                <button
                  type="button"
                  disabled={!canValidate || busy !== null}
                  onClick={() => act({ action: "valider" }, "valider")}
                  className="rounded-lg bg-slate-900 px-3 py-1.5 text-xs font-bold text-white disabled:opacity-40"
                >
                  Valider mes choix
                </button>
              ))}
          </div>
          {!d.valide && !canValidate && c.editable && (
            <p className="mt-1 text-xs text-amber-700">
              Il te faut {need} choix pour valider
              {d.nbChoix < c.minChoix ? ` (encore ${c.minChoix - d.nbChoix})` : ""}.
            </p>
          )}
          {mine.length > 0 && (
            <ul className="mt-3 space-y-1 text-sm text-slate-800">
              {mine.map((m) => (
                <li key={m.id}>
                  <span className="font-semibold">{m.spe}</span> · {hm(m.startsAt)}-{hm(m.endsAt)}
                  {m.prof ? ` · ${m.prof}` : ""}
                  {m.location ? ` · ${m.location}` : ""}
                </li>
              ))}
            </ul>
          )}
        </div>}

        {error && (
          <div role="alert" className="mt-3 rounded-xl bg-rose-50 px-4 py-3 text-sm font-semibold text-rose-800 ring-1 ring-rose-200">
            {error}
          </div>
        )}

        {!d.valide &&
          days.map(([key, list]) => (
            <section key={key} className="mt-6">
              <h2 className="text-sm font-bold capitalize text-slate-700">{dayLabel(list[0].startsAt)}</h2>
              <ul className="mt-2 space-y-2">
                {list.map((x) => {
                  const reste = Math.max(0, x.places - x.inscrits);
                  return (
                    <li
                      key={x.id}
                      className={`flex items-center justify-between gap-3 rounded-xl bg-white p-3 ring-1 ${x.choisi ? "ring-emerald-400" : "ring-slate-200"}`}
                    >
                      <div className="min-w-0">
                        <div className="text-sm font-bold text-slate-900">
                          {x.spe} <span className="font-normal text-slate-500">· {hm(x.startsAt)}-{hm(x.endsAt)}</span>
                        </div>
                        <div className="text-xs text-slate-500">
                          {x.prof || "—"}
                          {x.location ? ` · ${x.location}` : ""} · {reste} place{reste > 1 ? "s" : ""} restante
                          {reste > 1 ? "s" : ""}
                        </div>
                        {!x.choisi && x.blocage && <div className="mt-0.5 text-xs text-slate-400">{x.blocage}</div>}
                      </div>
                      {c.editable &&
                        (x.choisi ? (
                          <button
                            type="button"
                            disabled={busy !== null}
                            onClick={() => act({ action: "retirer", creneauId: x.id }, x.id)}
                            className="shrink-0 rounded-lg px-3 py-2 text-xs font-bold text-rose-700 ring-1 ring-rose-200 disabled:opacity-50"
                          >
                            Retirer
                          </button>
                        ) : (
                          <button
                            type="button"
                            disabled={busy !== null || Boolean(x.blocage)}
                            onClick={() => act({ action: "choisir", creneauId: x.id }, x.id)}
                            className="shrink-0 rounded-lg bg-slate-900 px-3 py-2 text-xs font-bold text-white disabled:opacity-30"
                          >
                            Choisir
                          </button>
                        ))}
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
      </div>
    </div>
  );
}
