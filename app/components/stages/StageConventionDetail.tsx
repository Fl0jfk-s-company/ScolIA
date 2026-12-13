"use client";

import { useMemo, useState, type ReactNode } from "react";
import type { StageCompanyDetails, StageConvention, StageSchedule } from "@/app/lib/stage-types";
import { describeCompanyDetailsChanges } from "@/app/lib/stage-company-details";
import StageCompanyDetailsForm from "@/app/components/stages/StageCompanyDetailsForm";
import {
  STAGE_CANCEL_CONFIRM_WORD,
  STAGE_CONVENTION_STATUS_LABELS,
  STAGE_OFFER_KIND_LABELS,
  STAGE_REFUSAL_DUPLICATE_REASON,
  STAGE_REFUSAL_REASON_MAX,
  formatCompanyAddress,
  isOfflinePaperConvention,
  isStageConventionCancelled,
  stageCompanyRhDisplayName,
} from "@/app/lib/stage-types";
import StagePreconventionForm from "@/app/components/stages/StagePreconventionForm";
import StageScheduleEditor from "@/app/components/stages/StageScheduleEditor";
import StageSchedulePanel from "@/app/components/stages/StageSchedulePanel";
import StageSignatureProgress from "@/app/components/stages/StageSignatureProgress";
import StageOutOfPeriodAlert from "@/app/components/stages/StageOutOfPeriodAlert";
import StageDiscussionChat from "@/app/components/stages/StageDiscussionChat";
import { buildSignatureSummary } from "@/app/lib/stage-signature-summary";
import { formatPeriodRangeFr } from "@/app/lib/stage-schedule";
import type { StagePeriodAlignment } from "@/app/lib/stage-period-alignment";
import { suggestScheduleForOfficialPeriod } from "@/app/lib/stage-period-alignment";
import type { StagesHubPermissions } from "@/app/components/stages/stages-hub-types";
import type { OneDriveUserProfile } from "@/app/lib/onedrive-user-profiles";

export type StageConventionDetailData = {
  convention: StageConvention;
  signLinks: Array<{ role: string; label: string; link: string; email?: string }>;
  periodAlignment?: StagePeriodAlignment | null;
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
};

type OneDriveUi = {
  oneDriveEnabled: boolean;
  connected: boolean;
  msalReady: boolean;
  checking: boolean;
  accountLabel?: string | null;
  error?: string | null;
  login: () => void | Promise<void>;
};

