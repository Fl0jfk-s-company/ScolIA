"use client";

import { useCallback, useEffect, useRef, useState } from "react";
import { useRouter, useSearchParams } from "next/navigation";
import StageCancelledPublicPage from "@/app/components/stages/StageCancelledPublicPage";
import StageConventionPdfPreview from "@/app/components/stages/StageConventionPdfPreview";
import StageOtpCodeInput from "@/app/components/stages/StageOtpCodeInput";
import StageScheduleEditor from "@/app/components/stages/StageScheduleEditor";
import StageOutOfPeriodAlert from "@/app/components/stages/StageOutOfPeriodAlert";
import StageDiscussionChat from "@/app/components/stages/StageDiscussionChat";
import StageCompanyDetailsForm from "@/app/components/stages/StageCompanyDetailsForm";
import type {
  StageCompanyDetails,
  StageDiscussionMessage,
  StageSchedule,
} from "@/app/lib/stage-types";
import type { StagePeriodAlignment } from "@/app/lib/stage-period-alignment";
import { STAGE_CANCELLED_PUBLIC_MESSAGE } from "@/app/lib/stage-types";

type SignMethod = "code_confirm" | "touch" | "paper_upload";

type ScheduleDay = {
  title: string;
  hours: string;
  label: string;
};

type SignView = {
  convention: {
    studentName: string;
    className: string;
    dateNaissance?: string | null;
    companyName: string;
    period: string;
    periodLabel?: string;
    scheduleSummary: string;
    scheduleDays?: ScheduleDay[];
    schedule?: StageSchedule;
    hasPdf: boolean;
  };
  scheduleConstraints?: {
    cycle: string;
    cycleLabel: string;
    rules: import("@/app/lib/stage-constraints").StageCycleConstraints;
    blockedPeriods: import("@/app/lib/stage-constraints").StageBlockedPeriod[];
  };
  signature: {
    role: string;
    roleLabel: string;
    label: string;
    status: string;
    signedAt?: string;
    signedBy?: string;
    reviewStatus?: string;
    signMethod?: string;
    /** Document papier reçu, pas encore vérifié par l'établissement. */
    paperPendingSince?: string | null;
  };
  /** Présent uniquement pour le tuteur de stage. */
  emergencyContacts?: {
    parents: Array<{ label: string; phone?: string; email?: string }>;
    school?: { phone?: string; email?: string };
  };
  isExternalSigner: boolean;
  stampsPdf: boolean;
  needsDrawnSignature: boolean;
  hasStoredReferentSignature: boolean;
  canRequestScheduleChange?: boolean;
  canRequestCompanyChange?: boolean;
  /** Présent uniquement pour le tuteur et le RH. */
  companyDetails?: StageCompanyDetails | null;
  companyChangeRequest?: { requestedByLabel: string; summary: string } | null;
  canDiscuss?: boolean;
  discussionMessages?: StageDiscussionMessage[];
  periodAlignment?: StagePeriodAlignment | null;
  scheduleChangeRequest?: {
    requestedAt: string;
    note?: string;
    requestedByLabel?: string;
    source?: string;
    previousPeriodLabel?: string;
    requestedPeriodLabel?: string;
    requestedScheduleSummary?: string;
  } | null;
  signingSuspended?: boolean;
  pdfUrl: string | null;
  pdfDownloadUrl: string | null;
};

