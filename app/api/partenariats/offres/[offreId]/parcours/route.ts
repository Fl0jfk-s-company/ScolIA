import { NextResponse } from "next/server";
import { z } from "zod";
import { requireModule } from "@/app/lib/intranet-auth";
import { getPartenariatOffreById, requireEtabId } from "@/app/lib/partenariats-db";
import { notifyFamilies } from "@/app/lib/partenariats-mail";
import {
  createEtape,
  deleteEtape,
  generatePartnerLink,
  getInscriptionRecipient,
  issueFamilyLink,
  listCreneauxAdmin,
  listEtapes,
  listValidatedRecipients,
  revokePartnerLink,
  setCurrentEtape,
  updateEtape,
} from "@/app/lib/partenariats-parcours-db";
import { CreneauActionSchema, runCreneauAction } from "@/app/lib/partenariats-creneau-actions";

type Ctx = { params: Promise<{ offreId: string }> };

/** Calendrier commun + créneaux (avec élèves placés) d’une offre. */
export async function GET(_req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId } = await ctx.params;
    const offre = await getPartenariatOffreById(offreId);
    if (!offre) return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    const [etapes, creneaux] = await Promise.all([listEtapes(offreId), listCreneauxAdmin(offreId)]);
    return NextResponse.json({ etapes, creneaux, currentEtapeId: offre.currentEtapeId });
  } catch (e) {
    console.error("[partenariats/parcours]", e);
    return NextResponse.json({ error: "Chargement impossible." }, { status: 500 });
  }
}

const EtapeFields = {
  title: z.string().max(200).optional(),
  periodLabel: z.string().max(80).optional(),
  description: z.string().max(2000).optional(),
  sortOrder: z.number().int().optional(),
};

const OtherActions = z.discriminatedUnion("action", [
  z.object({ action: z.literal("etape_create"), ...EtapeFields }),
  z.object({ action: z.literal("etape_update"), etapeId: z.string().uuid(), ...EtapeFields }),
  z.object({ action: z.literal("etape_delete"), etapeId: z.string().uuid() }),
  z.object({
    action: z.literal("etape_current"),
    etapeId: z.string().uuid().nullable(),
    notify: z.boolean().optional(),
  }),
  z.object({ action: z.literal("partner_link_generate") }),
  z.object({ action: z.literal("partner_link_revoke") }),
  z.object({ action: z.literal("family_link_send"), inscriptionId: z.string().uuid() }),
  z.object({ action: z.literal("family_link_copy"), inscriptionId: z.string().uuid() }),
  z.object({ action: z.literal("family_link_send_all") }),
]);

export async function POST(req: Request, ctx: Ctx) {
  const gate = await requireModule("partenariats");
  if (!gate.ok) return gate.response;
  try {
    const { offreId } = await ctx.params;
    const offre = await getPartenariatOffreById(offreId);
    if (!offre) return NextResponse.json({ error: "Offre introuvable." }, { status: 404 });
    const raw = await req.json();

    const creneau = CreneauActionSchema.safeParse(raw);
    if (creneau.success) {
      const etabId = await requireEtabId();
      const r = await runCreneauAction({
        etabId,
        offre: { id: offre.id, title: offre.title, creneauxLabel: offre.creneauxLabel },
        actor: "etablissement",
        input: creneau.data,
      });
      return NextResponse.json({ ok: true, ...r });
    }

    const body = OtherActions.parse(raw);
    switch (body.action) {
      case "etape_create":
        return NextResponse.json({ ok: true, etape: await createEtape(offreId, body) });
      case "etape_update":
        return NextResponse.json({ ok: true, etape: await updateEtape(offreId, body.etapeId, body) });
      case "etape_delete":
        await deleteEtape(offreId, body.etapeId);
        return NextResponse.json({ ok: true });
      case "etape_current": {
        const { etape, recipients, offreTitle } = await setCurrentEtape(offreId, body.etapeId);
        let notified = 0;
        if (body.notify && etape) {
          const r = await notifyFamilies(recipients, offreTitle, {
            kind: "etape",
            etapeTitle: etape.title,
            etapeDescription: etape.description,
          });
          notified = r.sent;
        }
        return NextResponse.json({ ok: true, notified });
      }
      case "partner_link_generate":
        return NextResponse.json({ ok: true, url: await generatePartnerLink(offreId) });
      case "partner_link_revoke":
        await revokePartnerLink(offreId);
        return NextResponse.json({ ok: true });
      case "family_link_send": {
        const recipient = await getInscriptionRecipient(offreId, body.inscriptionId);
        if (!recipient) return NextResponse.json({ error: "Inscription introuvable." }, { status: 404 });
        const r = await notifyFamilies([recipient], offre.title, { kind: "lien" });
        if (!r.sent) return NextResponse.json({ error: "E-mail non envoyé." }, { status: 502 });
        return NextResponse.json({ ok: true, notified: r.sent });
      }
      case "family_link_send_all": {
        const recipients = await listValidatedRecipients(offreId);
        if (recipients.length === 0) {
          return NextResponse.json({ error: "Aucune famille validée avec un e-mail." }, { status: 400 });
        }
        const r = await notifyFamilies(recipients, offre.title, { kind: "lien" });
        return NextResponse.json({ ok: true, notified: r.sent, total: recipients.length });
      }
      case "family_link_copy": {
        const recipient = await getInscriptionRecipient(offreId, body.inscriptionId);
        if (!recipient) return NextResponse.json({ error: "Inscription introuvable." }, { status: 404 });
        return NextResponse.json({ ok: true, url: await issueFamilyLink(body.inscriptionId) });
      }
    }
  } catch (e) {
    if (e instanceof z.ZodError) {
      return NextResponse.json({ error: e.issues[0]?.message || "Données invalides." }, { status: 400 });
    }
    const msg = e instanceof Error ? e.message : String(e);
    return NextResponse.json({ error: msg }, { status: 400 });
  }
}
