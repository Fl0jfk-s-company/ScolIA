import { NextResponse } from "next/server";
import { z } from "zod";
import { requireModule } from "@/app/lib/intranet-auth";
import {
  getPartenariatOffreById,
  listPartenariatInscriptions,
  updatePartenariatInscriptionStatus,
} from "@/app/lib/partenariats-db";
import { notifyFamilies } from "@/app/lib/partenariats-mail";
import {
  getInscriptionRecipient,
  updateInscriptionSuivi,
} from "@/app/lib/partenariats-parcours-db";
import {
  PARTENARIAT_INSCRIPTION_STATUSES,
  PARTENARIAT_PAYMENT_STATUSES,
  PARTENARIAT_REFUND_STATUSES,
  type PartenariatInscriptionRecord,
} from "@/app/lib/partenariats-types";

type Ctx = { params: Promise<{ offreId: string }> };

export async function GET(_req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId } = await ctx.params;
    const inscriptions = await listPartenariatInscriptions(offreId);
    return NextResponse.json({ inscriptions });
  } catch (e) {
    return NextResponse.json({ error: String(e) }, { status: 500 });
  }
}

const PatchSchema = z.object({
  inscriptionId: z.string().uuid(),
  status: z.enum(PARTENARIAT_INSCRIPTION_STATUSES).optional(),
  adminNote: z.string().max(2000).optional(),
  paymentStatus: z.enum(PARTENARIAT_PAYMENT_STATUSES).optional(),
  refundStatus: z.enum(PARTENARIAT_REFUND_STATUSES).optional(),
  refundLabel: z.string().max(120).optional(),
  /** Prévenir la famille par e-mail (validation / refus). Oui par défaut. */
  notifyFamily: z.boolean().optional(),
});

export async function PATCH(req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId } = await ctx.params;
    const body = PatchSchema.parse(await req.json());
    const offre = await getPartenariatOffreById(offreId);
    if (!offre) return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    const recipient = await getInscriptionRecipient(offreId, body.inscriptionId);
    if (!recipient) return NextResponse.json({ error: "Inscription introuvable." }, { status: 404 });

    let inscription: PartenariatInscriptionRecord | null = null;
    if (
      body.paymentStatus !== undefined ||
      body.refundStatus !== undefined ||
      body.refundLabel !== undefined
    ) {
      inscription = await updateInscriptionSuivi(offreId, body.inscriptionId, body);
    }
    let familyMail: { sent: number; failed: number } | null = null;
    if (body.status !== undefined) {
      const before = recipient.status;
      inscription = await updatePartenariatInscriptionStatus(
        body.inscriptionId,
        body.status,
        body.adminNote,
      );
      if (
        body.notifyFamily !== false &&
        body.status !== before &&
        (body.status === "validee" || body.status === "refusee")
      ) {
        familyMail = await notifyFamilies([recipient], offre.title, { kind: body.status });
      }
    }
    return NextResponse.json({ inscription, familyMail });
  } catch (e) {
    if (e instanceof z.ZodError) {
      return NextResponse.json(
        { error: e.issues[0]?.message || "Données invalides." },
        { status: 400 },
      );
    }
    const msg = e instanceof Error ? e.message : String(e);
    return NextResponse.json({ error: msg }, { status: 400 });
  }
}
