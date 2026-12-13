import "server-only";

/**
 * Actions sur les créneaux partagées par l’établissement et le partenaire,
 * avec l’e-mail aux familles concernées.
 */
import { z } from "zod";
import {
  assignInscriptionFor,
  cancelCreneauFor,
  createCreneauFor,
  updateCreneauFor,
} from "@/app/lib/partenariats-parcours-db";
import { formatWhenParis, notifyFamilies } from "@/app/lib/partenariats-mail";

const isoDate = z.string().min(1).max(40);

export const CreneauActionSchema = z.discriminatedUnion("action", [
  z.object({
    action: z.literal("creneau_create"),
    startsAt: isoDate,
    endsAt: isoDate.nullable().optional(),
    places: z.number().int().min(1).max(500),
    location: z.string().max(300).optional(),
    notes: z.string().max(1000).optional(),
  }),
  z.object({
    action: z.literal("creneau_update"),
    creneauId: z.string().uuid(),
    startsAt: isoDate.optional(),
    endsAt: isoDate.nullable().optional(),
    places: z.number().int().min(1).max(500).optional(),
    location: z.string().max(300).optional(),
    notes: z.string().max(1000).optional(),
  }),
  z.object({
    action: z.literal("creneau_cancel"),
    creneauId: z.string().uuid(),
    reason: z.string().max(500).optional(),
  }),
  z.object({
    action: z.literal("placer"),
    inscriptionId: z.string().uuid(),
    /** null = retirer l’élève de son créneau (établissement seulement). */
    creneauId: z.string().uuid().nullable(),
    notify: z.boolean().optional(),
  }),
]);

export type CreneauAction = z.infer<typeof CreneauActionSchema>;

export async function runCreneauAction(opts: {
  etabId: string;
  offre: { id: string; title: string; creneauxLabel: string | null };
  actor: "partenaire" | "etablissement";
  input: CreneauAction;
}): Promise<{ notified: number }> {
  const { etabId, offre, actor, input } = opts;
  const label = offre.creneauxLabel || "Créneau";
  switch (input.action) {
    case "creneau_create":
      await createCreneauFor(etabId, offre.id, input, actor);
      return { notified: 0 };
    case "creneau_update": {
      const { recipients, creneau } = await updateCreneauFor(etabId, offre.id, input.creneauId, input);
      const r = await notifyFamilies(recipients, offre.title, {
        kind: "creneau_modifie",
        creneauxLabel: label,
        when: formatWhenParis(creneau.startsAt),
      });
      return { notified: r.sent };
    }
    case "creneau_cancel": {
      const { recipients, creneau } = await cancelCreneauFor(
        etabId,
        offre.id,
        input.creneauId,
        input.reason || "",
      );
      const r = await notifyFamilies(recipients, offre.title, {
        kind: "creneau_annule",
        creneauxLabel: label,
        when: formatWhenParis(creneau.startsAt),
        reason: input.reason || "",
      });
      return { notified: r.sent };
    }
    case "placer": {
      if (actor === "partenaire" && input.creneauId === null) {
        throw new Error("Le partenaire déplace un élève vers un autre créneau, sans le retirer.");
      }
      const { recipient, creneau, changed } = await assignInscriptionFor(
        etabId,
        offre.id,
        input.inscriptionId,
        input.creneauId,
        actor,
      );
      // Seul l’établissement peut placer sans prévenir ; un déplacement par le partenaire est toujours annoncé.
      if (!changed || !creneau || (actor === "etablissement" && input.notify === false)) {
        return { notified: 0 };
      }
      const r = await notifyFamilies([recipient], offre.title, {
        kind: "creneau_place",
        creneauxLabel: label,
        when: formatWhenParis(creneau.startsAt),
      });
      return { notified: r.sent };
    }
  }
}