function SignatureCanvas({ onChange }: { onChange: (dataUrl: string | null) => void }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const drawing = useRef(false);

  const getPos = (e: React.MouseEvent | React.TouchEvent) => {
    const canvas = canvasRef.current!;
    const rect = canvas.getBoundingClientRect();
    const scaleX = canvas.width / rect.width;
    const scaleY = canvas.height / rect.height;
    if ("touches" in e) {
      const t = e.touches[0];
      return { x: (t.clientX - rect.left) * scaleX, y: (t.clientY - rect.top) * scaleY };
    }
    return { x: (e.clientX - rect.left) * scaleX, y: (e.clientY - rect.top) * scaleY };
  };

  const start = (e: React.MouseEvent | React.TouchEvent) => {
    e.preventDefault();
    drawing.current = true;
    const ctx = canvasRef.current?.getContext("2d");
    if (!ctx) return;
    const { x, y } = getPos(e);
    ctx.beginPath();
    ctx.moveTo(x, y);
  };

  const move = (e: React.MouseEvent | React.TouchEvent) => {
    if (!drawing.current) return;
    e.preventDefault();
    const ctx = canvasRef.current?.getContext("2d");
    if (!ctx) return;
    const { x, y } = getPos(e);
    ctx.lineWidth = 2.5;
    ctx.lineCap = "round";
    ctx.strokeStyle = "#1a1a1a";
    ctx.lineTo(x, y);
    ctx.stroke();
    onChange(canvasRef.current?.toDataURL("image/png") ?? null);
  };

  const end = () => {
    drawing.current = false;
    onChange(canvasRef.current?.toDataURL("image/png") ?? null);
  };

  const clear = () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    canvas.getContext("2d")?.clearRect(0, 0, canvas.width, canvas.height);
    onChange(null);
  };

  return (
    <div>
      <p className="mb-2 text-xs font-semibold text-stone-600">
        Signez avec le doigt ou la souris dans le cadre ci-dessous
      </p>
      <canvas
        ref={canvasRef}
        width={400}
        height={120}
        className="w-full cursor-crosshair touch-none rounded-lg border-2 border-dashed border-stone-300 bg-white"
        onMouseDown={start}
        onMouseMove={move}
        onMouseUp={end}
        onMouseLeave={end}
        onTouchStart={start}
        onTouchMove={move}
        onTouchEnd={end}
      />
      <button
        type="button"
        onClick={clear}
        className="mt-2 text-xs font-semibold text-stone-500 underline hover:text-stone-800"
      >
        Effacer
      </button>
    </div>
  );
}

function fileToBase64(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ""));
    reader.onerror = () => reject(new Error("Lecture fichier impossible"));
    reader.readAsDataURL(file);
  });
}

