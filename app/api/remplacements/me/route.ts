import { NextResponse } from "next/server";
import { requireRemplacementsAccess, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { loadReglagesView } from "@/app/lib/remplacements-reglages-view";
import { isOvhSmsConfigured } from "@/app/lib/sms/ovh";

export const dynamic = "force-dynamic";

export async function GET() {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const reglages = await loadReglagesView();
    return NextResponse.json(
      {
        isAdmin: gate.actor.isAdmin,
        isGestionnaire: gate.actor.isGestionnaire,
        smsConfigured: isOvhSmsConfigured(),
        reglages,
      },
      { headers: NO_STORE },
    );
  } catch (e) {
    console.error("[remplacements/me]", e instanceof Error ? e.message : "erreur");
    return NextResponse.json({ error: "Chargement impossible." }, { status: 500, headers: NO_STORE });
  }
}
