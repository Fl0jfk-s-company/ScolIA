import { safeCurrentUser } from "@/app/lib/intranet-session";
import { NextResponse } from "next/server";

import { intranetRolesFromMetadata } from "@/app/lib/intranet-roles";
import { requireAuth } from "@/app/lib/intranet-auth";
import {
  canCreateConventionAsStaff,
  canCreateOffer,
  canReviewPreconvention,
  canBrowseStageConventions,
  canViewAllConventions,
  canViewReferentConventions,
} from "@/app/lib/stage-access";
import { conventionForStaff } from "@/app/lib/stage-convention-access";
import { ensureStageYearAutoPurge } from "@/app/lib/stage-auto-purge";
import { conventionVisibleToUser } from "@/app/lib/stage-referent";
import { conventionMatchesStageSecteurs, resolveStageViewerSecteurs } from "@/app/lib/stage-sector-scope";
import { ensureConventionReferent, listPrincipalClassesForUser } from "@/app/lib/stage-referents-config";
import {
  getStageWatchersConfig,
  listWatcherAssignmentsForUser,
} from "@/app/lib/stage-watchers-config";
import { defaultStageSchedule } from "@/app/lib/stage-schedule";
import {
  ensureStudentAccessToken,
  normalizeConventionInput,
} from "@/app/lib/stage-workflow";
import {
  getStageConvention,
  getStageOffer,
  listConventionsForDossier,
  saveStageConvention,
} from "@/app/lib/stage-storage";
import { loadActiveStageConventions } from "@/app/lib/stage-convention-load";
import {
  currentStageSchoolYear,
  stageUid,
  studentDossierKey,
  type StageConvention,
} from "@/app/lib/stage-types";

function displayName(user: Awaited<ReturnType<typeof safeCurrentUser>>) {
  const first = user?.firstName?.trim() || "";
  const last = user?.lastName?.trim() || "";
  return `${first} ${last}`.trim() || "Utilisateur";
}

export async function GET(req: Request) {
  try {
    const gate = await requireAuth();
    if (!gate.ok) return gate.response;

    await ensureStageYearAutoPurge();

    const user = await safeCurrentUser();
    const roles = intranetRolesFromMetadata(user?.publicMetadata);
    const { searchParams } = new URL(req.url);
    const dossier = searchParams.get("dossier");

    if (dossier === "1" && searchParams.get("firstName") && searchParams.get("lastName") && searchParams.get("className")) {
      if (!canBrowseStageConventions(roles)) {
        return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
      }
      const conventions = await listConventionsForDossier({
        firstName: searchParams.get("firstName")!,
        lastName: searchParams.get("lastName")!,
        className: searchParams.get("className")!,
      });
      return NextResponse.json({
        dossierKey: studentDossierKey({
          firstName: searchParams.get("firstName")!,
          lastName: searchParams.get("lastName")!,
          className: searchParams.get("className")!,
        }),
        conventions: conventions.map((c) => conventionForStaff(c, roles)),
      });
    }

    const watchersCfg = await getStageWatchersConfig(currentStageSchoolYear());
    const watcherAssignments = listWatcherAssignmentsForUser(watchersCfg, gate.ctx.userId);

    if (
      !canBrowseStageConventions(roles) &&
      !canViewAllConventions(roles) &&
      !canViewReferentConventions(roles) &&
      !canCreateOffer(roles) &&
      watcherAssignments.length === 0
    ) {
      return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
    }

    const all = await loadActiveStageConventions();
    const userEmail = user?.primaryEmailAddress?.emailAddress?.trim().toLowerCase() || "";
    const viewerSecteurs = await resolveStageViewerSecteurs(roles, gate.ctx.userId);
    const principalClassNames = canViewReferentConventions(roles)
      ? await listPrincipalClassesForUser(gate.ctx.userId)
      : [];
    const conventions = all
      .filter((c) =>
        conventionVisibleToUser(
          c,
          roles,
          userEmail,
          gate.ctx.userId,
          principalClassNames,
          watcherAssignments,
        ),
      )
      .filter((c) => conventionMatchesStageSecteurs(c, viewerSecteurs));
    return NextResponse.json({
      conventions: conventions.map((c) => conventionForStaff(c, roles)),
    });
  } catch (error) {
    return NextResponse.json({ error: String(error) }, { status: 500 });
  }
}

export async function POST(req: Request) {
  try {
    const gate = await requireAuth();
    if (!gate.ok) return gate.response;

    const user = await safeCurrentUser();
    const roles = intranetRolesFromMetadata(user?.publicMetadata);
    // Les familles passent par le lien public vérifié : créer ici donnerait à un parent le
    // jeton de modification d'une convention au nom de n'importe quel élève.
    if (!canCreateConventionAsStaff(roles)) {
      return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
    }

    const body = await req.json();
    const now = new Date().toISOString();
    let convention: StageConvention = {
      id: stageUid("conv"),
      schoolYear: currentStageSchoolYear(),
      status: "draft",
      internshipKind: "pfmp",
      student: {
        firstName: "",
        lastName: "",
        className: "",
        level: "3e",
      },
      company: {
        name: "",
        address: "",
        postalCode: "",
        city: "",
        activity: "",
        tutorName: "",
        tutorEmail: "",
      },
      schedule: defaultStageSchedule("uniform_week"),
      teacherReferent: { name: "", email: "" },
      signatures: [],
      createdAt: now,
      updatedAt: now,
      createdBy: {
        role: "staff",
        userId: gate.ctx.userId,
        name: displayName(user),
      },
      history: [{ at: now, by: displayName(user), action: "CREATION" }],
    };

    if (body.offerId) {
      const offer = await getStageOffer(String(body.offerId));
      if (offer && offer.status === "approved") {
        convention.offerId = offer.id;
        convention.internshipKind = offer.kind === "job_ete" ? "job_ete" : offer.kind;
        convention.company = {
          name: offer.companyName,
          address: offer.companyAddress || "",
          siret: offer.companySiret,
          activity: offer.sector || offer.description.slice(0, 120),
          tutorName: offer.contactName,
          tutorEmail: offer.contactEmail,
          tutorPhone: offer.contactPhone,
        };
        if (offer.periodStart && offer.periodEnd) {
          convention.schedule = {
            ...convention.schedule,
            periodStart: offer.periodStart,
            periodEnd: offer.periodEnd,
          };
        }
      }
    }

    convention = normalizeConventionInput(body, convention);

    if (roles.includes("professeur") && !canReviewPreconvention(roles)) {
      const email = user?.primaryEmailAddress?.emailAddress?.trim().toLowerCase() || "";
      const name = displayName(user);
      convention.teacherReferent = {
        name: convention.teacherReferent.name?.trim() || name,
        email: convention.teacherReferent.email?.trim() || email,
        userId: gate.ctx.userId,
      };
    }

    convention = await ensureConventionReferent(convention);
    convention = await ensureStudentAccessToken(convention);
    await saveStageConvention(convention);

    return NextResponse.json({
      success: true,
      convention: conventionForStaff(convention, roles),
      studentLink: canReviewPreconvention(roles) && convention.studentAccessToken
        ? `/stages/eleve?token=${encodeURIComponent(convention.studentAccessToken)}`
        : null,
    });
  } catch (error) {
    return NextResponse.json({ error: String(error) }, { status: 500 });
  }
}
