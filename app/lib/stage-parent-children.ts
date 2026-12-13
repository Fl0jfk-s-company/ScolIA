import "server-only";
import { resolveCurrentEtablissementId } from "@/app/lib/ent-core-db";
import { buildFamillePortailData } from "@/app/lib/famille-auth";
import { conventionBelongsToChildren } from "@/app/lib/stage-convention-access";
import type { StageConvention } from "@/app/lib/stage-types";

/**
 * Le compte est-il responsable de l'élève de cette convention (mêmes rattachements que
 * l'espace famille) ? Au moindre doute : non.
 */
export async function isParentOfConventionStudent(
  convention: StageConvention,
  userId: string,
  userEmail: string,
): Promise<boolean> {
  const etablissementId = await resolveCurrentEtablissementId();
  if (!etablissementId) return false;
  const { enfants } = await buildFamillePortailData(etablissementId, userId, userEmail);
  return conventionBelongsToChildren(convention, enfants);
}
