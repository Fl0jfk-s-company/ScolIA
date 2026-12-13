"use client";

import { useCallback, useEffect, useMemo, useState } from "react";
import {
  api,
  btnCls,
  btnDarkCls,
  btnDangerCls,
  cardCls,
  inputCls,
  type DestinataireView,
  type MeInfo,
  type Membre,
} from "./shared";

function norm(s: string) {
  return s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
}

function MembrePicker({
  membres,
  onPick,
  placeholder,
  exclude,
}: {
  membres: Membre[];
  onPick: (m: Membre) => void;
  placeholder: string;
  exclude?: Set<string>;
}) {
  const [q, setQ] = useState("");
  const res = useMemo(() => {
    const n = norm(q.trim());
    if (n.length < 2) return [];
    return membres.filter((m) => !exclude?.has(m.userId) && norm(`${m.displayName} ${m.email}`).includes(n)).slice(0, 8);
  }, [q, membres, exclude]);
  return (
    <div>
      <input className={inputCls} placeholder={placeholder} value={q} onChange={(e) => setQ(e.target.value)} />
      {res.length > 0 && (
        <ul className="mt-1 divide-y divide-slate-100 overflow-hidden rounded-xl ring-1 ring-slate-200">
          {res.map((m) => (
            <li key={m.userId}>
              <button
                type="button"
                className="block min-h-11 w-full px-3 py-2 text-left text-base hover:bg-slate-50"
                onClick={() => {
                  onPick(m);
                  setQ("");
                }}
              >
                <span className="font-semibold text-slate-900">{m.displayName}</span>{" "}
                <span className="text-sm text-slate-500">{m.email}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

function DestRow({ d, onChanged, flash }: { d: DestinataireView; onChanged: () => void; flash: (t: string, ok?: boolean) => void }) {
  const [phone, setPhone] = useState(d.phoneMobile ?? "");
  const [busy, setBusy] = useState(false);

  async function patch(body: Record<string, unknown>, ok: string) {
    setBusy(true);
    try {
      await api(`/api/remplacements/destinataires/${encodeURIComponent(d.id)}`, { method: "PATCH", body: JSON.stringify(body) });
      flash(ok);
      onChanged();
    } catch (e) {
      flash(e instanceof Error ? e.message : "Erreur.", false);
    } finally {
      setBusy(false);
    }
  }
  async function remove() {
    if (!window.confirm(`Retirer ${d.displayName} de la liste ?`)) return;
    setBusy(true);
    try {
      await api(`/api/remplacements/destinataires/${encodeURIComponent(d.id)}`, { method: "DELETE" });
      onChanged();
    } catch (e) {
      flash(e instanceof Error ? e.message : "Erreur.", false);
    } finally {
      setBusy(false);
    }
  }

  return (
    <li className={`rounded-xl p-3 ring-1 ring-slate-200 ${d.actif ? "bg-white" : "bg-slate-50 opacity-70"}`}>
      <div className="flex flex-wrap items-center gap-2">
        <span className="text-base font-bold text-slate-900">{d.displayName}</span>
        <span className="text-xs text-slate-500">{d.email}</span>
        {!d.phoneMobile && <span className="text-xs font-semibold text-amber-700">pas de portable</span>}
        {!d.actif && <span className="text-xs font-semibold text-slate-500">désactivé</span>}
      </div>
      <div className="mt-2 flex flex-wrap gap-2">
        <input
          className={`${inputCls} min-w-0 flex-1`}
          inputMode="tel"
          placeholder={d.phoneMasque || "Portable (06 / 07…)"}
          value={phone}
          onChange={(e) => setPhone(e.target.value)}
        />
        <button type="button" className={btnCls} disabled={busy || phone === (d.phoneMobile ?? "")} onClick={() => patch({ phoneMobile: phone }, "Portable enregistré.")}>
          Enregistrer
        </button>
        <button type="button" className={btnCls} disabled={busy} onClick={() => patch({ actif: !d.actif }, d.actif ? "Désactivé." : "Réactivé.")}>
          {d.actif ? "Désactiver" : "Réactiver"}
        </button>
        <button type="button" className={btnDangerCls} disabled={busy} onClick={remove}>
          Retirer
        </button>
      </div>
    </li>
  );
}

export default function ReglagesTab({ me, onReglagesChanged }: { me: MeInfo; onReglagesChanged: () => void }) {
  const [membres, setMembres] = useState<Membre[]>([]);
  const [dests, setDests] = useState<DestinataireView[]>([]);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [expediteur, setExpediteur] = useState(me.reglages.smsExpediteur ?? "");
  const [testPhone, setTestPhone] = useState("");
  const [busy, setBusy] = useState(false);
  const [testRes, setTestRes] = useState<string>("");

  const flash = useCallback((text: string, ok = true) => setMsg({ ok, text }), []);

  const loadDests = useCallback(async () => {
    try {
      const j = await api<{ destinataires: DestinataireView[] }>("/api/remplacements/destinataires");
      setDests(j.destinataires);
    } catch (e) {
      flash(e instanceof Error ? e.message : "Erreur.", false);
    }
  }, [flash]);

  useEffect(() => {
    void loadDests();
    api<{ membres: Membre[] }>("/api/remplacements/membres")
      .then((j) => setMembres(j.membres))
      .catch(() => setMembres([]));
  }, [loadDests]);

  async function saveReglages(body: Record<string, unknown>, ok: string) {
    setBusy(true);
    try {
      await api("/api/remplacements/reglages", { method: "PUT", body: JSON.stringify(body) });
      flash(ok);
      onReglagesChanged();
    } catch (e) {
      flash(e instanceof Error ? e.message : "Erreur.", false);
    } finally {
      setBusy(false);
    }
  }

  async function addDest(m: Membre) {
    try {
      await api("/api/remplacements/destinataires", { method: "POST", body: JSON.stringify({ userId: m.userId }) });
      flash(`${m.displayName} ajouté(e).`);
      await loadDests();
    } catch (e) {
      flash(e instanceof Error ? e.message : "Erreur.", false);
    }
  }

  async function test(canal: "email" | "sms") {
    setBusy(true);
    setTestRes("");
    try {
      const j = await api<{ ok: boolean; statut: string; detail: string }>("/api/remplacements/test", {
        method: "POST",
        body: JSON.stringify(canal === "sms" ? { canal, phone: testPhone } : { canal }),
      });
      setTestRes(`${j.ok ? "Réussi" : "Échec"} — ${j.detail || j.statut}`);
    } catch (e) {
      setTestRes(e instanceof Error ? e.message : "Erreur.");
    } finally {
      setBusy(false);
    }
  }

  const present = useMemo(() => new Set(dests.map((d) => d.userId)), [dests]);

  return (
    <div className="space-y-4">
      {msg && (
        <p className={`rounded-xl px-3 py-2 text-sm font-semibold ${msg.ok ? "bg-emerald-50 text-emerald-800" : "bg-rose-50 text-rose-800"}`}>{msg.text}</p>
      )}

      {me.isAdmin && (
        <div className={`${cardCls} space-y-3`}>
          <h2 className="text-base font-bold text-slate-900">Gestionnaire et SMS</h2>
          <div>
            <div className="text-sm font-semibold text-slate-700">
              Gestionnaire actuelle : {me.reglages.gestionnaireNom || "non désignée"}
            </div>
            <div className="mt-1">
              <MembrePicker
                membres={membres}
                placeholder="Rechercher une personne pour la désigner…"
                onPick={(m) => saveReglages({ gestionnaireUserId: m.userId }, `${m.displayName} est désignée gestionnaire.`)}
              />
            </div>
          </div>
          <label className="block text-sm font-semibold text-slate-700">
            Nom d&apos;expéditeur SMS (3 à 11 lettres ou chiffres)
            <div className="mt-1 flex gap-2">
              <input className={inputCls} maxLength={11} value={expediteur} onChange={(e) => setExpediteur(e.target.value)} />
              <button type="button" className={btnCls} disabled={busy || expediteur === me.reglages.smsExpediteur} onClick={() => saveReglages({ smsExpediteur: expediteur }, "Expéditeur enregistré.")}>
                Enregistrer
              </button>
            </div>
          </label>
          <label className="flex items-center gap-3 text-base font-semibold">
            <input type="checkbox" className="h-5 w-5" checked={me.reglages.smsActif} disabled={busy} onChange={(e) => saveReglages({ smsActif: e.target.checked }, e.target.checked ? "SMS activés." : "SMS désactivés.")} />
            SMS activé
          </label>
          <label className="flex items-center gap-3 text-base font-semibold">
            <input type="checkbox" className="h-5 w-5" checked={me.reglages.smsModeEssai} disabled={busy} onChange={(e) => saveReglages({ smsModeEssai: e.target.checked }, e.target.checked ? "Mode essai activé." : "Mode essai désactivé : les SMS seront réels.")} />
            Mode essai (aucun SMS réel envoyé)
          </label>
          {!me.smsConfigured && <p className="text-sm text-slate-500">Le compte SMS n&apos;est pas encore configuré : seuls l&apos;e-mail et la notification fonctionnent.</p>}
        </div>
      )}

      <div className={`${cardCls} space-y-3`}>
        <h2 className="text-base font-bold text-slate-900">Surveillants à prévenir</h2>
        <MembrePicker membres={membres} exclude={present} placeholder="Ajouter une personne (tapez 2 lettres)…" onPick={addDest} />
        {dests.length === 0 ? (
          <p className="text-sm text-slate-500">Aucun destinataire pour l&apos;instant.</p>
        ) : (
          <ul className="space-y-2">
            {dests.map((d) => (
              <DestRow key={d.id} d={d} onChanged={loadDests} flash={flash} />
            ))}
          </ul>
        )}
      </div>

      <div className={`${cardCls} space-y-3`}>
        <h2 className="text-base font-bold text-slate-900">Tester</h2>
        <button type="button" className={`${btnCls} w-full sm:w-auto`} disabled={busy} onClick={() => test("email")}>
          M&apos;envoyer un e-mail de test
        </button>
        <div className="flex flex-wrap gap-2">
          <input className={`${inputCls} min-w-0 flex-1`} inputMode="tel" placeholder="Mon portable (06 / 07…)" value={testPhone} onChange={(e) => setTestPhone(e.target.value)} />
          <button type="button" className={btnDarkCls} disabled={busy || !testPhone.trim()} onClick={() => test("sms")}>
            M&apos;envoyer un SMS de test
          </button>
        </div>
        {testRes && <p className="rounded-xl bg-slate-50 px-3 py-2 text-sm font-semibold text-slate-800">{testRes}</p>}
      </div>
    </div>
  );
}