export default function StageConventionDetail({
  detail,
  permissions,
  busy,
  adminReviewNote,
  adminEditing,
  sessionUser,
  oneDriveProfile,
  od,
  onClose,
  onAdminReviewNote,
  onAdminEditing,
  onConventionChange,
  onAdminReview,
  onAdminRefuse,
  onAdminSave,
  onResendSignatures,
  onResendSignature,
  onMarkSignatureManual,
  onRemoveSignatory,
  onRevokeSignature,
  onAddSignatory,
  onFileToEleveDossier,
  onFileToOneDrive,
  onReviewTutorEmailChange,
  onReviewScheduleChange,
  onProposeAmendment,
  onUpdateCompanyContacts,
  onUpdateCompanySiret,
  onUpdateCompanyDetails,
  onReviewCompanyChange,
  onDeleteStage,
}: {
  detail: StageConventionDetailData;
  permissions: StagesHubPermissions | undefined;
  busy: boolean;
  adminReviewNote: string;
  adminEditing: boolean;
  sessionUser: { id?: string } | null | undefined;
  oneDriveProfile: OneDriveUserProfile | null;
  od: OneDriveUi;
  onClose: () => void;
  onAdminReviewNote: (v: string) => void;
  onAdminEditing: (v: boolean) => void;
  onConventionChange: (next: StageConvention) => void;
  onAdminReview: (approved: boolean) => void;
  /** Refus définitif avec motif (doublon…) : le dossier est clos. */
  onAdminRefuse?: (reason: string) => void;
  onAdminSave: () => void;
  onResendSignatures: () => void;
  onResendSignature: (signatureId: string) => void;
  onMarkSignatureManual: (signatureId: string) => void;
  onRemoveSignatory: (signatureId: string) => void;
  onRevokeSignature: (signatureId: string) => void;
  onAddSignatory: () => void;
  onFileToEleveDossier: () => void;
  onFileToOneDrive: () => void;
  onReviewTutorEmailChange: (approved: boolean) => void;
  onReviewScheduleChange: (approved: boolean) => void;
  onProposeAmendment: (payload: {
    schedule: StageSchedule;
    note: string;
    stagePeriodId?: string;
    stageLabel?: string;
  }) => void;
  onUpdateCompanyContacts?: (contacts: {
    tutorName: string;
    tutorEmail: string;
    tutorPhone?: string;
    rhExtraSigner: boolean;
    rhFirstName?: string;
    rhLastName?: string;
    rhEmail?: string;
  }) => void | Promise<void>;
  /** Ajout / correction du SIRET après coup (admin / direction). Rejette en cas d'erreur. */
  onUpdateCompanySiret?: (siret: string) => Promise<void>;
  /** Correction des informations entreprise (admin / direction). Rejette en cas d'erreur. */
  onUpdateCompanyDetails?: (details: StageCompanyDetails) => Promise<void>;
  onReviewCompanyChange?: (approved: boolean) => void;
  onDeleteStage?: (confirmWord: string) => void;
}) {
  const c = detail.convention;
  const offlinePaper = isOfflinePaperConvention(c);
  const canShowOneDriveFiling = permissions?.canFileToOneDrive && c.status === "signed";
  const canShowEleveDossierFiling = permissions?.canReviewPreconvention && c.status === "signed";
  const alignment = detail.periodAlignment;
  const canProposeAmendment =
    Boolean(permissions?.canReviewPreconvention) &&
    !c.scheduleChangeRequest &&
    (c.status === "admin_review" ||
      c.status === "convention_deposited" ||
      c.status === "signatures_pending" ||
      c.status === "signed");
  const canDeleteStage =
    Boolean(permissions?.canReviewPreconvention) &&
    Boolean(onDeleteStage) &&
    c.status !== "cancelled" &&
    c.status !== "archived";

  const [amendOpen, setAmendOpen] = useState(false);
  const [amendNote, setAmendNote] = useState(
    "La première semaine choisie n'est pas compatible avec le calendrier scolaire : les élèves seront en cours. Merci d'accepter le calage sur la période officielle.",
  );
  const suggestedSchedule = useMemo(() => {
    const ref = alignment?.referencePeriod;
    if (ref) return suggestScheduleForOfficialPeriod(c.schedule, ref);
    return c.schedule;
  }, [alignment?.referencePeriod, c.schedule]);
  const [amendSchedule, setAmendSchedule] = useState<StageSchedule>(suggestedSchedule);
  const [deleteOpen, setDeleteOpen] = useState(false);
  const [deleteConfirm, setDeleteConfirm] = useState("");
  const canEditCompanyContacts =
    Boolean(permissions?.canReviewPreconvention) &&
    Boolean(onUpdateCompanyContacts) &&
    (c.status === "signatures_pending" || c.status === "signed");

  return (
    <div className="mt-3 space-y-4 rounded-xl border border-[#2F6B4A]/25 bg-[#f7faf8] p-4">
      <div className="flex flex-wrap items-start justify-between gap-2">
        <div>
          <p className="text-sm font-bold text-[#1F3D2B]">
            {c.stageLabel ? `${c.stageLabel} · ` : ""}
            {c.company.name}
          </p>
          <p className="text-xs text-stone-600">
            {STAGE_CONVENTION_STATUS_LABELS[c.status]}
            {offlinePaper ? " · hors plateforme" : ""}
          </p>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="rounded-lg border border-stone-300 px-3 py-1.5 text-xs font-semibold text-stone-700 hover:bg-white"
        >
          Fermer
        </button>
      </div>

      <StageOutOfPeriodAlert alignment={alignment} />

      {offlinePaper && (
        <p className="rounded-lg border border-sky-200 bg-sky-50 px-3 py-2 text-xs text-sky-950">
          Convention enregistrée hors plateforme (PDF déjà signé sur papier). Aucun circuit de
          signatures électroniques n&apos;a été lancé.
        </p>
      )}

      <div className="max-w-md">
        <StageSignatureProgress summary={buildSignatureSummary(c)} />
      </div>

      {!adminEditing && (
        <ConventionInfoSummary
          convention={c}
          canEditCompanyContacts={canEditCompanyContacts}
          busy={busy}
          onSaveCompanyContacts={onUpdateCompanyContacts}
          onSaveCompanyDetails={
            permissions?.canReviewPreconvention &&
            !c.companyChangeRequest &&
            !c.scheduleChangeRequest &&
            (c.status === "admin_review" ||
              c.status === "signatures_pending" ||
              c.status === "signed")
              ? onUpdateCompanyDetails
              : undefined
          }
          onSaveSiret={
            permissions?.canReviewPreconvention && !isStageConventionCancelled(c)
              ? onUpdateCompanySiret
              : undefined
          }
        />
      )}

      {permissions?.canReviewPreconvention && (
        <StageDiscussionChat
          conventionId={c.id}
          initialMessages={c.discussion?.messages ?? []}
          authorHint="Secrétariat / établissement"
          title="Discussion avenant / convention"
        />
      )}

      {canProposeAmendment && (
        <div className="rounded-xl border-2 border-indigo-300 bg-indigo-50 px-4 py-3 space-y-3">
          <p className="text-sm font-black text-indigo-950">Demande d&apos;avenant</p>
          <p className="text-xs text-indigo-900 leading-relaxed">
            Proposez de nouvelles dates (période officielle) et un motif court. Un e-mail part aux
            responsables légaux, au tuteur, à la direction et au professeur référent avec leur lien
            — ils peuvent discuter et répondre uniquement via ce lien.
          </p>
          {!amendOpen ? (
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setAmendSchedule(suggestedSchedule);
                setAmendOpen(true);
              }}
              className="rounded-lg bg-indigo-800 px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
            >
              Ouvrir une demande d&apos;avenant
            </button>
          ) : (
            <div className="space-y-3">
              {alignment?.officialPeriods?.length ? (
                <div className="flex flex-wrap gap-2">
                  {alignment.officialPeriods.map((p) => (
                    <button
                      key={p.id}
                      type="button"
                      onClick={() =>
                        setAmendSchedule(suggestScheduleForOfficialPeriod(c.schedule, p))
                      }
                      className="rounded-lg border border-indigo-400 bg-white px-2 py-1 text-[11px] font-semibold text-indigo-900"
                    >
                      Caler sur {p.label}
                    </button>
                  ))}
                </div>
              ) : null}
              <StageScheduleEditor
                value={amendSchedule}
                onChange={setAmendSchedule}
                title="Nouvelles dates / horaires proposés"
              />
              <label className="block text-xs font-semibold text-indigo-950">
                Motif (envoyé aux parties)
                <textarea
                  className="mt-1 w-full rounded-lg border border-indigo-300 px-3 py-2 text-base sm:text-sm min-h-[72px] bg-white"
                  value={amendNote}
                  onChange={(e) => setAmendNote(e.target.value)}
                />
              </label>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  disabled={busy || !amendNote.trim()}
                  onClick={() => {
                    const ref = alignment?.officialPeriods.find(
                      (p) =>
                        p.periodStart === amendSchedule.periodStart &&
                        p.periodEnd === amendSchedule.periodEnd,
                    );
                    onProposeAmendment({
                      schedule: amendSchedule,
                      note: amendNote.trim(),
                      stagePeriodId: ref?.id,
                      stageLabel: ref?.label,
                    });
                    setAmendOpen(false);
                  }}
                  className="rounded-lg bg-indigo-900 px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
                >
                  Envoyer la demande d&apos;avenant
                </button>
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => setAmendOpen(false)}
                  className="rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700"
                >
                  Annuler
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {permissions?.canReviewPreconvention && c.tutorEmailChangeRequest && (
        <div className="rounded-xl border-2 border-amber-400 bg-amber-50 px-4 py-3 space-y-3">
          <p className="text-sm font-black text-amber-950">
            Demande élève — changer l&apos;e-mail du tuteur
          </p>
          <p className="text-xs text-amber-900 leading-relaxed">
            Actuel : <strong>{c.tutorEmailChangeRequest.previousEmail || "—"}</strong>
            <br />
            Demandé : <strong>{c.tutorEmailChangeRequest.requestedEmail}</strong>
            {c.tutorEmailChangeRequest.note ? (
              <>
                <br />
                Motif : {c.tutorEmailChangeRequest.note}
              </>
            ) : null}
          </p>
          <p className="text-[11px] text-amber-800">
            Validez uniquement si l&apos;adresse est correcte. Ensuite le tuteur sera relancé sur la
            nouvelle adresse (aucun changement tant que vous n&apos;avez pas validé).
          </p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => onReviewTutorEmailChange(true)}
              className="rounded-lg bg-[#2F6B4A] px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
            >
              Valider et relancer le tuteur
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => onReviewTutorEmailChange(false)}
              className="rounded-lg border border-rose-300 bg-white px-3 py-1.5 text-xs font-semibold text-rose-800 disabled:opacity-50"
            >
              Refuser
            </button>
          </div>
        </div>
      )}

      {permissions?.canReviewPreconvention && c.companyChangeRequest && onReviewCompanyChange && (
        <div className="rounded-xl border-2 border-orange-400 bg-orange-50 px-4 py-3 space-y-3">
          <p className="text-sm font-black text-orange-950">
            Correction des informations entreprise à valider
          </p>
          <p className="text-xs text-orange-900 leading-relaxed">
            Demandée par <strong>{c.companyChangeRequest.requestedByLabel}</strong> (via lien)
            <br />
            {describeCompanyDetailsChanges(
              c.companyChangeRequest.previous,
              c.companyChangeRequest.requested,
            )}
            {c.companyChangeRequest.note ? (
              <>
                <br />
                Motif : {c.companyChangeRequest.note}
              </>
            ) : null}
          </p>
          <p className="text-[11px] text-orange-800">
            Les signatures sont suspendues. Si vous validez, elles repartent toutes à zéro et chaque
            signataire reçoit un nouveau lien.
          </p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => onReviewCompanyChange(true)}
              className="rounded-lg bg-[#2F6B4A] px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
            >
              Valider et relancer les signatures
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => onReviewCompanyChange(false)}
              className="rounded-lg border border-rose-300 bg-white px-3 py-1.5 text-xs font-semibold text-rose-800 disabled:opacity-50"
            >
              Refuser
            </button>
          </div>
        </div>
      )}

      {permissions?.canReviewPreconvention && c.scheduleChangeRequest && (
        <div className="rounded-xl border-2 border-orange-400 bg-orange-50 px-4 py-3 space-y-3">
          <p className="text-sm font-black text-orange-950">
            Demande d&apos;avenant — période / jours / horaires
          </p>
          <p className="text-xs text-orange-900 leading-relaxed">
            Demandé par :{" "}
            <strong>{c.scheduleChangeRequest.requestedByLabel || "Signataire"}</strong>
            {c.scheduleChangeRequest.source === "staff" ? " (établissement)" : " (via lien)"}
            {c.scheduleChangeRequest.note ? (
              <>
                <br />
                Motif : {c.scheduleChangeRequest.note}
              </>
            ) : null}
          </p>
          <div className="grid gap-3 lg:grid-cols-2">
            <div>
              <p className="mb-1 text-[11px] font-bold uppercase tracking-wide text-orange-800">
                Actuel
              </p>
              <StageSchedulePanel
                periodLabel={
                  formatPeriodRangeFr(
                    c.scheduleChangeRequest.previousSchedule.periodStart,
                    c.scheduleChangeRequest.previousSchedule.periodEnd,
                  ) ||
                  `${c.scheduleChangeRequest.previousSchedule.periodStart} → ${c.scheduleChangeRequest.previousSchedule.periodEnd}`
                }
                days={c.scheduleChangeRequest.previousSchedule.days || []}
                mode={c.scheduleChangeRequest.previousSchedule.mode}
              />
            </div>
            <div>
              <p className="mb-1 text-[11px] font-bold uppercase tracking-wide text-orange-800">
                Demandé
              </p>
              <StageSchedulePanel
                periodLabel={
                  formatPeriodRangeFr(
                    c.scheduleChangeRequest.requestedSchedule.periodStart,
                    c.scheduleChangeRequest.requestedSchedule.periodEnd,
                  ) ||
                  `${c.scheduleChangeRequest.requestedSchedule.periodStart} → ${c.scheduleChangeRequest.requestedSchedule.periodEnd}`
                }
                days={c.scheduleChangeRequest.requestedSchedule.days || []}
                mode={c.scheduleChangeRequest.requestedSchedule.mode}
              />
            </div>
          </div>
          <p className="text-[11px] text-orange-900 leading-relaxed">
            Si vous validez : le PDF est régénéré, <strong>toutes les signatures</strong> (déjà
            déposées ou en attente) sont annulées, et chaque signataire reçoit un nouveau lien.
          </p>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => onReviewScheduleChange(true)}
              className="rounded-lg bg-[#2F6B4A] px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
            >
              Valider et appliquer l&apos;avenant
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => onReviewScheduleChange(false)}
              className="rounded-lg border border-rose-300 bg-white px-3 py-1.5 text-xs font-semibold text-rose-800 disabled:opacity-50"
            >
              Refuser
            </button>
          </div>
        </div>
      )}

      {permissions?.canReviewPreconvention &&
        (c.status === "admin_review" || c.status === "convention_deposited") &&
        alignment?.outside && (
          <p className="rounded-lg border-2 border-rose-500 bg-rose-50 px-3 py-2 text-sm font-bold text-rose-950">
            Validation bloquée visuellement : ce stage est hors période officielle. Corrigez les
            dates ou ouvrez un avenant avant de lancer les signatures.
          </p>
        )}

      {c.stageAbsenceIds && c.stageAbsenceIds.length > 0 && c.schedule.periodStart && c.schedule.periodEnd && (
        <p className="rounded-lg border border-sky-200 bg-sky-50 px-3 py-2 text-xs text-sky-950">
          Absence motif stage déclarée à l&apos;accueil{" "}
          <strong>
            {formatPeriodRangeFr(c.schedule.periodStart, c.schedule.periodEnd) ||
              `${c.schedule.periodStart} → ${c.schedule.periodEnd}`}
          </strong>
          .
        </p>
      )}

      <div className="flex flex-wrap gap-2">
        {c.uploadedPdf && (
          <a
            href={`/api/stages/conventions/${c.id}/uploaded-pdf?t=${encodeURIComponent(c.updatedAt || c.id)}`}
            target="_blank"
            rel="noopener noreferrer"
            className="rounded-lg border border-emerald-300 bg-emerald-50 px-3 py-1.5 text-xs font-semibold text-emerald-900 hover:bg-emerald-100"
          >
            Télécharger PDF signé
          </a>
        )}
        <a
          href={`/api/stages/conventions/${c.id}/pdf?t=${encodeURIComponent(c.updatedAt || c.id)}`}
          className="rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-800 hover:bg-stone-50"
        >
          Télécharger PDF à jour
        </a>
        {permissions?.canReviewPreconvention &&
          !offlinePaper &&
          c.status === "signatures_pending" && (
          <button
            type="button"
            onClick={onResendSignatures}
            disabled={busy}
            className="rounded-lg border border-[#2F6B4A] px-3 py-1.5 text-xs font-semibold text-[#2F6B4A] disabled:opacity-50"
          >
            Renvoyer les e-mails
          </button>
        )}
        {permissions?.canReviewPreconvention &&
          !offlinePaper &&
          (c.status === "signatures_pending" || c.status === "signed") && (
            <button
              type="button"
              onClick={onAddSignatory}
              disabled={busy}
              className="rounded-lg border border-indigo-300 bg-indigo-50 px-3 py-1.5 text-xs font-semibold text-indigo-900 disabled:opacity-50"
            >
              Ajouter un signataire
            </button>
          )}
      </div>

      {canShowEleveDossierFiling && (
        <FilingBlock
          title="Dossier élève (intranet)"
          hint="La convention signée est déposée automatiquement dans le tiroir Scolaire."
        >
          {c.eleveDossierFiling ? (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-2 text-xs text-emerald-900">
              <p className="font-semibold">Déjà déposée dans le dossier scolaire</p>
              <p className="mt-1">{c.eleveDossierFiling.title}</p>
              <a
                href={`/eleves/dossier/${c.eleveDossierFiling.eleveId}`}
                className="mt-1 inline-block font-semibold text-[#2F6B4A] underline"
              >
                Ouvrir le dossier →
              </a>
            </div>
          ) : c.eleveDossierFilingPending ? (
            <div className="rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-900">
              <p className="font-semibold">Dépôt automatique en attente</p>
              {c.eleveDossierFilingError && <p className="mt-1">{c.eleveDossierFilingError}</p>}
              <button
                type="button"
                disabled={busy}
                onClick={onFileToEleveDossier}
                className="mt-2 rounded-lg bg-[#2F6B4A] px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
              >
                Réessayer le dépôt
              </button>
            </div>
          ) : (
            <p className="rounded-lg border border-stone-200 bg-white px-3 py-2 text-xs text-stone-600">
              Dépôt automatique en cours ou prévu dès que l&apos;élève est bien rattaché.
            </p>
          )}
        </FilingBlock>
      )}

      {canShowOneDriveFiling && (
        <FilingBlock
          title="OneDrive"
          hint="Dépôt dans le dossier OneDrive de l'élève (si configuré)."
        >
          {detail.eleveMatch?.targetOneDriveLabel && (
            <p className="text-xs text-stone-600">
              Cible : <strong>{detail.eleveMatch.targetOneDriveLabel}</strong>
              {detail.eleveMatch.folderPath ? (
                <>
                  {" "}
                  — <span className="font-mono">{detail.eleveMatch.folderPath}</span>
                </>
              ) : null}
            </p>
          )}
          {c.oneDriveFiling ? (
            <div className="rounded-lg border border-emerald-200 bg-emerald-50 px-3 py-2 text-xs text-emerald-900">
              {c.oneDriveFiling.folderPath}/{c.oneDriveFiling.fileName}
            </div>
          ) : (
            <div className="flex flex-wrap items-center gap-2">
              {sessionUser && oneDriveProfile && detail.eleveMatch?.secteur && oneDriveProfile.secteur !== detail.eleveMatch.secteur && (
                <p className="w-full rounded-lg border border-amber-200 bg-amber-50 px-3 py-2 text-xs text-amber-900">
                  Secteur « {detail.eleveMatch.targetOneDriveLabel ?? detail.eleveMatch.secteur} » —
                  connectez le compte Microsoft correspondant.
                </p>
              )}
              {od.oneDriveEnabled && (
                <>
                  {od.connected ? (
                    <span className="rounded-lg border border-emerald-200 bg-emerald-50 px-2 py-1 text-xs font-semibold text-emerald-800">
                      OneDrive connecté{od.accountLabel ? ` (${od.accountLabel})` : ""}
                    </span>
                  ) : (
                    <button
                      type="button"
                      onClick={() => void od.login()}
                      disabled={!od.msalReady || od.checking}
                      className="rounded-lg bg-blue-600 px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
                    >
                      Se connecter à OneDrive
                    </button>
                  )}
                  <button
                    type="button"
                    onClick={onFileToOneDrive}
                    disabled={busy || od.checking || !od.msalReady || !od.oneDriveEnabled}
                    className="rounded-lg bg-[#2F6B4A] px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
                  >
                    {busy || od.checking ? "Envoi…" : "Envoyer vers OneDrive"}
                  </button>
                </>
              )}
              {od.error && <p className="w-full text-xs text-rose-700">{od.error}</p>}
            </div>
          )}
        </FilingBlock>
      )}

      {permissions?.canReviewPreconvention && c.status === "convention_deposited" && (
        <div className="flex flex-wrap gap-2 [&>button]:flex-1 [&>button]:whitespace-nowrap [&>button]:py-2.5 [&>button]:text-sm sm:[&>button]:flex-none sm:[&>button]:whitespace-normal sm:[&>button]:py-1.5 sm:[&>button]:text-xs">
          <button
            type="button"
            onClick={() => onAdminReview(true)}
            className="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white"
          >
            Valider → lancer les signatures
          </button>
          <button
            type="button"
            onClick={() => onAdminReview(false)}
            className="rounded-lg bg-amber-600 px-3 py-1.5 text-xs font-semibold text-white"
          >
            Refuser
          </button>
        </div>
      )}

      {permissions?.canReviewPreconvention && c.status === "admin_review" && (
        <div className="space-y-3">
          <button
            type="button"
            onClick={() => onAdminEditing(!adminEditing)}
            className="rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-800"
          >
            {adminEditing ? "Masquer l'éditeur" : "Modifier la préconvention"}
          </button>
          {adminEditing && (
            <StagePreconventionForm
              convention={c}
              onChange={onConventionChange}
              onSave={onAdminSave}
              onSubmit={onAdminSave}
              busy={busy}
              identityLocked={Boolean(c.ocrMeta?.matchedEleveIne)}
              showAdminHint
            />
          )}
          <label className="block text-xs max-w-xl">
            Motif (demande de modification : facultatif · refus : obligatoire)
            <textarea
              className="mt-1 w-full rounded-lg border border-stone-300 px-3 py-2 text-base sm:text-sm min-h-[64px]"
              value={adminReviewNote}
              maxLength={STAGE_REFUSAL_REASON_MAX}
              onChange={(e) => onAdminReviewNote(e.target.value)}
            />
          </label>
          {onAdminRefuse ? (
            <button
              type="button"
              onClick={() => onAdminReviewNote(STAGE_REFUSAL_DUPLICATE_REASON)}
              className="rounded-full border border-rose-300 bg-white px-3 py-1 text-[11px] font-bold text-rose-800 hover:bg-rose-50"
            >
              Motif : doublon — ce stage existe déjà
            </button>
          ) : null}
          <div className="flex flex-wrap gap-2 [&>button]:flex-1 [&>button]:whitespace-nowrap [&>button]:py-2.5 [&>button]:text-sm sm:[&>button]:flex-none sm:[&>button]:whitespace-normal sm:[&>button]:py-1.5 sm:[&>button]:text-xs">
            <button
              type="button"
              onClick={() => onAdminReview(true)}
              className="rounded-lg bg-emerald-600 px-3 py-1.5 text-xs font-semibold text-white"
            >
              Valider → lancer signatures
            </button>
            <button
              type="button"
              onClick={() => onAdminReview(false)}
              className="rounded-lg bg-amber-600 px-3 py-1.5 text-xs font-semibold text-white"
              title="Renvoie le dossier à la famille pour qu'elle le corrige"
            >
              Demander une modification
            </button>
            {onAdminRefuse ? (
              <button
                type="button"
                disabled={busy || !adminReviewNote.trim()}
                onClick={() => {
                  if (
                    window.confirm(
                      "Refuser définitivement cette demande ?\n\nLe dossier sera clos (rien à corriger) et la famille recevra le motif par e-mail.",
                    )
                  ) {
                    onAdminRefuse(adminReviewNote);
                  }
                }}
                className="rounded-lg bg-rose-700 px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
                title={
                  adminReviewNote.trim()
                    ? "Refus définitif : le dossier est clos"
                    : "Indiquez d'abord un motif"
                }
              >
                Refuser définitivement
              </button>
            ) : null}
          </div>
        </div>
      )}

      {(c.signatures.length > 0 || detail.signLinks?.length > 0) && (
        <div>
          <h3 className="text-xs font-bold uppercase tracking-wide text-stone-600">Signataires</h3>
          <ul className="mt-2 space-y-2">
            {(() => {
              const summary = buildSignatureSummary(c);
              const nonBlockingById = new Map(
                summary.items.map((item) => [item.id, Boolean(item.nonBlocking)]),
              );
              return c.signatures.map((sig) => {
              const pending = sig.status === "en_attente" && Boolean(sig.signToken);
              const signed = sig.status === "signe";
              const nonBlocking = nonBlockingById.get(sig.id) === true;
              return (
                <li
                  key={sig.id}
                  className={`flex flex-wrap items-center gap-2 rounded-lg border px-3 py-2 text-sm ${
                    nonBlocking
                      ? "border-stone-200 bg-stone-50 text-stone-600"
                      : "border-stone-200 bg-white"
                  }`}
                >
                  <span className={`font-medium ${nonBlocking ? "line-through decoration-stone-400" : ""}`}>
                    {sig.label}
                  </span>
                  {sig.signEmail ? (
                    <span className="text-xs text-stone-500">({sig.signEmail})</span>
                  ) : null}
                  {signed ? (
                    <span className="rounded-full bg-emerald-50 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wide text-emerald-800">
                      {sig.signMethod === "paper_upload" ? "Signé (papier)" : "Signé"}
                    </span>
                  ) : nonBlocking ? (
                    <span className="inline-flex items-center gap-1 rounded-full border border-stone-300 bg-stone-100 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wide text-stone-600">
                      <span aria-hidden className="text-sm font-black leading-none">
                        ×
                      </span>
                      Optionnel
                    </span>
                  ) : (
                    <span className="rounded-full bg-amber-50 px-2 py-0.5 text-[10px] font-bold uppercase tracking-wide text-amber-800">
                      En attente
                    </span>
                  )}
                  {permissions?.canReviewPreconvention && pending && !nonBlocking && (
                    <>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => onResendSignature(sig.id)}
                        className="rounded-lg border border-[#2F6B4A] px-2 py-1 text-xs font-semibold text-[#2F6B4A] disabled:opacity-50"
                      >
                        Relancer
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => onMarkSignatureManual(sig.id)}
                        className="rounded-lg border border-stone-400 px-2 py-1 text-xs font-semibold text-stone-700 disabled:opacity-50"
                      >
                        Valider manuellement
                      </button>
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => onRemoveSignatory(sig.id)}
                        className="rounded-lg border border-rose-300 px-2 py-1 text-xs font-semibold text-rose-700 disabled:opacity-50"
                      >
                        Retirer
                      </button>
                    </>
                  )}
                  {permissions?.canReviewPreconvention && signed && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => onRevokeSignature(sig.id)}
                      className="rounded-lg border border-amber-500 px-2 py-1 text-xs font-semibold text-amber-800 disabled:opacity-50"
                    >
                      Demander une nouvelle signature
                    </button>
                  )}
                </li>
              );
            });
            })()}
          </ul>
        </div>
      )}

      {canDeleteStage ? (
        <div className="rounded-xl border border-rose-300 bg-rose-50/80 px-4 py-3 space-y-3">
          <div>
            <p className="text-sm font-bold text-rose-950">Supprimer ce stage</p>
            <p className="mt-1 text-xs leading-relaxed text-rose-900/90">
              Action réservée à l&apos;administratif. Le dossier est annulé de A à Z : signatures,
              liens envoyés et préconvention deviennent inutilisables. Irréversible.
            </p>
          </div>
          {!deleteOpen ? (
            <button
              type="button"
              disabled={busy}
              onClick={() => {
                setDeleteConfirm("");
                setDeleteOpen(true);
              }}
              className="rounded-lg border border-rose-400 bg-white px-3 py-1.5 text-xs font-bold text-rose-800 hover:bg-rose-100 disabled:opacity-50"
            >
              Supprimer le stage…
            </button>
          ) : (
            <div className="space-y-2">
              <label className="block text-xs font-semibold text-rose-950">
                Pour confirmer, tapez{" "}
                <span className="font-mono text-rose-700">{STAGE_CANCEL_CONFIRM_WORD}</span>
                <input
                  value={deleteConfirm}
                  onChange={(e) => setDeleteConfirm(e.target.value)}
                  placeholder={STAGE_CANCEL_CONFIRM_WORD}
                  autoComplete="off"
                  spellCheck={false}
                  className="mt-1 w-full max-w-xs rounded-lg border border-rose-300 bg-white px-3 py-2 font-mono text-sm"
                />
              </label>
              <div className="flex flex-wrap gap-2">
                <button
                  type="button"
                  disabled={busy}
                  onClick={() => {
                    setDeleteOpen(false);
                    setDeleteConfirm("");
                  }}
                  className="rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 disabled:opacity-50"
                >
                  Annuler
                </button>
                <button
                  type="button"
                  disabled={
                    busy ||
                    deleteConfirm.trim().toLowerCase() !== STAGE_CANCEL_CONFIRM_WORD
                  }
                  onClick={() => onDeleteStage?.(deleteConfirm.trim())}
                  className="rounded-lg bg-rose-700 px-3 py-1.5 text-xs font-bold text-white disabled:opacity-50"
                >
                  {busy ? "Suppression…" : "Confirmer la suppression"}
                </button>
              </div>
            </div>
          )}
        </div>
      ) : null}
    </div>
  );
}

