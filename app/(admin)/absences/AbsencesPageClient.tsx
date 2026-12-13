"use client";

import { ouvrirUrlSecurisee } from "@/app/lib/open-secure-url";
import { useMemo, useState, useEffect } from "react";
import dynamic from "next/dynamic";
import { rolesFromUserLike } from "@/app/lib/intranet-roles";
import { useAppUser, useSessionUser } from "@/app/hooks/useAppUser";
import { useRouter, useSearchParams } from "next/navigation";
import AbsencesCalendar from "@/app/components/absences/AbsencesCalendar";
import ModulePageHeader from "@/app/components/module-chrome/ModulePageHeader";
import ModulePageShell from "@/app/components/module-chrome/ModulePageShell";
import ModuleTabFallback from "@/app/components/module-chrome/ModuleTabFallback";
import ModuleTabNav from "@/app/components/module-chrome/ModuleTabNav";
import EstablishmentSelect from "@/app/components/establishments/EstablishmentSelect";
import { useAppContext } from "@/app/hooks/useAppContext";
import {
  canChooseDeclarationScope,
  canDeclareAbsenceOnBehalf,
  canManageAbsence,
  canManageAbsenceAttachment,
  canViewAbsenceAttachment,
  canViewCalendar,
  isAbsencePendingForManager,
  isEducationSurveillanceStaff,
  resolveAbsenceScope,
  resolveSelfDeclarationScope,
  type AbsenceRecord,
} from "@/app/lib/absences-types";
import { viewerCanConfigureAbsenceProcessors, viewerCanSeeAbsenceDirectionQueue, viewerIsAbsenceProcessor } from "@/app/lib/absences-admin-access";
import type { NotificationsConfig } from "@/app/lib/app-config-schemas";
import { formatAbsencePeriod, type AbsencePeriodType } from "@/app/lib/absence-period";
import {
  addOuvrableDays,
  CONGE_EXCEPTIONNEL_SUBMOTIFS,
  congeExceptionnelJoursAide,
  forcedHoursTreatmentForNonDiscretionaryAbsence,
  formatAbsenceHoursTreatment,
  formatMakeupSlotsText,
  formatStaffPreferredTreatment,
  getCongeExceptionnelSubmotif,
  getHoursTreatmentOptions,
  hoursTreatmentFieldLabel,
  emptyMakeupSlotDraft,
  isNonDiscretionaryAbsence,
  isNonDiscretionaryTreatment,
  isRattrapageTreatment,
  isRhRetardAbsence,
  isSansIncidenceTreatment,
  needsMakeupSlotsFromStaff,
  NON_DISCRETIONARY_ABSENCE_REASONS,
  nonDiscretionaryKindLabel,
  nonDiscretionaryTreatmentFromReason,
  requiresProcessorAfterValidation,
  validateHoursTreatmentForAbsence,
  type MakeupSlotDraft,
  type NonDiscretionaryAbsenceTreatment,
} from "@/app/lib/absence-hours-treatment";
import { compareAbsenceRecordsAlphabetically } from "@/app/lib/absences-shared-utils";
import {
  canDepositJustificatif,
  isPendingAbsence,
  isWaitingAdminTreatment,
  itemDecision,
  resolvedHoursTreatment,
  transmissionLabel,
  validationConfirmMessage,
  type AbsenceDecision,
  type AbsenceItem,
  type AbsenceScope,
  type AbsenceWorkflowStatus,
  type Etablissement,
} from "@/app/lib/absences-page-model";
import AbsenceMakeupSlotsEditor from "@/app/components/absences/AbsenceMakeupSlotsEditor";
import { AbsenceInternalThreadPanel } from "@/app/components/absences/AbsenceInternalThreadPanel";
import AbsenceSuiviBlock from "@/app/components/absences/AbsenceSuiviBlock";
import AbsencesSuiviTraitees from "@/app/components/absences/AbsencesSuiviTraitees";
import AbsenceMotifEditor from "@/app/components/absences/AbsenceMotifEditor";

const AbsencesDeclareOther = dynamic(
  () => import("@/app/components/absences/AbsencesDeclareOther"),
  { ssr: false, loading: () => <ModuleTabFallback /> },
);
const AbsencesProcessorsPanel = dynamic(
  () => import("@/app/components/absences/AbsencesProcessorsPanel"),
  { ssr: false, loading: () => <ModuleTabFallback /> },
);

import DirectoryPersonSelect, {
  directoryMemberLabel,
} from "@/app/components/settings/DirectoryPersonSelect";
import type { DirectoryMemberOption } from "@/app/components/prof-room/ProfRoomAdminPicker";

type DirectoryMemberWithRoles = DirectoryMemberOption & { roles?: string[] };

