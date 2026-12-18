"use client";

import { Suspense, useCallback, useEffect, useState } from "react";
import dynamic from "next/dynamic";
import { useSearchParams } from "next/navigation";
import { useSessionUser } from "@/app/hooks/useAppUser";
import { useOneDriveConnection } from "@/app/hooks/useOneDriveConnection";
import type { OneDriveUserProfile } from "@/app/lib/onedrive-user-profiles";
import StagePendingSignaturesPanel from "@/app/components/stages/StagePendingSignaturesPanel";
import StageConventionDetail, {
  type StageConventionDetailData,
} from "@/app/components/stages/StageConventionDetail";
import StagesBoardPanel, {
  resolveBoardQuickReviewKind,
} from "@/app/components/stages/StagesBoardPanel";
import StageOfflineCreateModal from "@/app/components/stages/StageOfflineCreateModal";
import StageManualSignatureModal, {
  type ManualSignaturePayload,
} from "@/app/components/stages/StageManualSignatureModal";
import StagePlatformCreateModal from "@/app/components/stages/StagePlatformCreateModal";
import StageSignaturesDrawer, {
  type StageSignaturePanelData,
} from "@/app/components/stages/StageSignaturesDrawer";
import type {
  StageTab,
  StagesHubBoard,
  StagesHubBoardCard,
} from "@/app/components/stages/stages-hub-types";
import ModulePageHeader from "@/app/components/module-chrome/ModulePageHeader";
import ModulePageShell from "@/app/components/module-chrome/ModulePageShell";
import ModuleTabFallback from "@/app/components/module-chrome/ModuleTabFallback";
import ModuleTabNav from "@/app/components/module-chrome/ModuleTabNav";
import { MODULE_TOUR_STEP_EVENT } from "@/app/lib/module-tour-actions";
import { resolveStagesTourTab } from "@/app/lib/module-tours";
import type { StageConvention } from "@/app/lib/stage-types";

const StagesClassePanel = dynamic(() => import("@/app/components/stages/StagesClassePanel"), {
  ssr: false,
  loading: () => <ModuleTabFallback />,
});
function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result ?? ""));
    reader.onerror = () => reject(new Error("Lecture du fichier impossible."));
    reader.readAsDataURL(file);
  });
}

const StagesSettingsPanel = dynamic(() => import("@/app/components/stages/StagesSettingsPanel"), {
  ssr: false,
  loading: () => <ModuleTabFallback />,
});
const StageRepasAbsencesPanel = dynamic(
  () => import("@/app/components/stages/StageRepasAbsencesPanel"),
  { ssr: false, loading: () => <ModuleTabFallback /> },
);

