import "server-only";

import { and, desc, eq, inArray, isNull } from "drizzle-orm";
import { formatDateSortieFromRow, isEleveActifPourListes } from "@/app/lib/eleve-actif-shared";
import { getDb } from "@/db/index";
import {
  eleve,
  eleveFoyerLink,
  eleveRegimePeriode,
  eleveScolarite,
  foyer,
} from "@/db/schema";
import { METIER_EVENT_TYPES } from "@/app/lib/eleve-core/events";
import { runEleveCoreHooks, syncStageConventionsForEleve } from "@/app/lib/eleve-core/hooks";
import {
  assertDifferentYears,
  assertIsoDate,
  EleveCoreError,
  parseScolariteStatut,
  planRegimeCutover,
  regimeAtDate,
  regimeImpliesDemiPension,
  storedRegimeLabel,
  type RegimePeriodInput,
} from "@/app/lib/eleve-core/invariants";
import { recordMetierEvent } from "@/app/lib/eleve-core/journal";
import {
  ensureAnneeScolaireByLabel,
  ensureCurrentAnneeId,
  ensureNextAnneeId,
} from "@/app/lib/eleve-core/years";

export type EleveCoreWriteOpts = {
  actorUserId?: string | null;
  skipHooks?: boolean;
};

export type EleveCoreSnapshot = {
  id: string;
  etablissementId: string;
  ine: string | null;
  nom: string;
  prenom: string;
  status: string;
  classe: string | null;
  siteId: string | null;
  anneeScolaireId: string | null;
  regime: string | null;
  scolariteId: string | null;
  prevue: {
    scolariteId: string;
    classe: string | null;
    siteId: string | null;
    anneeScolaireId: string | null;
  } | null;
};

async function emit(
  event: Parameters<typeof recordMetierEvent>[0],
  opts?: EleveCoreWriteOpts,
): Promise<void> {
  await recordMetierEvent(event);
  await runEleveCoreHooks(event, { skipHooks: opts?.skipHooks });
}

export async function getEleve(opts: {
  etablissementId: string;
  eleveId: string;
}): Promise<EleveCoreSnapshot | null> {
  const db = getDb();
  const [row] = await db
    .select({
      id: eleve.id,
      etablissementId: eleve.etablissementId,
      ine: eleve.ine,
      nom: eleve.nom,
      prenom: eleve.prenom,
      status: eleve.status,
      classePlat: eleve.classe,
      regimePlat: eleve.regime,
    })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  if (!row) return null;

  const scolarites = await db
    .select()
    .from(eleveScolarite)
    .where(
      and(
        eq(eleveScolarite.etablissementId, opts.etablissementId),
        eq(eleveScolarite.eleveId, opts.eleveId),
        inArray(eleveScolarite.statut, ["en_cours", "prevue"]),
      ),
    )
    .orderBy(desc(eleveScolarite.updatedAt));

  const enCours = scolarites.find((s) => s.statut === "en_cours") ?? null;
  const prevue = scolarites.find((s) => s.statut === "prevue") ?? null;

  let regime = storedRegimeLabel(row.regimePlat);
  if (enCours) {
    const periods = await listRegimePeriodes({
      etablissementId: opts.etablissementId,
      scolariteId: enCours.id,
    });
    const today = new Date().toISOString().slice(0, 10);
    regime = regimeAtDate(periods, today) ?? regime;
  }

  return {
    id: row.id,
    etablissementId: row.etablissementId,
    ine: row.ine,
    nom: row.nom,
    prenom: row.prenom,
    status: row.status,
    classe: enCours?.classe ?? row.classePlat,
    siteId: enCours?.siteId ?? null,
    anneeScolaireId: enCours?.anneeScolaireId ?? null,
    regime,
    scolariteId: enCours?.id ?? null,
    prevue: prevue
      ? {
          scolariteId: prevue.id,
          classe: prevue.classe,
          siteId: prevue.siteId,
          anneeScolaireId: prevue.anneeScolaireId,
        }
      : null,
  };
}

export async function listRegimePeriodes(opts: {
  etablissementId: string;
  scolariteId: string;
}): Promise<RegimePeriodInput[]> {
  const db = getDb();
  const rows = await db
    .select({
      regime: eleveRegimePeriode.regime,
      dateDebut: eleveRegimePeriode.dateDebut,
      dateFin: eleveRegimePeriode.dateFin,
    })
    .from(eleveRegimePeriode)
    .where(
      and(
        eq(eleveRegimePeriode.etablissementId, opts.etablissementId),
        eq(eleveRegimePeriode.scolariteId, opts.scolariteId),
      ),
    );
  return rows.map((r) => ({
    regime: r.regime,
    dateDebut: String(r.dateDebut),
    dateFin: r.dateFin ? String(r.dateFin) : null,
  }));
}

