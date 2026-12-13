import { NextResponse } from "next/server";
import { z } from "zod";
import { requireModule } from "@/app/lib/intranet-auth";
import { getPartenariatSignatureUrl } from "@/app/lib/partenariats-db";

type Ctx = { params: Promise<{ offreId: string; inscriptionId: string }> };

/** Redirige vers un lien court de la signature, après contrôle des droits. */
export async function GET(_req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId, inscriptionId } = await ctx.params;
    const ids = z.tuple([z.string().uuid(), z.string().uuid()]);
    if (!ids.safeParse([offreId, inscriptionId]).success) {
      return NextResponse.json({ error: "Signature introuvable." }, { status: 404 });
    }
    const url = await getPartenariatSignatureUrl(offreId, inscriptionId);
    if (!url) {
      return NextResponse.json({ error: "Signature introuvable." }, { status: 404 });
    }
    const res = NextResponse.redirect(url, 302);
    res.headers.set("Cache-Control", "no-store");
    return res;
  } catch (e) {
    console.error("[partenariats/signature]", e);
    return NextResponse.json({ error: "Signature indisponible." }, { status: 500 });
  }
}
