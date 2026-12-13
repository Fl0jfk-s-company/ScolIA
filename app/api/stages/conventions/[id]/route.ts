import { NextResponse } from "next/server";
import { safeCurrentUser } from "@/app/lib/intranet-session";
import { intranetRolesFromMetadata } from "@/app/lib/intranet-roles";
import { requireAuth } from "@/app/lib/intranet-auth";
import { canReviewPreconvention, canViewAllConventions, canViewReferentConventions } from "@/app/lib/stage-access";
import { conventionVisibleToUser } from "@/app/lib/stage-referent";
import {
  approveDepositedConvention,
  addConventionSignatory,
  markConventionSignatureManual,
  normalizeConventionInput,
  postStageDiscussionMessage,
  proposeStaffScheduleAmendment,
  removeConventionSignatory,
  reviewConventionSignature,
  revokeConventionSignature,
  reviewPreconvention,
  reviewScheduleChangeRequest,
  reviewTutorEmailChangeRequest,
  submitPreconvention,
  updateCompanyContactsAfterValidation,
  updateConventionCompanyDetails,
  reviewCompanyDetailsChange,
  updateConventionCompanySiret,
} from "@/app/lib/stage-workflow";
import { getStageConvention, saveStageConvention } from "@/app/lib/stage-storage";
import { ensureConventionReferent, listPrincipalClassesForUser, userCanAssignStageReferentForClass } from "@/app/lib/stage-referents-config";
import {
  getStageWatchersConfig,
  listWatcherAssignmentsForUser,
} from "@/app/lib/stage-watchers-config";
import { notifyAllStageSignatureRequests, notifyStageDepositAdminRejected, notifyStageSignatureRequest } from "@/app/lib/stage-notify";
import type { StageSignerRole } from "@/app/lib/stage-types";
import { currentStageSchoolYear } from "@/app/lib/stage-types";
import {
  findEleveByIne,
  matchEleveForConvention,
  resolveConventionSecteur,
  resolveOneDriveProfileForConvention,
} from "@/app/lib/stage-eleve-match";
import { resolveOneDriveProfileForUserServer } from "@/app/lib/onedrive-user-profiles.server";
import { assessConventionPeriodAlignment } from "@/app/lib/stage-period-alignment-server";

import { reviewPaperSubmission } from "@/app/lib/stage-paper-submission";
import {
  conventionForStaff,
  redactConventionForParent,
  stageSignLinksForViewer,
} from "@/app/lib/stage-convention-access";
import { isParentOfConventionStudent } from "@/app/lib/stage-parent-children";
import { stageActorFirstName } from "@/app/lib/stage-actor-name";

function displayName(user: Awaited<ReturnType<typeof safeCurrentUser>>) {
  return stageActorFirstName(user);
}

export async function GET(_req: Request, ctx: { params: Promise<{ id: string }> }) {
  try {
    const gate = await requireAuth();
    if (!gate.ok) return gate.response;

    const user = await safeCurrentUser();
    const roles = intranetRolesFromMetadata(user?.publicMetadata);
    const { id } = await ctx.params;
    const convention = await getStageConvention(id);
    if (!convention) return NextResponse.json({ error: "Convention introuvable." }, { status: 404 });

    const userEmail = user?.primaryEmailAddress?.emailAddress?.trim().toLowerCase() || "";
    const principalClassNames = canViewReferentConventions(roles)
      ? await listPrincipalClassesForUser(gate.ctx.userId)
      : [];
    const watchers = await getStageWatchersConfig(convention.schoolYear || currentStageSchoolYear());
    const watcherAssignments = listWatcherAssignmentsForUser(watchers, gate.ctx.userId);
    const staffView = conventionVisibleToUser(
      convention,
      roles,
      userEmail,
      gate.ctx.userId,
      principalClassNames,
      watcherAssignments,
    );
    if (!staffView) {
      if (
        !roles.includes("parent") ||
        !(await isParentOfConventionStudent(convention, gate.ctx.userId, userEmail))
      ) {
        return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
      }
      // Le fil de discussion passe par le lien de signature, pas par cette route.
      if (new URL(_req.url).searchParams.get("discussion") === "1") {
        return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
      }
      return NextResponse.json({
        convention: redactConventionForParent(convention),
        periodAlignment: await assessConventionPeriodAlignment(convention),
        studentLink: null,
        signLinks: [],
        eleveMatch: null,
      });
    }

    const signLinks = stageSignLinksForViewer(convention, roles, userEmail);

    const directoryProfile = user ? await resolveOneDriveProfileForUserServer(user) : null;
    const targetProfile = await resolveOneDriveProfileForConvention(convention, directoryProfile);
    const eleveMatch = await matchEleveForConvention(convention, targetProfile);
    const conventionSecteur = await resolveConventionSecteur(convention);
    const periodAlignment = await assessConventionPeriodAlignment(convention);

    if (new URL(_req.url).searchParams.get("discussion") === "1") {
      return NextResponse.json({
        discussionMessages: convention.discussion?.messages ?? [],
      });
    }

    return NextResponse.json({
      convention: conventionForStaff(convention, roles),
      periodAlignment,
      studentLink: canReviewPreconvention(roles) && convention.studentAccessToken
        ? `/stages/eleve?token=${encodeURIComponent(convention.studentAccessToken)}`
        : null,
      signLinks,
      eleveMatch: {
        matchedEleve: eleveMatch.matchedEleve
          ? {
              ine: eleveMatch.matchedEleve.ine,
              nom: eleveMatch.matchedEleve.nom,
              prenom: eleveMatch.matchedEleve.prenom,
              folderName: eleveMatch.matchedEleve.folderName,
            }
          : null,
        folderPath: eleveMatch.folderPath,
        secteur: conventionSecteur,
        targetOneDriveLabel: targetProfile?.label ?? null,
        debug: eleveMatch.debug,
      },
    });
  } catch (error) {
    return NextResponse.json({ error: String(error) }, { status: 500 });
  }
}