export async function getRegimeAtDate(opts: {
  etablissementId: string;
  eleveId: string;
  on: string;
}): Promise<string | null> {
  assertIsoDate(opts.on, "date");
  const db = getDb();
  const rows = await db
    .select({
      regime: eleveRegimePeriode.regime,
      dateDebut: eleveRegimePeriode.dateDebut,
      dateFin: eleveRegimePeriode.dateFin,
    })
    .from(eleveRegimePeriode)
    .where(
      and(
        eq(eleveRegimePeriode.etablissementId, opts.etablissementId),
        eq(eleveRegimePeriode.eleveId, opts.eleveId),
      ),
    );
  return regimeAtDate(
    rows.map((r) => ({
      regime: r.regime,
      dateDebut: String(r.dateDebut),
      dateFin: r.dateFin ? String(r.dateFin) : null,
    })),
    opts.on,
  );
}

async function findActiveSameYear(opts: {
  etablissementId: string;
  eleveId: string;
  anneeScolaireId: string;
}): Promise<{ id: string; statut: string } | null> {
  const db = getDb();
  const [row] = await db
    .select({ id: eleveScolarite.id, statut: eleveScolarite.statut })
    .from(eleveScolarite)
    .where(
      and(
        eq(eleveScolarite.etablissementId, opts.etablissementId),
        eq(eleveScolarite.eleveId, opts.eleveId),
        eq(eleveScolarite.anneeScolaireId, opts.anneeScolaireId),
        inArray(eleveScolarite.statut, ["en_cours", "prevue"]),
      ),
    )
    .limit(1);
  return row ?? null;
}

async function findEnCours(opts: {
  etablissementId: string;
  eleveId: string;
}): Promise<{
  id: string;
  classe: string | null;
  siteId: string | null;
  anneeScolaireId: string | null;
  statut: string;
  demiPension: boolean;
} | null> {
  const db = getDb();
  const [row] = await db
    .select({
      id: eleveScolarite.id,
      classe: eleveScolarite.classe,
      siteId: eleveScolarite.siteId,
      anneeScolaireId: eleveScolarite.anneeScolaireId,
      statut: eleveScolarite.statut,
      demiPension: eleveScolarite.demiPension,
    })
    .from(eleveScolarite)
    .where(
      and(
        eq(eleveScolarite.etablissementId, opts.etablissementId),
        eq(eleveScolarite.eleveId, opts.eleveId),
        eq(eleveScolarite.statut, "en_cours"),
      ),
    )
    .limit(1);
  return row ?? null;
}

async function closeEnCours(
  row: NonNullable<Awaited<ReturnType<typeof findEnCours>>>,
  opts: { etablissementId: string; eleveId: string; reason: string },
  write?: EleveCoreWriteOpts,
): Promise<void> {
  const db = getDb();
  await db
    .update(eleveScolarite)
    .set({ statut: "terminee", updatedAt: new Date() })
    .where(eq(eleveScolarite.id, row.id));
  await emit(
    {
      etablissementId: opts.etablissementId,
      type: METIER_EVENT_TYPES.SCOLARITE_CLOSED,
      aggregate: "scolarite",
      aggregateId: row.id,
      eleveId: opts.eleveId,
      payload: { reason: opts.reason, classeAvant: row.classe },
      actorUserId: write?.actorUserId,
    },
    write,
  );
}

async function elevePatchStatusIfActif(
  opts: {
    etablissementId: string;
    eleveId: string;
    eleveStatus?: string | null;
  },
): Promise<"inscrit" | undefined> {
  const db = getDb();
  const [row] = await db
    .select({ status: eleve.status, dateSortie: eleve.dateSortie })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  const status = opts.eleveStatus ?? row?.status;
  const dateSortie = formatDateSortieFromRow(row?.dateSortie);
  if (!isEleveActifPourListes({ status, dateSortie })) return undefined;
  return "inscrit";
}

/**
 * Pose / met à jour la classe de l’année (une seule `en_cours`).
 * Changement 4e B → 4e C : update de la même ligne.
 */
