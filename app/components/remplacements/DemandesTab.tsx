"use client";

import { useCallback, useEffect, useState } from "react";
import type { RemplacementDemandeSummary } from "@/app/lib/remplacements-db";
import DemandeDetail from "./DemandeDetail";
import {
  api,
  btnCls,
  btnDarkCls,
  cardCls,
  fmtDate,
  inputCls,
  STATUT_LABEL,
  type MeInfo,
} from "./shared";

type CreneauForm = { debut: string; fin: string; mission: string; lieu: string };

function todayIso(): string {
  return new Date().toLocaleDateString("fr-CA", { timeZone: "Europe/Paris" });
}

function plusHours(hhmm: string, h: number): string {
  const [hh, mm] = hhmm.split(":").map(Number);
  const t = Math.min(23 * 60 + 59, hh * 60 + mm + h * 60);
  return `${String(Math.floor(t / 60)).padStart(2, "0")}:${String(t % 60).padStart(2, "0")}`;
}

function NouvelleDemande({ onCreated, onCancel }: { onCreated: (id: string) => void; onCancel: () => void }) {
  const [date, setDate] = useState(todayIso());
  const [remplace, setRemplace] = useState("");
  const [note, setNote] = useState("");
  const [deadline, setDeadline] = useState("");
  const [creneaux, setCreneaux] = useState<CreneauForm[]>([{ debut: "08:00", fin: "12:00", mission: "", lieu: "" }]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  function setC(i: number, patch: Partial<CreneauForm>) {
    setCreneaux((l) => l.map((c, k) => (k === i ? { ...c, ...patch } : c)));
  }
  function addC() {
    setCreneaux((l) => {
      const last = l[l.length - 1];
      const debut = last?.fin || "14:00";
      return [...l, { debut, fin: plusHours(debut, 3), mission: last?.mission || "", lieu: last?.lieu || "" }];
    });
  }

  async function submit() {
    setBusy(true);
    setError("");
    try {
      const j = await api<{ id: string }>("/api/remplacements/demandes", {
        method: "POST",
        body: JSON.stringify({
          date,
          remplaceLabel: remplace.trim() || undefined,
          note: note.trim() || undefined,
          deadline: deadline ? new Date(deadline).toISOString() : undefined,
          creneaux: creneaux.map((c) => ({
            debut: c.debut,
            fin: c.fin,
            mission: c.mission.trim() || undefined,
            lieu: c.lieu.trim() || undefined,
          })),
        }),
      });
      onCreated(j.id);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Erreur.");
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className={`${cardCls} space-y-4`}>
      <h2 className="text-lg font-bold text-slate-900">Nouvelle demande</h2>
      <label className="block text-sm font-semibold text-slate-700">
        Date
        <input type="date" className={`${inputCls} mt-1`} value={date} onChange={(e) => setDate(e.target.value)} />
      </label>
      <label className="block text-sm font-semibold text-slate-700">
        Personne remplacée
        <input className={`${inputCls} mt-1`} value={remplace} onChange={(e) => setRemplace(e.target.value)} placeholder="Ex. Mme Martin" />
      </label>
      <div className="space-y-3">
        <div className="text-sm font-semibold text-slate-700">Créneaux</div>
        {creneaux.map((c, i) => (
          <div key={i} className="space-y-2 rounded-xl bg-slate-50 p-3 ring-1 ring-slate-200">
            <div className="grid grid-cols-2 gap-2">
              <label className="text-xs font-semibold text-slate-600">
                Début
                <input type="time" className={`${inputCls} mt-1`} value={c.debut} onChange={(e) => setC(i, { debut: e.target.value })} />
              </label>
              <label className="text-xs font-semibold text-slate-600">
                Fin
                <input type="time" className={`${inputCls} mt-1`} value={c.fin} onChange={(e) => setC(i, { fin: e.target.value })} />
              </label>
            </div>
            <input className={inputCls} placeholder="Mission (ex. surveillance cour)" value={c.mission} onChange={(e) => setC(i, { mission: e.target.value })} />
            <input className={inputCls} placeholder="Lieu (ex. cour du collège)" value={c.lieu} onChange={(e) => setC(i, { lieu: e.target.value })} />
            {creneaux.length > 1 && (
              <button type="button" className="text-sm font-bold text-rose-700 underline" onClick={() => setCreneaux((l) => l.filter((_, k) => k !== i))}>
                Supprimer ce créneau
              </button>
            )}
          </div>
        ))}
        <button type="button" className={btnCls} onClick={addC}>
          + Ajouter un créneau
        </button>
      </div>
      <label className="block text-sm font-semibold text-slate-700">
        Note (facultatif)
        <textarea className={`${inputCls} mt-1`} rows={2} value={note} onChange={(e) => setNote(e.target.value)} />
        <span className="mt-1 block text-xs font-normal text-slate-500">
          Visible par les surveillants contactés. N&apos;indiquez pas de motif médical.
        </span>
      </label>
      <label className="block text-sm font-semibold text-slate-700">
        Heure limite de réponse (facultatif)
        <input type="datetime-local" className={`${inputCls} mt-1`} value={deadline} onChange={(e) => setDeadline(e.target.value)} />
      </label>
      {error && <p className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-800">{error}</p>}
      <div className="flex flex-wrap gap-2">
        <button type="button" className={btnDarkCls} disabled={busy} onClick={submit}>
          {busy ? "Création…" : "Créer la demande"}
        </button>
        <button type="button" className={btnCls} onClick={onCancel}>
          Annuler
        </button>
      </div>
    </div>
  );
}

export default function DemandesTab({ me }: { me: MeInfo }) {
  const [periode, setPeriode] = useState<"avenir" | "passees">("avenir");
  const [demandes, setDemandes] = useState<RemplacementDemandeSummary[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [creating, setCreating] = useState(false);
  const [openId, setOpenId] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      const j = await api<{ demandes: RemplacementDemandeSummary[] }>(`/api/remplacements/demandes?periode=${periode}`);
      setDemandes(j.demandes);
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Erreur.");
    } finally {
      setLoading(false);
    }
  }, [periode]);

  useEffect(() => {
    setLoading(true);
    void load();
  }, [load]);

  if (openId) {
    return (
      <DemandeDetail
        id={openId}
        me={me}
        onBack={() => {
          setOpenId(null);
          void load();
        }}
      />
    );
  }

  if (creating) {
    return (
      <NouvelleDemande
        onCancel={() => setCreating(false)}
        onCreated={(id) => {
          setCreating(false);
          setOpenId(id);
        }}
      />
    );
  }

  return (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center gap-2">
        <button type="button" className={btnDarkCls} onClick={() => setCreating(true)}>
          + Nouvelle demande
        </button>
        <div className="ml-auto flex gap-1">
          {(["avenir", "passees"] as const).map((p) => (
            <button
              key={p}
              type="button"
              onClick={() => setPeriode(p)}
              className={`rounded-xl px-3 py-2 text-sm font-bold ${periode === p ? "bg-slate-900 text-white" : "ring-1 ring-slate-300 text-slate-700"}`}
            >
              {p === "avenir" ? "À venir" : "Passées"}
            </button>
          ))}
        </div>
      </div>
      {error && <p className="rounded-xl bg-rose-50 px-3 py-2 text-sm font-semibold text-rose-800">{error}</p>}
      {loading ? (
        <p className="text-sm text-slate-500">Chargement…</p>
      ) : demandes.length === 0 ? (
        <p className={`${cardCls} text-center text-sm text-slate-500`}>
          {periode === "avenir" ? "Aucune demande à venir." : "Aucune demande passée."}
        </p>
      ) : (
        <ul className="space-y-2">
          {demandes.map((d) => {
            const st = STATUT_LABEL[d.statut];
            return (
              <li key={d.id}>
                <button type="button" onClick={() => setOpenId(d.id)} className={`${cardCls} block w-full text-left hover:bg-slate-50`}>
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="text-base font-bold capitalize text-slate-900">{fmtDate(d.date)}</span>
                    <span className={`rounded-full px-2 py-0.5 text-xs font-bold ${st.cls}`}>{st.text}</span>
                  </div>
                  <div className="mt-1 text-sm text-slate-600">
                    {d.remplaceLabel ? `Remplace ${d.remplaceLabel} · ` : ""}
                    {d.nbCreneaux} créneau{d.nbCreneaux > 1 ? "x" : ""} · {d.nbReponses}/{d.nbInvitations} réponse
                    {d.nbReponses > 1 ? "s" : ""}
                  </div>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
