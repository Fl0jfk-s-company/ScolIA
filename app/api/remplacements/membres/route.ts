import { NextResponse } from "next/server";
import { requireRemplacementsAccess, REMPLACEMENTS_NO_STORE as NO_STORE } from "@/app/lib/remplacements-auth";
import { listDirectoryMembers } from "@/app/lib/directory-members";

export const dynamic = "force-dynamic";

export async function GET() {
  const gate = await requireRemplacementsAccess("staff");
  if (!gate.ok) return gate.response;
  try {
    const rows = await listDirectoryMembers();
    const membres = rows
      .filter((m) => !m.pending && m.externalUserId)
      .map((m) => ({
        userId: m.externalUserId,
        displayName: m.displayName?.trim() || `${m.firstName ?? ""} ${m.lastName ?? ""}`.trim() || m.email,
        email: m.email,
      }))
      .sort((a, b) => a.displayName.localeCompare(b.displayName, "fr"));
    return NextResponse.json({ membres }, { headers: NO_STORE });
  } catch (e) {
    console.error("[remplacements/membres]", e instanceof Error ? e.message : "erreur");
    return NextResponse.json({ error: "Chargement impossible." }, { status: 500, headers: NO_STORE });
  }
}