export async function applyClasseCourante(
  opts: {
    etablissementId: string;
    eleveId: string;
    classe: string;
    siteId?: string | null;
    anneeScolaireId?: string | null;
    etablissementPrecedent?: string | null;
    eleveStatus?: string | null;
  },
  write?: EleveCoreWriteOpts,
): Promise<{ scolariteId: string }> {
  const classe = opts.classe.trim();
  if (!classe) throw new EleveCoreError("INVALID_CLASSE", "Classe requise.");

  const db = getDb();
  const anneeId = opts.anneeScolaireId?.trim() || (await ensureCurrentAnneeId(opts.etablissementId));
  const asTerminee = opts.eleveStatus === "ancien" || opts.eleveStatus === "archive";
  const enCours = await findEnCours({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
  });
  const sameYear = await findActiveSameYear({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
    anneeScolaireId: anneeId,
  });

  if (asTerminee) {
    if (enCours) {
      await closeEnCours(
        enCours,
        { etablissementId: opts.etablissementId, eleveId: opts.eleveId, reason: "status_ancien" },
        write,
      );
    }
    return { scolariteId: enCours?.id ?? sameYear?.id ?? "" };
  }

  if (enCours && enCours.anneeScolaireId && enCours.anneeScolaireId !== anneeId) {
    await closeEnCours(
      enCours,
      {
        etablissementId: opts.etablissementId,
        eleveId: opts.eleveId,
        reason: "nouvelle_annee_en_cours",
      },
      write,
    );
  }

  const targetId =
    sameYear?.id ?? (enCours && enCours.anneeScolaireId === anneeId ? enCours.id : null);

  if (targetId) {
    const [targetRow] = await db
      .select({
        id: eleveScolarite.id,
        statut: eleveScolarite.statut,
        classe: eleveScolarite.classe,
        siteId: eleveScolarite.siteId,
      })
      .from(eleveScolarite)
      .where(eq(eleveScolarite.id, targetId))
      .limit(1);
    if (!targetRow) return { scolariteId: targetId };

    if (write?.skipHooks && targetRow.statut === "terminee") {
      return { scolariteId: targetId };
    }

    const [eleveRow] = await db
      .select({
        classe: eleve.classe,
        status: eleve.status,
        dateSortie: eleve.dateSortie,
      })
      .from(eleve)
      .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
      .limit(1);

    const dateSortie = formatDateSortieFromRow(eleveRow?.dateSortie);
    if (
      write?.skipHooks &&
      !isEleveActifPourListes({
        status: opts.eleveStatus ?? eleveRow?.status,
        dateSortie,
      })
    ) {
      return { scolariteId: targetId };
    }

    const beforeClasse = targetRow.classe;
    const fromPrevue = targetRow.statut === "prevue";
    const scolPatch: {
      statut?: string;
      classe?: string;
      siteId?: string | null;
      updatedAt?: Date;
    } = {};
    if (targetRow.statut === "prevue") scolPatch.statut = "en_cours";
    if ((targetRow.classe ?? "").trim() !== classe) scolPatch.classe = classe;
    if (
      opts.siteId !== undefined &&
      (targetRow.siteId ?? null) !== (opts.siteId ?? null)
    ) {
      scolPatch.siteId = opts.siteId ?? null;
    }

    const statusPatch = await elevePatchStatusIfActif({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
      eleveStatus: opts.eleveStatus,
    });
    const eleveClasse = (eleveRow?.classe ?? "").trim();
    const elevePatch: { classe?: string; status?: string; updatedAt?: Date } = {};
    if (eleveClasse !== classe) elevePatch.classe = classe;
    if (statusPatch && eleveRow?.status !== statusPatch) elevePatch.status = statusPatch;

    if (Object.keys(scolPatch).length === 0 && Object.keys(elevePatch).length === 0) {
      return { scolariteId: targetId };
    }

    if (Object.keys(scolPatch).length > 0) {
      scolPatch.updatedAt = new Date();
      await db.update(eleveScolarite).set(scolPatch).where(eq(eleveScolarite.id, targetId));
    }
    if (Object.keys(elevePatch).length > 0) {
      elevePatch.updatedAt = new Date();
      await db
        .update(eleve)
        .set(elevePatch)
        .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)));
    }

    if (fromPrevue) {
      await emit(
        {
          etablissementId: opts.etablissementId,
          type: METIER_EVENT_TYPES.SCOLARITE_OPENED,
          aggregate: "scolarite",
          aggregateId: targetId,
          eleveId: opts.eleveId,
          payload: { classe, from: "prevue", anneeScolaireId: anneeId },
          actorUserId: write?.actorUserId,
        },
        write,
      );
    } else if (beforeClasse !== classe) {
      await emit(
        {
          etablissementId: opts.etablissementId,
          type: METIER_EVENT_TYPES.SCOLARITE_CLASSE_CHANGED,
          aggregate: "scolarite",
          aggregateId: targetId,
          eleveId: opts.eleveId,
          payload: { before: beforeClasse, after: classe, siteId: opts.siteId ?? null },
          actorUserId: write?.actorUserId,
        },
        write,
      );
    } else if (!write?.skipHooks) {
      // Classe inchangée : on réaligne quand même les conventions de stage restées sur une ancienne classe.
      await syncStageConventionsForEleve({
        etablissementId: opts.etablissementId,
        eleveId: opts.eleveId,
        classe,
      });
    }
    return { scolariteId: targetId };
  }

  if (write?.skipHooks) {
    const [termineeRow] = await db
      .select({ id: eleveScolarite.id })
      .from(eleveScolarite)
      .where(
        and(
          eq(eleveScolarite.etablissementId, opts.etablissementId),
          eq(eleveScolarite.eleveId, opts.eleveId),
          eq(eleveScolarite.anneeScolaireId, anneeId),
          eq(eleveScolarite.statut, "terminee"),
        ),
      )
      .limit(1);
    if (termineeRow) return { scolariteId: termineeRow.id };

    const [eleveRow] = await db
      .select({ status: eleve.status, dateSortie: eleve.dateSortie })
      .from(eleve)
      .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
      .limit(1);
    const dateSortie = formatDateSortieFromRow(eleveRow?.dateSortie);
    if (
      !isEleveActifPourListes({
        status: opts.eleveStatus ?? eleveRow?.status,
        dateSortie,
      })
    ) {
      return { scolariteId: "" };
    }
  }

  const [created] = await db
    .insert(eleveScolarite)
    .values({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
      anneeScolaireId: anneeId,
      classe,
      siteId: opts.siteId ?? null,
      statut: "en_cours",
      etablissementPrecedent: opts.etablissementPrecedent ?? null,
    })
    .returning({ id: eleveScolarite.id });

  const statusPatch = await elevePatchStatusIfActif({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
    eleveStatus: opts.eleveStatus,
  });
  const eleveInsertPatch: { classe?: string; status?: string; updatedAt?: Date } = {};
  const [eleveBeforeInsert] = await db
    .select({ classe: eleve.classe, status: eleve.status })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  if ((eleveBeforeInsert?.classe ?? "").trim() !== classe) eleveInsertPatch.classe = classe;
  if (statusPatch && eleveBeforeInsert?.status !== statusPatch) eleveInsertPatch.status = statusPatch;
  if (Object.keys(eleveInsertPatch).length > 0) {
    eleveInsertPatch.updatedAt = new Date();
    await db
      .update(eleve)
      .set(eleveInsertPatch)
      .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)));
  }

  await emit(
    {
      etablissementId: opts.etablissementId,
      type: METIER_EVENT_TYPES.SCOLARITE_OPENED,
      aggregate: "scolarite",
      aggregateId: created.id,
      eleveId: opts.eleveId,
      payload: { classe, statut: "en_cours", anneeScolaireId: anneeId, siteId: opts.siteId ?? null },
      actorUserId: write?.actorUserId,
    },
    write,
  );
  return { scolariteId: created.id };
}

