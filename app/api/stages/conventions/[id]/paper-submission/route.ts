import { NextResponse } from "next/server";
import { requireAuth } from "@/app/lib/intranet-auth";
import { safeCurrentUser } from "@/app/lib/intranet-session";
import { intranetRolesFromMetadata } from "@/app/lib/intranet-roles";
import { canReviewPreconvention } from "@/app/lib/stage-access";
import { getStageConvention } from "@/app/lib/stage-storage";
import { readStageObject } from "@/app/lib/stage-paper-submission";

/** Document signé en attente de vérification (secrétariat / direction). */
export async function GET(req: Request, ctx: { params: Promise<{ id: string }> }) {
  try {
    const gate = await requireAuth();
    if (!gate.ok) return gate.response;
    const user = await safeCurrentUser();
    if (!canReviewPreconvention(intranetRolesFromMetadata(user?.publicMetadata))) {
      return NextResponse.json({ error: "Réservé à l'administratif / direction." }, { status: 403 });
    }
    const { id } = await ctx.params;
    const signatureId = new URL(req.url).searchParams.get("signatureId") || "";
    const convention = await getStageConvention(id);
    const submission = convention?.signatures.find((s) => s.id === signatureId)?.paperSubmission;
    if (!submission) {
      return NextResponse.json({ error: "Aucun document en attente." }, { status: 404 });
    }
    const bytes = await readStageObject(submission.s3Key);
    return new NextResponse(Buffer.from(bytes), {
      headers: {
        "Content-Type": "application/pdf",
        "Content-Disposition": 'inline; filename="document-signe.pdf"',
        "Cache-Control": "private, no-store",
        "X-Content-Type-Options": "nosniff",
      },
    });
  } catch (error) {
    console.error("[stages] paper submission:", error);
    return NextResponse.json({ error: "Document indisponible." }, { status: 500 });
  }
}