export default function AbsencesPageClient({
  embeddedInRh = false,
}: {
  /** Affiché dans le hub RH (`/rh?tab=absences&view=…`). */
  embeddedInRh?: boolean;
} = {}) {
  const { user, isLoaded } = useSessionUser();
  const { user: appUser } = useAppUser();
  const { data: appCtx } = useAppContext();
  const establishments = appCtx?.establishments ?? [];
  const viewerUserIds = useMemo(
    () =>
      [appUser?.businessUserId, appUser?.id, appUser?.externalUserId, user?.id].filter(
        (id): id is string => Boolean(id && String(id).trim()),
      ),
    [appUser?.businessUserId, appUser?.id, appUser?.externalUserId, user?.id],
  );
  const [items, setItems] = useState<AbsenceItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [etablissement, setEtablissement] = useState<Etablissement>("");
  const [periodType, setPeriodType] = useState<AbsencePeriodType>("multi_day");
  const [singleDayDate, setSingleDayDate] = useState("");
  const [startTime, setStartTime] = useState("");
  const [endTime, setEndTime] = useState("");
  const [startDate, setStartDate] = useState("");
  const [endDate, setEndDate] = useState("");
  const [reasonSelect, setReasonSelect] = useState("");
  const [reasonOther, setReasonOther] = useState("");
  const [congeExceptionnelCode, setCongeExceptionnelCode] = useState("");
  const [reclassCongeCode, setReclassCongeCode] = useState<Record<string, string>>({});
  const [details, setDetails] = useState("");
  const [justificationFile, setJustificationFile] = useState<File | null>(null);
  const [staffPreferredTreatment, setStaffPreferredTreatment] = useState<string>("");
  const [staffPreferredMakeupSlots, setStaffPreferredMakeupSlots] = useState<MakeupSlotDraft[]>([
    emptyMakeupSlotDraft(),
  ]);
  const resolvedReason =
    reasonSelect === "__other__" ? reasonOther.trim() : reasonSelect.trim();
  const medicalTreatmentFromReason = nonDiscretionaryTreatmentFromReason(resolvedReason);
  const isMedicalDeclaration = Boolean(medicalTreatmentFromReason);
  const isCongeExceptionnelDeclaration = medicalTreatmentFromReason === "CONGE_EXCEPTIONNEL";
  const selectedCongeSub = isCongeExceptionnelDeclaration
    ? getCongeExceptionnelSubmotif(congeExceptionnelCode)
    : null;
  const [replyMakeupSlots, setReplyMakeupSlots] = useState<Record<string, MakeupSlotDraft[]>>({});
  const [savingMakeupSlotsId, setSavingMakeupSlotsId] = useState<string | null>(null);
  const [threadDrafts, setThreadDrafts] = useState<Record<string, string>>({});
  const [sendingThreadId, setSendingThreadId] = useState<string | null>(null);
  const [managerNotes, setManagerNotes] = useState<Record<string, string>>({});
  const [managerHoursTreatment, setManagerHoursTreatment] = useState<Record<string, string>>({});
  const [directionConfirmedSlots, setDirectionConfirmedSlots] = useState<Record<string, string>>({});
  const [uploadingJustificationId, setUploadingJustificationId] = useState<string | null>(null);
  const roles = rolesFromUserLike(user);
  const [declareScope, setDeclareScope] = useState<AbsenceScope>("ogec");
  const [forOther, setForOther] = useState(false);
  const [colleague, setColleague] = useState<DirectoryMemberWithRoles | null>(null);
  const [directoryMembers, setDirectoryMembers] = useState<DirectoryMemberWithRoles[]>([]);
  const [loadingDirectory, setLoadingDirectory] = useState(false);
  const router = useRouter();
  const searchParams = useSearchParams();
  const showCalendar = canViewCalendar(roles);
  const canOnBehalf = canDeclareAbsenceOnBehalf(roles);
  const canConfigureProcessors = viewerCanConfigureAbsenceProcessors(roles);
  const [viewerIsProcessor, setViewerIsProcessor] = useState(false);
  const [processorNotifications, setProcessorNotifications] = useState<NotificationsConfig | null>(null);
  const canTreat = viewerCanSeeAbsenceDirectionQueue(
    {
      email: user?.primaryEmailAddress?.emailAddress,
      userId: user?.id,
      roles,
    },
    processorNotifications,
    establishments,
  );
  const directionAuthCtx = useMemo(
    () => ({
      establishments,
      userId: user?.id,
      userIds: viewerUserIds,
      email: user?.primaryEmailAddress?.emailAddress,
      notifications: processorNotifications,
    }),
    [establishments, user?.id, viewerUserIds, user?.primaryEmailAddress?.emailAddress, processorNotifications],
  );

  const subjectRoles = useMemo(() => {
    if (forOther && colleague) {
      return Array.isArray(colleague.roles) ? colleague.roles.map(String) : [];
    }
    return roles;
  }, [forOther, colleague, roles]);
  const canChooseScope = canChooseDeclarationScope(subjectRoles);
  const effectiveScope = canChooseScope ? declareScope : resolveSelfDeclarationScope(subjectRoles);

  const asRecord = (item: AbsenceItem) => item as unknown as AbsenceRecord;

  const viewerRef = {
    email: user?.primaryEmailAddress?.emailAddress,
    userId: user?.id,
    roles,
  };

  const isProcessorForItem = (item: AbsenceItem) =>
    Boolean(processorNotifications) &&
    viewerIsAbsenceProcessor(asRecord(item), viewerRef, processorNotifications, establishments);

  const canViewJustificatif = (item: AbsenceItem) =>
    Boolean(item.justification?.fileUrl) &&
    (canViewAbsenceAttachment(asRecord(item), user?.id || "", roles, {
      establishments,
      userId: user?.id,
    }) ||
      isProcessorForItem(item));

  const canDeleteJustificatif = (item: AbsenceItem) =>
    canManageAbsenceAttachment(asRecord(item), roles, {
      establishments,
      userId: user?.id,
    });
  const defaultTab = showCalendar ? "calendrier" : "se-declarer";
  const rawTab = embeddedInRh ? searchParams.get("view") : searchParams.get("tab");
  const activeTab =
    rawTab === "declarer" || rawTab === "mes-demandes" || rawTab === "autre-personne"
      ? "se-declarer"
      : rawTab || defaultTab;
  const absencesHref = (view: string) =>
    embeddedInRh ? `/rh?tab=dashboard&section=absences&view=${view}` : `/absences?tab=${view}`;
  const setTab = (tab: string) => router.push(absencesHref(tab));
  const [calendarRefresh, setCalendarRefresh] = useState(0);

  useEffect(() => {
    if (!isLoaded) return;
    if (activeTab === "calendrier" && !showCalendar) {
      router.replace(absencesHref("se-declarer"));
    }
    if (rawTab === "autre-personne") {
      router.replace(absencesHref("se-declarer") + (canOnBehalf ? "&forOther=1" : ""));
    }
    if (rawTab === "declarer" || rawTab === "mes-demandes") {
      router.replace(absencesHref("se-declarer"));
    }
    // absencesHref is stable for a given embeddedInRh
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [activeTab, rawTab, showCalendar, canOnBehalf, isLoaded, router, embeddedInRh]);

  useEffect(() => {
    if (!canOnBehalf) return;
    const flag = searchParams.get("forOther");
    if (flag === "1" || flag === "true") setForOther(true);
  }, [canOnBehalf, searchParams]);

  useEffect(() => {
    if (!canOnBehalf || !forOther) return;
    let cancelled = false;
    (async () => {
      try {
        setLoadingDirectory(true);
        const res = await fetch("/api/absences/directory-users", { cache: "no-store" });
        const data = await res.json().catch(() => ({}));
        if (!res.ok) throw new Error(data?.error || "Annuaire indisponible.");
        if (!cancelled) setDirectoryMembers(Array.isArray(data.users) ? data.users : []);
      } catch (e: unknown) {
        if (!cancelled) setError(e instanceof Error ? e.message : "Erreur annuaire.");
      } finally {
        if (!cancelled) setLoadingDirectory(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [canOnBehalf, forOther]);

  useEffect(() => {
    if (!forOther || !colleague) return;
    const colleagueRoles = Array.isArray(colleague.roles) ? colleague.roles.map(String) : [];
    setDeclareScope(resolveSelfDeclarationScope(colleagueRoles));
  }, [forOther, colleague]);

  useEffect(() => {
    if (forOther) return;
    setDeclareScope(resolveSelfDeclarationScope(roles));
  }, [forOther, roles]);
  const fetchItems = async () => {
    try {
      setLoading(true);
      const res = await fetch("/api/absences");
      const data = await res.json().catch(() => null);
      if (!res.ok) {
        throw new Error(
          data && typeof data === "object" && "error" in data && typeof data.error === "string"
            ? data.error
            : "Chargement impossible",
        );
      }
      setItems(Array.isArray(data) ? data : []);
    } catch (e: any) { setError(e?.message || "Erreur de chargement.");
    } finally { setLoading(false);
    }
  };
  useEffect(() => {
    if (!isLoaded || !user) return;
    let cancelled = false;
    void (async () => {
      try {
        const res = await fetch("/api/absences/processors", { cache: "no-store" });
        const data = (await res.json().catch(() => null)) as {
          viewerIsProcessor?: boolean;
          processors?: {
            absencesNotifyProfEcole?: { email: string; userId?: string } | null;
            absencesNotifyProfCollege?: { email: string; userId?: string } | null;
            absencesNotifyProfLycee?: { email: string; userId?: string } | null;
            absencesNotifyOgecCompta?: string[];
            absencesValidatorsOgec?: Array<{ email: string; userId?: string; label?: string }>;
            absencesValidatorsProfEcole?: Array<{ email: string; userId?: string; label?: string }>;
            absencesValidatorsProfCollege?: Array<{ email: string; userId?: string; label?: string }>;
            absencesValidatorsProfLycee?: Array<{ email: string; userId?: string; label?: string }>;
          };
        } | null;
        if (!res.ok || cancelled || !data) return;
        setViewerIsProcessor(Boolean(data.viewerIsProcessor));
        if (data.processors) {
          setProcessorNotifications({
            travelsCompta: [],
            absencesNotifyOgecCompta: data.processors.absencesNotifyOgecCompta ?? [],
            absencesNotifyProfEcole: data.processors.absencesNotifyProfEcole ?? undefined,
            absencesNotifyProfCollege: data.processors.absencesNotifyProfCollege ?? undefined,
            absencesNotifyProfLycee: data.processors.absencesNotifyProfLycee ?? undefined,
            absencesValidatorsOgec: data.processors.absencesValidatorsOgec ?? [],
            absencesValidatorsProfEcole: data.processors.absencesValidatorsProfEcole ?? [],
            absencesValidatorsProfCollege: data.processors.absencesValidatorsProfCollege ?? [],
            absencesValidatorsProfLycee: data.processors.absencesValidatorsProfLycee ?? [],
          });
        }
      } catch {
        /* onglet traitement masqué */
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [isLoaded, user]);

  useEffect(() => {
    if (isLoaded && user) fetchItems();
  }, [isLoaded, user]);

  useEffect(() => {
    if (!isLoaded || activeTab !== "se-declarer" || typeof window === "undefined") return;
    if (window.location.hash !== "#nouvelle-absence") return;
    requestAnimationFrame(() => {
      document.getElementById("nouvelle-absence")?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  }, [isLoaded, activeTab]);
  const submitAbsence = async () => {
    setError(null);
    if (forOther && !colleague?.externalUserId) {
      setError("Choisissez la personne concernée.");
      return;
    }
    if (!reasonSelect) {
      setError("Merci de choisir un motif.");
      return;
    }
    if (reasonSelect === "__other__" && !reasonOther.trim()) {
      setError("Merci d'indiquer le motif.");
      return;
    }
    if (reasonSelect === "Congé exceptionnel" && !congeExceptionnelCode) {
      setError("Merci de préciser le type de congé exceptionnel.");
      return;
    }
    if (!resolvedReason) {
      setError("Merci de remplir le motif.");
      return;
    }
    if (periodType === "single_day") {
      if (!singleDayDate || !startTime || !endTime) {
        setError("Pour une journée, indiquez la date et les heures.");
        return;
      }
      if (endTime <= startTime) {
        setError("L'heure de fin doit être après l'heure de début.");
        return;
      }
    } else if (!startDate || !endDate) {
      setError("Indiquez la date de début et la date de fin.");
      return;
    } else if (endDate < startDate) {
      setError("La date de fin doit être après la date de début.");
      return;
    }
    if (effectiveScope === "professeur" && !etablissement) {
      setError("Merci de choisir un établissement.");
      return;
    }
    try {
      setSaving(true);
      let justification: { fileName: string; fileUrl: string } | null = null;
      if (justificationFile) {
        const presignRes = await fetch("/api/travels/upload", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({
            fileName: justificationFile.name,
            fileType: justificationFile.type || "application/octet-stream",
          }),
        });
        const presignPayload = (await presignRes.json().catch(() => null)) as {
          uploadUrl?: string;
          fileUrl?: string;
          error?: string;
        } | null;
        if (!presignRes.ok || !presignPayload?.uploadUrl || !presignPayload?.fileUrl) {
          throw new Error(presignPayload?.error || "Impossible de préparer l'upload du justificatif.");
        }
        await fetch(presignPayload.uploadUrl, {
          method: "PUT",
          body: justificationFile,
          headers: { "Content-Type": justificationFile.type || "application/octet-stream" },
        });
        justification = {
          fileName: justificationFile.name,
          fileUrl: presignPayload.fileUrl,
        };
      }
      const res = await fetch("/api/absences", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          ...(forOther && colleague?.externalUserId
            ? { onBehalfOf: { userId: colleague.externalUserId } }
            : {}),
          data: {
            scope: effectiveScope,
            etablissement: effectiveScope === "professeur" ? etablissement : null,
            periodType,
            startDate: periodType === "single_day" ? singleDayDate : startDate,
            endDate: periodType === "single_day" ? singleDayDate : endDate,
            startTime: periodType === "single_day" ? startTime : null,
            endTime: periodType === "single_day" ? endTime : null,
            reason: resolvedReason,
            details: details.trim(),
            justification,
            staffPreferredTreatment: medicalTreatmentFromReason
              ? medicalTreatmentFromReason
              : staffPreferredTreatment || null,
            staffPreferredMakeupSlots:
              medicalTreatmentFromReason
                ? null
                : isRattrapageTreatment(staffPreferredTreatment)
                  ? formatMakeupSlotsText(staffPreferredMakeupSlots) || null
                  : null,
            ...(isCongeExceptionnelDeclaration && congeExceptionnelCode
              ? { congeExceptionnelCode }
              : {}),
          },
        }),
      });
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(payload?.error || "Échec création");
      setPeriodType("multi_day");
      setSingleDayDate("");
      setStartTime("");
      setEndTime("");
      setStartDate("");
      setEndDate("");
      setReasonSelect("");
      setReasonOther("");
      setCongeExceptionnelCode("");
      setDetails("");
      setStaffPreferredTreatment("");
      setStaffPreferredMakeupSlots([emptyMakeupSlotDraft()]);
      setJustificationFile(null);
      if (forOther) setColleague(null);
      await fetchItems();
      setCalendarRefresh((n) => n + 1);
    } catch (e: any) { setError(e?.message || "Erreur de création.");
    } finally { setSaving(false);
    }
  };
  const canManageItem = (item: AbsenceItem) =>
    canManageAbsence(asRecord(item), roles, directionAuthCtx);

  const canUseAbsenceThread = (item: AbsenceItem) => {
    const isOwner =
      item.createdBy.userId === user?.id ||
      (user?.primaryEmailAddress?.emailAddress &&
        item.createdBy.email?.toLowerCase() ===
          user.primaryEmailAddress.emailAddress.toLowerCase());
    return Boolean(isOwner || canManageItem(item) || isProcessorForItem(item));
  };

  const postThreadMessage = async (item: AbsenceItem) => {
    const text = (threadDrafts[item.id] || "").trim();
    if (!text || sendingThreadId) return;
    setSendingThreadId(item.id);
    try {
      const res = await fetch("/api/absences", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          id: item.id,
          action: "POST_MESSAGE",
          messageText: text,
        }),
      });
      const data = await res.json().catch(() => ({}));
      if (!res.ok) {
        alert(data?.error || "Impossible d’envoyer le message.");
        return;
      }
      setThreadDrafts((prev) => ({ ...prev, [item.id]: "" }));
      await fetchItems();
    } catch {
      alert("Impossible d’envoyer le message.");
    } finally {
      setSendingThreadId(null);
    }
  };

  const updateWorkflow = async (
    id: string,
    action:
      | "VALIDER"
      | "REFUSER"
      | "RELANCER_JUSTIFICATIF"
      | "RELANCER_CRENEAUX_RATTRAPAGE"
      | "TRAITER_ADMIN",
    item?: AbsenceItem,
  ) => {
    if (action === "VALIDER" && item) {
      const forcedMedical = forcedHoursTreatmentForNonDiscretionaryAbsence(asRecord(item));
      const treatmentValue =
        forcedMedical || resolvedHoursTreatment(item, managerHoursTreatment);
      const treatmentCheck = forcedMedical
        ? ({ ok: true as const, treatment: forcedMedical })
        : validateHoursTreatmentForAbsence(
            item.data.scope,
            item.data.etablissement,
            treatmentValue,
            { isRetard: isRhRetardAbsence(asRecord(item)) },
          );
      if (!treatmentCheck.ok) {
        alert(treatmentCheck.error);
        return;
      }
      if (!confirm(validationConfirmMessage(item, treatmentCheck.treatment))) return;
    }
    if (
      action === "REFUSER" &&
      item &&
      isNonDiscretionaryAbsence(asRecord(item))
    ) {
      alert(
        "Les absences maladie ou enfant malade ne peuvent pas être refusées. Vous pouvez uniquement valider (prise d'acte).",
      );
      return;
    }
    if (action === "REFUSER" && !confirm("Êtes-vous sûr de refuser cette absence ? Cette action est définitive.")) return;
    if (
      action === "RELANCER_JUSTIFICATIF" &&
      item?.justification?.fileUrl &&
      !confirm(
        "Un justificatif a déjà été déposé. Relancer quand même pour demander un complément ou un autre document ?",
      )
    ) {
      return;
    }
    if (
      action === "RELANCER_CRENEAUX_RATTRAPAGE" &&
      !confirm(
        "Envoyer une relance pour demander à la personne d’indiquer quand elle compte rattraper ses heures ?",
      )
    ) {
      return;
    }
    if (
      action === "TRAITER_ADMIN" &&
      !confirm(
        "Marquer cette absence comme traitée (déclaration rectorat / RH effectuée) ? Le dossier sera clôturé.",
      )
    ) {
      return;
    }
    try {
      const res = await fetch("/api/absences", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          id,
          action,
          managerNote: managerNotes[id] || "",
          ...(action === "VALIDER"
            ? {
                hoursTreatment:
                  forcedHoursTreatmentForNonDiscretionaryAbsence(asRecord(item!)) ||
                  resolvedHoursTreatment(item!, managerHoursTreatment),
                directionConfirmedMakeupSlots: isNonDiscretionaryAbsence(asRecord(item!))
                  ? null
                  : directionConfirmedSlots[id]?.trim() || null,
              }
            : {}),
        }),
      });
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(payload?.error || "Échec mise à jour");
      if (action === "RELANCER_JUSTIFICATIF") {
        alert("Demande de pièce envoyée. La personne peut la déposer dans l’application.");
      }
      if (action === "RELANCER_CRENEAUX_RATTRAPAGE") {
        alert(
          "Relance envoyée. La personne peut indiquer ses créneaux de rattrapage dans « Se déclarer ».",
        );
      }
      if (action === "VALIDER" && item) {
        const treatment = resolvedHoursTreatment(item, managerHoursTreatment);
        if (isSansIncidenceTreatment(treatment)) {
          alert(
            "Retard validé et affiché au calendrier. Prise d’acte seule : aucune suite (ni rectorat, ni rattrapage).",
          );
        } else if (item.data.scope !== "ogec") {
          const emails = Array.isArray(payload?.validationRecipients)
            ? (payload.validationRecipients as unknown[]).filter((e) => typeof e === "string")
            : [];
          if (isRattrapageTreatment(treatment)) {
            alert(
              "Absence validée et affichée au calendrier. Rattrapage interne : pas d’envoi au secrétariat rectorat.",
            );
          } else if (emails.length === 0) {
            alert(
              "Absence validée et affichée au calendrier. Aucune personne n’est configurée pour le traitement rectorat (Absences → Paramétrage).",
            );
          }
        }
      }
      await fetchItems();
    } catch (e: any) { alert(e?.message || "Erreur mise à jour.")}
  };

  const submitMakeupSlots = async (item: AbsenceItem) => {
    const drafts = replyMakeupSlots[item.id] ?? [emptyMakeupSlotDraft()];
    const text = formatMakeupSlotsText(drafts);
    if (!text) {
      alert("Indiquez au moins un créneau complet (jour, heure de début et heure de fin).");
      return;
    }
    try {
      setSavingMakeupSlotsId(item.id);
      const res = await fetch("/api/absences", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          id: item.id,
          action: "RENSEIGNER_CRENEAUX_RATTRAPAGE",
          staffPreferredMakeupSlots: text,
        }),
      });
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(payload?.error || "Échec enregistrement des créneaux");
      setReplyMakeupSlots((prev) => {
        const next = { ...prev };
        delete next[item.id];
        return next;
      });
      await fetchItems();
      alert("Créneaux de rattrapage enregistrés. La direction en a été informée.");
    } catch (e: unknown) {
      alert(e instanceof Error ? e.message : "Erreur lors de l’enregistrement.");
    } finally {
      setSavingMakeupSlotsId(null);
    }
  };
  const uploadJustification = async (id: string, file: File) => {
    try {
      setUploadingJustificationId(id);
      const presignRes = await fetch("/api/travels/upload", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ fileName: file.name, fileType: file.type || "application/octet-stream" }),
      });
      const presignPayload = (await presignRes.json().catch(() => null)) as {
        uploadUrl?: string;
        fileUrl?: string;
        error?: string;
      } | null;
      if (!presignRes.ok || !presignPayload?.uploadUrl || !presignPayload?.fileUrl) {
        throw new Error(presignPayload?.error || "Impossible de préparer l'upload du justificatif.");
      }
      await fetch(presignPayload.uploadUrl, {
        method: "PUT",
        body: file,
        headers: { "Content-Type": file.type || "application/octet-stream" },
      });
      const patchRes = await fetch("/api/absences", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          id,
          action: "DEPOSER_JUSTIFICATIF",
          justification: {
            fileName: file.name,
            fileUrl: presignPayload.fileUrl,
          },
        }),
      });
      const payload = await patchRes.json().catch(() => ({}));
      if (!patchRes.ok) throw new Error(payload?.error || "Échec dépôt justificatif.");
      await fetchItems();
    } catch (e: any) { alert(e?.message || "Erreur dépôt justificatif.");
    } finally { setUploadingJustificationId(null)}
  };
  const correctScope = async (item: AbsenceItem, newScope: AbsenceScope) => {
    const currentScope = resolveAbsenceScope(asRecord(item));
    if (currentScope === newScope) return;
    let etablissement: Etablissement | null = item.data.etablissement;
    if (newScope === "ogec") {
      etablissement = null;
    } else if (!etablissement) {
      const labels = establishments.map((e) => e.label);
      const picked = prompt(
        `Établissement pour cette absence professeur (${labels.join(", ") || "aucun site configuré"}) :`,
        labels[0] || "",
      );
      if (!picked || !labels.includes(picked)) return;
      etablissement = picked as Etablissement;
    }
    if (!confirm(`Reclasser cette absence en « ${newScope === "ogec" ? "Personnel OGEC" : "Professeur"} » ?`)) return;
    try {
      const res = await fetch("/api/absences", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: item.id, action: "CORRIGER_SCOPE", scope: newScope, etablissement }),
      });
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(payload?.error || "Correction impossible.");
      await fetchItems();
      setCalendarRefresh((n) => n + 1);
    } catch (e: unknown) {
      alert(e instanceof Error ? e.message : "Erreur correction type.");
    }
  };

  const reclasserNonDiscretionnaire = async (
    item: AbsenceItem,
    treatment: NonDiscretionaryAbsenceTreatment,
  ) => {
    const congeCode =
      treatment === "CONGE_EXCEPTIONNEL" ? reclassCongeCode[item.id] || "" : "";
    if (treatment === "CONGE_EXCEPTIONNEL" && !getCongeExceptionnelSubmotif(congeCode)) {
      alert("Merci de préciser le type de congé exceptionnel.");
      return;
    }
    const label = nonDiscretionaryKindLabel(treatment);
    if (
      !confirm(
        `Déclarer cette absence en « ${label} » ?\n\nElle quittera la file direction (prise d’acte) et partira directement au traitement administratif (secrétariat / compta), sans rattrapage.`,
      )
    ) {
      return;
    }
    try {
      const res = await fetch("/api/absences", {
        method: "PATCH",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          id: item.id,
          action: "RECLASSER_ARRET_MALADIE",
          treatment,
          ...(treatment === "CONGE_EXCEPTIONNEL" ? { congeExceptionnelCode: congeCode } : {}),
          managerNote: managerNotes[item.id] || "",
        }),
      });
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(payload?.error || "Reclassement impossible.");
      await fetchItems();
      setCalendarRefresh((n) => n + 1);
      alert(
        `Absence déclarée en ${label} et transmise au traitement. Elle n’apparaît plus dans la file direction.`,
      );
    } catch (e: unknown) {
      alert(e instanceof Error ? e.message : "Erreur lors du reclassement.");
    }
  };

  const deleteJustificatif = async (itemId: string) => {
    if (!confirm("Supprimer ce justificatif ?")) return;
    try {
      const res = await fetch("/api/absences/delete-document", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: itemId, target: "justification" }),
      });
      const payload = await res.json().catch(() => ({}));
      if (!res.ok) throw new Error(payload?.error || "Suppression impossible.");
      await fetchItems();
    } catch (e: unknown) {
      alert(e instanceof Error ? e.message : "Erreur suppression justificatif.");
    }
  };

  const openAbsenceDocument = async (absenceId: string, docIndex = 0) => {
    try {
      // iPhone / iPad / application installée : pas d'onglet vide (il restait sur about:blank).
      await ouvrirUrlSecurisee(async () => {
        const res = await fetch(
          `/api/absences/document-url?id=${encodeURIComponent(absenceId)}&index=${encodeURIComponent(String(docIndex))}`,
          { cache: "no-store" },
        );
        const data = await res.json().catch(() => null);
        if (!res.ok || !data || typeof data !== "object" || !("url" in data) || !data?.url) {
          throw new Error(
            data && typeof data === "object" && data && "error" in data && typeof (data as { error?: unknown }).error === "string"
              ? (data as { error: string }).error
              : "Impossible d'ouvrir le justificatif.",
          );
        }
        return String((data as { url: string }).url);
      });
    } catch (e: unknown) {
      alert(e instanceof Error ? e.message : "Erreur d'accès au justificatif.");
    }
  };
  const statusStyle = (s: AbsenceWorkflowStatus) =>
    s === "CLOTUREE"
      ? "bg-emerald-50 text-emerald-700 border-emerald-200"
      : s === "JUSTIFICATIF_DEPOSE"
      ? "bg-blue-50 text-blue-700 border-blue-200"
      : s === "A_TRAITER"
      ? "bg-indigo-50 text-indigo-700 border-indigo-200"
      : "bg-amber-50 text-amber-700 border-amber-200";
  const decisionStyle = (d: AbsenceDecision) =>
    d === "VALIDEE"
      ? "bg-emerald-50 text-emerald-700 border-emerald-200"
      : d === "REFUSEE"
      ? "bg-rose-50 text-rose-700 border-rose-200"
      : "bg-slate-50 text-slate-700 border-slate-200";
  const sorted = useMemo(() => [...items].sort((a, b) => +new Date(b.createdAt) - +new Date(a.createdAt)), [items]);
  const selfItems = useMemo(() => {
    const myEmail = (user?.primaryEmailAddress?.emailAddress || "").toLowerCase();
    const mine = sorted.filter((i) => {
      const src = i.source;
      if (src === "admin_manual" || src === "admin_pdf") return false;
      if (user?.id && i.createdBy.userId === user.id) return true;
      if (myEmail && i.createdBy.email && i.createdBy.email.toLowerCase() === myEmail) return true;
      return false;
    });
    const pending = mine.filter(
      (i) =>
        isPendingAbsence(i) || isWaitingAdminTreatment(i) || needsMakeupSlotsFromStaff(i),
    );
    const rest = mine.filter(
      (i) =>
        !isPendingAbsence(i) && !isWaitingAdminTreatment(i) && !needsMakeupSlotsFromStaff(i),
    );
    pending.sort((a, b) => compareAbsenceRecordsAlphabetically(asRecord(a), asRecord(b)));
    return [...pending, ...rest];
  }, [sorted, user?.id, user?.primaryEmailAddress?.emailAddress]);
  const pendingItems = useMemo(
    () =>
      sorted
        .filter((i) =>
          isAbsencePendingForManager(
            i as unknown as AbsenceRecord,
            user?.id || "",
            roles,
            directionAuthCtx,
          ),
        )
        .sort((a, b) => compareAbsenceRecordsAlphabetically(asRecord(a), asRecord(b))),
    [sorted, user?.id, roles, directionAuthCtx],
  );
  const adminQueue = useMemo(
    () =>
      sorted.filter((i) => {
        if (!isWaitingAdminTreatment(i)) return false;
        if (i.source === "admin_manual" || i.source === "admin_pdf") return false;
        if (!requiresProcessorAfterValidation(asRecord(i))) return false;
        if (!processorNotifications) return viewerIsProcessor || canTreat;
        return viewerIsAbsenceProcessor(
          asRecord(i),
          {
            email: user?.primaryEmailAddress?.emailAddress,
            userId: user?.id,
            roles,
          },
          processorNotifications,
          establishments,
        );
      }),
    [sorted, processorNotifications, viewerIsProcessor, canTreat, user, roles, establishments],
  );
  // Administratifs / compta / admins : demandes pas encore validées, motif corrigeable.
  const awaitingDirectionItems = useMemo(
    () =>
      canOnBehalf
        ? sorted
            .filter(
              (i) =>
                isPendingAbsence(i) && i.source !== "admin_manual" && i.source !== "admin_pdf",
            )
            .sort((a, b) => compareAbsenceRecordsAlphabetically(asRecord(a), asRecord(b)))
        : [],
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [sorted, canOnBehalf],
  );
  const treatedItems = selfItems.filter((i) => i.workflowStatus === "CLOTUREE");
  const pendingSelfCount = selfItems.filter(
    (i) => isPendingAbsence(i) || isWaitingAdminTreatment(i) || needsMakeupSlotsFromStaff(i),
  ).length;
  const showTraitementTab = viewerIsProcessor || adminQueue.length > 0;
  const showSuiviTab = canTreat || viewerIsProcessor || showCalendar;
  // Demandes d'autorisation déjà décidées (hors convocations / imports PDF).
  const decidedItems = sorted.filter(
    (i) => i.source !== "admin_manual" && i.source !== "admin_pdf" && itemDecision(i) !== "EN_ATTENTE",
  );
  const tabs = [
    { id: "calendrier", label: "Calendrier", show: showCalendar },
    { id: "se-declarer", label: "Demande d'autorisation", show: true },
    { id: "a-traiter", label: "Absences à valider", show: canTreat },
    { id: "en-attente", label: "En attente direction", show: canOnBehalf },
    { id: "traitement", label: "Traitement RH / rectorat", show: showTraitementTab },
    { id: "suivi", label: "Suivi des absences traitées", show: showSuiviTab },
    { id: "parametrage", label: "Paramétrage", show: canConfigureProcessors },
  ].filter((t) => t.show);

  if (!isLoaded) return null;

  const tabNav = (
    <ModuleTabNav
      className="mb-6"
      navDataTour="absences-tabs"
      tabs={tabs.map((t) => ({
        id: t.id,
        label: t.label,
        dataAttrs: { "data-absences-tab": t.id },
      }))}
      active={activeTab}
      onChange={setTab}
      badges={{
        "a-traiter": pendingItems.length,
        "se-declarer": pendingSelfCount,
        traitement: adminQueue.length,
      }}
    />
  );

  const body = (
    <>
      {tabNav}

      {activeTab === "calendrier" && showCalendar ? (
        <div className="space-y-8" data-tour="absences-calendar">
          <AbsencesCalendar refreshKey={calendarRefresh} />
          <details className="group rounded-3xl border border-slate-200 bg-white open:shadow-sm">
            <summary className="cursor-pointer list-none px-6 py-4 font-bold text-slate-800 marker:content-none [&::-webkit-details-marker]:hidden">
              Saisie calendrier / PDF (sans validation direction)
              <span className="ml-2 text-xs font-semibold text-slate-500">
                — convocations, import OCR
              </span>
            </summary>
            <div className="border-t border-slate-100 px-6 pb-6 pt-2">
              <AbsencesDeclareOther onSuccess={() => setCalendarRefresh((n) => n + 1)} />
            </div>
          </details>
        </div>
      ) : null}

      {activeTab === "se-declarer" ? (
      <div className="grid grid-cols-1 xl:grid-cols-3 gap-6">
        <div id="nouvelle-absence" data-tour="absences-declare" className="xl:col-span-1 bg-white border border-slate-200 rounded-3xl p-6 h-fit scroll-mt-24">
          <h2 className="text-xl font-black text-slate-900 mb-4">Nouvelle demande d&apos;autorisation d&apos;absence</h2>
          <div className="space-y-4">
            {canOnBehalf ? (
              <label className="flex items-start gap-3 rounded-xl border border-slate-200 bg-slate-50 px-3 py-3 cursor-pointer">
                <input
                  type="checkbox"
                  className="mt-1 h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
                  checked={forOther}
                  onChange={(e) => {
                    const checked = e.target.checked;
                    setForOther(checked);
                    setError(null);
                    if (!checked) setColleague(null);
                  }}
                />
                <span className="text-sm text-slate-700">
                  <span className="font-bold text-slate-900">Pour une autre personne</span>
                  <span className="block text-xs text-slate-500 mt-0.5">
                    Sinon, la demande est pour vous. Le type (professeur / OGEC) suit automatiquement la personne choisie.
                  </span>
                </span>
              </label>
            ) : null}

            {canOnBehalf && forOther ? (
              <div>
                <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">
                  Personne concernée
                </label>
                <DirectoryPersonSelect
                  members={directoryMembers}
                  selectedId={colleague?.externalUserId}
                  selectedEmail={colleague?.email}
                  onChange={(m) => {
                    if (!m) {
                      setColleague(null);
                      return;
                    }
                    const full =
                      directoryMembers.find((x) => x.externalUserId === m.externalUserId) || m;
                    setColleague(full);
                  }}
                  loading={loadingDirectory}
                />
                {colleague ? (
                  <p className="text-xs text-slate-500 mt-1">
                    Demande pour <span className="font-semibold">{directoryMemberLabel(colleague)}</span>
                  </p>
                ) : null}
              </div>
            ) : null}

            {forOther && !colleague ? (
              <div className="rounded-xl border border-dashed border-slate-300 bg-slate-50 px-3 py-2 text-sm text-slate-500">
                Choisissez d&apos;abord la personne : le type personnel se calcule automatiquement.
              </div>
            ) : canChooseScope ? (
              <div>
                <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">
                  Type d&apos;absence
                </label>
                <select
                  value={declareScope}
                  onChange={(e) => setDeclareScope(e.target.value as AbsenceScope)}
                  className="w-full rounded-xl border border-slate-200 px-3 py-2 bg-white"
                >
                  <option value="ogec">Personnel OGEC</option>
                  <option value="professeur">Professeur</option>
                </select>
                <p className="text-xs text-amber-700 mt-1 font-medium">
                  {forOther
                    ? "Cette personne cumule enseignement et personnel OGEC — choisissez la bonne catégorie."
                    : "Votre compte cumule enseignement et personnel OGEC — choisissez la bonne catégorie."}
                </p>
              </div>
            ) : (
              <div className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm">
                <span className="font-black text-slate-700">Type :</span>{" "}
                <span className="font-semibold text-slate-800">
                  {effectiveScope === "professeur" ? "Professeur" : "Personnel OGEC"}
                </span>
                {forOther ? (
                  <span className="block text-xs text-slate-500 mt-1">Déterminé automatiquement selon les rôles de la personne.</span>
                ) : null}
              </div>
            )}
            {!(forOther && !colleague) && effectiveScope === "professeur" && (
              <div>
                <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">Établissement</label>
                <EstablishmentSelect
                  value={etablissement}
                  onChange={setEtablissement}
                  establishments={establishments}
                  includeGroupe={false}
                  className="w-full rounded-xl border border-slate-200 px-3 py-2 bg-white"
                />
              </div>
            )}
            <div>
              <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">Durée</label>
              <select
                value={periodType}
                onChange={(e) => setPeriodType(e.target.value as AbsencePeriodType)}
                className="w-full rounded-xl border border-slate-200 px-3 py-2 bg-white"
              >
                <option value="single_day">Une journée (créneau horaire)</option>
                <option value="multi_day">Plusieurs jours</option>
              </select>
            </div>
            {periodType === "single_day" ? (
              <>
                <div>
                  <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">Date</label>
                  <input
                    value={singleDayDate}
                    onChange={(e) => setSingleDayDate(e.target.value)}
                    type="date"
                    className="w-full rounded-xl border border-slate-200 px-3 py-2"
                  />
                </div>
                <div className="grid grid-cols-2 gap-3">
                  <div>
                    <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">De</label>
                    <input
                      value={startTime}
                      onChange={(e) => setStartTime(e.target.value)}
                      type="time"
                      className="w-full rounded-xl border border-slate-200 px-3 py-2"
                    />
                  </div>
                  <div>
                    <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">À</label>
                    <input
                      value={endTime}
                      onChange={(e) => setEndTime(e.target.value)}
                      type="time"
                      className="w-full rounded-xl border border-slate-200 px-3 py-2"
                    />
                  </div>
                </div>
                <p className="text-xs text-slate-500">Ex. rendez-vous médical de 15h à 16h — vous restez disponible le reste de la journée.</p>
              </>
            ) : (
              <>
                <div>
                  <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">Date début</label>
                  <input value={startDate} onChange={(e) => setStartDate(e.target.value)} type="date" className="w-full rounded-xl border border-slate-200 px-3 py-2" />
                </div>
                <div>
                  <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">Date fin</label>
                  <input value={endDate} onChange={(e) => setEndDate(e.target.value)} type="date" className="w-full rounded-xl border border-slate-200 px-3 py-2" />
                </div>
              </>
            )}
            <div>
              <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">
                Motif <span className="text-rose-600">*</span>
              </label>
              <select
                value={reasonSelect}
                onChange={(e) => {
                  const next = e.target.value;
                  setReasonSelect(next);
                  if (nonDiscretionaryTreatmentFromReason(next)) {
                    setStaffPreferredTreatment("");
                    setStaffPreferredMakeupSlots([emptyMakeupSlotDraft()]);
                  }
                  if (next !== "Congé exceptionnel") setCongeExceptionnelCode("");
                  if (next !== "__other__") setReasonOther("");
                }}
                className="w-full rounded-xl border border-slate-200 px-3 py-2 bg-white"
              >
                <option value="">— Choisir un motif —</option>
                <option value="Retard">Retard</option>
                {NON_DISCRETIONARY_ABSENCE_REASONS.map((option) => (
                  <option key={option.value} value={option.value}>
                    {option.label}
                  </option>
                ))}
                <option value="__other__">Autre motif (autorisation d&apos;absence)…</option>
              </select>
              {reasonSelect === "Retard" ? (
                <p className="text-xs text-slate-500 mt-2">
                  Pour un retard, la direction pourra valider sans suite (ni déclaration rectorat /
                  instance, ni rattrapage), ou exiger un traitement classique selon la durée.
                </p>
              ) : null}
              {reasonSelect === "__other__" ? (
                <input
                  value={reasonOther}
                  onChange={(e) => setReasonOther(e.target.value)}
                  type="text"
                  placeholder="Ex: Rendez-vous médical, formation…"
                  className="w-full rounded-xl border border-slate-200 px-3 py-2 mt-2"
                />
              ) : null}
              {isCongeExceptionnelDeclaration ? (
                <div className="mt-2 space-y-2">
                  <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block">
                    Type d&apos;événement <span className="text-rose-600">*</span>
                  </label>
                  <select
                    value={congeExceptionnelCode}
                    onChange={(e) => {
                      const code = e.target.value;
                      setCongeExceptionnelCode(code);
                      const sub = getCongeExceptionnelSubmotif(code);
                      if (
                        sub?.joursOuvrables &&
                        periodType === "multi_day" &&
                        startDate &&
                        !endDate
                      ) {
                        const suggested = addOuvrableDays(startDate, sub.joursOuvrables);
                        if (suggested) setEndDate(suggested);
                      }
                    }}
                    className="w-full rounded-xl border border-slate-200 px-3 py-2 bg-white"
                  >
                    <option value="">— Choisir —</option>
                    {CONGE_EXCEPTIONNEL_SUBMOTIFS.map((sub) => (
                      <option key={sub.code} value={sub.code}>
                        {sub.label}
                        {sub.joursOuvrables != null ? ` (${sub.joursOuvrables} j. ouvrables)` : ""}
                      </option>
                    ))}
                  </select>
                  {selectedCongeSub ? (
                    <p className="text-xs text-slate-500">{congeExceptionnelJoursAide(selectedCongeSub.code)}</p>
                  ) : (
                    <p className="text-xs text-slate-500">
                      Durées indicatives (CCN EPNL art. 5.6.1 — plancher Code du travail si plus
                      favorable). Les dates restent libres.
                    </p>
                  )}
                </div>
              ) : null}
              {isMedicalDeclaration ? (
                <p className="text-xs text-slate-500 mt-2">
                  Arrêt de travail, enfant malade ou congé exceptionnel : les heures seront traitées
                  administrativement (déclaration
                  {effectiveScope === "ogec" ? " / comptabilité" : " secrétariat"}
                  ), sans possibilité de rattrapage. La direction valide uniquement (pas de
                  refus).
                </p>
              ) : null}
            </div>
            <div>
              <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">Détails (optionnel)</label>
              <textarea
                value={details}
                onChange={(e) => setDetails(e.target.value)}
                rows={4}
                className="w-full rounded-xl border border-slate-200 px-3 py-2"
              />
            </div>
            {!(forOther && !colleague) && !isMedicalDeclaration && (
              <div className="rounded-xl border border-indigo-100 bg-indigo-50 px-4 py-3 space-y-3">
                <p className="text-xs font-black uppercase tracking-wider text-indigo-700">Votre préférence (optionnel)</p>
                <p className="text-xs text-slate-600">
                  Ce n&apos;est qu&apos;une indication : la décision finale appartient à la direction.
                </p>
                <div>
                  <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-1">
                    Préférez-vous plutôt…
                  </label>
                  <select
                    value={staffPreferredTreatment}
                    onChange={(e) => {
                      const next = e.target.value;
                      setStaffPreferredTreatment(next);
                      if (next !== "RATTRAPAGE" && next !== "RATTRAPAGE_INTERNE") {
                        setStaffPreferredMakeupSlots([emptyMakeupSlotDraft()]);
                      }
                    }}
                    className="w-full rounded-xl border border-slate-200 px-3 py-2 bg-white text-sm"
                  >
                    <option value="">— Aucune préférence —</option>
                    {effectiveScope === "ogec" ? (
                      <>
                        <option value="RATTRAPAGE">Un rattrapage des heures</option>
                        <option value="DEDUCTION_SALAIRE">Une déduction / perte de rémunération</option>
                      </>
                    ) : (
                      <>
                        <option value="RATTRAPAGE_INTERNE">Un rattrapage des heures</option>
                        <option value="DECLARATION_INSTANCE">
                          Sans rattrapage (déclaration au rectorat / instance)
                        </option>
                      </>
                    )}
                  </select>
                </div>
                {(staffPreferredTreatment === "RATTRAPAGE" || staffPreferredTreatment === "RATTRAPAGE_INTERNE") && (
                  <div>
                    <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-1">
                      Quand comptez-vous rattraper vos heures ?
                    </label>
                    <p className="text-xs text-slate-500 mb-2">
                      Indiquez un ou plusieurs créneaux (jour + horaires). Vous pourrez aussi les préciser plus tard si la direction valide un rattrapage.
                    </p>
                    <AbsenceMakeupSlotsEditor
                      idPrefix="declare-makeup"
                      slots={staffPreferredMakeupSlots}
                      onChange={setStaffPreferredMakeupSlots}
                    />
                  </div>
                )}
              </div>
            )}
            <div>
              <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-2">
                Pièce justificative (optionnel)
              </label>
              <input type="file" onChange={(e) => setJustificationFile(e.target.files?.[0] || null)} className="w-full rounded-xl border border-slate-200 px-3 py-2 bg-white"/>
              {justificationFile && (
                <p className="text-xs text-slate-500 mt-1">
                  Fichier sélectionné: <span className="font-semibold">{justificationFile.name}</span>
                </p>
              )}
            </div>
            {error && <div className="text-sm text-rose-700 bg-rose-50 border border-rose-100 rounded-xl px-3 py-2">{error}</div>}
            <button
              type="button"
              onClick={submitAbsence}
              disabled={saving || (forOther && !colleague)}
              className="w-full bg-indigo-600 hover:bg-indigo-700 text-white font-bold py-3 rounded-xl disabled:opacity-60"
            >
              {saving
                ? "Envoi..."
                : forOther
                  ? "Envoyer la demande pour cette personne"
                  : "Envoyer la demande d'autorisation"}
            </button>
          </div>
        </div>
        <div className="xl:col-span-2 space-y-4">
          <div className="bg-white border border-slate-200 rounded-3xl p-4">
            <h3 className="font-black text-slate-900">Mes demandes d&apos;autorisation</h3>
            <p className="text-xs text-slate-500">Vos demandes d&apos;autorisation d&apos;absence et leur statut.</p>
          </div>
          {loading ? (
            <div className="bg-white border border-slate-200 rounded-3xl p-8 text-slate-500">Chargement…</div>
          ) : selfItems.length === 0 ? (
            <div className="bg-white border border-dashed border-slate-300 rounded-3xl p-8 text-slate-500">Aucune demande enregistrée.</div>
          ) : (
            selfItems.filter((item) => item.workflowStatus !== "CLOTUREE").map((item) => (
              <div key={item.id} className="bg-white border border-slate-200 rounded-2xl p-4">
                <div className="flex flex-wrap gap-2 items-center justify-between mb-2">
                  <p className="font-bold text-slate-800">
                    {item.data.scope === "ogec"
                      ? item.data.ogecValidator?.label
                        ? `Personnel OGEC → ${item.data.ogecValidator.label}`
                        : "Personnel OGEC"
                      : `Professeur (${item.data.etablissement})`}
                  </p>
                  <span className={`text-xs font-black px-3 py-1 rounded-xl border ${decisionStyle(itemDecision(item))}`}>
                    {itemDecision(item) === "VALIDEE"
                      ? item.workflowStatus === "CLOTUREE"
                        ? "VALIDÉE · TRAITÉE"
                        : "VALIDÉE · EN TRAITEMENT"
                      : itemDecision(item) === "REFUSEE"
                        ? "REFUSÉE"
                        : "EN ATTENTE"}
                  </span>
                </div>
                <p className="text-xs text-slate-500">{formatAbsencePeriod(item.data)}</p>
                <p className="text-sm text-slate-700 mt-1">
                  <span className="font-bold">Motif :</span> {item.data.reason}
                </p>
                {(item.staffPreferredTreatment || item.staffPreferredMakeupSlots) && (
                  <div className="mt-2 rounded-xl border border-indigo-100 bg-indigo-50 px-3 py-2 text-sm">
                    <p className="text-[11px] font-black uppercase tracking-wider text-indigo-600 mb-1">
                      Votre préférence (indication)
                    </p>
                    {item.staffPreferredTreatment && (
                      <p className="text-slate-700">
                        {formatStaffPreferredTreatment(item.staffPreferredTreatment)}
                      </p>
                    )}
                    {item.staffPreferredMakeupSlots && (
                      <p className="text-slate-700 mt-1">
                        <span className="font-bold">Moment envisagé : </span>
                        {item.staffPreferredMakeupSlots}
                      </p>
                    )}
                  </div>
                )}
                {item.directionConfirmedMakeupSlots && (
                  <p className="text-sm text-emerald-700 mt-2 font-semibold">
                    Rattrapage confirmé : {item.directionConfirmedMakeupSlots}
                  </p>
                )}
                {item.hoursTreatment && itemDecision(item) === "VALIDEE" ? (
                  <p className="text-sm text-indigo-700 mt-1 font-semibold">
                    Décision direction : {formatAbsenceHoursTreatment(item.hoursTreatment)}
                  </p>
                ) : null}
                {itemDecision(item) === "VALIDEE" ? (
                  <AbsenceSuiviBlock
                    item={asRecord(item)}
                    notifications={processorNotifications}
                    establishments={establishments}
                  />
                ) : null}
                {needsMakeupSlotsFromStaff(item) &&
                (item.createdBy.userId === user?.id ||
                  (user?.primaryEmailAddress?.emailAddress &&
                    item.createdBy.email?.toLowerCase() ===
                      user.primaryEmailAddress.emailAddress.toLowerCase())) ? (
                  <div className="mt-3 rounded-xl border border-amber-200 bg-amber-50 px-3 py-3 space-y-2">
                    <p className="text-sm font-bold text-amber-900">
                      {item.makeupSlotsRelanceAt
                        ? "On vous a demandé d’indiquer quand vous comptez rattraper vos heures."
                        : "Indiquez quand vous comptez rattraper vos heures."}
                    </p>
                    <p className="text-xs text-amber-800">
                      Saisissez un ou plusieurs créneaux (jour + plage horaire). La direction en sera informée.
                    </p>
                    <AbsenceMakeupSlotsEditor
                      idPrefix={`reply-makeup-${item.id}`}
                      slots={replyMakeupSlots[item.id] ?? [emptyMakeupSlotDraft()]}
                      onChange={(slots) =>
                        setReplyMakeupSlots((prev) => ({ ...prev, [item.id]: slots }))
                      }
                    />
                    <button
                      type="button"
                      onClick={() => void submitMakeupSlots(item)}
                      disabled={savingMakeupSlotsId === item.id}
                      className="px-4 py-2 rounded-xl bg-amber-600 hover:bg-amber-700 text-white font-bold text-sm disabled:opacity-60"
                    >
                      {savingMakeupSlotsId === item.id ? "Enregistrement…" : "Enregistrer mes créneaux"}
                    </button>
                  </div>
                ) : null}
                {canUseAbsenceThread(item) ? (
                  <AbsenceInternalThreadPanel
                    messages={item.messages || []}
                    draft={threadDrafts[item.id] || ""}
                    onDraftChange={(value) =>
                      setThreadDrafts((prev) => ({ ...prev, [item.id]: value }))
                    }
                    onSend={() => void postThreadMessage(item)}
                    sending={sendingThreadId === item.id}
                    disabled={itemDecision(item) === "REFUSEE"}
                  />
                ) : null}
                {item.justification?.fileUrl && canViewJustificatif(item) ? (
                  <p className="text-sm text-slate-700 mt-2">
                    <span className="font-bold">Justificatif :</span>{" "}
                    <button
                      type="button"
                      onClick={() => openAbsenceDocument(item.id)}
                      className="text-indigo-700 underline font-semibold"
                    >
                      {item.justification.fileName || "Voir le fichier"}
                    </button>
                  </p>
                ) : null}
                {canDepositJustificatif(item) ? (
                  <div className="mt-3">
                    <p className="text-sm text-amber-700 mb-2 font-semibold">
                      {item.justificatifRelanceAt
                        ? "Une pièce justificative vous est demandée (sans nouvelle validation direction)."
                        : isWaitingAdminTreatment(item)
                          ? "Vous pouvez déposer une pièce (arrêt de travail, justificatif…) pour le traitement administratif."
                          : "Vous pouvez déposer un justificatif."}
                    </p>
                    <label className="inline-flex items-center gap-2 px-4 py-2 rounded-xl border border-slate-200 text-sm font-bold cursor-pointer hover:bg-slate-50">
                      {uploadingJustificationId === item.id ? "Upload…" : "Déposer justificatif"}
                      <input
                        type="file"
                        className="hidden"
                        onChange={(e) => {
                          const f = e.target.files?.[0];
                          if (!f) return;
                          uploadJustification(item.id, f);
                          e.currentTarget.value = "";
                        }}
                      />
                    </label>
                  </div>
                ) : null}
              </div>
            ))
          )}
          {treatedItems.length > 0 && (
            <div className="mt-6 space-y-3">
              <h3 className="font-black text-slate-900">Historique traité</h3>
              {treatedItems.map((item) => (
                <div key={`t-${item.id}`} className="bg-white border border-slate-200 rounded-2xl p-4 opacity-90">
                  <p className="text-xs text-slate-500">{formatAbsencePeriod(item.data)}</p>
                  {transmissionLabel(item) && <p className="text-sm text-emerald-700 font-semibold mt-1">{transmissionLabel(item)}</p>}
                </div>
              ))}
            </div>
          )}
        </div>
      </div>
      ) : null}

      {activeTab === "a-traiter" && canTreat ? (
        <div data-tour="absences-treat" className="space-y-4">
          <div className="bg-white border border-slate-200 rounded-3xl p-4">
            <h3 className="font-black text-slate-900">En attente de décision</h3>
            <p className="text-xs text-slate-500">
              Demandes d&apos;autorisation d&apos;absence à valider, refuser ou relancer pour justificatif.
            </p>
          </div>
          {loading ? (
            <div className="bg-white border border-slate-200 rounded-3xl p-8 text-slate-500">Chargement des absences...</div>
          ) : pendingItems.length === 0 ? (
            <div className="bg-white border border-dashed border-slate-300 rounded-3xl p-8 text-slate-500">Aucune absence en attente.</div>
          ) : (
            pendingItems.map((item) => (
              <div key={item.id} className="bg-white border border-slate-200 rounded-3xl p-5">
                <div className="flex flex-wrap gap-3 items-center justify-between mb-3">
                  <div>
                    <p className="font-black text-slate-900">
                      {item.createdBy.name} —{" "}
                      {resolveAbsenceScope(asRecord(item)) === "ogec"
                        ? "Personnel OGEC"
                        : `Professeur (${item.data.etablissement || "—"})`}
                    </p>
                    {isEducationSurveillanceStaff(item.createdBy.roles) ? (
                      <p className="text-xs font-semibold text-violet-700 mt-0.5">
                        Profil Surveillant
                      </p>
                    ) : null}
                    <p className="text-xs text-slate-500">
                      {formatAbsencePeriod(item.data)} • {item.createdBy.email || "email non renseigné"}
                    </p>
                  </div>
                  <div className="flex gap-2">
                    <span className={`text-xs font-black px-3 py-1.5 rounded-xl border ${statusStyle(item.workflowStatus)}`}>
                      {item.workflowStatus === "OUVERTE"
                        ? "OUVERTE"
                        : item.workflowStatus === "JUSTIFICATIF_DEPOSE"
                          ? "JUSTIFICATIF DÉPOSÉ"
                          : item.workflowStatus === "A_TRAITER"
                            ? "À TRAITER RH"
                            : "CLOTURÉE"}
                    </span>
                    <span className={`text-xs font-black px-3 py-1.5 rounded-xl border ${decisionStyle(itemDecision(item))}`}>
                      {itemDecision(item) === "VALIDEE" ? "VALIDÉE" : itemDecision(item) === "REFUSEE" ? "REFUSÉE" : "DÉCISION EN ATTENTE"}
                    </span>
                  </div>
                </div>
                <p className="text-sm text-slate-700 mb-1">
                  <span className="font-bold">Motif:</span> {item.data.reason}
                </p>
                {item.data.details && (
                  <p className="text-sm text-slate-600 mb-3">
                    <span className="font-bold">Détails:</span> {item.data.details}
                  </p>
                )}
                {item.managerNote && (
                  <p className="text-sm text-indigo-700 mb-3">
                    <span className="font-bold">Note direction/compta:</span> {item.managerNote}
                  </p>
                )}
                {item.justification?.fileUrl && canViewJustificatif(item) ? (
                  <div className="mb-3 rounded-xl border border-indigo-100 bg-indigo-50/60 px-3 py-2.5">
                    <p className="text-[11px] font-black uppercase tracking-wide text-indigo-700">
                      Pièce justificative
                    </p>
                    <p className="mt-1 text-sm text-slate-800 flex flex-wrap items-center gap-2">
                      <button
                        type="button"
                        onClick={() => openAbsenceDocument(item.id)}
                        className="text-indigo-700 underline font-semibold"
                      >
                        {item.justification.fileName || "Voir le fichier"}
                      </button>
                      {canDeleteJustificatif(item) && (
                        <button
                          type="button"
                          onClick={() => deleteJustificatif(item.id)}
                          className="text-xs font-bold text-rose-700 underline"
                        >
                          Supprimer
                        </button>
                      )}
                    </p>
                  </div>
                ) : item.workflowStatus === "JUSTIFICATIF_DEPOSE" && !canViewJustificatif(item) ? (
                  <p className="text-sm text-slate-500 mb-3 italic">
                    Un justificatif a été déposé (non consultable avec vos droits).
                  </p>
                ) : null}
                {item.justificatifRelanceAt && isPendingAbsence(item) && (
                  <p className="text-sm text-amber-700 mb-3 font-semibold">
                    {item.justification?.fileUrl ? "Complément demandé" : "Justificatif en attente"} (relance envoyée le{" "}
                    {new Date(item.justificatifRelanceAt).toLocaleDateString("fr-FR", {
                      day: "2-digit",
                      month: "2-digit",
                      year: "numeric",
                      hour: "2-digit",
                      minute: "2-digit",
                    })}
                    )
                  </p>
                )}
                {item.createdBy.userId === user?.id && item.justificatifRelanceAt && isPendingAbsence(item) && (
                  <div className="mb-3">
                    <label className="inline-flex items-center gap-2 px-4 py-2 rounded-xl border border-slate-200 text-sm font-bold cursor-pointer hover:bg-slate-50">
                      {uploadingJustificationId === item.id
                        ? "Upload..."
                        : item.justification?.fileUrl
                          ? "Déposer un nouveau justificatif"
                          : "Déposer justificatif"}
                      <input
                        type="file"
                        className="hidden"
                        onChange={(e) => {
                          const f = e.target.files?.[0];
                          if (!f) return;
                          uploadJustification(item.id, f);
                          e.currentTarget.value = "";
                        }}
                      />
                    </label>
                  </div>
                )}
                {canManageItem(item) && isPendingAbsence(item) && (
                  <div className="mt-3 pt-3 border-t border-slate-100">
                    <div className="mb-3">
                      <AbsenceMotifEditor
                        key={`${item.id}-${item.updatedAt || ""}`}
                        item={item}
                        scope={resolveAbsenceScope(asRecord(item))}
                        onSaved={async () => {
                          await fetchItems();
                          setCalendarRefresh((n) => n + 1);
                        }}
                      />
                    </div>
                    <p className="text-xs text-slate-500 mb-2">
                      Mauvais type déclaré ?{" "}
                      <button
                        type="button"
                        className="font-bold text-indigo-700 underline"
                        onClick={() =>
                          correctScope(item, resolveAbsenceScope(asRecord(item)) === "ogec" ? "professeur" : "ogec")
                        }
                      >
                        Reclasser en {resolveAbsenceScope(asRecord(item)) === "ogec" ? "Professeur" : "Personnel OGEC"}
                      </button>
                    </p>
                    {!isNonDiscretionaryAbsence(asRecord(item)) ? (
                      <div className="mb-3 rounded-xl border border-slate-200 bg-slate-50 px-3 py-2.5">
                        <p className="text-[11px] font-black uppercase tracking-wide text-slate-600">
                          Reclasser en motif sans rattrapage ?
                        </p>
                        <p className="mt-1 text-xs text-slate-600">
                          Arrêt de travail, enfant malade ou congé exceptionnel : la demande quitte
                          cette liste et part au traitement (secrétariat / compta), sans choix
                          rattrapage / déduction.
                        </p>
                        <div className="mt-2 flex flex-wrap gap-2">
                          <button
                            type="button"
                            onClick={() => reclasserNonDiscretionnaire(item, "MALADIE")}
                            className="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-900 text-white font-bold text-xs"
                          >
                            Déclarer en arrêt de travail
                          </button>
                          <button
                            type="button"
                            onClick={() => reclasserNonDiscretionnaire(item, "ENFANT_MALADE")}
                            className="px-3 py-1.5 rounded-lg border border-slate-300 bg-white hover:bg-slate-100 text-slate-800 font-bold text-xs"
                          >
                            Déclarer en enfant malade
                          </button>
                        </div>
                        <div className="mt-2 flex flex-wrap items-end gap-2">
                          <div className="min-w-[14rem] flex-1">
                            <label className="text-[10px] font-black uppercase tracking-wider text-slate-500 block mb-1">
                              Congé exceptionnel
                            </label>
                            <select
                              value={reclassCongeCode[item.id] || ""}
                              onChange={(e) =>
                                setReclassCongeCode((p) => ({ ...p, [item.id]: e.target.value }))
                              }
                              className="w-full rounded-lg border border-slate-200 px-2 py-1.5 text-xs bg-white"
                            >
                              <option value="">— Type d&apos;événement —</option>
                              {CONGE_EXCEPTIONNEL_SUBMOTIFS.map((sub) => (
                                <option key={sub.code} value={sub.code}>
                                  {sub.label}
                                  {sub.joursOuvrables != null
                                    ? ` (${sub.joursOuvrables} j.)`
                                    : ""}
                                </option>
                              ))}
                            </select>
                          </div>
                          <button
                            type="button"
                            onClick={() => reclasserNonDiscretionnaire(item, "CONGE_EXCEPTIONNEL")}
                            className="px-3 py-1.5 rounded-lg border border-slate-300 bg-white hover:bg-slate-100 text-slate-800 font-bold text-xs"
                          >
                            Déclarer en congé exceptionnel
                          </button>
                        </div>
                      </div>
                    ) : null}
                    {isNonDiscretionaryAbsence(asRecord(item)) ? (
                      <div className="mb-3 rounded-xl border border-amber-200 bg-amber-50 px-3 py-2 text-sm text-amber-950">
                        <p className="font-bold">
                          {(() => {
                            const kind = forcedHoursTreatmentForNonDiscretionaryAbsence(asRecord(item));
                            if (kind === "ENFANT_MALADE") return "Enfant malade";
                            if (kind === "CONGE_EXCEPTIONNEL") return "Congé exceptionnel";
                            return "Arrêt de travail";
                          })()}{" "}
                          — validation obligatoire
                        </p>
                        <p className="text-xs mt-1 text-amber-900/80">
                          Pas de refus possible. Les heures sont obligatoirement traitées (déclarées
                          / transmises
                          {item.data.scope === "ogec" ? " à la comptabilité" : " au secrétariat"}
                          ) — aucun rattrapage.
                        </p>
                      </div>
                    ) : (
                      <p className="text-xs text-slate-500 mb-2">
                        Valider ou refuser même sans pièce jointe. « Relancer » invite le demandeur à déposer un justificatif — ou un complément si le premier ne suffit pas.
                      </p>
                    )}
                    {!isNonDiscretionaryAbsence(asRecord(item)) &&
                      (item.staffPreferredTreatment || item.staffPreferredMakeupSlots) && (
                      <div className="mb-3 rounded-xl border border-indigo-100 bg-indigo-50 px-3 py-2 text-sm">
                        <p className="text-[11px] font-black uppercase tracking-wider text-indigo-600 mb-1">
                          Préférence du déclarant (indication, pas une décision)
                        </p>
                        {item.staffPreferredTreatment && (
                          <p className="text-slate-700">
                            <span className="font-bold">Souhait : </span>
                            {formatStaffPreferredTreatment(item.staffPreferredTreatment)}
                          </p>
                        )}
                        {item.staffPreferredMakeupSlots ? (
                          <p className="text-slate-700 mt-1">
                            <span className="font-bold">Moment envisagé pour rattraper : </span>
                            {item.staffPreferredMakeupSlots}
                          </p>
                        ) : item.staffPreferredTreatment === "RATTRAPAGE" ||
                          item.staffPreferredTreatment === "RATTRAPAGE_INTERNE" ? (
                          <p className="text-slate-500 mt-1 text-xs">Aucun créneau proposé pour l&apos;instant.</p>
                        ) : null}
                      </div>
                    )}
                    {isNonDiscretionaryAbsence(asRecord(item)) ? (
                      <div className="mb-2">
                        <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-1">
                          {hoursTreatmentFieldLabel(item.data.scope)} <span className="text-rose-600">*</span>
                        </label>
                        <div className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-sm text-slate-800 font-semibold">
                          {formatAbsenceHoursTreatment(
                            forcedHoursTreatmentForNonDiscretionaryAbsence(asRecord(item)),
                          )}
                        </div>
                        <p className="text-xs text-slate-400 mt-1">
                          Traitement des heures imposé par le motif : déclaration administrative,
                          sans rattrapage. La direction confirme uniquement.
                        </p>
                      </div>
                    ) : (
                      <>
                        <div className="mb-2">
                          <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-1">
                            {hoursTreatmentFieldLabel(item.data.scope)} <span className="text-rose-600">*</span>
                          </label>
                          <select
                            required
                            value={resolvedHoursTreatment(item, managerHoursTreatment)}
                            onChange={(e) =>
                              setManagerHoursTreatment((p) => ({ ...p, [item.id]: e.target.value }))
                            }
                            className="w-full rounded-xl border border-slate-200 px-3 py-2 text-sm bg-white"
                          >
                            <option value="">— Choisir —</option>
                            {getHoursTreatmentOptions(item.data.scope, item.data.etablissement, {
                              isRetard: isRhRetardAbsence(asRecord(item)),
                            }).map((option) => (
                              <option key={option.value} value={option.value}>
                                {option.label}
                              </option>
                            ))}
                          </select>
                          <p className="text-xs text-slate-400 mt-1">
                            {isRhRetardAbsence(asRecord(item))
                              ? "Retard : vous pouvez prendre acte sans suite, demander un rattrapage, ou une déclaration administrative."
                              : item.data.scope === "ogec"
                                ? "Décision direction — heures rattrapées ou déduites du salaire."
                                : "Décision direction — rattrapage en interne ou déclaration ONISE / rectorat."}
                          </p>
                        </div>
                        {(resolvedHoursTreatment(item, managerHoursTreatment) === "RATTRAPAGE_INTERNE" ||
                          resolvedHoursTreatment(item, managerHoursTreatment) === "RATTRAPAGE") && (
                          <div className="mb-2">
                            <label className="text-[11px] font-black uppercase tracking-wider text-slate-500 block mb-1">
                              À quel moment souhaitez-vous qu&apos;ils rattrapent leurs heures ?
                            </label>
                            <textarea
                              rows={2}
                              placeholder="Ex : Jeudi 19 mars de 10h à 12h — à communiquer au professeur"
                              value={directionConfirmedSlots[item.id] ?? item.directionConfirmedMakeupSlots ?? ""}
                              onChange={(e) => setDirectionConfirmedSlots((p) => ({ ...p, [item.id]: e.target.value }))}
                              className="w-full rounded-xl border border-slate-200 px-3 py-2 text-sm"
                            />
                            <p className="text-xs text-slate-400 mt-1">
                              Ces créneaux seront transmis au demandeur dans l&apos;e-mail de confirmation.
                            </p>
                          </div>
                        )}
                      </>
                    )}
                    <textarea
                      rows={2}
                      placeholder="Note interne (optionnel)"
                      value={managerNotes[item.id] ?? item.managerNote ?? ""}
                      onChange={(e) => setManagerNotes((p) => ({ ...p, [item.id]: e.target.value }))}
                      className="w-full rounded-xl border border-slate-200 px-3 py-2 text-sm"
                    />
                    <div className="flex flex-wrap gap-2 mt-2">
                      <button
                        type="button"
                        onClick={() => updateWorkflow(item.id, "VALIDER", item)}
                        className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-700 text-white font-bold text-sm"
                      >
                        Valider
                      </button>
                      {!isNonDiscretionaryAbsence(asRecord(item)) ? (
                        <button
                          type="button"
                          onClick={() => updateWorkflow(item.id, "REFUSER", item)}
                          className="px-4 py-2 rounded-xl bg-rose-600 hover:bg-rose-700 text-white font-bold text-sm"
                        >
                          Refuser
                        </button>
                      ) : null}
                      <button
                        type="button"
                        onClick={() => updateWorkflow(item.id, "RELANCER_JUSTIFICATIF", item)}
                        className="px-4 py-2 rounded-xl bg-amber-500 hover:bg-amber-600 text-white font-bold text-sm"
                      >
                        {item.justification?.fileUrl ? "Demander un complément" : "Relancer pour justificatif"}
                      </button>
                      {!isNonDiscretionaryAbsence(asRecord(item)) &&
                      !item.directionConfirmedMakeupSlots &&
                      isRattrapageTreatment(
                        resolvedHoursTreatment(item, managerHoursTreatment) ||
                          item.staffPreferredTreatment,
                      ) ? (
                        <button
                          type="button"
                          onClick={() => updateWorkflow(item.id, "RELANCER_CRENEAUX_RATTRAPAGE", item)}
                          className="px-4 py-2 rounded-xl bg-violet-600 hover:bg-violet-700 text-white font-bold text-sm"
                        >
                          {item.staffPreferredMakeupSlots
                            ? "Demander une précision sur les créneaux"
                            : "Relancer pour créneaux de rattrapage"}
                        </button>
                      ) : null}
                    </div>
                  </div>
                )}
                {canUseAbsenceThread(item) ? (
                  <AbsenceInternalThreadPanel
                    messages={item.messages || []}
                    draft={threadDrafts[item.id] || ""}
                    onDraftChange={(value) =>
                      setThreadDrafts((prev) => ({ ...prev, [item.id]: value }))
                    }
                    onSend={() => void postThreadMessage(item)}
                    sending={sendingThreadId === item.id}
                    disabled={itemDecision(item) === "REFUSEE"}
                  />
                ) : null}
              </div>
            ))
          )}
        </div>
      ) : null}

      {activeTab === "en-attente" && canOnBehalf ? (
        <div className="space-y-4">
          <div className="bg-white border border-slate-200 rounded-3xl p-4">
            <h3 className="font-black text-slate-900">En attente de validation direction</h3>
            <p className="text-xs text-slate-500">
              Demandes pas encore validées. Si la personne s&apos;est trompée de motif ou de
              traitement (ex. congé exceptionnel au lieu d&apos;un rattrapage), corrigez-le ici
              avant la décision de la direction.
            </p>
          </div>
          {loading ? (
            <div className="bg-white border border-slate-200 rounded-3xl p-8 text-slate-500">Chargement…</div>
          ) : awaitingDirectionItems.length === 0 ? (
            <div className="bg-white border border-dashed border-slate-300 rounded-3xl p-8 text-slate-500">
              Aucune demande en attente.
            </div>
          ) : (
            awaitingDirectionItems.map((item) => (
              <div key={item.id} className="bg-white border border-slate-200 rounded-3xl p-5">
                <p className="font-black text-slate-900">
                  {item.createdBy.name} —{" "}
                  {resolveAbsenceScope(asRecord(item)) === "ogec"
                    ? "Personnel OGEC"
                    : `Professeur (${item.data.etablissement || "—"})`}
                </p>
                <p className="text-xs text-slate-500">{formatAbsencePeriod(item.data)}</p>
                <p className="text-sm text-slate-700 mt-2">
                  <span className="font-bold">Motif :</span> {item.data.reason}
                </p>
                {item.staffPreferredTreatment ? (
                  <p className="text-sm text-slate-700 mt-1">
                    <span className="font-bold">Traitement souhaité :</span>{" "}
                    {formatStaffPreferredTreatment(item.staffPreferredTreatment)}
                  </p>
                ) : null}
                {item.staffPreferredMakeupSlots ? (
                  <p className="text-sm text-slate-700 mt-1">
                    <span className="font-bold">Rattrapage prévu :</span>{" "}
                    {item.staffPreferredMakeupSlots}
                  </p>
                ) : null}
                {item.data.details ? (
                  <p className="text-sm text-slate-600 mt-1">
                    <span className="font-bold">Détails :</span> {item.data.details}
                  </p>
                ) : null}
                <div className="mt-3 pt-3 border-t border-slate-100">
                  <AbsenceMotifEditor
                    key={`${item.id}-${item.updatedAt || ""}`}
                    item={item}
                    scope={resolveAbsenceScope(asRecord(item))}
                    onSaved={async () => {
                      await fetchItems();
                      setCalendarRefresh((n) => n + 1);
                    }}
                  />
                </div>
              </div>
            ))
          )}
        </div>
      ) : null}

      {activeTab === "traitement" && showTraitementTab ? (
        <div className="space-y-4">
          <div className="bg-white border border-slate-200 rounded-3xl p-4">
            <h3 className="font-black text-slate-900">Dossiers à traiter</h3>
            <p className="text-xs text-slate-500">
              Professeurs : déclarations rectorat / instance et absences arrêt de travail / enfant malade /
              congé exceptionnel (pas le rattrapage interne). OGEC : dossiers RH validés, y compris arrêt
              de travail / enfant malade / congé exceptionnel. Demandez une pièce si besoin, puis marquez
              traité une fois la déclaration faite.
            </p>
          </div>
          {loading ? (
            <div className="bg-white border border-slate-200 rounded-3xl p-8 text-slate-500">Chargement…</div>
          ) : adminQueue.length === 0 ? (
            <div className="bg-white border border-dashed border-slate-300 rounded-3xl p-8 text-slate-500">
              Aucun dossier en attente de traitement.
            </div>
          ) : (
            adminQueue.map((item) => (
              <div key={`adm-${item.id}`} className="bg-white border border-slate-200 rounded-3xl p-5">
                <p className="font-black text-slate-900">
                  {item.createdBy.name} —{" "}
                  {resolveAbsenceScope(asRecord(item)) === "ogec"
                    ? "Personnel OGEC"
                    : `Professeur (${item.data.etablissement || "—"})`}
                </p>
                <p className="text-xs text-slate-500 mt-1">{formatAbsencePeriod(item.data)}</p>
                <p className="text-sm text-slate-700 mt-2">
                  <span className="font-bold">Motif :</span> {item.data.reason}
                </p>
                {item.hoursTreatment ? (
                  <p className="text-sm text-indigo-700 mt-1 font-semibold">
                    {formatAbsenceHoursTreatment(item.hoursTreatment)}
                  </p>
                ) : null}
                <AbsenceSuiviBlock
                  item={asRecord(item)}
                  notifications={processorNotifications}
                  establishments={establishments}
                  showProcessorsAlways
                />
                {item.staffPreferredTreatment ? (
                  <p className="text-sm text-slate-600 mt-1">
                    <span className="font-bold">Préférence du déclarant : </span>
                    {formatStaffPreferredTreatment(item.staffPreferredTreatment)}
                  </p>
                ) : null}
                {item.staffPreferredMakeupSlots ? (
                  <p className="text-sm text-slate-700 mt-1">
                    <span className="font-bold">Créneaux proposés : </span>
                    {item.staffPreferredMakeupSlots}
                  </p>
                ) : null}
                {item.directionConfirmedMakeupSlots ? (
                  <p className="text-sm text-emerald-700 mt-1 font-semibold">
                    Rattrapage confirmé : {item.directionConfirmedMakeupSlots}
                  </p>
                ) : null}
                {item.justification?.fileUrl && canViewJustificatif(item) ? (
                  <p className="text-sm text-slate-700 mt-2">
                    <span className="font-bold">Pièce :</span>{" "}
                    <button
                      type="button"
                      onClick={() => openAbsenceDocument(item.id)}
                      className="text-indigo-700 underline font-semibold"
                    >
                      {item.justification.fileName || "Voir le fichier"}
                    </button>
                  </p>
                ) : (
                  <p className="text-sm text-amber-700 mt-2">Aucune pièce jointe pour l’instant.</p>
                )}
                {item.justificatifRelanceAt ? (
                  <p className="text-sm text-amber-700 mt-2 font-semibold">Pièce demandée à la personne.</p>
                ) : null}
                {item.makeupSlotsRelanceAt && !item.staffPreferredMakeupSlots && !item.directionConfirmedMakeupSlots ? (
                  <p className="text-sm text-violet-700 mt-2 font-semibold">
                    Créneaux de rattrapage demandés (relance envoyée).
                  </p>
                ) : null}
                <label className="mt-3 inline-flex items-center gap-2 px-4 py-2 rounded-xl border border-slate-200 text-sm font-bold cursor-pointer hover:bg-slate-50">
                  {uploadingJustificationId === item.id
                    ? "Upload…"
                    : item.justification?.fileUrl
                      ? "Joindre un autre document"
                      : "Joindre une pièce"}
                  <input
                    type="file"
                    className="hidden"
                    onChange={(e) => {
                      const f = e.target.files?.[0];
                      if (!f) return;
                      uploadJustification(item.id, f);
                      e.currentTarget.value = "";
                    }}
                  />
                </label>
                <textarea
                  placeholder="Note interne (optionnel)"
                  value={managerNotes[item.id] ?? item.adminNote ?? ""}
                  onChange={(e) => setManagerNotes((p) => ({ ...p, [item.id]: e.target.value }))}
                  className="mt-3 w-full rounded-xl border border-slate-200 px-3 py-2 text-sm"
                />
                <div className="mt-3 flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => updateWorkflow(item.id, "RELANCER_JUSTIFICATIF", item)}
                    className="px-4 py-2 rounded-xl bg-amber-500 hover:bg-amber-600 text-white font-bold text-sm"
                  >
                    {item.justification?.fileUrl ? "Demander un complément" : "Demander une pièce jointe"}
                  </button>
                  {isRattrapageTreatment(item.hoursTreatment) && !item.directionConfirmedMakeupSlots ? (
                    <button
                      type="button"
                      onClick={() => updateWorkflow(item.id, "RELANCER_CRENEAUX_RATTRAPAGE", item)}
                      className="px-4 py-2 rounded-xl bg-violet-600 hover:bg-violet-700 text-white font-bold text-sm"
                    >
                      {item.staffPreferredMakeupSlots
                        ? "Demander une précision sur les créneaux"
                        : "Relancer pour créneaux de rattrapage"}
                    </button>
                  ) : null}
                  <button
                    type="button"
                    onClick={() => updateWorkflow(item.id, "TRAITER_ADMIN", item)}
                    className="px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-700 text-white font-bold text-sm"
                  >
                    Marquer comme traité
                  </button>
                </div>
                {canUseAbsenceThread(item) ? (
                  <AbsenceInternalThreadPanel
                    messages={item.messages || []}
                    draft={threadDrafts[item.id] || ""}
                    onDraftChange={(value) =>
                      setThreadDrafts((prev) => ({ ...prev, [item.id]: value }))
                    }
                    onSend={() => void postThreadMessage(item)}
                    sending={sendingThreadId === item.id}
                    disabled={itemDecision(item) === "REFUSEE"}
                  />
                ) : null}
              </div>
            ))
          )}
        </div>
      ) : null}

      {activeTab === "suivi" && showSuiviTab ? (
        <AbsencesSuiviTraitees items={decidedItems} loading={loading} />
      ) : null}

      {activeTab === "parametrage" && canConfigureProcessors ? <AbsencesProcessorsPanel /> : null}
    </>
  );

  if (embeddedInRh) {
    return (
      <div className="space-y-4">
        <div className="mb-2">
          <h2 className="text-xl font-black text-slate-900">Absences</h2>
          <p className="text-sm text-slate-500 mt-1">
            Demandes d&apos;autorisation d&apos;absence, suivi et calendrier — intégré au module RH.
          </p>
        </div>
        {body}
      </div>
    );
  }

  return (
    <ModulePageShell maxWidthClass="max-w-[1500px]" tourModuleId="absences">
      <ModulePageHeader
        title="Absences"
        description="Demandes d'autorisation d'absence, suivi et calendrier."
      />
      {body}
    </ModulePageShell>
  );
}