/** Prépare l’année suivante (autre classe / autre site du groupe). Ne change pas la classe actuelle. */
export async function openPrevueScolarite(
  opts: {
    etablissementId: string;
    eleveId: string;
    classe?: string | null;
    siteId?: string | null;
    anneeScolaireId?: string | null;
    etablissementPrecedent?: string | null;
    demiPension?: boolean;
  },
  write?: EleveCoreWriteOpts,
): Promise<{ scolariteId: string }> {
  const db = getDb();
  const anneeId = opts.anneeScolaireId?.trim() || (await ensureNextAnneeId(opts.etablissementId));
  const enCours = await findEnCours({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
  });
  assertDifferentYears(enCours?.anneeScolaireId ?? null, anneeId);

  const sameYear = await findActiveSameYear({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
    anneeScolaireId: anneeId,
  });
  if (sameYear) {
    await db
      .update(eleveScolarite)
      .set({
        ...(opts.classe !== undefined ? { classe: opts.classe?.trim() || null } : {}),
        ...(opts.siteId !== undefined ? { siteId: opts.siteId } : {}),
        statut: "prevue",
        ...(opts.etablissementPrecedent !== undefined
          ? { etablissementPrecedent: opts.etablissementPrecedent }
          : {}),
        ...(opts.demiPension !== undefined ? { demiPension: opts.demiPension } : {}),
        updatedAt: new Date(),
      })
      .where(eq(eleveScolarite.id, sameYear.id));
    await emit(
      {
        etablissementId: opts.etablissementId,
        type: METIER_EVENT_TYPES.SCOLARITE_CLASSE_CHANGED,
        aggregate: "scolarite",
        aggregateId: sameYear.id,
        eleveId: opts.eleveId,
        payload: { statut: "prevue", classe: opts.classe ?? null, anneeScolaireId: anneeId },
        actorUserId: write?.actorUserId,
      },
      write,
    );
    return { scolariteId: sameYear.id };
  }

  const [created] = await db
    .insert(eleveScolarite)
    .values({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
      anneeScolaireId: anneeId,
      classe: opts.classe?.trim() || null,
      siteId: opts.siteId ?? null,
      statut: "prevue",
      demiPension: Boolean(opts.demiPension),
      etablissementPrecedent: opts.etablissementPrecedent ?? null,
    })
    .returning({ id: eleveScolarite.id });

  await emit(
    {
      etablissementId: opts.etablissementId,
      type: METIER_EVENT_TYPES.SCOLARITE_OPENED,
      aggregate: "scolarite",
      aggregateId: created.id,
      eleveId: opts.eleveId,
      payload: {
        statut: "prevue",
        classe: opts.classe ?? null,
        anneeScolaireId: anneeId,
        siteId: opts.siteId ?? null,
      },
      actorUserId: write?.actorUserId,
    },
    write,
  );
  return { scolariteId: created.id };
}