export default function StagePublicSignerClient() {
  const searchParams = useSearchParams();
  const router = useRouter();
  const initialToken = searchParams.get("token") || "";
  const [token, setToken] = useState(initialToken);
  const [view, setView] = useState<SignView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [cancelled, setCancelled] = useState(false);
  const [signerName, setSignerName] = useState("");
  const [signaturePng, setSignaturePng] = useState<string | null>(null);
  const [paperFile, setPaperFile] = useState<File | null>(null);
  const [paperDragOver, setPaperDragOver] = useState(false);
  const [signMethod, setSignMethod] = useState<SignMethod>("code_confirm");
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const [confirmCode, setConfirmCode] = useState("");
  const [codeSent, setCodeSent] = useState(false);
  const [codeHint, setCodeHint] = useState<string | null>(null);
  const [editSchedule, setEditSchedule] = useState(false);
  const [editCompany, setEditCompany] = useState(false);
  const [draftSchedule, setDraftSchedule] = useState<StageSchedule | null>(null);
  const [scheduleNote, setScheduleNote] = useState("");
  const [scheduleMsg, setScheduleMsg] = useState<string | null>(null);

  const load = useCallback(async (activeToken: string) => {
    if (!activeToken) {
      setView(null);
      return;
    }
    const res = await fetch(`/api/stages/public/sign?token=${encodeURIComponent(activeToken)}`, {
      cache: "no-store",
    });
    const data = await res.json();
    if (res.status === 410 || data?.cancelled === true) {
      setCancelled(true);
      setView(null);
      setError(data?.message || data?.error || STAGE_CANCELLED_PUBLIC_MESSAGE);
      return;
    }
    if (!res.ok) throw new Error(data?.error || "Lien invalide");
    setCancelled(false);
    setView(data);
    if (data.signature?.status === "signe") {
      setDone(true);
    }
    if (data.isExternalSigner) {
      setSignMethod("touch");
    }
    if (data.convention?.schedule) {
      setDraftSchedule(data.convention.schedule);
    }
  }, []);

  useEffect(() => {
    if (initialToken) {
      void load(initialToken).catch((e: unknown) =>
        setError(e instanceof Error ? e.message : "Erreur"),
      );
    }
  }, [initialToken, load]);

  async function submitScheduleChange() {
    if (!token || !draftSchedule) return;
    setBusy(true);
    setError(null);
    setScheduleMsg(null);
    try {
      const res = await fetch("/api/stages/public/sign", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "request_schedule_change",
          token,
          schedule: draftSchedule,
          note: scheduleNote.trim() || undefined,
        }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Envoi impossible");
      setScheduleMsg(
        data.message ||
          "Demande envoyée à l'établissement. Les signatures sont suspendues jusqu'à validation.",
      );
      setEditSchedule(false);
      await load(token);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function submitCompanyChange(details: StageCompanyDetails, note: string) {
    if (!token) return;
    setBusy(true);
    setError(null);
    setScheduleMsg(null);
    try {
      const res = await fetch("/api/stages/public/sign", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "request_company_change",
          token,
          details,
          note: note.trim() || undefined,
        }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Envoi impossible");
      setScheduleMsg(data.message || "Correction envoyée à l'établissement.");
      setEditCompany(false);
      await load(token);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function requestEmailCode() {
    if (!token) return;
    setBusy(true);
    setError(null);
    setCodeHint(null);
    try {
      const res = await fetch("/api/stages/public/sign", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "request_confirm_code", token }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Envoi du code impossible");
      setCodeSent(true);
      setCodeHint("Un code à 6 chiffres vient d'être envoyé à votre adresse e-mail.");
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function sign(chosenMethod?: SignMethod) {
    if (!view || !token) return;
    const method = chosenMethod ?? signMethod;

    if (view.periodAlignment?.outside) {
      const ok = window.confirm(
        `ATTENTION — ce stage est HORS PÉRIODE OFFICIELLE.\n\n${view.periodAlignment.message}\n\nConfirmez-vous vouloir signer malgré tout ?`,
      );
      if (!ok) return;
    }

    if (method === "code_confirm" && view.isExternalSigner) {
      if (!codeSent) {
        await requestEmailCode();
        return;
      }
      if (!/^\d{6}$/.test(confirmCode.trim())) {
        setError("Saisissez le code à 6 chiffres reçu par e-mail.");
        return;
      }
    }

    if (method === "touch" && !signaturePng && !view.hasStoredReferentSignature && view.needsDrawnSignature) {
      setError("Dessinez votre signature dans le cadre ci-dessous.");
      return;
    }
    if (method === "touch" && view.isExternalSigner && !signaturePng) {
      setError("Dessinez votre signature dans le cadre ci-dessous.");
      return;
    }
    if (method === "paper_upload" && !paperFile) {
      setError("Déposez le PDF signé (glisser-déposer ou parcourir).");
      return;
    }

    setBusy(true);
    setError(null);
    try {
      let paperPdfBase64: string | undefined;
      if (method === "paper_upload" && paperFile) {
        paperPdfBase64 = await fileToBase64(paperFile);
      }

      const res = await fetch("/api/stages/public/sign", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          token,
          signerName,
          signMethod: method,
          signaturePngBase64: method === "touch" ? signaturePng || undefined : undefined,
          paperPdfBase64,
          paperFileName: paperFile?.name,
          confirmCode: method === "code_confirm" ? confirmCode.trim() : undefined,
        }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      // Un document papier ne vaut signature qu'après vérification.
      if (!data.paperPending) setDone(true);
      else setPaperFile(null);
      await load(token);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  if (!token) {
    return (
      <main className="min-h-screen bg-[#f6f8f5] px-4 py-10">
        <div className="mx-auto max-w-md rounded-2xl border border-stone-200 bg-white p-6 shadow-sm">
          <h1 className="text-2xl font-black text-[#1F3D2B]">Signer une convention</h1>
          <p className="mt-2 text-sm text-stone-600">
            Utilisez le lien sécurisé reçu par e-mail pour accéder à la page de signature.
          </p>
          <button
            type="button"
            onClick={() => router.push("/")}
            className="mt-6 w-full rounded-lg bg-[#2F6B4A] py-3 text-sm font-bold text-white"
          >
            Retour à l&apos;accueil
          </button>
        </div>
      </main>
    );
  }

  if (!view && !error) {
    return <main className="flex min-h-screen items-center justify-center p-6">Chargement…</main>;
  }

  if (cancelled) {
    return (
      <StageCancelledPublicPage
        message={error || STAGE_CANCELLED_PUBLIC_MESSAGE}
      />
    );
  }

  if (error && !view) {
    return (
      <main className="flex min-h-screen items-center justify-center p-6">
        <p className="text-rose-700">{error}</p>
      </main>
    );
  }

  if (!view) return null;

  const isDirection = view.signature.role === "direction";
  const isProf =
    view.signature.role === "professeur_referent" ||
    view.signature.role === "professeur_principal";
  const scheduleDays = view.convention.scheduleDays ?? [];
  const signingSuspended = Boolean(view.signingSuspended);
  const canEditSchedule = Boolean(view.canRequestScheduleChange) && !done;

  return (
    <main className="min-h-screen bg-[#f6f8f5] px-4 py-10">
      <div className="mx-auto max-w-2xl rounded-2xl border border-stone-200 bg-white p-6 shadow-sm">
        <h1 className="text-2xl font-black text-[#1F3D2B]">Signature convention de stage</h1>
        <p className="mt-2 text-sm text-stone-600">En tant que : {view.signature.roleLabel}</p>

        {view.stampsPdf && !view.isExternalSigner && (
          <p className="mt-3 rounded-lg border border-blue-200 bg-blue-50 px-3 py-2 text-xs text-blue-900">
            {isDirection
              ? "Votre signature enregistrée (direction) sera apposée directement sur le PDF."
              : view.hasStoredReferentSignature
                ? "Votre signature enregistrée (Mon compte → Sécurité) sera apposée sur le PDF."
                : isProf
                  ? "Enregistrez d'abord votre signature dans Mon compte → Sécurité → Ma signature, ou dessinez-la ci-dessous."
                  : "Dessinez votre signature : elle sera intégrée au PDF de la convention."}
          </p>
        )}

        <div className="mt-6 grid gap-3 sm:grid-cols-2">
          <div className="rounded-2xl border border-stone-200/80 bg-gradient-to-br from-[#1F3D2B] to-[#2F6B4A] p-4 text-white shadow-sm">
            <p className="text-[11px] font-semibold uppercase tracking-[0.14em] text-white/70">
              Élève
            </p>
            <p className="mt-1 text-lg font-bold leading-tight">{view.convention.studentName}</p>
            <p className="mt-1 text-sm text-white/85">{view.convention.className}</p>
          </div>
          <div className="rounded-2xl border border-stone-200 bg-stone-50 p-4">
            <p className="text-[11px] font-semibold uppercase tracking-[0.14em] text-stone-500">
              Entreprise
            </p>
            <p className="mt-1 text-lg font-bold leading-tight text-stone-900">
              {view.convention.companyName}
            </p>
          </div>
        </div>

        {view.emergencyContacts &&
          (view.emergencyContacts.parents.length > 0 || view.emergencyContacts.school) && (
            <div className="mt-3 rounded-2xl border border-rose-200 bg-rose-50/70 px-4 py-3 text-sm text-rose-950">
              <p className="text-[11px] font-semibold uppercase tracking-[0.14em] text-rose-800/80">
                En cas d&apos;urgence
              </p>
              <ul className="mt-2 space-y-2">
                {view.emergencyContacts.parents.map((p) => (
                  <li key={p.label}>
                    <span className="font-semibold">{p.label}</span>
                    {p.phone && (
                      <>
                        {" · "}
                        <a
                          className="underline"
                          href={`tel:${p.phone.replace(/[^+0-9]/g, "")}`}
                        >
                          {p.phone}
                        </a>
                      </>
                    )}
                    {p.email && (
                      <>
                        {" · "}
                        <a className="underline" href={`mailto:${p.email}`}>
                          {p.email}
                        </a>
                      </>
                    )}
                  </li>
                ))}
                {view.emergencyContacts.school && (
                  <li>
                    <span className="font-semibold">Établissement</span>
                    {view.emergencyContacts.school.phone && (
                      <>
                        {" · "}
                        <a
                          className="underline"
                          href={`tel:${view.emergencyContacts.school.phone.replace(/[^+0-9]/g, "")}`}
                        >
                          {view.emergencyContacts.school.phone}
                        </a>
                      </>
                    )}
                    {view.emergencyContacts.school.email && (
                      <>
                        {" · "}
                        <a className="underline" href={`mailto:${view.emergencyContacts.school.email}`}>
                          {view.emergencyContacts.school.email}
                        </a>
                      </>
                    )}
                  </li>
                )}
              </ul>
              <p className="mt-2 text-xs text-rose-900/80">
                Prévenez l&apos;établissement et les responsables de l&apos;élève. Ces coordonnées
                sont confidentielles et réservées au suivi du stage.
              </p>
            </div>
          )}

        <div className="mt-3 rounded-2xl border border-amber-200/70 bg-gradient-to-r from-amber-50 to-orange-50 px-4 py-3">
          <p className="text-[11px] font-semibold uppercase tracking-[0.14em] text-amber-800/70">
            Période
          </p>
          <p className="mt-1 text-base font-bold capitalize text-amber-950">
            {view.convention.periodLabel || view.convention.period}
          </p>
        </div>

        <div className="mt-4">
          <StageOutOfPeriodAlert alignment={view.periodAlignment} />
        </div>

        {scheduleDays.length > 0 && (
          <div className="mt-3">
            <p className="mb-2 text-[11px] font-semibold uppercase tracking-[0.14em] text-stone-500">
              Horaires de présence
            </p>
            <div className="grid gap-2 sm:grid-cols-2">
              {scheduleDays.map((day) => (
                <div
                  key={day.label}
                  className="flex items-center justify-between gap-3 rounded-xl border border-stone-200 bg-white px-3 py-2.5 shadow-sm"
                >
                  <span className="text-sm font-semibold capitalize text-stone-800">{day.title}</span>
                  <span className="rounded-lg bg-[#2F6B4A]/10 px-2 py-1 font-mono text-xs font-bold text-[#1F3D2B]">
                    {day.hours}
                  </span>
                </div>
              ))}
            </div>
          </div>
        )}

        {scheduleMsg && (
          <p className="mt-4 rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-2 text-sm text-emerald-900">
            {scheduleMsg}
          </p>
        )}

        {view.scheduleChangeRequest && (
          <div className="mt-4 rounded-xl border border-amber-300 bg-amber-50 p-4 space-y-2">
            <p className="text-sm font-bold text-amber-950">
              Demande d&apos;avenant en attente
            </p>
            <p className="text-xs text-amber-900 leading-relaxed">
              {view.scheduleChangeRequest.requestedByLabel
                ? `${view.scheduleChangeRequest.requestedByLabel} propose`
                : "Proposition"}{" "}
              de passer de{" "}
              <strong>{view.scheduleChangeRequest.previousPeriodLabel || "—"}</strong> à{" "}
              <strong>{view.scheduleChangeRequest.requestedPeriodLabel || "—"}</strong>.
              L&apos;établissement doit valider avant que la signature puisse reprendre. Si la
              demande est acceptée, tous les signataires devront re-signer.
            </p>
            {view.scheduleChangeRequest.note ? (
              <p className="text-xs text-amber-800">Motif : {view.scheduleChangeRequest.note}</p>
            ) : null}
          </div>
        )}

        {view.signature.paperPendingSince && !done && (
          <div className="mt-4 rounded-xl border border-violet-300 bg-violet-50 p-4">
            <p className="text-sm font-bold text-violet-950">Document signé bien reçu</p>
            <p className="mt-1 text-xs leading-relaxed text-violet-900">
              Reçu le {new Date(view.signature.paperPendingSince).toLocaleString("fr-FR")}.
              L&apos;établissement va le vérifier avant de prendre votre signature en compte. En cas
              d&apos;erreur, vous pouvez envoyer un nouveau document : il remplacera le précédent.
            </p>
          </div>
        )}

        {view.companyChangeRequest && (
          <div className="mt-4 rounded-xl border border-amber-300 bg-amber-50 p-4 space-y-2">
            <p className="text-sm font-bold text-amber-950">Correction de l&apos;entreprise en attente</p>
            <p className="text-xs text-amber-900 leading-relaxed">
              {view.companyChangeRequest.requestedByLabel} : {view.companyChangeRequest.summary}
            </p>
            <p className="text-xs text-amber-900 leading-relaxed">
              Si l&apos;établissement valide, tous les signataires recevront un nouveau lien pour
              signer la convention corrigée.
            </p>
          </div>
        )}

        {view.canRequestCompanyChange && view.companyDetails && (
          <div className="mt-4 rounded-xl border border-stone-200 bg-stone-50 p-4 space-y-2">
            <p className="text-sm font-bold text-[#1F3D2B]">Une erreur sur l&apos;entreprise ?</p>
            <p className="text-xs text-stone-600 leading-relaxed">
              Raison sociale, adresse, SIRET ou activité : proposez la correction. L&apos;établissement
              la validera ; toutes les signatures repartiront alors à zéro.
            </p>
            {editCompany ? (
              <>
                <StageCompanyDetailsForm
                  initial={view.companyDetails}
                  busy={busy}
                  withNote
                  submitLabel="Envoyer la correction"
                  onCancel={() => {
                    setEditCompany(false);
                    setError(null);
                  }}
                  onSubmit={submitCompanyChange}
                />
                {error && <p className="text-sm text-rose-700">{error}</p>}
              </>
            ) : (
              <button
                type="button"
                onClick={() => {
                  setEditCompany(true);
                  setError(null);
                  setScheduleMsg(null);
                }}
                className="rounded-lg border border-amber-500 bg-amber-50 px-3 py-2 text-xs font-bold text-amber-900"
              >
                Corriger les informations de l&apos;entreprise
              </button>
            )}
          </div>
        )}

        {canEditSchedule && !editSchedule && (
          <div className="mt-4 rounded-xl border border-stone-200 bg-stone-50 p-4 space-y-2">
            <p className="text-sm font-bold text-[#1F3D2B]">Demander un avenant ?</p>
            <p className="text-xs text-stone-600 leading-relaxed">
              Changement de dates, d&apos;horaires ou d&apos;une semaine incompatible avec le
              calendrier scolaire : proposez une correction. L&apos;établissement validera ; les
              signatures en cours seront alors annulées et chacun devra re-signer.
            </p>
            <button
              type="button"
              onClick={() => {
                setEditSchedule(true);
                setDraftSchedule(view.convention.schedule ?? draftSchedule);
                setError(null);
                setScheduleMsg(null);
              }}
              className="rounded-lg border border-amber-500 bg-amber-50 px-3 py-2 text-xs font-bold text-amber-900"
            >
              Demander un avenant (dates / horaires)
            </button>
          </div>
        )}

        {canEditSchedule && editSchedule && draftSchedule && (
          <div className="mt-4 space-y-3">
            <StageScheduleEditor
              value={draftSchedule}
              onChange={setDraftSchedule}
              title="Proposez les dates et horaires corrigés"
              constraints={
                view.scheduleConstraints
                  ? {
                      rules: view.scheduleConstraints.rules,
                      blockedPeriods: view.scheduleConstraints.blockedPeriods,
                    }
                  : null
              }
              dateNaissance={view.convention.dateNaissance}
              cycleLabel={view.scheduleConstraints?.cycleLabel}
            />
            <label className="block text-xs font-semibold text-stone-600">
              Motif
              <textarea
                className="mt-1 w-full rounded-lg border border-stone-300 px-3 py-2 text-sm min-h-[64px]"
                value={scheduleNote}
                onChange={(e) => setScheduleNote(e.target.value)}
                placeholder="Ex. une semaine tombe pendant les cours — caler sur la période officielle…"
              />
            </label>
            {error && <p className="text-sm text-rose-700">{error}</p>}
            <div className="flex flex-wrap gap-2">
              <button
                type="button"
                disabled={busy}
                onClick={() => void submitScheduleChange()}
                className="rounded-lg bg-amber-800 px-4 py-2 text-sm font-bold text-white disabled:opacity-50"
              >
                {busy ? "Envoi…" : "Envoyer la demande d'avenant"}
              </button>
              <button
                type="button"
                disabled={busy}
                onClick={() => {
                  setEditSchedule(false);
                  setError(null);
                }}
                className="rounded-lg border border-stone-300 px-4 py-2 text-sm font-semibold text-stone-700"
              >
                Annuler
              </button>
            </div>
          </div>
        )}

        {view.canDiscuss && token ? (
          <div className="mt-4">
            <StageDiscussionChat
              token={token}
              initialMessages={view.discussionMessages ?? []}
              title="Échanges (direction, responsable légal, tuteur, professeur référent)"
            />
          </div>
        ) : null}

        {view.pdfUrl && (
          <div className="mt-6">
            <p className="mb-2 text-xs font-bold text-stone-600">Aperçu du document</p>
            <StageConventionPdfPreview url={view.pdfUrl} />
          </div>
        )}

        {signingSuspended ? (
          <p className="mt-6 rounded-lg border border-amber-200 bg-amber-50 px-4 py-3 text-sm text-amber-950">
            Signature temporairement suspendue : une demande de modification attend la validation de
            l&apos;établissement. Vous pouvez échanger dans le fil de discussion ci-dessus.
          </p>
        ) : done ? (
          <p className="mt-6 rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800">
            {`Signature enregistrée${view.signature.signedBy ? ` par ${view.signature.signedBy}` : ""}${view.stampsPdf ? " — paraphe ajouté sur le PDF." : "."}`}
          </p>
        ) : view.isExternalSigner ? (
          <div className="mt-6 space-y-5">
            <input
              className="w-full rounded-lg border border-stone-300 px-3 py-2 text-sm"
              placeholder="Votre nom (ex. M. Dupont)"
              value={signerName}
              onChange={(e) => setSignerName(e.target.value)}
            />

            <div className="flex flex-wrap gap-2">
              {(
                [
                  { id: "code_confirm" as const, label: "Code e-mail" },
                  { id: "touch" as const, label: "Signer au doigt" },
                  ...(view.signature.role === "tuteur_entreprise" ||
                  view.signature.role === "rh_entreprise"
                    ? [{ id: "paper_upload" as const, label: "Document papier" }]
                    : []),
                ]
              ).map(({ id, label }) => (
                <button
                  key={id}
                  type="button"
                  onClick={() => {
                    setSignMethod(id);
                    setError(null);
                    if (id !== "code_confirm") {
                      setCodeSent(false);
                      setConfirmCode("");
                      setCodeHint(null);
                    }
                  }}
                  className={`rounded-lg border px-3 py-2 text-xs font-bold ${
                    signMethod === id
                      ? "border-[#2F6B4A] bg-[#2F6B4A] text-white"
                      : "border-stone-300 text-stone-700"
                  }`}
                >
                  {label}
                </button>
              ))}
            </div>

            {signMethod === "code_confirm" && (
              <div className="space-y-3 rounded-lg border border-stone-200 bg-stone-50 p-4 text-sm text-stone-700">
                {!codeSent ? (
                  <p>
                    Cliquez sur <strong>Valider ma signature</strong> : un code à 6 chiffres sera
                    envoyé à votre e-mail. Vous le saisirez ensuite pour confirmer.
                  </p>
                ) : (
                  <>
                    {codeHint && (
                      <p className="rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-2 text-emerald-800">
                        {codeHint}
                      </p>
                    )}
                    <StageOtpCodeInput
                      value={confirmCode}
                      onChange={setConfirmCode}
                      id="stage-sign-otp"
                      disabled={busy}
                      autoFocus
                    />
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void requestEmailCode()}
                      className="text-xs font-semibold text-[#2F6B4A] underline disabled:opacity-50"
                    >
                      Renvoyer le code
                    </button>
                  </>
                )}
              </div>
            )}

            {signMethod === "touch" && <SignatureCanvas onChange={setSignaturePng} />}

            {signMethod === "paper_upload" && (
              <div className="space-y-3">
                {view.pdfDownloadUrl && (
                  <a
                    href={view.pdfDownloadUrl}
                    className="inline-flex rounded-lg bg-stone-800 px-4 py-2 text-sm font-bold text-white"
                  >
                    Télécharger la convention (PDF)
                  </a>
                )}
                <p className="text-xs text-stone-600">
                  Imprimez, signez en papier, puis déposez le scan (PDF) ou une photo (JPG/PNG)
                  ci-dessous. Votre signature manuscrite reste sur le document : les autres parties
                  signeront électroniquement sur une page dédiée, sans l&apos;écraser.
                </p>
                <label
                  onDragEnter={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setPaperDragOver(true);
                  }}
                  onDragOver={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setPaperDragOver(true);
                  }}
                  onDragLeave={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setPaperDragOver(false);
                  }}
                  onDrop={(e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    setPaperDragOver(false);
                    const file = e.dataTransfer.files?.[0] ?? null;
                    if (!file) return;
                    const ok =
                      file.type === "application/pdf" ||
                      file.type.startsWith("image/") ||
                      /\.(pdf|png|jpe?g|webp|gif)$/i.test(file.name);
                    if (!ok) {
                      setError("Fichier non accepté : PDF ou image uniquement.");
                      return;
                    }
                    setError(null);
                    setPaperFile(file);
                  }}
                  className={[
                    "flex min-h-[120px] cursor-pointer flex-col items-center justify-center rounded-xl border-2 border-dashed px-4 py-6 text-center text-sm transition-colors",
                    paperDragOver
                      ? "border-[#2F6B4A] bg-emerald-50 text-[#2F6B4A]"
                      : "border-stone-300 bg-stone-50 text-stone-600 hover:border-[#2F6B4A]",
                  ].join(" ")}
                >
                  <input
                    type="file"
                    accept="application/pdf,image/*"
                    className="hidden"
                    onChange={(e) => {
                      setPaperFile(e.target.files?.[0] ?? null);
                      e.target.value = "";
                    }}
                  />
                  {paperFile
                    ? paperFile.name
                    : paperDragOver
                      ? "Déposez le fichier ici"
                      : "Glisser-déposer ou cliquer pour choisir un fichier"}
                </label>
              </div>
            )}

            {error && <p className="text-sm text-rose-700">{error}</p>}
            <button
              type="button"
              disabled={busy}
              onClick={() => void sign()}
              className="w-full rounded-lg bg-[#2F6B4A] py-3 text-sm font-bold text-white disabled:opacity-50"
            >
              {busy
                ? "Envoi…"
                : signMethod === "code_confirm" && !codeSent
                  ? "Valider ma signature (recevoir le code)"
                  : "Valider ma signature"}
            </button>
          </div>
        ) : (
          <div className="mt-6 space-y-4">
            <input
              className="w-full rounded-lg border border-stone-300 px-3 py-2 text-sm"
              placeholder="Votre nom (ex. M. Dupont)"
              value={signerName}
              onChange={(e) => setSignerName(e.target.value)}
            />

            {view.needsDrawnSignature && <SignatureCanvas onChange={setSignaturePng} />}

            {error && <p className="text-sm text-rose-700">{error}</p>}
            <button
              type="button"
              disabled={busy}
              onClick={() => void sign("code_confirm")}
              className="w-full rounded-lg bg-[#2F6B4A] py-3 text-sm font-bold text-white disabled:opacity-50"
            >
              {view.stampsPdf ? "Signer et apposer sur le PDF" : "Signer la convention"}
            </button>
          </div>
        )}
      </div>
    </main>
  );
}
