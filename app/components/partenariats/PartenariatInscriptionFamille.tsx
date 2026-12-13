"use client";

import { useCallback, useEffect, useState } from "react";
import PartenariatSignaturePad from "@/app/components/partenariats/PartenariatSignaturePad";
import {
  PARTENARIAT_DOC_MAX_BYTES,
  PARTENARIAT_SESSION_HEADER,
  type PartenariatOffrePublicDetail,
} from "@/app/lib/partenariats-types";

type Enfant = {
  id: string;
  prenom: string;
  nom: string;
  classe: string;
  niveauLabel: string;
  preinscrit: boolean;
  eligible: boolean;
  raison: string | null;
};
type Famille = {
  email: string;
  parent: { prenom: string; nom: string; telephone: string };
  enfants: Enfant[];
};

const input = "rounded-xl border border-slate-200 px-3 py-2 text-sm";
const labelCls = "flex flex-col gap-1 text-xs font-semibold text-slate-600";
const btn =
  "rounded-xl bg-sky-700 px-5 py-2.5 text-sm font-bold text-white hover:bg-sky-800 disabled:opacity-60";

function storageKey(slug: string) {
  return `partenariat-session:${slug}`;
}

/** Inscription réservée aux familles de l’établissement : e-mail → code → enfants → formulaire. */
export default function PartenariatInscriptionFamille({ offre }: { offre: PartenariatOffrePublicDetail }) {
  const [step, setStep] = useState<"email" | "code" | "form" | "done">("email");
  const [email, setEmail] = useState("");
  const [code, setCode] = useState("");
  const [info, setInfo] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [token, setToken] = useState<string | null>(null);
  const [famille, setFamille] = useState<Famille | null>(null);

  const [selected, setSelected] = useState<string[]>([]);
  const [parentFirstName, setParentFirstName] = useState("");
  const [parentLastName, setParentLastName] = useState("");
  const [parentPhone, setParentPhone] = useState("");
  const [answers, setAnswers] = useState<Record<string, string>>({});
  const [files, setFiles] = useState<Record<string, File | null>>({});
  const [engagementAccepted, setEngagementAccepted] = useState(false);
  const [signatureDataUrl, setSignatureDataUrl] = useState<string | null>(null);
  const [dossiers, setDossiers] = useState<Array<{ prenom: string; url: string | null }>>([]);

  const loadFamille = useCallback(
    async (t: string) => {
      const res = await fetch(`/api/partenariats/public/${offre.slug}/famille`, {
        headers: { [PARTENARIAT_SESSION_HEADER]: t },
        cache: "no-store",
      });
      const data = (await res.json()) as Famille & { error?: string };
      if (!res.ok) throw new Error(data.error || "Session expirée.");
      setFamille(data);
      setParentFirstName(data.parent.prenom);
      setParentLastName(data.parent.nom);
      setParentPhone(data.parent.telephone);
      const eligibles = data.enfants.filter((e) => e.eligible);
      setSelected(eligibles.length === 1 ? [eligibles[0].id] : []);
      setStep("form");
    },
    [offre.slug],
  );

  // Reprise après un rechargement de page (session de 2 h gardée dans l’onglet).
  useEffect(() => {
    let saved: string | null = null;
    try {
      saved = sessionStorage.getItem(storageKey(offre.slug));
    } catch {
      saved = null;
    }
    if (!saved) return;
    setToken(saved);
    void loadFamille(saved).catch(() => {
      try {
        sessionStorage.removeItem(storageKey(offre.slug));
      } catch {
        /* rien */
      }
      setToken(null);
    });
  }, [offre.slug, loadFamille]);

  async function askCode(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/partenariats/public/${offre.slug}/acces`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email }),
      });
      const data = (await res.json()) as { message?: string; error?: string };
      if (!res.ok) throw new Error(data.error || "Envoi impossible.");
      setInfo(data.message || null);
      setStep("code");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function checkCode(e: React.FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/partenariats/public/${offre.slug}/acces/verifier`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ email, code }),
      });
      const data = (await res.json()) as { sessionToken?: string; error?: string };
      if (!res.ok || !data.sessionToken) throw new Error(data.error || "Code incorrect.");
      setToken(data.sessionToken);
      try {
        sessionStorage.setItem(storageKey(offre.slug), data.sessionToken);
      } catch {
        /* navigation privée : la session reste en mémoire */
      }
      await loadFamille(data.sessionToken);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  async function submit(e: React.FormEvent) {
    e.preventDefault();
    if (!token) return;
    setBusy(true);
    setError(null);
    try {
      for (const d of offre.formDocuments) {
        const f = files[d.id];
        if (f && f.size > PARTENARIAT_DOC_MAX_BYTES) throw new Error(`« ${f.name} » dépasse 10 Mo.`);
      }
      const fd = new FormData();
      fd.append(
        "data",
        JSON.stringify({
          eleveIds: selected,
          parentFirstName,
          parentLastName,
          parentPhone,
          answers,
          engagementAccepted,
          signatureDataUrl,
        }),
      );
      for (const [docId, f] of Object.entries(files)) {
        if (f) fd.append(`doc:${docId}`, f, f.name);
      }
      const res = await fetch(`/api/partenariats/public/${offre.slug}/inscrire`, {
        method: "POST",
        headers: { [PARTENARIAT_SESSION_HEADER]: token },
        body: fd,
      });
      const data = (await res.json()) as {
        error?: string;
        dossiers?: Array<{ prenom: string; url: string | null }>;
      };
      if (!res.ok) throw new Error(data.error || "Inscription impossible.");
      setDossiers(data.dossiers || []);
      setStep("done");
      try {
        sessionStorage.removeItem(storageKey(offre.slug));
      } catch {
        /* rien */
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  }

  function restart() {
    try {
      sessionStorage.removeItem(storageKey(offre.slug));
    } catch {
      /* rien */
    }
    setToken(null);
    setFamille(null);
    setCode("");
    setInfo(null);
    setError(null);
    setStep("email");
  }

  const errorBox = error ? (
    <p className="rounded-xl border border-rose-200 bg-rose-50 px-3 py-2 text-sm text-rose-800">{error}</p>
  ) : null;

  if (step === "done") {
    return (
      <div className="mt-4 space-y-3 rounded-xl bg-emerald-50 px-4 py-3 text-sm text-emerald-900">
        <p>
          Inscription enregistrée. Elle doit maintenant être validée par l’établissement. Un e-mail de
          confirmation vous est envoyé avec le lien de suivi.
        </p>
        <div className="flex flex-wrap gap-2">
          {dossiers
            .filter((d) => d.url)
            .map((d) => (
              <a
                key={d.url!}
                href={d.url!}
                className="inline-block rounded-lg bg-emerald-700 px-3 py-2 font-bold text-white hover:bg-emerald-800"
              >
                Suivre le dossier de {d.prenom}
              </a>
            ))}
        </div>
      </div>
    );
  }

  if (step === "email") {
    return (
      <form onSubmit={(e) => void askCode(e)} className="mt-4 space-y-3">
        <p className="text-sm text-slate-700">
          L’inscription est réservée aux familles de l’établissement. Indiquez l’adresse e-mail que vous avez
          donnée à l’établissement : vous recevrez un code pour continuer.
        </p>
        <label className={labelCls}>
          Votre adresse e-mail
          <input
            required
            type="email"
            autoComplete="email"
            className={input}
            value={email}
            onChange={(e) => setEmail(e.target.value)}
          />
        </label>
        {errorBox}
        <button type="submit" disabled={busy} className={btn}>
          {busy ? "Envoi…" : "Recevoir mon code"}
        </button>
      </form>
    );
  }

  if (step === "code") {
    return (
      <form onSubmit={(e) => void checkCode(e)} className="mt-4 space-y-3">
        {info ? <p className="rounded-xl bg-sky-50 px-4 py-3 text-sm text-sky-900">{info}</p> : null}
        <label className={labelCls}>
          Code reçu par e-mail (6 chiffres)
          <input
            required
            inputMode="numeric"
            autoComplete="one-time-code"
            maxLength={6}
            className={`${input} max-w-[10rem] tracking-[0.3em]`}
            value={code}
            onChange={(e) => setCode(e.target.value.replace(/\D/g, ""))}
          />
        </label>
        {errorBox}
        <div className="flex flex-wrap items-center gap-3">
          <button type="submit" disabled={busy || code.length !== 6} className={btn}>
            {busy ? "Vérification…" : "Continuer"}
          </button>
          <button type="button" className="text-xs font-bold text-slate-500 hover:underline" onClick={restart}>
            Changer d’adresse / renvoyer un code
          </button>
        </div>
        <p className="text-xs text-slate-500">
          Rien reçu ? Vérifiez vos courriers indésirables. Si votre adresse n’est pas connue de
          l’établissement, contactez {offre.contactName || "l’établissement"}
          {offre.contactEmail ? ` (${offre.contactEmail})` : ""}.
        </p>
      </form>
    );
  }

  if (!famille) return null;
  const eligibles = famille.enfants.filter((e) => e.eligible);

  return (
    <form onSubmit={(e) => void submit(e)} className="mt-4 space-y-5">
      <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl bg-slate-50 px-3 py-2 text-xs text-slate-600">
        <span>
          Connecté avec <strong>{famille.email}</strong> (vérifié par code)
        </span>
        <button type="button" className="font-bold hover:underline" onClick={restart}>
          Ce n’est pas moi
        </button>
      </div>

      <fieldset className="space-y-2">
        <legend className="text-sm font-black text-slate-900">Quel enfant inscrire ?</legend>
        {famille.enfants.map((e) => (
          <label
            key={e.id}
            className={`flex items-center gap-3 rounded-xl border px-3 py-2 text-sm ${
              e.eligible ? "cursor-pointer border-slate-200 bg-white" : "border-slate-100 bg-slate-50 text-slate-400"
            }`}
          >
            <input
              type="checkbox"
              disabled={!e.eligible}
              checked={selected.includes(e.id)}
              onChange={(ev) =>
                setSelected((prev) => (ev.target.checked ? [...prev, e.id] : prev.filter((x) => x !== e.id)))
              }
            />
            <span className="min-w-0 flex-1">
              <span className="font-bold">
                {e.prenom} {e.nom}
              </span>{" "}
              <span className="text-xs">
                {e.classe || e.niveauLabel || ""}
                {e.preinscrit ? " · préinscrit(e)" : ""}
              </span>
            </span>
            {e.raison ? <span className="text-xs font-semibold">{e.raison}</span> : null}
          </label>
        ))}
        {eligibles.length === 0 ? (
          <p className="rounded-xl bg-amber-50 px-4 py-3 text-sm text-amber-900">
            Aucun de vos enfants ne peut être inscrit à cette offre. En cas d’erreur, contactez{" "}
            {offre.contactName || "l’établissement"}
            {offre.contactEmail ? ` (${offre.contactEmail})` : ""}.
          </p>
        ) : null}
      </fieldset>

      {eligibles.length > 0 ? (
        <>
          <fieldset className="grid gap-3 sm:grid-cols-3">
            <legend className="mb-2 text-sm font-black text-slate-900">Responsable légal</legend>
            <label className={labelCls}>
              Prénom *
              <input required className={input} value={parentFirstName} onChange={(e) => setParentFirstName(e.target.value)} />
            </label>
            <label className={labelCls}>
              Nom *
              <input required className={input} value={parentLastName} onChange={(e) => setParentLastName(e.target.value)} />
            </label>
            <label className={labelCls}>
              Téléphone
              <input className={input} value={parentPhone} onChange={(e) => setParentPhone(e.target.value)} />
            </label>
          </fieldset>

          {offre.formQuestions.length > 0 ? (
            <fieldset className="space-y-3">
              <legend className="mb-1 text-sm font-black text-slate-900">Questions</legend>
              {offre.formQuestions.map((q) => (
                <div key={q.id} className={labelCls}>
                  <span>
                    {q.label}
                    {q.required ? " *" : ""}
                  </span>
                  {q.help ? <span className="font-normal text-slate-500">{q.help}</span> : null}
                  {q.type === "oui_non" ? (
                    <div className="flex gap-4 text-sm font-medium text-slate-800">
                      {["oui", "non"].map((v) => (
                        <label key={v} className="inline-flex items-center gap-1.5">
                          <input
                            type="radio"
                            name={`q-${q.id}`}
                            required={q.required}
                            checked={answers[q.id] === v}
                            onChange={() => setAnswers((a) => ({ ...a, [q.id]: v }))}
                          />
                          {v === "oui" ? "Oui" : "Non"}
                        </label>
                      ))}
                    </div>
                  ) : q.type === "choix" ? (
                    <select
                      required={q.required}
                      className={input}
                      value={answers[q.id] || ""}
                      onChange={(e) => setAnswers((a) => ({ ...a, [q.id]: e.target.value }))}
                    >
                      <option value="">—</option>
                      {q.choices.map((c) => (
                        <option key={c} value={c}>
                          {c}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <textarea
                      required={q.required}
                      rows={2}
                      className={input}
                      value={answers[q.id] || ""}
                      onChange={(e) => setAnswers((a) => ({ ...a, [q.id]: e.target.value }))}
                    />
                  )}
                </div>
              ))}
            </fieldset>
          ) : null}

          {offre.formDocuments.length > 0 ? (
            <fieldset className="space-y-3">
              <legend className="mb-1 text-sm font-black text-slate-900">Documents à joindre</legend>
              <p className="text-xs text-slate-500">PDF ou photo, 10 Mo maximum chacun.</p>
              {offre.formDocuments.map((d) => (
                <label key={d.id} className={labelCls}>
                  <span>
                    {d.label}
                    {d.required ? " *" : ""}
                  </span>
                  {d.help ? <span className="font-normal text-slate-500">{d.help}</span> : null}
                  <input
                    type="file"
                    required={d.required}
                    accept="application/pdf,image/jpeg,image/png,image/heic,image/webp"
                    className="text-sm"
                    onChange={(e) => setFiles((f) => ({ ...f, [d.id]: e.target.files?.[0] ?? null }))}
                  />
                </label>
              ))}
            </fieldset>
          ) : null}

          <label className="flex items-start gap-2 text-sm text-slate-700">
            <input
              type="checkbox"
              className="mt-1"
              checked={engagementAccepted}
              onChange={(e) => setEngagementAccepted(e.target.checked)}
              required
            />
            <span>{offre.engagementText}</span>
          </label>

          {offre.requireSignature ? (
            <div>
              <p className="mb-2 text-xs font-semibold text-slate-600">Signature du responsable légal *</p>
              <PartenariatSignaturePad onChange={setSignatureDataUrl} />
              <p className="mt-1 text-[11px] text-slate-500">
                Votre signature est rattachée à l’adresse {famille.email}, vérifiée par le code reçu.
              </p>
            </div>
          ) : null}

          {errorBox}
          <button type="submit" disabled={busy || selected.length === 0} className={btn}>
            {busy
              ? "Envoi…"
              : selected.length > 1
                ? `Inscrire mes ${selected.length} enfants`
                : "Valider l’inscription"}
          </button>
        </>
      ) : null}
    </form>
  );
}