async function alignRegimePlat(
  etablissementId: string,
  eleveId: string,
  scolariteId: string,
  regime: string,
): Promise<void> {
  const db = getDb();
  const [row] = await db
    .select({ regime: eleve.regime })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, etablissementId), eq(eleve.id, eleveId)))
    .limit(1);
  if (!row || storedRegimeLabel(row.regime) === regime) return;
  await db
    .update(eleve)
    .set({ regime, updatedAt: new Date() })
    .where(and(eq(eleve.etablissementId, etablissementId), eq(eleve.id, eleveId)));
  await db
    .update(eleveScolarite)
    .set({ demiPension: regimeImpliesDemiPension(regime), updatedAt: new Date() })
    .where(eq(eleveScolarite.id, scolariteId));
}

export async function applyRegimeChange(
  opts: {
    etablissementId: string;
    eleveId: string;
    regime: string;
    effectiveOn: string;
    scolariteId?: string;
  },
  write?: EleveCoreWriteOpts,
): Promise<{ noop: boolean; scolariteId: string }> {
  const label = storedRegimeLabel(opts.regime);
  if (!label) throw new EleveCoreError("INVALID_REGIME", "Régime requis.");
  const effectiveOn = assertIsoDate(opts.effectiveOn, "date d’effet");

  const db = getDb();
  let scolariteId = opts.scolariteId;
  if (!scolariteId) {
    const enCours = await findEnCours({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
    });
    if (!enCours) {
      throw new EleveCoreError(
        "NO_SCOLARITE",
        "Aucune scolarité en cours — posez la classe avant le régime.",
      );
    }
    scolariteId = enCours.id;
  }

  const [open] = await db
    .select({
      id: eleveRegimePeriode.id,
      regime: eleveRegimePeriode.regime,
      dateDebut: eleveRegimePeriode.dateDebut,
      dateFin: eleveRegimePeriode.dateFin,
    })
    .from(eleveRegimePeriode)
    .where(
      and(
        eq(eleveRegimePeriode.etablissementId, opts.etablissementId),
        eq(eleveRegimePeriode.scolariteId, scolariteId),
        eq(eleveRegimePeriode.eleveId, opts.eleveId),
        isNull(eleveRegimePeriode.dateFin),
      ),
    )
    .orderBy(desc(eleveRegimePeriode.dateDebut))
    .limit(1);

  const openPeriod = open
    ? {
        regime: open.regime,
        dateDebut: String(open.dateDebut),
        dateFin: null as string | null,
      }
    : null;

  const plan = planRegimeCutover({
    open: openPeriod,
    nextRegime: label,
    effectiveOn,
  });
  if (plan.noop) {
    // Période déjà au bon régime : réaligne quand même la fiche plate.
    // Sinon la synchro « plat → scolarité » lancée à l'ouverture de la fiche
    // remettrait l'ancien régime (ex. revenir en Externe).
    await alignRegimePlat(opts.etablissementId, opts.eleveId, scolariteId, plan.next.regime);
    return { noop: true, scolariteId };
  }

  if (plan.replaceOpen && open) {
    await db
      .update(eleveRegimePeriode)
      .set({ regime: plan.next.regime, updatedAt: new Date() })
      .where(eq(eleveRegimePeriode.id, open.id));
  } else {
    if (open && plan.closeDateFin) {
      await db
        .update(eleveRegimePeriode)
        .set({ dateFin: plan.closeDateFin, updatedAt: new Date() })
        .where(eq(eleveRegimePeriode.id, open.id));
    }
    await db.insert(eleveRegimePeriode).values({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
      scolariteId,
      regime: plan.next.regime,
      dateDebut: plan.next.dateDebut,
      dateFin: null,
    });
  }

  await db
    .update(eleve)
    .set({ regime: plan.next.regime, updatedAt: new Date() })
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)));
  await db
    .update(eleveScolarite)
    .set({
      demiPension: regimeImpliesDemiPension(plan.next.regime),
      updatedAt: new Date(),
    })
    .where(eq(eleveScolarite.id, scolariteId));

  await emit(
    {
      etablissementId: opts.etablissementId,
      type: METIER_EVENT_TYPES.ELEVE_REGIME_CHANGED,
      aggregate: "regime",
      aggregateId: scolariteId,
      eleveId: opts.eleveId,
      payload: {
        before: openPeriod?.regime ?? null,
        after: plan.next.regime,
        effectiveOn,
        closedOn: plan.closeDateFin,
        replaceOpen: plan.replaceOpen,
      },
      actorUserId: write?.actorUserId,
    },
    write,
  );
  return { noop: false, scolariteId };
}