export async function PATCH(req: Request, ctx: { params: Promise<{ id: string }> }) {
  try {
    const gate = await requireAuth();
    if (!gate.ok) return gate.response;

    const user = await safeCurrentUser();
    const roles = intranetRolesFromMetadata(user?.publicMetadata);
    const { id } = await ctx.params;
    let convention = await getStageConvention(id);
    if (!convention) return NextResponse.json({ error: "Convention introuvable." }, { status: 404 });

    const body = await req.json();
    const action = String(body.action ?? "save");

    if (action === "save") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      convention = normalizeConventionInput(body.convention ?? body, convention);
      convention = await ensureConventionReferent(convention);
      const now = new Date().toISOString();
      if (canReviewPreconvention(roles) && convention.status === "admin_review") {
        convention = {
          ...convention,
          updatedAt: now,
          history: [
            ...convention.history,
            { at: now, by: displayName(user), action: "ADMIN_MODIFIE" },
          ],
        };
      }
      await saveStageConvention(convention);
      return NextResponse.json({ success: true, convention });
    }

    if (action === "assign_referent") {
      const allowed =
        canReviewPreconvention(roles) ||
        (await userCanAssignStageReferentForClass(
          gate.ctx.userId,
          convention.student.className,
          convention.schoolYear,
        ));
      if (!allowed) {
        return NextResponse.json(
          { error: "Seul le professeur principal de la classe (ou l'administratif) peut déléguer un référent." },
          { status: 403 },
        );
      }
      const externalUserId = String(body.externalUserId ?? "").trim();
      const name = String(body.name ?? "").trim();
      const email = String(body.email ?? "").trim().toLowerCase();
      if (!externalUserId || !name || !email) {
        return NextResponse.json(
          { error: "Choisissez un professeur référent (nom et e-mail requis)." },
          { status: 400 },
        );
      }
      const now = new Date().toISOString();
      convention = {
        ...convention,
        teacherReferent: { name, email, userId: externalUserId },
        updatedAt: now,
        history: [
          ...convention.history,
          {
            at: now,
            by: displayName(user),
            action: "REFERENT_DELEGUE",
            note: `${name} <${email}>`,
          },
        ],
      };
      await saveStageConvention(convention);
      const { upsertStudentReferentAssignments } = await import("@/app/lib/stage-referent-students");
      const { stageRosterStudentKey } = await import("@/app/lib/stage-referents-config");
      await upsertStudentReferentAssignments({
        className: convention.student.className,
        schoolYear: convention.schoolYear,
        updatedBy: displayName(user),
        teacher: { externalUserId, name, email },
        students: [
          {
            key: stageRosterStudentKey(convention.student.lastName, convention.student.firstName),
            studentName: `${convention.student.firstName} ${convention.student.lastName}`.trim(),
          },
        ],
      }).catch((err) => console.warn("[stages] map élève référent:", err));
      return NextResponse.json({ success: true, convention: conventionForStaff(convention, roles) });
    }

    if (action === "submit") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      convention = normalizeConventionInput(body.convention ?? body, convention);
      const result = await submitPreconvention(convention, displayName(user));
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "admin_review") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const approved = body.approved === true;
      if (convention.status === "convention_deposited" && approved) {
        const result = await approveDepositedConvention(convention, {
          by: gate.ctx.userId,
          byName: displayName(user),
          note: String(body.note ?? "").trim() || undefined,
        });
        if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
        const next = result.convention;
        const signLinks = next.signatures
          .filter((s) => s.signToken)
          .map((s) => ({
            role: s.role,
            label: s.label,
            email: s.signEmail,
            link: `/stages/signer?token=${encodeURIComponent(s.signToken!)}`,
          }));
        return NextResponse.json({ success: true, convention: next, signLinks });
      }
      if (convention.status === "convention_deposited" && !approved) {
        const now = new Date().toISOString();
        const note = String(body.note ?? "").trim() || undefined;
        const next = {
          ...convention,
          status: "cancelled" as const,
          updatedAt: now,
          adminReview: {
            at: now,
            by: gate.ctx.userId,
            byName: displayName(user),
            approved: false,
            note,
          },
          history: [
            ...convention.history,
            { at: now, by: displayName(user), action: "DEPOT_REFUSE", note },
          ],
        };
        await saveStageConvention(next);
        void notifyStageDepositAdminRejected(next, note).catch((e) =>
          console.error("[stages] notify depot reject:", e),
        );
        return NextResponse.json({ success: true, convention: next, signLinks: [] });
      }
      try {
        const next = await reviewPreconvention(convention, {
          by: gate.ctx.userId,
          byName: displayName(user),
          approved,
          note: String(body.note ?? "").trim() || undefined,
        });
        const signLinks = next.signatures
          .filter((s) => s.signToken)
          .map((s) => ({
            role: s.role,
            label: s.label,
            email: s.signEmail,
            secureCode: s.signSecureCode,
            link: `/stages/signer?token=${encodeURIComponent(s.signToken!)}`,
          }));
        return NextResponse.json({ success: true, convention: next, signLinks });
      } catch (e: unknown) {
        return NextResponse.json(
          { error: e instanceof Error ? e.message : "Erreur validation préconvention." },
          { status: 400 },
        );
      }
    }

    if (action === "attach_eleve") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const ine = String(body.matchedEleveIne ?? "").trim();
      if (ine) {
        const found = await findEleveByIne(ine);
        if (!found) {
          return NextResponse.json(
            { error: `INE introuvable dans eleves.json : ${ine}` },
            { status: 400 },
          );
        }
      }
      const now = new Date().toISOString();
      convention = {
        ...convention,
        updatedAt: now,
        ocrMeta: {
          extractedAt: convention.ocrMeta?.extractedAt ?? now,
          matchedEleveIne: ine || undefined,
          matchScore: ine ? 4 : convention.ocrMeta?.matchScore,
          raw: convention.ocrMeta?.raw,
        },
        history: [
          ...convention.history,
          {
            at: now,
            by: displayName(user),
            action: "ELEVE_RATTACHE",
            note: ine || "Rattachement retiré",
          },
        ],
      };
      await saveStageConvention(convention);
      return NextResponse.json({ success: true, convention });
    }

    if (action === "review_signature") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const signatureId = String(body.signatureId ?? "").trim();
      if (!signatureId) {
        return NextResponse.json({ error: "signatureId requis." }, { status: 400 });
      }
      const result = await reviewConventionSignature({
        conventionId: convention.id,
        signatureId,
        accepted: body.accepted === true,
        by: gate.ctx.userId,
        byName: displayName(user),
        note: String(body.note ?? "").trim() || undefined,
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "revoke_signature") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const signatureId = String(body.signatureId ?? "").trim();
      if (!signatureId) {
        return NextResponse.json({ error: "signatureId requis." }, { status: 400 });
      }
      const result = await revokeConventionSignature({
        conventionId: convention.id,
        signatureId,
        byName: displayName(user),
        note: String(body.note ?? "").trim() || undefined,
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "review_tutor_email_change") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const approved = body.approved === true;
      const result = await reviewTutorEmailChangeRequest({
        convention,
        approved,
        byName: displayName(user),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({
        success: true,
        convention: result.convention,
        message: approved
          ? "E-mail tuteur mis à jour — demande de signature renvoyée."
          : "Demande de changement d'e-mail tuteur refusée.",
      });
    }

    if (action === "update_company_siret") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const result = await updateConventionCompanySiret({
        conventionId: convention.id,
        siret: String(body.siret ?? "").slice(0, 40),
        byName: displayName(user),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "review_paper_submission") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const result = await reviewPaperSubmission({
        conventionId: convention.id,
        signatureId: String(body.signatureId ?? ""),
        submissionId: String(body.submissionId ?? ""),
        approved: body.approved === true,
        reason: String(body.reason ?? ""),
        byName: displayName(user),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, message: result.message });
    }

    if (action === "update_company_details" || action === "review_company_change") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const result =
        action === "update_company_details"
          ? await updateConventionCompanyDetails({
              convention,
              details: body.details,
              byName: displayName(user),
            })
          : await reviewCompanyDetailsChange({
              convention,
              approved: body.approved === true,
              note: String(body.note ?? "").slice(0, 1000),
              byName: displayName(user),
            });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({
        success: true,
        convention: result.convention,
        message: result.message,
        signLinks: result.convention.signatures
          .filter((s) => s.signToken && s.status === "en_attente")
          .map((s) => ({
            role: s.role,
            label: s.label,
            email: s.signEmail,
            link: `/stages/signer?token=${encodeURIComponent(s.signToken!)}`,
          })),
      });
    }

    if (action === "update_company_contacts") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const contactsRaw =
        body.contacts && typeof body.contacts === "object"
          ? (body.contacts as Record<string, unknown>)
          : body;
      const result = await updateCompanyContactsAfterValidation({
        convention,
        contacts: {
          tutorName: String(contactsRaw.tutorName ?? ""),
          tutorEmail: String(contactsRaw.tutorEmail ?? ""),
          tutorPhone:
            contactsRaw.tutorPhone === undefined || contactsRaw.tutorPhone === null
              ? undefined
              : String(contactsRaw.tutorPhone),
          rhExtraSigner: contactsRaw.rhExtraSigner === true,
          rhFirstName:
            contactsRaw.rhFirstName === undefined || contactsRaw.rhFirstName === null
              ? undefined
              : String(contactsRaw.rhFirstName),
          rhLastName:
            contactsRaw.rhLastName === undefined || contactsRaw.rhLastName === null
              ? undefined
              : String(contactsRaw.rhLastName),
          rhEmail:
            contactsRaw.rhEmail === undefined || contactsRaw.rhEmail === null
              ? undefined
              : String(contactsRaw.rhEmail),
        },
        byName: displayName(user),
      });
      if (!result.ok) {
        // Contacts may already be saved when only the mail resend failed.
        if (result.error.startsWith("Contacts enregistrés")) {
          const refreshed = await getStageConvention(convention.id);
          return NextResponse.json(
            {
              error: result.error,
              convention: refreshed ?? convention,
            },
            { status: 400 },
          );
        }
        return NextResponse.json({ error: result.error }, { status: 400 });
      }
      const signLinks = result.convention.signatures
        .filter((s) => s.signToken && s.status === "en_attente")
        .map((s) => ({
          role: s.role,
          label: s.label,
          email: s.signEmail,
          link: `/stages/signer?token=${encodeURIComponent(s.signToken!)}`,
        }));
      return NextResponse.json({
        success: true,
        convention: result.convention,
        signLinks,
        message: result.message,
        resentRoles: result.resentRoles,
      });
    }

    if (action === "review_schedule_change") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const approved = body.approved === true;
      const result = await reviewScheduleChangeRequest({
        convention,
        approved,
        byName: displayName(user),
        note: String(body.note ?? "").trim() || undefined,
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      const signLinks = result.convention.signatures
        .filter((s) => s.signToken && s.status === "en_attente")
        .map((s) => ({
          role: s.role,
          label: s.label,
          email: s.signEmail,
          link: `/stages/signer?token=${encodeURIComponent(s.signToken!)}`,
        }));
      return NextResponse.json({
        success: true,
        convention: result.convention,
        signLinks,
        periodAlignment: await assessConventionPeriodAlignment(result.convention),
        message: approved
          ? "Avenant appliqué — PDF régénéré ; signatures réinitialisées si nécessaire."
          : "Demande d'avenant refusée.",
      });
    }

    if (action === "propose_amendment") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const result = await proposeStaffScheduleAmendment({
        convention,
        schedule: body.schedule,
        note: String(body.note ?? "").trim() || undefined,
        byName: displayName(user),
        stagePeriodId: String(body.stagePeriodId ?? "").trim() || undefined,
        stageLabel: String(body.stageLabel ?? "").trim() || undefined,
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({
        success: true,
        convention: result.convention,
        periodAlignment: await assessConventionPeriodAlignment(result.convention),
        message:
          "Demande d'avenant envoyée aux parties (responsable légal, tuteur, direction, professeur référent) avec leurs liens.",
      });
    }

    if (action === "post_discussion_message") {
      const canPost =
        canReviewPreconvention(roles) ||
        canViewAllConventions(roles) ||
        canViewReferentConventions(roles);
      const posterEmail = user?.primaryEmailAddress?.emailAddress?.trim().toLowerCase() || "";
      if (
        !canPost ||
        !conventionVisibleToUser(
          convention,
          roles,
          posterEmail,
          gate.ctx.userId,
          canViewReferentConventions(roles)
            ? await listPrincipalClassesForUser(gate.ctx.userId)
            : [],
        )
      ) {
        return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
      }
      const result = await postStageDiscussionMessage({
        convention,
        authorRole: "secretariat",
        authorLabel: String(body.authorLabel ?? "").trim() || displayName(user),
        body: String(body.body ?? ""),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({
        success: true,
        message: result.message,
        discussionMessages: result.convention.discussion?.messages ?? [],
        convention: conventionForStaff(result.convention, roles),
      });
    }

    if (action === "resend_signature") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      if (convention.status !== "signatures_pending") {
        return NextResponse.json({ error: "Aucune signature en attente." }, { status: 400 });
      }
      const signatureId = String(body.signatureId ?? "").trim();
      const sig = convention.signatures.find((s) => s.id === signatureId);
      if (!sig || sig.status !== "en_attente") {
        return NextResponse.json({ error: "Signature introuvable ou déjà signée." }, { status: 400 });
      }
      const mail = await notifyStageSignatureRequest(convention, sig);
      return NextResponse.json({
        success: true,
        mail,
        role: sig.role,
        email: sig.signEmail,
      });
    }

    if (action === "resend_signatures") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      if (convention.status !== "signatures_pending") {
        return NextResponse.json({ error: "Aucune signature en attente." }, { status: 400 });
      }
      const mail = await notifyAllStageSignatureRequests(convention);
      return NextResponse.json({ success: true, mail });
    }

    if (action === "add_signatory") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const role = String(body.role ?? "").trim() as StageSignerRole;
      const email = String(body.email ?? "").trim();
      const name = String(body.name ?? "").trim() || undefined;
      const result = await addConventionSignatory({
        conventionId: convention.id,
        role,
        email,
        name,
        byName: displayName(user),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "remove_signatory") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const signatureId = String(body.signatureId ?? "").trim();
      if (!signatureId) {
        return NextResponse.json({ error: "signatureId requis." }, { status: 400 });
      }
      const result = await removeConventionSignatory({
        conventionId: convention.id,
        signatureId,
        byName: displayName(user),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "mark_signature_manual") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const signatureId = String(body.signatureId ?? "").trim();
      if (!signatureId) {
        return NextResponse.json({ error: "signatureId requis." }, { status: 400 });
      }
      const result = await markConventionSignatureManual({
        conventionId: convention.id,
        signatureId,
        byName: displayName(user),
        note: String(body.note ?? "").trim() || undefined,
        paperPdfBase64: String(body.paperPdfBase64 ?? "").trim() || undefined,
        paperFileName: String(body.paperFileName ?? "").trim().slice(0, 200) || undefined,
        presentOnPaperSignatureIds: Array.isArray(body.presentOnPaperSignatureIds)
          ? body.presentOnPaperSignatureIds.map((v: unknown) => String(v)).slice(0, 20)
          : undefined,
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "file_eleve_dossier") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const { fileSignedConventionToEleveDossier } = await import(
        "@/app/lib/stage-eleve-dossier-filing"
      );
      const result = await fileSignedConventionToEleveDossier(convention, displayName(user));
      if (!result.ok) {
        return NextResponse.json({ error: result.error }, { status: 400 });
      }
      return NextResponse.json({
        success: true,
        convention: result.convention,
        eleveDossier: {
          eleveId: result.eleveId,
          documentId: result.documentId,
          dossierUrl: `/eleves/dossier/${result.eleveId}`,
        },
      });
    }

    if (action === "admin_refuse") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const { refuseStageConvention } = await import("@/app/lib/stage-workflow");
      const result = await refuseStageConvention({
        conventionId: id,
        by: gate.ctx.userId,
        byName: displayName(user),
        reason: String(body.reason ?? ""),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    if (action === "cancel") {
      if (!canReviewPreconvention(roles)) {
        return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
      }
      const { cancelStageConvention } = await import("@/app/lib/stage-workflow");
      const result = await cancelStageConvention({
        conventionId: id,
        byName: displayName(user),
        note: String(body.note ?? "").trim() || undefined,
        confirmWord: String(body.confirm ?? body.confirmWord ?? ""),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({ success: true, convention: result.convention });
    }

    return NextResponse.json({ error: "Action inconnue." }, { status: 400 });
  } catch (error) {
    return NextResponse.json({ error: String(error) }, { status: 500 });
  }
}
