import { NextResponse } from "next/server";
import { z } from "zod";
import { getPartenariatOffreBySlug } from "@/app/lib/partenariats-db";
import { readFamilleSession } from "@/app/lib/partenariats-famille-acces";
import {
  InscriptionFamilleError,
  submitFamilleInscriptions,
  type FamilleInscriptionFile,
} from "@/app/lib/partenariats-inscription-famille";
import { notifyPartenariatInscription } from "@/app/lib/partenariats-mail";
import { issueFamilyLink } from "@/app/lib/partenariats-parcours-db";
import { PARTENARIAT_DOC_MAX_BYTES, PARTENARIAT_SESSION_HEADER } from "@/app/lib/partenariats-types";

export const runtime = "nodejs";
export const maxDuration = 60;

const DataSchema = z.object({
  eleveIds: z.array(z.string().uuid()).min(1).max(10),
  parentFirstName: z.string().max(80),
  parentLastName: z.string().max(80),
  parentPhone: z.string().max(40).optional(),
  answers: z.record(z.string(), z.string().max(2000)).optional(),
  engagementAccepted: z.boolean(),
  signatureDataUrl: z.string().max(3_000_000).nullable().optional(),
});

type Ctx = { params: Promise<{ slug: string }> };

/** Inscription par une famille dont l’e-mail a été vérifié par code (multipart : data + fichiers). */
export async function POST(req: Request, ctx: Ctx) {
  try {
    const { slug } = await ctx.params;
    const offre = await getPartenariatOffreBySlug(slug);
    if (!offre || !offre.enabled) return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    const session = await readFamilleSession({
      offreId: offre.id,
      token: req.headers.get(PARTENARIAT_SESSION_HEADER),
    });
    if (!session) {
      return NextResponse.json({ error: "Session expirée. Demandez un nouveau code." }, { status: 401 });
    }

    const form = await req.formData();
    const data = DataSchema.parse(JSON.parse(String(form.get("data") || "{}")));
    const files: FamilleInscriptionFile[] = [];
    let total = 0;
    for (const [name, value] of form.entries()) {
      if (!name.startsWith("doc:") || !(value instanceof File)) continue;
      if (value.size > PARTENARIAT_DOC_MAX_BYTES) {
        return NextResponse.json({ error: `« ${value.name} » dépasse 10 Mo.` }, { status: 400 });
      }
      total += value.size;
      if (total > 40 * 1024 * 1024) {
        return NextResponse.json({ error: "Documents trop lourds au total (40 Mo maximum)." }, { status: 400 });
      }
      files.push({
        docId: name.slice(4),
        fileName: value.name || "document",
        contentType: (value.type || "").toLowerCase(),
        buffer: Buffer.from(await value.arrayBuffer()),
      });
    }

    const inscriptions = await submitFamilleInscriptions(session, offre, {
      eleveIds: data.eleveIds,
      parentFirstName: data.parentFirstName,
      parentLastName: data.parentLastName,
      parentPhone: data.parentPhone || "",
      answers: data.answers || {},
      files,
      engagementAccepted: data.engagementAccepted,
      signatureDataUrl: data.signatureDataUrl ?? null,
    });

    const dossiers: Array<{ prenom: string; url: string | null }> = [];
    for (const inscription of inscriptions) {
      let dossierLink: string | null = null;
      try {
        dossierLink = await issueFamilyLink(inscription.id);
      } catch (e) {
        console.error("[partenariats/inscrire] lien dossier", e);
      }
      dossiers.push({ prenom: inscription.eleveFirstName, url: dossierLink });
      void notifyPartenariatInscription({ offre, inscription, dossierLink });
    }
    return NextResponse.json({ success: true, dossiers }, { status: 201 });
  } catch (e) {
    if (e instanceof z.ZodError || e instanceof SyntaxError) {
      return NextResponse.json({ error: "Données invalides." }, { status: 400 });
    }
    if (e instanceof InscriptionFamilleError) {
      return NextResponse.json({ error: e.message }, { status: 400 });
    }
    console.error("[partenariats/inscrire]", e);
    return NextResponse.json({ error: "Inscription impossible pour le moment." }, { status: 500 });
  }
}
