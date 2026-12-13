import { safeCurrentUser } from "@/app/lib/intranet-session";
import { NextResponse } from "next/server";

import { intranetRolesFromMetadata } from "@/app/lib/intranet-roles";
import { requireAuth } from "@/app/lib/intranet-auth";
import {
  canBrowseStageConventions,
  canViewReferentConventions,
} from "@/app/lib/stage-access";
import { conventionVisibleToUser } from "@/app/lib/stage-referent";
import { listPrincipalClassesForUser } from "@/app/lib/stage-referents-config";
import { buildFreshConventionPdfDownload, readConventionPdf } from "@/app/lib/stage-pdf-store";
import { isParentOfConventionStudent } from "@/app/lib/stage-parent-children";
import { getStageConvention } from "@/app/lib/stage-storage";

export async function GET(_req: Request, ctx: { params: Promise<{ id: string }> }) {
  try {
    const gate = await requireAuth();
    if (!gate.ok) return gate.response;

    const user = await safeCurrentUser();
    const roles = intranetRolesFromMetadata(user?.publicMetadata);
    if (
      !canBrowseStageConventions(roles) &&
      !canViewReferentConventions(roles) &&
      !roles.includes("parent")
    ) {
      return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
    }

    const { id } = await ctx.params;
    const convention = await getStageConvention(id);
    if (!convention) return NextResponse.json({ error: "Convention introuvable." }, { status: 404 });

    let familyView = false;
    if (!canBrowseStageConventions(roles)) {
      const userEmail = user?.primaryEmailAddress?.emailAddress?.trim().toLowerCase() || "";
      const principalClassNames = canViewReferentConventions(roles)
        ? await listPrincipalClassesForUser(gate.ctx.userId)
        : [];
      if (
        !conventionVisibleToUser(
          convention,
          roles,
          userEmail,
          gate.ctx.userId,
          principalClassNames,
        )
      ) {
        // Un parent : uniquement la convention de son enfant, sans rien modifier.
        familyView =
          roles.includes("parent") &&
          (await isParentOfConventionStudent(convention, gate.ctx.userId, userEmail));
        if (!familyView) {
          return NextResponse.json({ error: "Accès réservé." }, { status: 403 });
        }
      }
    }

    const { bytes, fileName } = familyView
      ? await readConventionPdf(convention)
      : await buildFreshConventionPdfDownload(convention);

    return new NextResponse(Buffer.from(bytes), {
      status: 200,
      headers: {
        "Content-Type": "application/pdf",
        "Content-Disposition": `attachment; filename="${fileName}"`,
        "Cache-Control": "no-store",
      },
    });
  } catch (error) {
    return NextResponse.json({ error: String(error) }, { status: 500 });
  }
}