function StagesContent() {
  const searchParams = useSearchParams();
  const { user: sessionUser } = useSessionUser();
  const [oneDriveProfile, setOneDriveProfile] = useState<OneDriveUserProfile | null>(null);
  const [board, setBoard] = useState<StagesHubBoard | null>(null);
  const odEnabled = Boolean(board?.permissions?.canFileToOneDrive);
  useEffect(() => {
    if (!sessionUser || !odEnabled) {
      setOneDriveProfile(null);
      return;
    }
    let cancelled = false;
    fetch("/api/onedrive/profile", { credentials: "include", cache: "no-store" })
      .then(async (r) => {
        if (!r.ok) return { profile: null };
        return r.json();
      })
      .then((j) => {
        if (!cancelled) setOneDriveProfile(j.profile || null);
      })
      .catch(() => {
        if (!cancelled) setOneDriveProfile(null);
      });
    return () => {
      cancelled = true;
    };
  }, [sessionUser, odEnabled]);
  const od = useOneDriveConnection({ enabled: odEnabled, restoreOnMount: false });
  const [selectedId, setSelectedId] = useState<string | null>(searchParams.get("convention"));
  const [detail, setDetail] = useState<{
    convention: StageConvention;
    studentLink: string | null;
    signLinks: Array<{ role: string; label: string; link: string; email?: string }>;
    periodAlignment?: import("@/app/lib/stage-period-alignment").StagePeriodAlignment | null;
    eleveMatch?: {
      matchedEleve: {
        ine?: string;
        nom: string;
        prenom: string;
        folderName: string;
      } | null;
      folderPath: string | null;
      secteur: string | null;
      targetOneDriveLabel: string | null;
    };
  } | null>(null);
  const [tab, setTab] = useState<StageTab>(() => {
    const raw = searchParams.get("tab");
    if (raw === "conventions") return "classe";
    if (raw === "board" || raw === "classe" || raw === "settings" || raw === "repas") {
      return raw;
    }
    return "board";
  });
  const [focusClassName, setFocusClassName] = useState<string | null>(
    () => searchParams.get("className")?.trim() || null,
  );
  const [busy, setBusy] = useState(false);
  const [manualSignatureId, setManualSignatureId] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [hasStoredSignature, setHasStoredSignature] = useState<boolean | undefined>(undefined);
  const [filingConventionId, setFilingConventionId] = useState<string | null>(null);
  const [adminReviewNote, setAdminReviewNote] = useState("");
  const [adminEditing, setAdminEditing] = useState(false);
  const [offlineModalOpen, setOfflineModalOpen] = useState(false);
  const [offlinePreset, setOfflinePreset] = useState<{
    firstName: string;
    lastName: string;
    className: string;
    ine?: string;
  } | null>(null);
  const [platformModalOpen, setPlatformModalOpen] = useState(false);
  const [platformPreset, setPlatformPreset] = useState<{
    firstName: string;
    lastName: string;
    className: string;
    ine?: string;
  } | null>(null);
  const [classeRefreshToken, setClasseRefreshToken] = useState(0);
  const [signaturesDrawerOpen, setSignaturesDrawerOpen] = useState(false);
  const [signaturesDrawerLoading, setSignaturesDrawerLoading] = useState(false);
  const [signaturesDrawerError, setSignaturesDrawerError] = useState<string | null>(null);
  const [signaturesDrawerData, setSignaturesDrawerData] =
    useState<StageSignaturePanelData | null>(null);
  const [signaturesDrawerBusyId, setSignaturesDrawerBusyId] = useState<string | null>(null);
  const [boardQuickReviewBusyId, setBoardQuickReviewBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    setError(null);
    const t0 = performance.now();
    try {
      const bRes = await fetch("/api/stages", { cache: "no-store" });
      const b = await bRes.json();
      if (!bRes.ok) throw new Error(b?.error || "Erreur");
      setBoard(b);
      setHasStoredSignature(
        typeof b?.hasStoredSignature === "boolean" ? b.hasStoredSignature : undefined,
      );
      const clientMs = Math.round(performance.now() - t0);
      console.info("[ScolIA][stages/hub]", {
        clientMs,
        server: b?.perf ?? null,
        valkey: b?.cache?.valkey ?? null,
      });
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    }
  }, []);

  const loadDetail = useCallback(async (id: string) => {
    const res = await fetch(`/api/stages/conventions/${id}`, { cache: "no-store" });
    const data = await res.json();
    if (!res.ok) throw new Error(data?.error || "Erreur");

    const className = String(data?.convention?.student?.className ?? "").trim();
    if (className) {
      try {
        await fetch("/api/stages/ensure-class", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            className,
            schoolYear: data.convention.schoolYear,
          }),
        });
      } catch {
        /* non bloquant — le roster tente quand même la classe */
      }
      setFocusClassName(className);
    } else {
      setFocusClassName(null);
    }

    setDetail(data);
    setSelectedId(id);
    setTab("classe");
  }, []);

  const closeDetail = useCallback(() => {
    setDetail(null);
    setSelectedId(null);
  }, []);

  const closeSignaturesDrawer = useCallback(() => {
    setSignaturesDrawerOpen(false);
    setSignaturesDrawerError(null);
    setSignaturesDrawerBusyId(null);
  }, []);

  const openSignaturesPanel = useCallback(async (card: StagesHubBoardCard) => {
    setSignaturesDrawerOpen(true);
    setSignaturesDrawerLoading(true);
    setSignaturesDrawerError(null);
    setSignaturesDrawerData({
      id: card.id,
      status: card.status,
      statusLabel: "Signatures en cours",
      studentName:
        card.studentName ||
        (card.student
          ? `${card.student.firstName} ${card.student.lastName}`.trim()
          : "Élève"),
      className: card.className || "",
      companyName: card.companyName || card.company?.name || "—",
      periodStart: "",
      periodEnd: "",
      canResend: false,
      photoUrl: card.photoUrl,
      signatureSummary: {
        total: 0,
        signed: 0,
        pending: 0,
        refused: 0,
        complete: false,
        items: [],
      },
    });
    try {
      const res = await fetch(`/api/stages/conventions/${card.id}/signature-panel`, {
        cache: "no-store",
      });
      const data = (await res.json()) as StageSignaturePanelData & { error?: string };
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setSignaturesDrawerData({
        ...data,
        photoUrl: card.photoUrl ?? data.photoUrl,
      });
    } catch (e: unknown) {
      setSignaturesDrawerError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setSignaturesDrawerLoading(false);
    }
  }, []);

  async function resendSignatureFromDrawer(signatureId: string) {
    if (!signaturesDrawerData) return;
    const conventionId = signaturesDrawerData.id;
    setSignaturesDrawerBusyId(signatureId);
    setSignaturesDrawerError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${conventionId}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "resend_signature", signatureId }),
      });
      const data = (await res.json()) as {
        error?: string;
        mail?: { sent?: boolean; reason?: string };
        email?: string;
      };
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setMsg(
        data.mail?.sent
          ? `Relance envoyée à ${data.email || "le signataire"}.`
          : `Relance non envoyée (${data.mail?.reason || "erreur"}).`,
      );
      await refreshSignaturesDrawer(conventionId);
    } catch (e: unknown) {
      setSignaturesDrawerError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setSignaturesDrawerBusyId(null);
    }
  }

  async function refreshSignaturesDrawer(conventionId: string) {
    const refresh = await fetch(`/api/stages/conventions/${conventionId}/signature-panel`, {
      cache: "no-store",
    });
    const refreshed = (await refresh.json()) as StageSignaturePanelData & { error?: string };
    if (refresh.ok) {
      setSignaturesDrawerData((prev) => ({
        ...refreshed,
        photoUrl: prev?.photoUrl ?? refreshed.photoUrl,
      }));
    }
  }

  /** Convention signée par le tuteur déposée depuis le volet : valide sa signature. */
  async function uploadSignedFromDrawer(signatureId: string, file: File) {
    if (!signaturesDrawerData) return;
    const conventionId = signaturesDrawerData.id;
    setSignaturesDrawerBusyId(signatureId);
    setSignaturesDrawerError(null);
    try {
      const paperPdfBase64 = await readFileAsDataUrl(file);
      const res = await fetch(`/api/stages/conventions/${conventionId}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "mark_signature_manual",
          signatureId,
          note: "Convention signée par le tuteur déposée",
          paperPdfBase64,
          paperFileName: file.name,
          presentOnPaperSignatureIds: [],
        }),
      });
      const data = (await res.json().catch(() => ({}))) as { error?: string };
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setMsg("Signature du tuteur validée — convention signée enregistrée.");
      await refreshSignaturesDrawer(conventionId);
      await load();
    } catch (e: unknown) {
      setSignaturesDrawerError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setSignaturesDrawerBusyId(null);
    }
  }

  useEffect(() => {
    void load();
  }, [load]);

  useEffect(() => {
    const raw = searchParams.get("tab");
    if (raw === "offers") setTab("board");
    if (raw === "conventions" || raw === "classe") setTab("classe");
    if (raw === "board" || raw === "settings" || raw === "repas") setTab(raw);
    const cls = searchParams.get("className")?.trim();
    if (cls) setFocusClassName(cls);
  }, [searchParams]);

  useEffect(() => {
    const onStep = (e: Event) => {
      const target = (e as CustomEvent<{ target?: string }>).detail?.target;
      const nextTab = resolveStagesTourTab(target);
      if (nextTab) setTab(nextTab);
    };
    window.addEventListener(MODULE_TOUR_STEP_EVENT, onStep);
    return () => window.removeEventListener(MODULE_TOUR_STEP_EVENT, onStep);
  }, []);

  useEffect(() => {
    const id = searchParams.get("convention");
    if (id) void loadDetail(id).catch(() => undefined);
  }, [searchParams, loadDetail]);

  const permissions = board?.permissions;

  async function adminReview(approved: boolean) {
    if (!detail) return;
    if (
      approved &&
      detail.periodAlignment?.outside &&
      !window.confirm(
        `ATTENTION — ce stage est HORS PÉRIODE OFFICIELLE.\n\n${detail.periodAlignment.message}\n\nVoulez-vous vraiment valider et lancer les signatures malgré tout ?`,
      )
    ) {
      return;
    }
    setBusy(true);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "admin_review",
          approved,
          note: adminReviewNote.trim() || undefined,
        }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setDetail(data);
      setAdminEditing(false);
      setAdminReviewNote("");
      setMsg(
        approved
          ? detail.convention.status === "convention_deposited"
            ? "Dépôt validé — e-mails de signature envoyés à l'élève, l'entreprise, le prof référent et la direction."
            : "Convention validée — e-mails de signature envoyés aux signataires (si SMTP configuré)."
          : detail.convention.status === "convention_deposited"
            ? "Modification demandée — la famille doit déposer un document corrigé."
            : "Modification demandée — e-mails envoyés aux responsables légaux si possible.",
      );
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  /** Valider / refuser depuis le tableau de bord sans ouvrir le suivi classe. */
  async function boardQuickReview(card: StagesHubBoardCard, approved: boolean, note?: string) {
    const kind = resolveBoardQuickReviewKind(card);
    const student =
      card.studentName ||
      (card.student
        ? `${card.student.firstName} ${card.student.lastName}`.trim()
        : "cet élève");
    const company = card.companyName || card.company?.name || "—";
    const dates =
      card.periodLabel ||
      (card.periodStart && card.periodEnd
        ? `${card.periodStart} → ${card.periodEnd}`
        : "non renseignées");
    const hours = card.hoursSummary || "non renseignés";
    const periodLine = card.periodAlignment
      ? card.periodAlignment.outside
        ? `⚠ HORS PÉRIODE OFFICIELLE — ${card.periodAlignment.shortMessage}`
        : card.periodAlignment.status === "aligned"
          ? `✓ ${card.periodAlignment.referencePeriodLabel || card.periodAlignment.shortMessage}`
          : card.periodAlignment.shortMessage
      : null;

    if (
      kind === "schedule" &&
      approved &&
      !window.confirm(
        [
          `Appliquer l’avenant pour ${student} ?`,
          `Entreprise : ${company}`,
          card.requestedPeriodLabel
            ? `Dates : ${card.requestedPeriodLabel}`
            : `Dates : ${dates}`,
          `Horaires : ${hours}`,
          periodLine || "",
          "",
          "Si des signatures sont en cours ou déjà déposées, elles seront annulées et chaque signataire devra re-signer.",
        ]
          .filter((line) => line !== "")
          .join("\n"),
      )
    ) {
      return;
    }
    if (kind === "deposit" && approved) {
      const confirmLines = [
        `Valider le dépôt de ${student} et lancer les signatures ?`,
        "",
        `Entreprise : ${company}`,
        `Dates : ${dates}`,
        `Horaires : ${hours}`,
      ];
      if (periodLine) confirmLines.push(`Période officielle : ${periodLine}`);
      if (card.periodAlignment?.outside) {
        confirmLines.push(
          "",
          "ATTENTION — ce stage est hors des périodes définies pour la classe.",
        );
      }
      if (!window.confirm(confirmLines.join("\n"))) return;
    }

    const action =
      kind === "tutor_email"
        ? "review_tutor_email_change"
        : kind === "schedule"
          ? "review_schedule_change"
          : "admin_review";

    setBoardQuickReviewBusyId(card.id);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${card.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action, approved, note: note?.trim() || undefined }),
      });
      const data = (await res.json()) as { error?: string; message?: string };
      if (!res.ok) throw new Error(data?.error || "Erreur");
      if (kind === "tutor_email") {
        setMsg(
          data.message ||
            (approved
              ? "E-mail tuteur mis à jour — demande de signature renvoyée."
              : "Demande d’e-mail tuteur refusée."),
        );
      } else if (kind === "schedule") {
        setMsg(
          data.message ||
            (approved
              ? "Avenant appliqué — signatures réinitialisées si nécessaire."
              : "Demande d’avenant refusée."),
        );
      } else {
        setMsg(
          approved
            ? card.status === "convention_deposited"
              ? "Dépôt validé — e-mails de signature envoyés."
              : "Convention validée — signatures lancées."
            : card.status === "convention_deposited"
              ? "Modification demandée — la famille doit déposer un document corrigé."
              : "Modification demandée — le dossier est renvoyé à la famille.",
        );
      }
      setClasseRefreshToken((n) => n + 1);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBoardQuickReviewBusyId(null);
    }
  }

  /** Refus définitif avec motif (doublon…) : le dossier est clos, la famille est prévenue. */
  async function refuseStage(conventionId: string, reason: string, fromDetail: boolean) {
    if (!reason.trim()) return;
    if (fromDetail) setBusy(true);
    else setBoardQuickReviewBusyId(conventionId);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${conventionId}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "admin_refuse", reason: reason.trim() }),
      });
      const data = (await res.json()) as { error?: string };
      if (!res.ok) throw new Error(data?.error || "Erreur");
      if (fromDetail) {
        closeDetail();
        setAdminReviewNote("");
      }
      setMsg("Demande refusée — dossier clos, motif envoyé à la famille par e-mail.");
      setClasseRefreshToken((n) => n + 1);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      if (fromDetail) setBusy(false);
      else setBoardQuickReviewBusyId(null);
    }
  }

  async function adminSavePreconvention() {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "save", convention: detail.convention }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setDetail({ ...detail, convention: data.convention });
      setMsg("Préconvention enregistrée (modification administrative).");
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function resendSignature(signatureId: string) {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "resend_signature", signatureId }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setMsg(
        data.mail?.sent
          ? `Relance envoyée à ${data.email || "le signataire"}.`
          : `Relance non envoyée (${data.mail?.reason || "erreur"}).`,
      );
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function resendSignatures() {
    if (!detail) return;
    setBusy(true);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "resend_signatures" }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setMsg(
        `Relance envoyée : ${data.mail?.sentCount ?? 0} e-mail(s) sur ${data.mail?.total ?? 0} signataire(s).`,
      );
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function bulkResendSignatures(filters: {
    secteur: "all" | "ecole" | "college" | "lycee";
    className: string;
    pendingConventionCount: number;
  }) {
    const scopeParts: string[] = [];
    if (filters.secteur !== "all") {
      const labels = { ecole: "École", college: "Collège", lycee: "Lycée" } as const;
      scopeParts.push(labels[filters.secteur]);
    }
    if (filters.className && filters.className !== "all") {
      scopeParts.push(`classe ${filters.className}`);
    }
    const scopeLabel = scopeParts.length > 0 ? ` (${scopeParts.join(" · ")})` : "";
    const ok = window.confirm(
      `Relancer tous les signataires qui n’ont pas encore signé pour les ${filters.pendingConventionCount} convention(s) en cours${scopeLabel} ?\n\nChaque personne encore en attente recevra un e-mail avec son lien de signature.`,
    );
    if (!ok) return;

    setBusy(true);
    setError(null);
    try {
      const res = await fetch("/api/stages/conventions/resend-signatures-bulk", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          secteur: filters.secteur === "all" ? undefined : filters.secteur,
          className:
            !filters.className || filters.className === "all"
              ? undefined
              : filters.className,
        }),
      });
      const data = (await res.json()) as {
        error?: string;
        conventionsWithPending?: number;
        pendingTotal?: number;
        sentCount?: number;
        failedCount?: number;
      };
      if (!res.ok) throw new Error(data?.error || "Erreur");
      const sent = data.sentCount ?? 0;
      const pending = data.pendingTotal ?? 0;
      const conventions = data.conventionsWithPending ?? 0;
      const failed = data.failedCount ?? 0;
      setMsg(
        failed > 0
          ? `Relance groupée : ${sent} e-mail(s) envoyé(s) sur ${pending} signataire(s) en attente (${conventions} convention(s)) — ${failed} convention(s) avec échec partiel.`
          : `Relance groupée : ${sent} e-mail(s) envoyé(s) à ${pending} signataire(s) en attente sur ${conventions} convention(s).`,
      );
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function reviewTutorEmailChange(approved: boolean) {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "review_tutor_email_change", approved }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      if (data.convention) {
        setDetail({ ...detail, convention: data.convention });
      }
      setMsg(
        data.message ||
          (approved
            ? "E-mail tuteur mis à jour — demande de signature renvoyée."
            : "Demande refusée."),
      );
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  /** Erreur relancée pour être affichée à côté du champ SIRET. */
  async function updateCompanySiret(siret: string) {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "update_company_siret", siret }),
      });
      const data = (await res.json().catch(() => ({}))) as {
        error?: string;
        convention?: typeof detail.convention;
      };
      if (!res.ok || !data.convention) throw new Error(data?.error || "Erreur");
      setDetail({ ...detail, convention: data.convention });
      setMsg("SIRET enregistré.");
      await load();
    } finally {
      setBusy(false);
    }
  }

  async function updateCompanyContacts(contacts: {
    tutorName: string;
    tutorEmail: string;
    tutorPhone?: string;
    rhExtraSigner: boolean;
    rhFirstName?: string;
    rhLastName?: string;
    rhEmail?: string;
  }) {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "update_company_contacts", contacts }),
      });
      const data = (await res.json()) as {
        error?: string;
        message?: string;
        convention?: typeof detail.convention;
        signLinks?: StageConventionDetailData["signLinks"];
      };
      if (data.convention) {
        setDetail({
          ...detail,
          convention: data.convention,
          signLinks: data.signLinks ?? detail.signLinks,
        });
      }
      if (!res.ok) {
        // Persistance OK mais relance mail en échec : on affiche l’avertissement sans bloquer.
        if (
          data.convention &&
          typeof data.error === "string" &&
          data.error.startsWith("Contacts enregistrés")
        ) {
          setMsg(data.error);
          await load();
          setClasseRefreshToken((n) => n + 1);
          return;
        }
        throw new Error(data?.error || "Erreur");
      }
      setMsg(data.message || "Contacts entreprise mis à jour.");
      await load();
      setClasseRefreshToken((n) => n + 1);
    } catch (e: unknown) {
      const message = e instanceof Error ? e.message : "Erreur";
      setError(message);
      throw e instanceof Error ? e : new Error(message);
    } finally {
      setBusy(false);
    }
  }

  async function patchCompanyDetails(payload: Record<string, unknown>) {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(payload),
      });
      const data = (await res.json()) as {
        error?: string;
        message?: string;
        convention?: typeof detail.convention;
        signLinks?: StageConventionDetailData["signLinks"];
      };
      if (!res.ok || !data.convention) throw new Error(data?.error || "Erreur");
      setDetail({
        ...detail,
        convention: data.convention,
        signLinks: data.signLinks ?? detail.signLinks,
      });
      setMsg(data.message || "Informations de l'entreprise mises à jour.");
      await load();
      setClasseRefreshToken((n) => n + 1);
    } catch (e: unknown) {
      const message = e instanceof Error ? e.message : "Erreur";
      setError(message);
      throw e instanceof Error ? e : new Error(message);
    } finally {
      setBusy(false);
    }
  }

  function reviewCompanyChange(approved: boolean) {
    if (
      approved &&
      !window.confirm(
        "Appliquer cette correction ? Toutes les signatures repartent à zéro et chaque signataire devra re-signer.",
      )
    ) {
      return;
    }
    void patchCompanyDetails({ action: "review_company_change", approved }).catch(() => undefined);
  }

  async function reviewScheduleChange(approved: boolean) {
    if (!detail) return;
    if (
      approved &&
      !window.confirm(
        "Appliquer cet avenant ? Si des signatures sont en cours ou déjà déposées, elles seront annulées et chaque signataire devra re-signer.",
      )
    ) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "review_schedule_change", approved }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      if (data.convention) {
        setDetail({
          ...detail,
          convention: data.convention,
          signLinks: data.signLinks ?? detail.signLinks,
          periodAlignment: data.periodAlignment ?? detail.periodAlignment,
        });
      }
      setMsg(
        data.message ||
          (approved
            ? "Avenant appliqué — signatures réinitialisées si nécessaire."
            : "Demande d'avenant refusée."),
      );
      await loadDetail(detail.convention.id);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function proposeAmendment(payload: {
    schedule: import("@/app/lib/stage-types").StageSchedule;
    note: string;
    stagePeriodId?: string;
    stageLabel?: string;
  }) {
    if (!detail) return;
    if (
      !window.confirm(
        "Envoyer cette demande d'avenant aux parties (responsable légal, tuteur, direction, professeur référent) ?",
      )
    ) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "propose_amendment",
          schedule: payload.schedule,
          note: payload.note,
          stagePeriodId: payload.stagePeriodId,
          stageLabel: payload.stageLabel,
        }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      if (data.convention) {
        setDetail({
          ...detail,
          convention: data.convention,
          periodAlignment: data.periodAlignment ?? detail.periodAlignment,
        });
      }
      setMsg(data.message || "Demande d'avenant envoyée.");
      await loadDetail(detail.convention.id);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function addSignatory() {
    if (!detail) return;
    const role = window.prompt(
      "Rôle (professeur_referent | professeur_principal | direction | parent | tuteur_entreprise | rh_entreprise) :",
      "professeur_referent",
    );
    if (!role) return;
    const email = window.prompt("E-mail du signataire :");
    if (!email) return;
    const name = window.prompt("Nom affiché (optionnel) :") || undefined;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "add_signatory", role, email, name }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setDetail({ ...detail, convention: data.convention });
      setMsg("Signataire ajouté — e-mail de signature envoyé.");
      await loadDetail(detail.convention.id);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function removeSignatory(signatureId: string) {
    if (!detail) return;
    if (!window.confirm("Retirer ce signataire et invalider son lien ?")) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "remove_signatory", signatureId }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setDetail({ ...detail, convention: data.convention });
      setMsg("Signataire retiré — lien invalidé.");
      await loadDetail(detail.convention.id);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function revokeSignature(signatureId: string) {
    if (!detail) return;
    const note =
      window.prompt(
        "Demander une nouvelle signature (ex. scan illisible, erreur). Motif optionnel :",
        "Merci de signer à nouveau",
      ) ?? undefined;
    if (note === undefined) return;
    if (
      !window.confirm(
        "Confirmer ? La signature actuelle sera annulée et un nouvel e-mail sera envoyé au signataire.",
      )
    ) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "revoke_signature",
          signatureId,
          note: note.trim() || undefined,
        }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setDetail({ ...detail, convention: data.convention });
      setMsg("Signature annulée — nouvelle demande envoyée au signataire.");
      await loadDetail(detail.convention.id);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function deleteStage(confirmWord: string) {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "cancel",
          confirm: confirmWord,
        }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      closeDetail();
      setMsg("Stage supprimé — liens de signature invalidés.");
      setClasseRefreshToken((n) => n + 1);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function markSignatureManual(signatureId: string, payload: ManualSignaturePayload) {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const paperPdfBase64 = payload.file ? await readFileAsDataUrl(payload.file) : undefined;
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          action: "mark_signature_manual",
          signatureId,
          note: payload.note,
          paperPdfBase64,
          paperFileName: payload.file?.name,
          presentOnPaperSignatureIds: payload.presentOnPaperSignatureIds,
        }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setManualSignatureId(null);
      setDetail({ ...detail, convention: data.convention });
      setMsg(
        payload.file
          ? "Signature validée — document rendu enregistré comme convention principale."
          : "Signature validée manuellement — lien invalidé.",
      );
      await loadDetail(detail.convention.id);
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }

  async function fileConventionToOneDrive(conventionId: string) {
    setFilingConventionId(conventionId);
    setBusy(true);
    setError(null);
    setMsg(null);
    try {
      const token = await od.ensureToken();
      if (!token) {
        setError(od.error || "Connectez-vous à OneDrive avant d'envoyer la convention.");
        return;
      }
      const res = await fetch(`/api/stages/conventions/${conventionId}/file-onedrive`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ accessToken: token }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur envoi OneDrive");
      if (detail?.convention.id === conventionId) {
        setDetail({ ...detail, convention: data.convention });
      }
      setMsg(
        `Convention déposée dans le dossier élève : ${data.oneDrive?.fullPath ?? data.oneDrive?.folderPath ?? "OneDrive"}.`,
      );
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
      setFilingConventionId(null);
    }
  }

  async function fileToOneDrive() {
    if (!detail) return;
    await fileConventionToOneDrive(detail.convention.id);
  }

  async function fileToEleveDossier() {
    if (!detail) return;
    setBusy(true);
    setError(null);
    try {
      const res = await fetch(`/api/stages/conventions/${detail.convention.id}`, {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ action: "file_eleve_dossier" }),
      });
      const data = await res.json();
      if (!res.ok) throw new Error(data?.error || "Erreur");
      setDetail({ ...detail, convention: data.convention });
      setMsg(
        `Convention enregistrée dans le dossier élève (tiroir scolaire).${
          data.eleveDossier?.dossierUrl ? ` Voir : ${data.eleveDossier.dossierUrl}` : ""
        }`,
      );
      await load();
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    } finally {
      setBusy(false);
    }
  }


  return (
    <ModulePageShell maxWidthClass="max-w-[1400px]" tourModuleId="stages">
      <ModulePageHeader
        title="Stages & conventions"
        description="Les élèves remplissent leur préconvention en ligne (entreprise, horaires, contacts). Après validation, chaque signataire reçoit un code sécurisé par e-mail."
        actions={
          <a
            href="/stages/presence"
            className="text-sm font-bold text-indigo-600 hover:underline"
          >
            Présence du jour →
          </a>
        }
      />

      {error && (
        <p className="mb-4 rounded-lg border border-rose-200 bg-rose-50 px-4 py-3 text-sm text-rose-800">{error}</p>
      )}
      {msg && (
        <p className="mb-4 rounded-lg border border-emerald-200 bg-emerald-50 px-4 py-3 text-sm text-emerald-800 break-all">{msg}</p>
      )}

      {board?.myPendingSignatures && board.myPendingSignatures.length > 0 && (
        <StagePendingSignaturesPanel
          items={board.myPendingSignatures}
          hasStoredSignature={hasStoredSignature}
        />
      )}

      {permissions?.referentOnly && (
        <div className="mb-6 rounded-xl border border-blue-200 bg-blue-50 px-4 py-3 text-sm text-blue-900">
          <p className="font-semibold">Vue professeur principal / référent</p>
          <p className="mt-1 text-blue-800">
            Professeur principal : toute votre classe. Référent stage : uniquement les
            stagiaires dont vous êtes le référent. Consultez l&apos;onglet{" "}
            <strong>Suivi classe</strong> et le tableau de bord pour suivre les signatures.
          </p>
        </div>
      )}

      {permissions?.consultOnly && !permissions?.referentOnly && (
        <div className="mb-6 rounded-xl border border-sky-200 bg-sky-50 px-4 py-3 text-sm text-sky-950">
          <p className="font-semibold">Consultation stages</p>
          <p className="mt-1 text-sky-900">
            Vous voyez les classes dont vous êtes professeur principal, et les stagiaires
            dont vous êtes le référent. Les validations et relances restent réservées à
            l&apos;administratif / direction.
          </p>
        </div>
      )}


      <ModuleTabNav
        className="mb-6"
        tabs={[
          {
            id: "board",
            label: "Tableau de bord",
            dataAttrs: { "data-stages-tab": "board" },
          },
          {
            id: "classe",
            label: "Suivi classe",
            hidden: permissions ? !permissions.canViewClassRoster : tab !== "classe",
            dataAttrs: { "data-stages-tab": "classe" },
          },
          {
            id: "repas",
            label: "Absences repas",
            hidden: !permissions?.canViewRepasAbsences,
            dataAttrs: { "data-stages-tab": "repas" },
          },
          {
            id: "settings",
            label: "Réglages",
            hidden: !permissions?.canManageStageSettings,
            dataAttrs: { "data-stages-tab": "settings" },
          },
        ]}
        active={tab}
        onChange={setTab}
        badges={{ classe: board?.counts?.myPendingSignatures }}
      />

      {tab === "classe" && permissions == null && <ModuleTabFallback />}

      {tab === "classe" && permissions?.canViewClassRoster && (
        <StagesClassePanel
          onOpenConvention={(id) => {
            void loadDetail(id);
          }}
          selectedConventionId={selectedId}
          focusClassName={focusClassName}
          refreshToken={classeRefreshToken}
          canFileOneDrive={Boolean(permissions?.canFileToOneDrive && od.oneDriveEnabled)}
          oneDriveConnected={od.connected}
          onFileOneDrive={(id) => void fileConventionToOneDrive(id)}
          filingConventionId={filingConventionId}
          canCreateOffline={Boolean(permissions?.canReviewPreconvention)}
          onCreateOffline={(preset) => {
            setOfflinePreset(preset);
            setOfflineModalOpen(true);
          }}
          canCreatePlatform={Boolean(permissions?.canReviewPreconvention)}
          onCreatePlatform={(preset) => {
            setPlatformPreset(preset);
            setPlatformModalOpen(true);
          }}
          detailSlot={
            detail && detail.convention.id === selectedId ? (
              <StageConventionDetail
                detail={detail}
                permissions={permissions}
                busy={busy}
                adminReviewNote={adminReviewNote}
                adminEditing={adminEditing}
                sessionUser={sessionUser}
                oneDriveProfile={oneDriveProfile}
                od={{
                  oneDriveEnabled: Boolean(od.oneDriveEnabled),
                  connected: od.connected,
                  msalReady: od.msalReady,
                  checking: od.checking,
                  accountLabel: od.accountLabel,
                  error: od.error,
                  login: () => od.login(),
                }}
                onClose={closeDetail}
                onAdminReviewNote={setAdminReviewNote}
                onAdminEditing={setAdminEditing}
                onConventionChange={(next) => setDetail({ ...detail, convention: next })}
                onAdminReview={(approved) => void adminReview(approved)}
                onAdminRefuse={(reason) => void refuseStage(detail.convention.id, reason, true)}
                onAdminSave={() => void adminSavePreconvention()}
                onResendSignatures={() => void resendSignatures()}
                onResendSignature={(id) => void resendSignature(id)}
                onMarkSignatureManual={(id) => setManualSignatureId(id)}
                onRemoveSignatory={(id) => void removeSignatory(id)}
                onRevokeSignature={(id) => void revokeSignature(id)}
                onAddSignatory={() => void addSignatory()}
                onFileToEleveDossier={() => void fileToEleveDossier()}
                onFileToOneDrive={() => void fileToOneDrive()}
                onReviewTutorEmailChange={(approved) => void reviewTutorEmailChange(approved)}
                onReviewScheduleChange={(approved) => void reviewScheduleChange(approved)}
                onProposeAmendment={(payload) => void proposeAmendment(payload)}
                onUpdateCompanyContacts={
                  permissions?.canReviewPreconvention
                    ? (contacts) => updateCompanyContacts(contacts)
                    : undefined
                }
                onUpdateCompanyDetails={
                  permissions?.canReviewPreconvention
                    ? (details) => patchCompanyDetails({ action: "update_company_details", details })
                    : undefined
                }
                onReviewCompanyChange={reviewCompanyChange}
                onUpdateCompanySiret={
                  permissions?.canReviewPreconvention ? updateCompanySiret : undefined
                }
                onDeleteStage={
                  permissions?.canReviewPreconvention
                    ? (confirmWord) => void deleteStage(confirmWord)
                    : undefined
                }
              />
            ) : null
          }
        />
      )}

      {tab === "board" && board && (
        <StagesBoardPanel
          board={board}
          onPaperReviewed={async () => {
            await load();
            setClasseRefreshToken((n) => n + 1);
          }}
          permissions={permissions}
          onLoadDetail={(id) => void loadDetail(id)}
          onOpenSignaturesPanel={(card) => void openSignaturesPanel(card)}
          onQuickReview={(card, approved, note) => void boardQuickReview(card, approved, note)}
          onQuickRefuse={(card, reason) => void refuseStage(card.id, reason, false)}
          quickReviewBusyId={boardQuickReviewBusyId}
          onCreateOffline={
            permissions?.canReviewPreconvention
              ? () => {
                  setOfflinePreset(null);
                  setOfflineModalOpen(true);
                }
              : undefined
          }
          onCreatePlatform={
            permissions?.canReviewPreconvention
              ? () => {
                  setPlatformPreset(null);
                  setPlatformModalOpen(true);
                }
              : undefined
          }
          onBulkResendSignatures={
            permissions?.canReviewPreconvention
              ? (filters) => void bulkResendSignatures(filters)
              : undefined
          }
          bulkResendBusy={busy}
        />
      )}

      <StageSignaturesDrawer
        open={signaturesDrawerOpen}
        loading={signaturesDrawerLoading}
        error={signaturesDrawerError}
        data={signaturesDrawerData}
        busySignatureId={signaturesDrawerBusyId}
        onClose={closeSignaturesDrawer}
        onResend={(signatureId) => void resendSignatureFromDrawer(signatureId)}
        onUploadSigned={(signatureId, file) => void uploadSignedFromDrawer(signatureId, file)}
        onOpenFull={() => {
          const id = signaturesDrawerData?.id;
          closeSignaturesDrawer();
          if (id) void loadDetail(id);
        }}
      />

      {detail && manualSignatureId ? (
        <StageManualSignatureModal
          convention={detail.convention}
          signatureId={manualSignatureId}
          busy={busy}
          onCancel={() => setManualSignatureId(null)}
          onSubmit={(payload) => void markSignatureManual(manualSignatureId, payload)}
        />
      ) : null}

      <StageOfflineCreateModal
        open={offlineModalOpen}
        presetStudent={offlinePreset}
        onClose={() => {
          setOfflineModalOpen(false);
          setOfflinePreset(null);
        }}
        onCreated={(conventionId) => {
          setMsg("Stage hors plateforme enregistré — convention signée (PDF papier).");
          void load();
          void loadDetail(conventionId);
          setTab("classe");
        }}
      />

      <StagePlatformCreateModal
        open={platformModalOpen}
        presetStudent={platformPreset}
        onClose={() => {
          setPlatformModalOpen(false);
          setPlatformPreset(null);
        }}
        onCreated={(conventionId) => {
          setMsg("Stage plateforme créé — signatures numériques envoyées.");
          setClasseRefreshToken((n) => n + 1);
          void load();
          void loadDetail(conventionId);
          setTab("classe");
        }}
      />

      {tab === "repas" && permissions?.canViewRepasAbsences && (
        <section className="mb-8 rounded-2xl border border-amber-200 bg-white p-6 shadow-sm">
          <h2 className="text-lg font-bold text-[#1F3D2B]">Absences repas (stages)</h2>
          <p className="mt-1 text-sm text-stone-600">
            Suivi journalier ou par période — filtre collège / lycée et export PDF pour la
            restauration.
          </p>
          <div className="mt-4">
            <StageRepasAbsencesPanel
              onOpenConvention={(id) => {
                void loadDetail(id);
              }}
            />
          </div>
        </section>
      )}

      {tab === "settings" && permissions?.canManageStageSettings && (
        <StagesSettingsPanel onSavedMsg={setMsg} />
      )}
    </ModulePageShell>
  );
}

export default function StagesPage() {
  return (
    <Suspense
      fallback={
        <ModulePageShell maxWidthClass="max-w-[1400px]">
          <p>Chargement…</p>
        </ModulePageShell>
      }
    >
      <StagesContent />
    </Suspense>
  );
}