function ConventionInfoSummary({
  convention,
  canEditCompanyContacts,
  busy,
  onSaveCompanyContacts,
  onSaveSiret,
  onSaveCompanyDetails,
}: {
  convention: StageConvention;
  onSaveCompanyDetails?: (details: StageCompanyDetails) => Promise<void>;
  canEditCompanyContacts?: boolean;
  busy?: boolean;
  onSaveSiret?: (siret: string) => Promise<void>;
  onSaveCompanyContacts?: (contacts: {
    tutorName: string;
    tutorEmail: string;
    tutorPhone?: string;
    rhExtraSigner: boolean;
    rhFirstName?: string;
    rhLastName?: string;
    rhEmail?: string;
  }) => void | Promise<void>;
}) {
  const company = convention.company;
  const student = convention.student;
  const schedule = convention.schedule;
  const parent1 =
    convention.parentSignerEmail || student.parent1Email || student.parentEmail || "";
  const parent2 = convention.parent2SignerEmail || student.parent2Email || "";
  const kindLabel = STAGE_OFFER_KIND_LABELS[convention.internshipKind] ?? convention.internshipKind;
  const periodLabel = formatPeriodRangeFr(schedule.periodStart, schedule.periodEnd);
  const [contactsOpen, setContactsOpen] = useState(false);
  const [companyOpen, setCompanyOpen] = useState(false);

  async function submitCompanyDetails(details: StageCompanyDetails) {
    if (!onSaveCompanyDetails) return;
    if (
      convention.status !== "admin_review" &&
      !window.confirm(
        "Toutes les signatures vont repartir à zéro, même celles déjà déposées, et chaque signataire recevra un nouveau lien. Continuer ?",
      )
    ) {
      return;
    }
    try {
      await onSaveCompanyDetails(details);
      setCompanyOpen(false);
    } catch {
      /* L’erreur est affichée par le parent. */
    }
  }
  const [tutorName, setTutorName] = useState(company.tutorName || "");
  const [tutorEmail, setTutorEmail] = useState(company.tutorEmail || "");
  const [tutorPhone, setTutorPhone] = useState(company.tutorPhone || "");
  const [rhEnabled, setRhEnabled] = useState(
    company.rhExtraSigner === true ||
      Boolean(company.rhEmail || company.rhFirstName || company.rhLastName),
  );
  const [rhFirstName, setRhFirstName] = useState(company.rhFirstName || "");
  const [rhLastName, setRhLastName] = useState(company.rhLastName || "");
  const [rhEmail, setRhEmail] = useState(company.rhEmail || "");

  function openContactsEditor() {
    setTutorName(company.tutorName || "");
    setTutorEmail(company.tutorEmail || "");
    setTutorPhone(company.tutorPhone || "");
    setRhEnabled(
      company.rhExtraSigner === true ||
        Boolean(company.rhEmail || company.rhFirstName || company.rhLastName),
    );
    setRhFirstName(company.rhFirstName || "");
    setRhLastName(company.rhLastName || "");
    setRhEmail(company.rhEmail || "");
    setContactsOpen(true);
  }

  async function submitContacts() {
    if (!onSaveCompanyContacts) return;
    const tutorSig = convention.signatures.find((s) => s.role === "tuteur_entreprise");
    const rhSig = convention.signatures.find((s) => s.role === "rh_entreprise");
    const tutorIdentityChanged =
      tutorName.trim().toLowerCase() !== (company.tutorName || "").trim().toLowerCase() ||
      tutorEmail.trim().toLowerCase() !== (company.tutorEmail || "").trim().toLowerCase();
    const rhWasEnabled =
      company.rhExtraSigner === true ||
      Boolean(company.rhEmail || company.rhFirstName || company.rhLastName);
    const rhIdentityChanged =
      rhEnabled !== rhWasEnabled ||
      (rhEnabled &&
        (`${rhFirstName} ${rhLastName}`.trim().toLowerCase() !==
          stageCompanyRhDisplayName(company).toLowerCase() ||
          rhEmail.trim().toLowerCase() !== (company.rhEmail || "").trim().toLowerCase()));
    const willInvalidate =
      (tutorIdentityChanged && tutorSig?.status === "signe") ||
      (rhIdentityChanged && rhSig?.status === "signe");
    if (
      willInvalidate &&
      !window.confirm(
        "Le tuteur ou le RH a déjà signé. La signature concernée sera annulée et une nouvelle demande pourra être renvoyée au contact mis à jour. Continuer ?",
      )
    ) {
      return;
    }
    try {
      await onSaveCompanyContacts({
        tutorName: tutorName.trim(),
        tutorEmail: tutorEmail.trim(),
        tutorPhone: tutorPhone.trim() || undefined,
        rhExtraSigner: rhEnabled,
        rhFirstName: rhEnabled ? rhFirstName.trim() || undefined : undefined,
        rhLastName: rhEnabled ? rhLastName.trim() || undefined : undefined,
        rhEmail: rhEnabled ? rhEmail.trim() || undefined : undefined,
      });
      setContactsOpen(false);
    } catch {
      /* L’erreur est affichée par le parent. */
    }
  }

  return (
    <div className="rounded-xl border border-stone-200 bg-white p-4 space-y-3 text-sm text-stone-800">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h3 className="text-xs font-bold uppercase tracking-wide text-stone-600">
          Informations de la préconvention
        </h3>
        {onSaveCompanyDetails && !companyOpen ? (
          <button
            type="button"
            disabled={busy}
            onClick={() => setCompanyOpen(true)}
            className="rounded-lg border border-[#2F6B4A] px-2.5 py-1 text-xs font-semibold text-[#2F6B4A] disabled:opacity-50"
          >
            Modifier l&apos;entreprise
          </button>
        ) : null}
        {canEditCompanyContacts && !contactsOpen ? (
          <button
            type="button"
            disabled={busy}
            onClick={openContactsEditor}
            className="rounded-lg border border-[#2F6B4A] px-2.5 py-1 text-xs font-semibold text-[#2F6B4A] disabled:opacity-50"
          >
            Modifier tuteur / RH
          </button>
        ) : null}
      </div>

      {companyOpen && onSaveCompanyDetails ? (
        <div className="rounded-xl border border-[#2F6B4A]/30 bg-[#f7faf8] p-3 space-y-3">
          <p className="text-xs text-stone-600 leading-relaxed">
            {convention.status === "admin_review"
              ? "Correction avant validation : aucune signature n'est encore lancée."
              : "Toute modification annule toutes les signatures, refait le PDF et relance chaque signataire. L'ancien PDF signé est conservé en archive."}
          </p>
          <StageCompanyDetailsForm
            initial={company}
            busy={busy}
            submitLabel="Enregistrer l'entreprise"
            onCancel={() => setCompanyOpen(false)}
            onSubmit={(details) => submitCompanyDetails(details)}
          />
        </div>
      ) : null}

      {contactsOpen && canEditCompanyContacts ? (
        <div className="rounded-xl border border-[#2F6B4A]/30 bg-[#f7faf8] p-3 space-y-3">
          <p className="text-xs text-stone-600 leading-relaxed">
            Vous pouvez corriger le tuteur et le RH même si la convention est déjà validée ou en
            cours de signature. Un changement de nom ou d&apos;e-mail annule la signature concernée
            et permet de renvoyer la demande au nouveau contact.
          </p>
          <div className="grid gap-3 sm:grid-cols-2">
            <label className="block text-xs font-semibold text-stone-700">
              Tuteur — nom
              <input
                className="mt-1 w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
                value={tutorName}
                onChange={(e) => setTutorName(e.target.value)}
                disabled={busy}
              />
            </label>
            <label className="block text-xs font-semibold text-stone-700">
              Tuteur — téléphone
              <input
                className="mt-1 w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
                type="tel"
                value={tutorPhone}
                onChange={(e) => setTutorPhone(e.target.value)}
                disabled={busy}
              />
            </label>
            <label className="block text-xs font-semibold text-stone-700 sm:col-span-2">
              Tuteur — e-mail
              <input
                className="mt-1 w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
                type="email"
                value={tutorEmail}
                onChange={(e) => setTutorEmail(e.target.value)}
                disabled={busy}
              />
            </label>
          </div>
          <label className="flex items-start gap-2 cursor-pointer">
            <input
              type="checkbox"
              className="mt-1 h-4 w-4 rounded border-stone-300 text-[#2F6B4A] focus:ring-[#2F6B4A]"
              checked={rhEnabled}
              disabled={busy}
              onChange={(e) => {
                const checked = e.target.checked;
                setRhEnabled(checked);
                if (!checked) {
                  setRhFirstName("");
                  setRhLastName("");
                  setRhEmail("");
                }
              }}
            />
            <span className="text-sm text-stone-800">
              <span className="font-semibold">RH / signataire entreprise supplémentaire</span>
              <span className="mt-0.5 block text-[11px] font-normal text-stone-500">
                En plus du tuteur. Prénom, nom et e-mail obligatoires pour envoyer le lien.
              </span>
            </span>
          </label>
          {rhEnabled ? (
            <div className="grid gap-3 sm:grid-cols-2 pl-6">
              <label className="block text-xs font-semibold text-stone-700">
                RH — prénom
                <input
                  className="mt-1 w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
                  value={rhFirstName}
                  onChange={(e) => setRhFirstName(e.target.value)}
                  disabled={busy}
                />
              </label>
              <label className="block text-xs font-semibold text-stone-700">
                RH — nom
                <input
                  className="mt-1 w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
                  value={rhLastName}
                  onChange={(e) => setRhLastName(e.target.value)}
                  disabled={busy}
                />
              </label>
              <label className="block text-xs font-semibold text-stone-700 sm:col-span-2">
                RH — e-mail
                <input
                  className="mt-1 w-full rounded-lg border border-stone-300 bg-white px-3 py-2 text-sm font-normal"
                  type="email"
                  value={rhEmail}
                  onChange={(e) => setRhEmail(e.target.value)}
                  disabled={busy}
                />
              </label>
            </div>
          ) : null}
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => setContactsOpen(false)}
              className="rounded-lg border border-stone-300 bg-white px-3 py-1.5 text-xs font-semibold text-stone-700 disabled:opacity-50"
            >
              Annuler
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={submitContacts}
              className="rounded-lg bg-[#2F6B4A] px-3 py-1.5 text-xs font-semibold text-white disabled:opacity-50"
            >
              {busy ? "Enregistrement…" : "Enregistrer tuteur / RH"}
            </button>
          </div>
        </div>
      ) : null}

      <dl className="grid gap-2 sm:grid-cols-2">
        <InfoRow label="Élève">
          {student.lastName} {student.firstName}
          {student.className ? ` · ${student.className}` : ""}
        </InfoRow>
        <InfoRow label="Type">{kindLabel}</InfoRow>
        {convention.stageLabel ? <InfoRow label="Période / libellé">{convention.stageLabel}</InfoRow> : null}
        <InfoRow label="Entreprise">{company.name || "—"}</InfoRow>
        <InfoRow label="Adresse">{formatCompanyAddress(company) || "—"}</InfoRow>
        {onSaveSiret ? (
          <InfoRow label="SIRET">
            <SiretEditor convention={convention} busy={busy} onSave={onSaveSiret} />
          </InfoRow>
        ) : company.siret ? (
          <InfoRow label="SIRET">{company.siret}</InfoRow>
        ) : null}
        {company.activity ? <InfoRow label="Activité">{company.activity}</InfoRow> : null}
        <InfoRow label="Tuteur">
          {company.tutorName || "—"}
          {company.tutorEmail ? (
            <>
              <br />
              <a className="text-[#2F6B4A] underline" href={`mailto:${company.tutorEmail}`}>
                {company.tutorEmail}
              </a>
            </>
          ) : null}
          {company.tutorPhone ? (
            <>
              <br />
              <span className="text-stone-600">{company.tutorPhone}</span>
            </>
          ) : null}
        </InfoRow>
        {(stageCompanyRhDisplayName(company) || company.rhEmail) ? (
          <InfoRow label="RH entreprise">
            {stageCompanyRhDisplayName(company) || null}
            {company.rhEmail?.includes("@") ? (
              <>
                {stageCompanyRhDisplayName(company) ? <br /> : null}
                <a className="text-[#2F6B4A] underline" href={`mailto:${company.rhEmail}`}>
                  {company.rhEmail}
                </a>
              </>
            ) : company.rhEmail ? (
              <>
                {stageCompanyRhDisplayName(company) ? <br /> : null}
                <span className="text-amber-800 text-xs">
                  E-mail manquant ou invalide (« {company.rhEmail} ») — corriger pour envoyer le lien
                  de signature.
                </span>
              </>
            ) : null}
          </InfoRow>
        ) : null}
        <InfoRow label="Responsable légal 1">
          {parent1 ? (
            <a className="text-[#2F6B4A] underline" href={`mailto:${parent1}`}>
              {parent1}
            </a>
          ) : (
            "—"
          )}
        </InfoRow>
        {parent2 ? (
          <InfoRow label="Responsable légal 2">
            <a className="text-[#2F6B4A] underline" href={`mailto:${parent2}`}>
              {parent2}
            </a>
          </InfoRow>
        ) : null}
        <InfoRow label="Référent">
          {convention.teacherReferent.name || "—"}
          {convention.teacherReferent.email ? (
            <>
              <br />
              <span className="text-stone-600">{convention.teacherReferent.email}</span>
            </>
          ) : null}
        </InfoRow>
      </dl>

      <StageSchedulePanel
        periodLabel={periodLabel || formatPeriodRangeFr(schedule.periodStart, schedule.periodEnd)}
        days={schedule.days || []}
        mode={schedule.mode}
      />
    </div>
  );
}

