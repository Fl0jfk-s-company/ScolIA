"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useModalDialog } from "@/app/hooks/useModalDialog";
import type { AnnuaireFiche, AnnuaireNumero } from "@/app/lib/annuaire-appel";

/**
 * « Qui voulez-vous contacter ? » : ligne du menu de gauche (personnel sauf profs).
 * Le micro démarre à l'ouverture ; la voix part au serveur (Voxtral), qui cherche
 * dans l'annuaire interne et relance la question s'il y a plusieurs réponses.
 */

type Fiche = AnnuaireFiche;
type Reponse = { transcription: string; resultats: Fiche[]; question: string | null; error?: string };
type Ligne = { qui: "moi" | "scolia"; texte: string };

const QUESTION_DEPART = "Qui voulez-vous contacter ?";
const SILENCE_MS = 1300;
const SANS_VOIX_MS = 7000;
const MAX_MS = 12000;
/** Pendant qu'on parle, la phrase déjà dite s'affiche (transcription partielle). */
const APERCU_MS = 1100;

const LIBELLE_NUMERO: Record<AnnuaireNumero["type"], string> = {
  poste: "Poste",
  portable: "Portable",
  autre: "",
};


function IconeTete({ className = "" }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={className} aria-hidden>
      <circle cx="12" cy="8" r="4" />
      <path d="M4 21c0-4 3.6-7 8-7s8 3 8 7" />
    </svg>
  );
}

/** Bonhomme + combiné + enveloppe : « qui contacter (téléphone ou e-mail) ». */
function IconeContact({ className = "" }: { className?: string }) {
  return (
    <svg viewBox="0 0 28 28" className={className} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
      <circle cx="10" cy="8" r="3.6" />
      <path d="M3.5 21c0-3.9 2.9-6.6 6.5-6.6 1.5 0 2.8.4 3.9 1.2" />
      <path d="M18.2 4.2c.5-.4 1.1-.3 1.4.2l.9 1.5c.3.5.2 1-.2 1.3l-.6.5c.4 1 1.1 1.8 2 2.3l.6-.4c.4-.3 1-.2 1.3.2l1 1.4c.3.5.2 1.1-.3 1.4l-.8.5c-.6.3-1.3.4-2 .1-2.4-1.1-4.2-3.1-5-5.6-.2-.7 0-1.4.5-1.9z" />
      <rect x="15" y="17.2" width="10" height="7" rx="1.3" />
      <path d="m15.5 18 4.5 3.3 4.5-3.3" />
    </svg>
  );
}

function IconeMicro({ className = "" }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" className={className} aria-hidden>
      <rect x="9" y="3" width="6" height="11" rx="3" />
      <path d="M5 11a7 7 0 0 0 14 0M12 18v3" />
    </svg>
  );
}

function choisirFormat(): { mimeType: string; fichier: string } | null {
  if (typeof MediaRecorder === "undefined") return null;
  const options = [
    { mimeType: "audio/webm;codecs=opus", fichier: "appel.webm" },
    { mimeType: "audio/webm", fichier: "appel.webm" },
    { mimeType: "audio/mp4", fichier: "appel.mp4" },
    { mimeType: "audio/ogg;codecs=opus", fichier: "appel.ogg" },
  ];
  return options.find((o) => MediaRecorder.isTypeSupported(o.mimeType)) ?? { mimeType: "", fichier: "appel.webm" };
}

export default function AnnuaireAppel({ onOpen }: { onOpen?: () => void }) {
  const [open, setOpen] = useState(false);
  return (
    <>
      <button
        type="button"
        onClick={() => {
          onOpen?.();
          setOpen(true);
        }}
        title="Qui contacter ? Téléphone et e-mail d'un collègue, à la voix ou au clavier"
        aria-label="Qui contacter ?"
        className="flex h-14 w-12 shrink-0 items-center justify-center rounded-xl transition hover:bg-white/60"
      >
        <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-[var(--dash-lime)] text-[var(--dash-ink)] shadow-sm">
          <IconeContact className="h-7 w-7" />
        </span>
      </button>
      {open && typeof document !== "undefined"
        ? createPortal(<FenetreAppel onClose={() => setOpen(false)} />, document.body)
        : null}
    </>
  );
}