/** Import / rattrapage : aligne scolarité courante + période ouverte sans inventer de dates de coupure. */
export async function syncScolariteCouranteFromPlat(
  opts: {
    etablissementId: string;
    eleveId: string;
    classe: string | null;
    regime?: string | null;
    status?: string | null;
    siteId?: string | null;
  },
  write?: EleveCoreWriteOpts,
): Promise<void> {
  const classe = opts.classe?.trim() || null;
  const asTerminee = opts.status === "ancien" || opts.status === "archive";

  if (!classe && asTerminee) {
    const enCours = await findEnCours({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
    });
    if (enCours) {
      await closeEnCours(
        enCours,
        {
          etablissementId: opts.etablissementId,
          eleveId: opts.eleveId,
          reason: "status_ancien",
        },
        { ...write, skipHooks: true },
      );
    }
    return;
  }
  if (!classe) return;

  const { scolariteId } = await applyClasseCourante(
    {
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
      classe,
      siteId: opts.siteId,
      eleveStatus: opts.status,
    },
    { ...write, skipHooks: true },
  );
  if (!scolariteId || asTerminee) return;

  const regime = storedRegimeLabel(opts.regime ?? null);
  if (!regime) return;

  const today = new Date().toISOString().slice(0, 10);
  await applyRegimeChange(
    {
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
      regime,
      effectiveOn: today,
      scolariteId,
    },
    { ...write, skipHooks: write?.skipHooks ?? true },
  );
}

export async function applyEleveStatus(
  opts: {
    etablissementId: string;
    eleveId: string;
    status: "preinscrit" | "inscrit" | "ancien" | "archive";
  },
  write?: EleveCoreWriteOpts,
): Promise<void> {
  const db = getDb();
  const [before] = await db
    .select({ status: eleve.status })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  if (!before) throw new EleveCoreError("ELEVE_NOT_FOUND", "Élève introuvable.");
  if (before.status === opts.status) return;

  await db
    .update(eleve)
    .set({ status: opts.status, updatedAt: new Date() })
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)));

  if (opts.status === "ancien" || opts.status === "archive") {
    const enCours = await findEnCours({
      etablissementId: opts.etablissementId,
      eleveId: opts.eleveId,
    });
    if (enCours) {
      await closeEnCours(
        enCours,
        {
          etablissementId: opts.etablissementId,
          eleveId: opts.eleveId,
          reason: `status_${opts.status}`,
        },
        write,
      );
    }
  }

  await emit(
    {
      etablissementId: opts.etablissementId,
      type: METIER_EVENT_TYPES.ELEVE_STATUS_CHANGED,
      aggregate: "eleve",
      aggregateId: opts.eleveId,
      eleveId: opts.eleveId,
      payload: { before: before.status, after: opts.status },
      actorUserId: write?.actorUserId,
    },
    write,
  );
}

/**
 * Annule une scolarisation posée par erreur : l’élève « inscrit » redevient « préinscrit ».
 * Sa scolarité en cours devient la scolarité prévue de l’année suivante (même classe),
 * ou est annulée si une scolarité prévue existe déjà. Il sort ainsi de toutes les listes
 * de classe de l’année (sorties, appel, etc.).
 */
export async function revertEleveToPreinscrit(
  opts: { etablissementId: string; eleveId: string },
  write?: EleveCoreWriteOpts,
): Promise<{ scolarite: "prevue" | "annulee" | "aucune"; classe: string | null }> {
  const db = getDb();
  const [before] = await db
    .select({ status: eleve.status })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  if (!before) throw new EleveCoreError("ELEVE_NOT_FOUND", "Élève introuvable.");
  if (before.status !== "inscrit") {
    throw new EleveCoreError(
      "ELEVE_NOT_INSCRIT",
      "Seul un élève au statut « Inscrit » peut repasser en préinscription.",
    );
  }

  const enCours = await findEnCours({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
  });
  let scolarite: "prevue" | "annulee" | "aucune" = "aucune";
  if (enCours) {
    const nextAnneeId = await ensureNextAnneeId(opts.etablissementId);
    // Une scolarité prévue l’an prochain existe déjà → on ne la double pas.
    const dejaPrevue =
      enCours.anneeScolaireId === nextAnneeId
        ? null
        : await findActiveSameYear({
            etablissementId: opts.etablissementId,
            eleveId: opts.eleveId,
            anneeScolaireId: nextAnneeId,
          });
    scolarite = dejaPrevue ? "annulee" : "prevue";
    await db
      .update(eleveScolarite)
      .set(
        dejaPrevue
          ? { statut: "annulee", updatedAt: new Date() }
          : { statut: "prevue", anneeScolaireId: nextAnneeId, updatedAt: new Date() },
      )
      .where(eq(eleveScolarite.id, enCours.id));
    await emit(
      {
        etablissementId: opts.etablissementId,
        type: METIER_EVENT_TYPES.SCOLARITE_CLOSED,
        aggregate: "scolarite",
        aggregateId: enCours.id,
        eleveId: opts.eleveId,
        payload: {
          reason: "retour_preinscription",
          statut: scolarite,
          classeAvant: enCours.classe,
          anneeScolaireAvant: enCours.anneeScolaireId,
        },
        actorUserId: write?.actorUserId,
      },
      write,
    );
  }

  // Statut + journal + invalidation du cache des listes de classes (hooks).
  await applyEleveStatus(
    { etablissementId: opts.etablissementId, eleveId: opts.eleveId, status: "preinscrit" },
    write,
  );
  return { scolarite, classe: enCours?.classe ?? null };
}

