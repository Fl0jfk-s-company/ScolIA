import { NextResponse } from "next/server";
import { z } from "zod";
import { requireModule } from "@/app/lib/intranet-auth";
import { getPartenariatDocumentUrl } from "@/app/lib/partenariats-db";

type Ctx = { params: Promise<{ offreId: string; inscriptionId: string }> };

/** Redirige vers un lien court d’un document déposé par la famille, après contrôle des droits. */
export async function GET(req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId, inscriptionId } = await ctx.params;
    const docId = new URL(req.url).searchParams.get("doc") || "";
    const ids = z.tuple([z.string().uuid(), z.string().uuid(), z.string().regex(/^[a-z0-9_-]{1,60}$/i)]);
    if (!ids.safeParse([offreId, inscriptionId, docId]).success) {
      return NextResponse.json({ error: "Document introuvable." }, { status: 404 });
    }
    const url = await getPartenariatDocumentUrl(offreId, inscriptionId, docId);
    if (!url) return NextResponse.json({ error: "Document introuvable." }, { status: 404 });
    const res = NextResponse.redirect(url, 302);
    res.headers.set("Cache-Control", "no-store");
    return res;
  } catch (e) {
    console.error("[partenariats/document]", e);
    return NextResponse.json({ error: "Document indisponible." }, { status: 500 });
  }
}
