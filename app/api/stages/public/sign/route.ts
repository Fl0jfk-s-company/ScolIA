import { NextResponse } from "next/server";
import {
  applyConventionSignature,
  canAccessStageDiscussionViaLink,
  canRequestScheduleChange,
  isStageConventionCancelled,
  postStageDiscussionMessageViaToken,
  requestCompanyDetailsChange,
  requestScheduleChange,
  requestSignConfirmCode,
  resolveSignTokenBySecureCode,
  STAGE_CANCELLED_PUBLIC_MESSAGE,
} from "@/app/lib/stage-workflow";
import {
  canRequestCompanyDetailsChange,
  describeCompanyDetailsChanges,
  pickCompanyDetails,
} from "@/app/lib/stage-company-details";
import { roleStampsPdf } from "@/app/lib/stage-pdf-sign";
import { loadReferentSignatureBytes } from "@/app/lib/stage-signature-store";
import { getSignTokenRef, getStageConvention } from "@/app/lib/stage-storage";
import {
  formatDaySlotLabel,
  formatPeriodRangeFr,
  scheduleSummary,
  STAGE_WEEKDAY_LABELS,
} from "@/app/lib/stage-schedule";
import {
  isExternalStageSignerRole,
  STAGE_SIGNER_ROLE_LABELS,
  type StageSignMethod,
} from "@/app/lib/stage-types";
import { getStageConstraintsPublicContext } from "@/app/lib/stage-constraints-config";
import { stageCycleLabel } from "@/app/lib/stage-config";
import { assessConventionPeriodAlignment } from "@/app/lib/stage-period-alignment-server";
import { buildEmergencyContacts } from "@/app/lib/stage-contacts-mask";
import { findEleveByIne } from "@/app/lib/eleves-registry";
import { loadAppConfig } from "@/app/lib/app-config";
import { clientIpFromRequest, createMemoryRateLimiter } from "@/app/lib/memory-rate-limit";

const signPublicLimiter = createMemoryRateLimiter({
  windowMs: 10 * 60 * 1000,
  max: 20,
});

const discussionLimiter = createMemoryRateLimiter({
  windowMs: 10 * 60 * 1000,
  max: 40,
});

function mapScheduleDays(convention: NonNullable<Awaited<ReturnType<typeof getStageConvention>>>) {
  return convention.schedule.days.map((day) => {
    const title = day.date
      ? new Date(`${day.date}T12:00:00`).toLocaleDateString("fr-FR", {
          weekday: "long",
          day: "numeric",
          month: "long",
        })
      : day.weekday
        ? STAGE_WEEKDAY_LABELS[day.weekday]
        : "Jour";
    let hours = "—";
    if (!day.hasLunchBreak && day.fullDayStart && day.fullDayEnd) {
      hours = `${day.fullDayStart} – ${day.fullDayEnd}`;
    } else {
      const parts: string[] = [];
      if (day.morningStart && day.morningEnd) {
        parts.push(`${day.morningStart} – ${day.morningEnd}`);
      }
      if (day.afternoonStart && day.afternoonEnd) {
        parts.push(`${day.afternoonStart} – ${day.afternoonEnd}`);
      }
      if (parts.length) hours = parts.join("  ·  ");
    }
    return {
      title,
      hours,
      label: formatDaySlotLabel(day),
    };
  });
}