/**
 * Scolarise un élève « préinscrit » dès cette année (arrivée en cours d’année) :
 * statut « inscrit » + classe en cours de l’année. Il apparaît alors dans les classes,
 * l’appel, la cantine, les sorties… Inverse de `revertEleveToPreinscrit`.
 * Une scolarité prévue l’an prochain dans la même classe est ramenée sur l’année en cours
 * (pas de doublon) ; une prévue dans une autre classe est laissée telle quelle.
 */
export async function scolariserElevePreinscrit(
  opts: { etablissementId: string; eleveId: string; classe: string; siteId?: string | null },
  write?: EleveCoreWriteOpts,
): Promise<{ classe: string; scolariteId: string }> {
  const classe = opts.classe.trim();
  if (!classe) throw new EleveCoreError("INVALID_CLASSE", "Choisissez la classe de l’élève.");
  const db = getDb();
  const [before] = await db
    .select({ status: eleve.status })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  if (!before) throw new EleveCoreError("ELEVE_NOT_FOUND", "Élève introuvable.");
  if (before.status !== "preinscrit") {
    throw new EleveCoreError(
      "ELEVE_NOT_PREINSCRIT",
      "Seul un élève en préinscription peut être scolarisé avec ce bouton.",
    );
  }

  const currentAnneeId = await ensureCurrentAnneeId(opts.etablissementId);
  const nextAnneeId = await ensureNextAnneeId(opts.etablissementId);
  const dejaCetteAnnee = await findActiveSameYear({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
    anneeScolaireId: currentAnneeId,
  });
  if (!dejaCetteAnnee && nextAnneeId !== currentAnneeId) {
    const [prevueAnProchain] = await db
      .select({ id: eleveScolarite.id, classe: eleveScolarite.classe })
      .from(eleveScolarite)
      .where(
        and(
          eq(eleveScolarite.etablissementId, opts.etablissementId),
          eq(eleveScolarite.eleveId, opts.eleveId),
          eq(eleveScolarite.anneeScolaireId, nextAnneeId),
          eq(eleveScolarite.statut, "prevue"),
        ),
      )
      .limit(1);
    if (prevueAnProchain && (prevueAnProchain.classe ?? "").trim() === classe) {
      await db
        .update(eleveScolarite)
        .set({ anneeScolaireId: currentAnneeId, updatedAt: new Date() })
        .where(eq(eleveScolarite.id, prevueAnProchain.id));
    }
  }

  // Statut d’abord : les hooks de la classe (listes, internat, stages) voient un élève actif.
  await applyEleveStatus(
    { etablissementId: opts.etablissementId, eleveId: opts.eleveId, status: "inscrit" },
    write,
  );
  try {
    const { scolariteId } = await applyClasseCourante(
      {
        etablissementId: opts.etablissementId,
        eleveId: opts.eleveId,
        classe,
        siteId: opts.siteId ?? null,
        anneeScolaireId: currentAnneeId,
        eleveStatus: "inscrit",
      },
      write,
    );
    return { classe, scolariteId };
  } catch (error) {
    // Pas d’élève « inscrit » sans classe : on revient en préinscription.
    await applyEleveStatus(
      { etablissementId: opts.etablissementId, eleveId: opts.eleveId, status: "preinscrit" },
      write,
    ).catch(() => undefined);
    throw error;
  }
}

/**
 * Sortie de l’établissement sans suppression : date de sortie + statut « ancien ».
 * La scolarité en cours est terminée : l’élève quitte classes, appel, internat…
 * Le dossier reste consultable (filtre « Ancien » de la liste des dossiers).
 */
export async function sortirEleveEtablissement(
  opts: { etablissementId: string; eleveId: string; dateSortie: string; today: string },
  write?: EleveCoreWriteOpts,
): Promise<{ dateSortie: string; classe: string | null }> {
  const dateSortie = opts.dateSortie.trim();
  if (
    !/^\d{4}-\d{2}-\d{2}$/.test(dateSortie) ||
    Number.isNaN(Date.parse(dateSortie)) ||
    dateSortie < "2000-01-01"
  ) {
    throw new EleveCoreError("INVALID_DATE", "Date de sortie invalide.");
  }
  if (dateSortie > opts.today) {
    throw new EleveCoreError(
      "DATE_SORTIE_FUTURE",
      "La date de sortie ne peut pas être dans le futur : faites la sortie le jour du départ.",
    );
  }
  const db = getDb();
  const [before] = await db
    .select({ status: eleve.status, classe: eleve.classe })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  if (!before) throw new EleveCoreError("ELEVE_NOT_FOUND", "Élève introuvable.");
  if (before.status !== "inscrit") {
    throw new EleveCoreError(
      "ELEVE_NOT_INSCRIT",
      "Seul un élève au statut « Inscrit » peut être sorti de l’établissement.",
    );
  }
  // La date d’abord : les hooks du changement de statut (internat…) relisent la fiche.
  await db
    .update(eleve)
    .set({ dateSortie, updatedAt: new Date() })
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)));
  // Statut « ancien » : termine la scolarité en cours + journal + hooks.
  await applyEleveStatus(
    { etablissementId: opts.etablissementId, eleveId: opts.eleveId, status: "ancien" },
    write,
  );
  return { dateSortie, classe: before.classe ?? null };
}

