import { after, NextResponse } from "next/server";
import { z } from "zod";
import { requireModule } from "@/app/lib/intranet-auth";
import { isOrgAdminFromAppUser } from "@/app/lib/auth-roles-db";
import { canManagePortesOuvertesParametrage } from "@/app/lib/portes-ouvertes-access";
import {
  buildAvisMailHtml,
  claimAvisRecipients,
  getAvisOverview,
  loadAvisBranding,
  sendClaimedAvisMails,
} from "@/app/lib/portes-ouvertes-avis";
import { getTenant, getTenantAppUrl, runWithTenant } from "@/app/lib/tenant-context";

/** Mail de suivi (note 0–10) envoyé à la main depuis une session archivée. */
const NO_STORE = { "Cache-Control": "private, no-store, max-age=0" };
const json = (body: unknown, status = 200) => NextResponse.json(body, { status, headers: NO_STORE });

const PostSchema = z.object({
  archiveId: z.string().uuid(),
  audience: z.enum(["venus", "tous", "absents"]),
  /** Garde-fou : confirmation explicite côté écran. */
  confirm: z.literal(true),
});

export async function GET(req: Request) {
  const gate = await requireModule("evenements");
  if (!gate.ok) return gate.response;
  const url = new URL(req.url);
  const id = url.searchParams.get("id") || "";
  if (!z.string().uuid().safeParse(id).success) return json({ error: "Archive manquante." }, 400);
  try {
    const preview = url.searchParams.get("preview");
    if (preview === "note" || preview === "absent") {
      const overview = await getAvisOverview(id);
      if (!overview) return json({ error: "Archive introuvable." }, 404);
      const baseUrl = await getTenantAppUrl();
      const html = buildAvisMailHtml({
        kind: preview,
        firstName: "Camille",
        lastName: "Martin",
        title: overview.title,
        branding: await loadAvisBranding(baseUrl),
        rateBaseUrl: null,
      });
      return json({ html });
    }
    const overview = await getAvisOverview(id);
    if (!overview) return json({ error: "Archive introuvable." }, 404);
    return json({ overview });
  } catch (e) {
    console.error("[portes-ouvertes avis GET]", e instanceof Error ? e.message : e);
    return json({ error: "Lecture impossible." }, 500);
  }
}

export async function POST(req: Request) {
  const gate = await requireModule("evenements");
  if (!gate.ok) return gate.response;
  const user = gate.ctx.user;
  if (!canManagePortesOuvertesParametrage(user.roles, isOrgAdminFromAppUser(user))) {
    return json({ error: "Droits insuffisants." }, 403);
  }
  const parsed = PostSchema.safeParse(await req.json().catch(() => null));
  if (!parsed.success) return json({ error: "Requête invalide." }, 400);
  try {
    const res = await claimAvisRecipients({
      archiveId: parsed.data.archiveId,
      audience: parsed.data.audience,
    });
    if (!res.ok) return json({ error: res.error }, res.status);
    if (res.claimed.length > 0) {
      const tenant = await getTenant();
      const baseUrl = await getTenantAppUrl();
      const actorName =
        [user.firstName, user.lastName].filter(Boolean).join(" ") || user.name || "Utilisateur";
      // Les e-mails partent après la réponse : la page répond tout de suite.
      after(() =>
        runWithTenant(tenant, () =>
          sendClaimedAvisMails({
            etabId: res.etabId,
            title: res.title,
            audience: parsed.data.audience,
            claimed: res.claimed,
            baseUrl,
            actorName,
          }),
        )
          .then((r) => console.info("[portes-ouvertes avis] envoyés", r))
          .catch((e) =>
            console.error("[portes-ouvertes avis] envoi", e instanceof Error ? e.message : "erreur"),
          ),
      );
    }
    return json({ success: true, sending: res.claimed.length });
  } catch (e) {
    console.error("[portes-ouvertes avis POST]", e instanceof Error ? e.message : e);
    return json({ error: "Envoi impossible." }, 500);
  }
}