export async function GET(req: Request) {
  try {
    const token = new URL(req.url).searchParams.get("token")?.trim();
    if (!token) return NextResponse.json({ error: "Jeton manquant." }, { status: 400 });

    const ref = await getSignTokenRef(token);
    if (!ref) return NextResponse.json({ error: "Lien invalide." }, { status: 404 });

    const convention = await getStageConvention(ref.conventionId);
    if (!convention) return NextResponse.json({ error: "Convention introuvable." }, { status: 404 });
    if (isStageConventionCancelled(convention)) {
      return NextResponse.json(
        {
          cancelled: true,
          error: STAGE_CANCELLED_PUBLIC_MESSAGE,
          message: STAGE_CANCELLED_PUBLIC_MESSAGE,
        },
        { status: 410 },
      );
    }

    const signature = convention.signatures.find((s) => s.id === ref.signatureId);
    if (!signature) return NextResponse.json({ error: "Signature introuvable." }, { status: 404 });

    const stampsPdf = roleStampsPdf(signature.role);
    let hasStoredReferentSignature = false;
    if (signature.role === "professeur_referent" && convention.teacherReferent.userId) {
      const stored = await loadReferentSignatureBytes(convention.teacherReferent.userId);
      hasStoredReferentSignature = Boolean(stored?.length);
    }
    if (signature.role === "professeur_principal") {
      const { resolvePrincipalSignerForClass } = await import("@/app/lib/stage-referents-config");
      const principal = await resolvePrincipalSignerForClass(
        convention.student.className,
        convention.schoolYear,
      );
      if (principal?.externalUserId) {
        const stored = await loadReferentSignatureBytes(principal.externalUserId);
        hasStoredReferentSignature = Boolean(stored?.length);
      }
    }

    const isExternal = isExternalStageSignerRole(signature.role);
    const needsDrawnSignature =
      !isExternal &&
      (signature.role === "professeur_referent" || signature.role === "professeur_principal") &&
      stampsPdf &&
      !hasStoredReferentSignature;

    const scheduleDays = mapScheduleDays(convention);
    const scheduleChangePending = Boolean(convention.scheduleChangeRequest);
    const companyChange = convention.companyChangeRequest;
    const canRequestSchedule =
      canRequestScheduleChange(convention, signature.role) &&
      !scheduleChangePending &&
      !companyChange;
    const isCompanySigner =
      signature.role === "tuteur_entreprise" || signature.role === "rh_entreprise";
    const canRequestCompanyChange =
      canRequestCompanyDetailsChange(convention, signature.role) &&
      !scheduleChangePending &&
      !companyChange;
    const canDiscuss = canAccessStageDiscussionViaLink(signature.role);
    const constraints = await getStageConstraintsPublicContext({
      level: convention.student.level,
      className: convention.student.className,
      schoolYear: convention.schoolYear,
    });
    const periodAlignment = await assessConventionPeriodAlignment(convention);

    const discussionOnly = new URL(req.url).searchParams.get("discussion") === "1";
    if (discussionOnly) {
      if (!canDiscuss) {
        return NextResponse.json({ error: "Accès discussion refusé." }, { status: 403 });
      }
      return NextResponse.json({
        discussionMessages: convention.discussion?.messages ?? [],
      });
    }

    // Contacts d'urgence : réservés au tuteur de stage (rôle tuteur_entreprise), jamais aux autres.
    let emergencyContacts: ReturnType<typeof buildEmergencyContacts> = null;
    if (signature.role === "tuteur_entreprise") {
      try {
        const ine = convention.ocrMeta?.matchedEleveIne?.trim();
        const [eleve, config] = await Promise.all([
          ine ? findEleveByIne(ine).catch(() => null) : Promise.resolve(null),
          loadAppConfig().catch(() => null),
        ]);
        emergencyContacts = buildEmergencyContacts({
          role: signature.role,
          parent1: {
            email:
              convention.parentSignerEmail ||
              convention.student.parent1Email ||
              convention.student.parentEmail ||
              eleve?.parent1Email ||
              eleve?.parentEmail,
            phone: eleve?.parent1Phone || eleve?.parentPhone,
          },
          parent2: {
            email:
              convention.parent2SignerEmail || convention.student.parent2Email || eleve?.parent2Email,
            phone: eleve?.parent2Phone,
          },
          school: { phone: config?.identity.phone?.display || config?.identity.phone?.tel },
        });
      } catch (error) {
        console.error("[stages/public/sign] emergency contacts failed", error);
      }
    }

    return NextResponse.json({
      ...(emergencyContacts ? { emergencyContacts } : {}),
      convention: {
        id: convention.id,
        studentName: `${convention.student.firstName} ${convention.student.lastName}`.trim(),
        className: convention.student.className,
        dateNaissance: convention.student.dateNaissance || null,
        companyName: convention.company.name,
        period: `${convention.schedule.periodStart} → ${convention.schedule.periodEnd}`,
        periodLabel: formatPeriodRangeFr(
          convention.schedule.periodStart,
          convention.schedule.periodEnd,
        ),
        scheduleSummary: scheduleSummary(convention.schedule),
        scheduleDays,
        schedule: convention.schedule,
        hasPdf: Boolean(convention.uploadedPdf?.s3Key),
      },
      periodAlignment,
      scheduleConstraints: {
        cycle: constraints.cycle,
        cycleLabel: stageCycleLabel(constraints.cycle),
        rules: constraints.rules,
        blockedPeriods: constraints.blockedPeriods,
      },
      signature: {
        role: signature.role,
        roleLabel: STAGE_SIGNER_ROLE_LABELS[signature.role],
        label: signature.label,
        status: signature.status,
        signedAt: signature.signedAt,
        signedBy: signature.signedBy,
        reviewStatus: signature.reviewStatus,
        signMethod: signature.signMethod,
        paperPendingSince: signature.paperSubmission?.receivedAt ?? null,
      },
      isExternalSigner: isExternal,
      stampsPdf,
      needsDrawnSignature,
      hasStoredReferentSignature,
      canRequestScheduleChange: canRequestSchedule,
      canRequestCompanyChange,
      companyDetails: isCompanySigner ? pickCompanyDetails(convention.company) : null,
      companyChangeRequest: companyChange
        ? {
            requestedByLabel: companyChange.requestedByLabel,
            summary: describeCompanyDetailsChanges(companyChange.previous, companyChange.requested),
          }
        : null,
      canDiscuss,
      discussionMessages: canDiscuss ? (convention.discussion?.messages ?? []) : [],
      scheduleChangeRequest: convention.scheduleChangeRequest
        ? {
            requestedAt: convention.scheduleChangeRequest.requestedAt,
            note: convention.scheduleChangeRequest.note,
            requestedByLabel: convention.scheduleChangeRequest.requestedByLabel,
            source: convention.scheduleChangeRequest.source,
            previousPeriodLabel: formatPeriodRangeFr(
              convention.scheduleChangeRequest.previousSchedule.periodStart,
              convention.scheduleChangeRequest.previousSchedule.periodEnd,
            ),
            requestedPeriodLabel: formatPeriodRangeFr(
              convention.scheduleChangeRequest.requestedSchedule.periodStart,
              convention.scheduleChangeRequest.requestedSchedule.periodEnd,
            ),
            requestedScheduleSummary: scheduleSummary(
              convention.scheduleChangeRequest.requestedSchedule,
            ),
            requestedSchedule: convention.scheduleChangeRequest.requestedSchedule,
            previousSchedule: convention.scheduleChangeRequest.previousSchedule,
          }
        : null,
      signingSuspended: scheduleChangePending || Boolean(companyChange),
      pdfUrl: convention.uploadedPdf?.s3Key
        ? `/api/stages/public/sign/pdf?token=${encodeURIComponent(token)}`
        : null,
      pdfDownloadUrl: convention.uploadedPdf?.s3Key
        ? `/api/stages/public/sign/pdf?token=${encodeURIComponent(token)}&download=1`
        : null,
    });
  } catch (error) {
    console.error("[stages/public/sign] unexpected error", error);
    return NextResponse.json(
      { error: "Une erreur est survenue. Réessayez dans quelques minutes." },
      { status: 500 },
    );
  }
}