/** SIRET : affichage + ajout (toujours) / correction (tant que personne n'a signé). */
function SiretEditor({
  convention,
  busy,
  onSave,
}: {
  convention: StageConvention;
  busy?: boolean;
  onSave: (siret: string) => Promise<void>;
}) {
  const current = convention.company.siret || "";
  const anySigned = convention.signatures.some((s) => s.status === "signe");
  const canModify = !current || !anySigned;
  const [open, setOpen] = useState(false);
  const [value, setValue] = useState(current);
  const [error, setError] = useState<string | null>(null);
  const digits = value.replace(/\D/g, "");

  async function submit() {
    if (digits.length !== 14) {
      setError("14 chiffres attendus.");
      return;
    }
    setError(null);
    try {
      await onSave(digits);
      setOpen(false);
    } catch (e: unknown) {
      setError(e instanceof Error ? e.message : "Erreur");
    }
  }

  if (!open) {
    return (
      <span className="inline-flex flex-wrap items-center gap-2">
        {current ? <span>{current}</span> : <span className="text-amber-800">Non renseigné</span>}
        {canModify ? (
          <button
            type="button"
            disabled={busy}
            onClick={() => {
              setValue(current);
              setError(null);
              setOpen(true);
            }}
            className="rounded-lg border border-[#2F6B4A] px-2 py-0.5 text-xs font-semibold text-[#2F6B4A] disabled:opacity-50"
          >
            {current ? "Modifier" : "Ajouter le SIRET"}
          </button>
        ) : null}
      </span>
    );
  }

  return (
    <span className="block space-y-1">
      <span className="flex flex-wrap items-center gap-2">
        <input
          type="text"
          inputMode="numeric"
          autoFocus
          value={value}
          maxLength={20}
          placeholder="14 chiffres"
          aria-label="SIRET"
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter") void submit();
            if (e.key === "Escape") setOpen(false);
          }}
          className="w-44 rounded-lg border border-stone-300 px-2 py-1 text-sm"
        />
        <button
          type="button"
          disabled={busy}
          onClick={() => void submit()}
          className="rounded-lg bg-[#2F6B4A] px-2.5 py-1 text-xs font-semibold text-white disabled:opacity-50"
        >
          {busy ? "Enregistrement…" : "Enregistrer"}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => setOpen(false)}
          className="rounded-lg border border-stone-300 px-2.5 py-1 text-xs font-semibold text-stone-700 disabled:opacity-50"
        >
          Annuler
        </button>
      </span>
      <span className="block text-xs text-stone-500">{digits.length}/14 chiffres</span>
      {error ? <span className="block text-xs font-semibold text-rose-700">{error}</span> : null}
    </span>
  );
}

function InfoRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div>
      <dt className="text-[11px] font-semibold uppercase tracking-wide text-stone-500">{label}</dt>
      <dd className="mt-0.5 text-sm text-stone-900">{children}</dd>
    </div>
  );
}

function FilingBlock({
  title,
  hint,
  children,
}: {
  title: string;
  hint: string;
  children: ReactNode;
}) {
  return (
    <div className="rounded-xl border border-stone-200 bg-white p-3 space-y-2">
      <div>
        <h3 className="text-xs font-bold text-[#1F3D2B]">{title}</h3>
        <p className="text-[11px] text-stone-500">{hint}</p>
      </div>
      {children}
    </div>
  );
}
