import { NextResponse } from "next/server";
import { requireModule } from "@/app/lib/intranet-auth";
import { listPartenariatStaff } from "@/app/lib/partenariats-staff";

/** Personnel de l’établissement (nom + e-mail) pour choisir qui reçoit les alertes d’inscription. */
export async function GET() {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    return NextResponse.json({ members: await listPartenariatStaff() });
  } catch (e) {
    console.error("[partenariats/personnel]", e);
    return NextResponse.json({ error: "Chargement impossible." }, { status: 500 });
  }
}