export async function POST(req: Request) {
  try {
    if (!(await signPublicLimiter.allow(clientIpFromRequest(req)))) {
      return NextResponse.json(
        { error: "Trop de tentatives. Réessayez dans quelques minutes." },
        { status: 429 },
      );
    }

    const body = await req.json();
    const action = String(body.action ?? "sign");

    if (action === "resolve_code") {
      const email = String(body.email ?? "").trim();
      const code = String(body.code ?? "").trim();
      const token = await resolveSignTokenBySecureCode(email, code);
      if (!token) {
        return NextResponse.json({ error: "E-mail ou code incorrect." }, { status: 404 });
      }
      return NextResponse.json({ token });
    }

    if (action === "request_confirm_code") {
      const token = String(body.token ?? "").trim();
      if (!token) return NextResponse.json({ error: "Jeton manquant." }, { status: 400 });
      const result = await requestSignConfirmCode(token);
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      if (!result.sent) {
        return NextResponse.json(
          {
            error:
              result.reason === "smtp"
                ? "Envoi e-mail indisponible (SMTP non configuré)."
                : "Impossible d'envoyer le code par e-mail.",
          },
          { status: 502 },
        );
      }
      return NextResponse.json({ success: true, sent: true });
    }

    if (action === "request_schedule_change") {
      const token = String(body.token ?? "").trim();
      if (!token) return NextResponse.json({ error: "Jeton manquant." }, { status: 400 });
      const result = await requestScheduleChange({
        token,
        schedule: body.schedule,
        note: String(body.note ?? "").trim() || undefined,
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({
        success: true,
        message:
          "Demande d'avenant envoyée. Les signatures sont suspendues jusqu'à validation de l'établissement.",
        scheduleChangeRequest: result.convention.scheduleChangeRequest ?? null,
      });
    }

    if (action === "request_company_change") {
      const token = String(body.token ?? "").trim();
      if (!token) return NextResponse.json({ error: "Jeton manquant." }, { status: 400 });
      const result = await requestCompanyDetailsChange({
        token,
        details: body.details,
        note: String(body.note ?? "").trim() || undefined,
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({
        success: true,
        message:
          "Correction envoyée à l'établissement. Les signatures sont suspendues jusqu'à sa validation.",
      });
    }

    if (action === "post_discussion_message") {
      if (!(await discussionLimiter.allow(clientIpFromRequest(req)))) {
        return NextResponse.json(
          { error: "Trop de messages. Réessayez dans quelques minutes." },
          { status: 429 },
        );
      }
      const token = String(body.token ?? "").trim();
      if (!token) return NextResponse.json({ error: "Jeton manquant." }, { status: 400 });
      const result = await postStageDiscussionMessageViaToken({
        token,
        body: String(body.body ?? ""),
      });
      if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
      return NextResponse.json({
        success: true,
        message: result.message,
        discussionMessages: result.convention.discussion?.messages ?? [],
      });
    }

    const token = String(body.token ?? "").trim();
    const signerName = String(body.signerName ?? "").trim();
    const signaturePngBase64 = String(body.signaturePngBase64 ?? "").trim() || undefined;
    const paperPdfBase64 = String(body.paperPdfBase64 ?? "").trim() || undefined;
    const paperFileName = String(body.paperFileName ?? "").trim() || undefined;
    const confirmCode = String(body.confirmCode ?? "").trim() || undefined;
    const signMethod = String(body.signMethod ?? "").trim() as StageSignMethod | "";
    if (!token) return NextResponse.json({ error: "Jeton manquant." }, { status: 400 });

    const result = await applyConventionSignature({
      token,
      signerName,
      signaturePngBase64,
      paperPdfBase64,
      paperFileName,
      confirmCode,
      signMethod: signMethod || undefined,
    });
    if (!result.ok) return NextResponse.json({ error: result.error }, { status: 400 });
    return NextResponse.json({
      success: true,
      paperPending: Boolean(
        result.convention.signatures.find((s) => s.signToken === token)?.paperSubmission,
      ),
      status: result.convention.status,
      reviewStatus: result.convention.signatures.find((s) => s.signToken === token)?.reviewStatus,
    });
  } catch (error) {
    console.error("[stages/public/sign] unexpected error", error);
    return NextResponse.json(
      { error: "Une erreur est survenue. Réessayez dans quelques minutes." },
      { status: 500 },
    );
  }
}