/** Annule une sortie faite par erreur : l’élève redevient inscrit dans sa classe. */
export async function annulerSortieEleve(
  opts: { etablissementId: string; eleveId: string },
  write?: EleveCoreWriteOpts,
): Promise<{ classe: string | null }> {
  const db = getDb();
  const [before] = await db
    .select({ status: eleve.status, classe: eleve.classe, regime: eleve.regime })
    .from(eleve)
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)))
    .limit(1);
  if (!before) throw new EleveCoreError("ELEVE_NOT_FOUND", "Élève introuvable.");
  if (before.status !== "ancien") {
    throw new EleveCoreError("ELEVE_NOT_SORTI", "Cet élève n’est pas sorti de l’établissement.");
  }
  const anneeId = await ensureCurrentAnneeId(opts.etablissementId);
  const [terminee] = await db
    .select({ id: eleveScolarite.id })
    .from(eleveScolarite)
    .where(
      and(
        eq(eleveScolarite.etablissementId, opts.etablissementId),
        eq(eleveScolarite.eleveId, opts.eleveId),
        eq(eleveScolarite.anneeScolaireId, anneeId),
        eq(eleveScolarite.statut, "terminee"),
      ),
    )
    .orderBy(desc(eleveScolarite.updatedAt))
    .limit(1);
  await db
    .update(eleve)
    .set({ dateSortie: null, updatedAt: new Date() })
    .where(and(eq(eleve.etablissementId, opts.etablissementId), eq(eleve.id, opts.eleveId)));
  const enCours = await findEnCours({
    etablissementId: opts.etablissementId,
    eleveId: opts.eleveId,
  });
  if (!enCours && terminee) {
    // Rouvre la scolarité de l’année terminée par la sortie (classe, site, régime intacts).
    await db
      .update(eleveScolarite)
      .set({ statut: "en_cours", updatedAt: new Date() })
      .where(eq(eleveScolarite.id, terminee.id));
    await emit(
      {
        etablissementId: opts.etablissementId,
        type: METIER_EVENT_TYPES.SCOLARITE_OPENED,
        aggregate: "scolarite",
        aggregateId: terminee.id,
        eleveId: opts.eleveId,
        payload: { classe: before.classe, from: "annulation_sortie", anneeScolaireId: anneeId },
        actorUserId: write?.actorUserId,
      },
      { ...write, skipHooks: true },
    );
  } else if (!enCours && before.classe?.trim()) {
    await syncScolariteCouranteFromPlat(
      {
        etablissementId: opts.etablissementId,
        eleveId: opts.eleveId,
        classe: before.classe,
        regime: before.regime,
        status: "inscrit",
      },
      { ...write, skipHooks: true },
    );
  }
  // Statut + journal + hooks (cache des listes, retour dans la liste internat).
  await applyEleveStatus(
    { etablissementId: opts.etablissementId, eleveId: opts.eleveId, status: "inscrit" },
    write,
  );
  return { classe: before.classe ?? null };
}

export async function recordFoyerChanged(
  opts: {
    etablissementId: string;
    eleveId: string;
    foyerId: string;
    action: string;
  },
  write?: EleveCoreWriteOpts,
): Promise<void> {
  await emit(
    {
      etablissementId: opts.etablissementId,
      type: METIER_EVENT_TYPES.FOYER_CHANGED,
      aggregate: "foyer",
      aggregateId: opts.foyerId,
      eleveId: opts.eleveId,
      payload: { action: opts.action },
      actorUserId: write?.actorUserId,
    },
    write,
  );
}

export async function listFoyerLinks(opts: {
  etablissementId: string;
  eleveId: string;
}): Promise<{ foyerId: string; label: string; relation: string }[]> {
  const db = getDb();
  const rows = await db
    .select({
      foyerId: eleveFoyerLink.foyerId,
      label: foyer.label,
      relation: eleveFoyerLink.relation,
    })
    .from(eleveFoyerLink)
    .innerJoin(foyer, eq(foyer.id, eleveFoyerLink.foyerId))
    .where(
      and(
        eq(eleveFoyerLink.etablissementId, opts.etablissementId),
        eq(eleveFoyerLink.eleveId, opts.eleveId),
      ),
    );
  return rows;
}

export { ensureAnneeScolaireByLabel, ensureCurrentAnneeId, ensureNextAnneeId, parseScolariteStatut };