function FenetreAppel({ onClose }: { onClose: () => void }) {
  const { panelRef } = useModalDialog(true, onClose);
  const [lignes, setLignes] = useState<Ligne[]>([{ qui: "scolia", texte: QUESTION_DEPART }]);
  const [resultats, setResultats] = useState<Fiche[]>([]);
  const [parmi, setParmi] = useState<string[] | null>(null);
  const [ecoute, setEcoute] = useState(false);
  const [envoi, setEnvoi] = useState(false);
  const [texte, setTexte] = useState("");
  const [copie, setCopie] = useState<string | null>(null);
  const [microIndispo, setMicroIndispo] = useState(false);
  const [parle, setParle] = useState(false);
  const [apercu, setApercu] = useState("");

  const recorderRef = useRef<MediaRecorder | null>(null);
  const streamRef = useRef<MediaStream | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const timersRef = useRef<number[]>([]);
  const annuleRef = useRef(false);
  const parmiRef = useRef<string[] | null>(null);
  parmiRef.current = parmi;
  const finRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    finRef.current?.scrollIntoView({ block: "nearest" });
  }, [lignes, resultats, apercu, parle]);

  const couperMicro = useCallback(() => {
    for (const t of timersRef.current) {
      window.clearTimeout(t);
      window.clearInterval(t);
    }
    timersRef.current = [];
    streamRef.current?.getTracks().forEach((t) => t.stop());
    streamRef.current = null;
    void audioCtxRef.current?.close().catch(() => {});
    audioCtxRef.current = null;
  }, []);

  const traiterReponse = useCallback((r: Reponse) => {
    if (r.transcription) setLignes((l) => [...l, { qui: "moi", texte: r.transcription }]);
    setResultats(r.resultats);
    if (r.question) {
      setLignes((l) => [...l, { qui: "scolia", texte: r.question! }]);
    }
    setParmi(r.resultats.length > 1 ? r.resultats.map((f) => f.id) : null);
    return Boolean(r.question && r.resultats.length > 1);
  }, []);

  const demarrerEcouteRef = useRef<() => void>(() => {});

  const envoyer = useCallback(
    async (corps: { audio?: Blob; fichier?: string; question?: string }) => {
      setEnvoi(true);
      try {
        let res: Response;
        const p = parmiRef.current;
        if (corps.audio) {
          const form = new FormData();
          form.append("audio", corps.audio, corps.fichier || "appel.webm");
          if (p) form.append("parmi", JSON.stringify(p));
          res = await fetch("/api/annuaire-appel", { method: "POST", body: form });
        } else {
          setLignes((l) => [...l, { qui: "moi", texte: corps.question || "" }]);
          res = await fetch("/api/annuaire-appel", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ question: corps.question, parmi: p }),
          });
        }
        const json = (await res.json().catch(() => ({}))) as Reponse;
        if (!res.ok) {
          setLignes((l) => [...l, { qui: "scolia", texte: json.error || "Service indisponible." }]);
          return;
        }
        // Le texte tapé est déjà affiché : on n'affiche pas deux fois la transcription.
        const relance = traiterReponse(corps.audio ? json : { ...json, transcription: "" });
        setApercu("");
        if (relance && corps.audio && !annuleRef.current) demarrerEcouteRef.current();
      } catch {
        setLignes((l) => [...l, { qui: "scolia", texte: "Connexion impossible. Réessayez." }]);
      } finally {
        setApercu("");
        setEnvoi(false);
      }
    },
    [traiterReponse],
  );

  const arreterEcoute = useCallback(() => {
    const rec = recorderRef.current;
    if (rec && rec.state !== "inactive") rec.stop();
    else couperMicro();
  }, [couperMicro]);

  const demarrerEcoute = useCallback(async () => {
    if (recorderRef.current && recorderRef.current.state !== "inactive") return;
    const format = choisirFormat();
    if (!format || !navigator.mediaDevices?.getUserMedia) {
      setMicroIndispo(true);
      return;
    }
    let stream: MediaStream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    } catch {
      setMicroIndispo(true);
      setLignes((l) =>
        l.some((x) => x.texte.startsWith("Micro refusé"))
          ? l
          : [...l, { qui: "scolia", texte: "Micro refusé : tapez le nom ci-dessous." }],
      );
      return;
    }
    if (annuleRef.current) {
      stream.getTracks().forEach((t) => t.stop());
      return;
    }
    streamRef.current = stream;
    const morceaux: Blob[] = [];
    const rec = new MediaRecorder(stream, format.mimeType ? { mimeType: format.mimeType } : undefined);
    recorderRef.current = rec;
    let voixEntendue = false;
    let apercuEnCours = false;
    let fini = false;
    setParle(false);
    setApercu("");

    // Aperçu en direct : on envoie ce qui a déjà été dit, une requête à la fois.
    const envoyerApercu = async () => {
      if (!voixEntendue || apercuEnCours || fini || morceaux.length === 0) return;
      apercuEnCours = true;
      try {
        const form = new FormData();
        form.append("audio", new Blob(morceaux, { type: rec.mimeType || format.mimeType || "audio/webm" }), format.fichier);
        form.append("apercu", "1");
        const res = await fetch("/api/annuaire-appel", { method: "POST", body: form });
        const json = (await res.json().catch(() => ({}))) as { transcription?: unknown };
        const t = typeof json.transcription === "string" ? json.transcription.trim() : "";
        if (t && !fini && !annuleRef.current) setApercu(t);
      } catch {
        /* l'aperçu est un confort : la transcription finale suit */
      } finally {
        apercuEnCours = false;
      }
    };

    rec.ondataavailable = (e) => {
      if (e.data.size > 0) morceaux.push(e.data);
    };
    rec.onstop = () => {
      fini = true;
      setParle(false);
      couperMicro();
      setEcoute(false);
      recorderRef.current = null;
      if (annuleRef.current) return;
      if (!voixEntendue || morceaux.length === 0) {
        setLignes((l) => [...l, { qui: "scolia", texte: "Je n'ai rien entendu. Cliquez sur le micro ou tapez le nom." }]);
        return;
      }
      const audio = new Blob(morceaux, { type: rec.mimeType || format.mimeType || "audio/webm" });
      void envoyer({ audio, fichier: format.fichier });
    };

    // Détection simple du silence : on s'arrête ~1,3 s après la fin de la phrase.
    try {
      const ctx = new AudioContext();
      audioCtxRef.current = ctx;
      const analyser = ctx.createAnalyser();
      analyser.fftSize = 1024;
      ctx.createMediaStreamSource(stream).connect(analyser);
      const buf = new Uint8Array(analyser.fftSize);
      let dernierSon = Date.now();
      const debut = Date.now();
      const tick = window.setInterval(() => {
        analyser.getByteTimeDomainData(buf);
        let somme = 0;
        for (const v of buf) somme += (v - 128) * (v - 128);
        const niveau = Math.sqrt(somme / buf.length);
        const maintenant = Date.now();
        if (niveau > 6) {
          if (!voixEntendue) setParle(true);
          voixEntendue = true;
          dernierSon = maintenant;
        }
        if (
          (voixEntendue && maintenant - dernierSon > SILENCE_MS) ||
          (!voixEntendue && maintenant - debut > SANS_VOIX_MS)
        ) {
          if (rec.state !== "inactive") rec.stop();
        }
      }, 100);
      timersRef.current.push(tick);
    } catch {
      voixEntendue = true; // pas d'analyse possible : l'utilisateur arrête lui-même
    }
    timersRef.current.push(
      window.setTimeout(() => {
        if (rec.state !== "inactive") rec.stop();
      }, MAX_MS),
      window.setInterval(() => void envoyerApercu(), APERCU_MS),
    );

    rec.start(250);
    setEcoute(true);
  }, [couperMicro, envoyer]);
  demarrerEcouteRef.current = () => void demarrerEcoute();

  // Le micro démarre à l'ouverture ; tout est coupé à la fermeture.
  useEffect(() => {
    annuleRef.current = false;
    void demarrerEcoute();
    return () => {
      annuleRef.current = true;
      const rec = recorderRef.current;
      if (rec && rec.state !== "inactive") rec.stop();
      couperMicro();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function recommencer() {
    arreterEcoute();
    setParmi(null);
    setResultats([]);
    setLignes([{ qui: "scolia", texte: QUESTION_DEPART }]);
    setTimeout(() => void demarrerEcoute(), 150);
  }

  function choisir(fiche: Fiche) {
    arreterEcoute();
    setResultats([fiche]);
    setParmi(null);
    setLignes((l) => [...l, { qui: "moi", texte: fiche.nom }]);
  }

  async function copier(numero: string) {
    try {
      await navigator.clipboard.writeText(numero);
      setCopie(numero);
      window.setTimeout(() => setCopie(null), 1500);
    } catch {
      /* presse-papiers indisponible */
    }
  }

  function envoyerTexte(e: React.FormEvent) {
    e.preventDefault();
    const q = texte.trim();
    if (!q || envoi) return;
    arreterEcoute();
    setTexte("");
    void envoyer({ question: q });
  }

  const plusieurs = resultats.length > 1;

  return (
    <div
      className="fixed inset-0 z-[200] flex items-end justify-center bg-black/40 p-3 sm:items-center"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={panelRef}
        role="dialog"
        aria-modal="true"
        aria-labelledby="annuaire-appel-titre"
        className="flex max-h-[85vh] w-full max-w-md flex-col overflow-hidden rounded-3xl bg-white shadow-2xl"
      >
        <div className="flex items-center gap-2 border-b border-black/5 px-4 py-3">
          <span className="flex h-8 w-8 items-center justify-center rounded-full bg-[var(--dash-lime)] text-[var(--dash-ink)]">
            <IconeTete className="h-4 w-4" />
          </span>
          <h2 id="annuaire-appel-titre" data-modal-title tabIndex={-1} className="flex-1 text-base font-bold text-[var(--dash-ink)] outline-none">
            Qui contacter ?
          </h2>
          <button type="button" onClick={recommencer} className="rounded-full px-2.5 py-1 text-xs font-semibold text-[var(--dash-mid)] hover:bg-black/5">
            Recommencer
          </button>
          <button type="button" onClick={onClose} aria-label="Fermer" className="rounded-full px-2 py-1 text-lg leading-none text-[var(--dash-mid)] hover:bg-black/5">
            ×
          </button>
        </div>

        <div className="flex-1 space-y-2 overflow-y-auto px-4 py-3" aria-live="polite">
          {lignes.map((l, i) => (
            <div key={i} className={l.qui === "moi" ? "flex justify-end" : "flex"}>
              <p
                className={`max-w-[85%] rounded-2xl px-3 py-1.5 text-sm ${
                  l.qui === "moi" ? "bg-[var(--dash-ink)] text-white" : "bg-[var(--dash-surface)] text-[var(--dash-ink)]"
                }`}
              >
                {l.texte}
              </p>
            </div>
          ))}

          {(ecoute && parle) || (envoi && apercu) ? (
            <div className="flex justify-end">
              <p className="max-w-[85%] rounded-2xl bg-[var(--dash-ink)]/70 px-3 py-1.5 text-sm italic text-white">
                {apercu || "…"}
                {ecoute ? <span className="ml-1 inline-block animate-pulse" aria-hidden>●</span> : null}
              </p>
            </div>
          ) : null}

          {resultats.length > 0 ? (
            <ul className="space-y-2 pt-1">
              {resultats.map((f) => (
                <li key={f.id} className="rounded-2xl border border-black/10 p-3">
                  <div className="flex items-start gap-2">
                    {f.photo ? (
                      // eslint-disable-next-line @next/next/no-img-element
                      <img src={f.photo} alt="" className="h-9 w-9 shrink-0 rounded-full object-cover" />
                    ) : null}
                    <div className="min-w-0 flex-1">
                      <p className="text-sm font-bold text-[var(--dash-ink)]">{f.nom}</p>
                      <p className="text-xs text-[var(--dash-mid)]">{f.fonction}</p>
                    </div>
                    {plusieurs ? (
                      <button
                        type="button"
                        onClick={() => choisir(f)}
                        className="shrink-0 rounded-full bg-[var(--dash-lime)] px-3 py-1 text-xs font-bold text-[var(--dash-ink)]"
                      >
                        Choisir
                      </button>
                    ) : null}
                  </div>
                  <div className="mt-2 flex flex-wrap gap-2">
                    {f.numeros.map((n) => (
                      <span
                        key={n.numero}
                        className={`rounded-xl px-3 py-1.5 text-sm font-bold ${
                          f.urgence ? "bg-red-600 text-white" : "bg-[var(--dash-ink)] text-white"
                        }`}
                      >
                        📞 {LIBELLE_NUMERO[n.type] ? `${LIBELLE_NUMERO[n.type]} ` : ""}{n.numero}
                      </span>
                    ))}
                    {f.emails.map((email) => (
                      <div key={email} className="flex min-w-0 max-w-full items-center gap-1">
                        <a
                          href={`mailto:${email}`}
                          className="min-w-0 break-all rounded-xl bg-[var(--dash-surface)] px-3 py-1.5 text-sm font-semibold text-[var(--dash-ink)] hover:bg-black/10"
                          title="Écrire un e-mail"
                        >
                          ✉️ {email}
                        </a>
                        <button
                          type="button"
                          onClick={() => void copier(email)}
                          className="rounded-lg px-1.5 py-1 text-xs text-[var(--dash-mid)] hover:bg-black/5"
                          title="Copier l'adresse"
                        >
                          {copie === email ? "Copié" : "Copier"}
                        </button>
                      </div>
                    ))}
                  </div>
                </li>
              ))}
            </ul>
          ) : null}
          <div ref={finRef} />
        </div>

        <form onSubmit={envoyerTexte} className="flex items-center gap-2 border-t border-black/5 px-3 py-3">
          {!microIndispo ? (
            <button
              type="button"
              onClick={() => (ecoute ? arreterEcoute() : void demarrerEcoute())}
              disabled={envoi}
              aria-label={ecoute ? "Arrêter l'écoute" : "Parler"}
              title={ecoute ? "J'ai fini" : "Parler"}
              className={`relative flex h-10 w-10 shrink-0 items-center justify-center rounded-full transition ${
                ecoute ? "bg-red-600 text-white" : "bg-[var(--dash-ink)] text-white"
              } disabled:opacity-40`}
            >
              {ecoute ? <span className="absolute inset-0 animate-ping rounded-full bg-red-500/40" aria-hidden /> : null}
              <IconeMicro className="relative h-5 w-5" />
            </button>
          ) : null}
          <input
            value={texte}
            onChange={(e) => setTexte(e.target.value)}
            placeholder={ecoute ? (parle ? "Je vous entends… (pause = j'ai fini)" : "Je vous écoute…") : envoi ? "Je cherche…" : "Nom, prénom ou fonction"}
            className="min-w-0 flex-1 rounded-full border border-black/10 bg-[var(--dash-surface)] px-4 py-2 text-sm outline-none focus:border-[var(--dash-ink)]"
            aria-label="Nom, prénom ou fonction"
          />
          <button
            type="submit"
            disabled={!texte.trim() || envoi}
            className="shrink-0 rounded-full bg-[var(--dash-lime)] px-3 py-2 text-sm font-bold text-[var(--dash-ink)] disabled:opacity-40"
          >
            OK
          </button>
        </form>
      </div>
    </div>
  );
}
