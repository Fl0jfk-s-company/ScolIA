/**
 * Intégration locale du socle élève (deux tenants, régime daté, prevue).
 * Usage : npx tsx --test --require ./scripts/stub-server-only.cjs app/lib/eleve-core/port.integration.test.ts
 */
import assert from "node:assert/strict";
import test from "node:test";
import { randomUUID } from "node:crypto";
import { eq } from "drizzle-orm";
import { eleve, etablissement, metierEvent } from "@/db/schema";
import { beginTestDatabase, endTestDatabase } from "@/app/lib/test-database-harness";

test("socle élève — tenant, régime daté, prevue (intégration)", async (t) => {
  if (!beginTestDatabase(t)) return;

  const { getDb, closeDb } = await import("@/db/index");
  const {
    applyClasseCourante,
    applyRegimeChange,
    getEleve,
    getRegimeAtDate,
    openPrevueScolarite,
  } = await import("@/app/lib/eleve-core/port");
  const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");

  const db = getDb();
  const slugA = `test-eleve-a-${randomUUID().slice(0, 8)}`;
  const slugB = `test-eleve-b-${randomUUID().slice(0, 8)}`;
  const [etabA] = await db
    .insert(etablissement)
    .values({ slug: slugA, name: "Tenant A test socle", dataBucket: "scola-dev" })
    .returning({ id: etablissement.id });
  const [etabB] = await db
    .insert(etablissement)
    .values({ slug: slugB, name: "Tenant B test socle", dataBucket: "scola-dev" })
    .returning({ id: etablissement.id });

  const [thomas] = await db
    .insert(eleve)
    .values({
      etablissementId: etabA.id,
      sourceKey: `test:${randomUUID()}`,
      nom: "TESTCORE",
      prenom: "Thomas",
      folderName: "TESTCORE Thomas",
      status: "inscrit",
    })
    .returning({ id: eleve.id });

  try {
    await applyClasseCourante(
      { etablissementId: etabA.id, eleveId: thomas.id, classe: "4B", siteId: "college" },
      { skipHooks: true },
    );
    await applyRegimeChange(
      {
        etablissementId: etabA.id,
        eleveId: thomas.id,
        regime: "Demi-pension",
        effectiveOn: "2026-09-01",
      },
      { skipHooks: true },
    );
    await applyRegimeChange(
      {
        etablissementId: etabA.id,
        eleveId: thomas.id,
        regime: "Interne",
        effectiveOn: "2027-01-15",
      },
      { skipHooks: true },
    );

    assert.equal(await getRegimeAtDate({ etablissementId: etabA.id, eleveId: thomas.id, on: "2027-01-14" }), "Demi-pension");
    assert.equal(await getRegimeAtDate({ etablissementId: etabA.id, eleveId: thomas.id, on: "2027-01-15" }), "Interne");

    const snap = await getEleve({ etablissementId: etabA.id, eleveId: thomas.id });
    assert.equal(snap?.classe, "4B");
    assert.equal(snap?.regime, "Demi-pension");

    const ghost = await getEleve({ etablissementId: etabB.id, eleveId: thomas.id });
    assert.equal(ghost, null);

    await openPrevueScolarite(
      {
        etablissementId: etabA.id,
        eleveId: thomas.id,
        classe: "3A",
        siteId: "college",
      },
      { skipHooks: true },
    );
    const afterPrevue = await getEleve({ etablissementId: etabA.id, eleveId: thomas.id });
    assert.equal(afterPrevue?.classe, "4B");
    assert.equal(afterPrevue?.prevue?.classe, "3A");

    await assert.rejects(
      () =>
        openPrevueScolarite(
          {
            etablissementId: etabA.id,
            eleveId: thomas.id,
            classe: "2nde",
            anneeScolaireId: afterPrevue?.anneeScolaireId ?? undefined,
          },
          { skipHooks: true },
        ),
      (err: unknown) => err instanceof EleveCoreError && err.code === "SAME_YEAR",
    );

    // Correction régime le même jour (import) — pas d’erreur d’ordre.
    await applyRegimeChange(
      {
        etablissementId: etabA.id,
        eleveId: thomas.id,
        regime: "Externe",
        effectiveOn: "2027-01-15",
      },
      { skipHooks: true },
    );
    assert.equal(
      await getRegimeAtDate({ etablissementId: etabA.id, eleveId: thomas.id, on: "2027-01-15" }),
      "Externe",
    );

    const { applyEleveStatus } = await import("@/app/lib/eleve-core/port");
    await applyEleveStatus(
      { etablissementId: etabA.id, eleveId: thomas.id, status: "ancien" },
      { skipHooks: true },
    );
    const afterAncien = await getEleve({ etablissementId: etabA.id, eleveId: thomas.id });
    assert.equal(afterAncien?.status, "ancien");
    assert.equal(afterAncien?.scolariteId, null);
    assert.ok(afterAncien?.prevue, "la scolarité prévue N+1 reste");

    const events = await db
      .select({ type: metierEvent.type })
      .from(metierEvent)
      .where(eq(metierEvent.eleveId, thomas.id));
    const types = new Set(events.map((e) => e.type));
    assert.ok(types.has("scolarite.opened") || types.has("scolarite.classe_changed"));
    assert.ok(types.has("eleve.regime_changed"));
    assert.ok(types.has("eleve.status_changed"));
  } finally {
    await db.delete(etablissement).where(eq(etablissement.id, etabA.id));
    await db.delete(etablissement).where(eq(etablissement.id, etabB.id));
    await endTestDatabase(closeDb);
  }
});

test("socle élève — retour en préinscription d’un élève scolarisé par erreur", async (t) => {
  if (!beginTestDatabase(t)) return;

  const { getDb, closeDb } = await import("@/db/index");
  const { applyClasseCourante, getEleve, revertEleveToPreinscrit } = await import(
    "@/app/lib/eleve-core/port"
  );
  const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");
  const { listElevesFromDb } = await import("@/app/lib/ent-core-db");

  const db = getDb();
  const [etab] = await db
    .insert(etablissement)
    .values({
      slug: `test-preinscrit-${randomUUID().slice(0, 8)}`,
      name: "Tenant retour préinscription",
      dataBucket: "scola-dev",
    })
    .returning({ id: etablissement.id });
  const [lea] = await db
    .insert(eleve)
    .values({
      etablissementId: etab.id,
      sourceKey: `test:${randomUUID()}`,
      nom: "TESTPRE",
      prenom: "Léa",
      folderName: "TESTPRE Léa",
      classe: "6E",
      status: "inscrit",
    })
    .returning({ id: eleve.id });

  try {
    await applyClasseCourante(
      { etablissementId: etab.id, eleveId: lea.id, classe: "6E" },
      { skipHooks: true },
    );
    const avant = await listElevesFromDb(etab.id, { status: "inscrit" });
    assert.ok(avant.some((e) => e.id === lea.id), "visible en 6E avant");

    const res = await revertEleveToPreinscrit(
      { etablissementId: etab.id, eleveId: lea.id },
      { skipHooks: true },
    );
    assert.equal(res.scolarite, "prevue");
    assert.equal(res.classe, "6E");

    const apres = await getEleve({ etablissementId: etab.id, eleveId: lea.id });
    assert.equal(apres?.status, "preinscrit");
    assert.equal(apres?.scolariteId, null, "plus de scolarité en cours");
    assert.ok(apres?.prevue, "classe gardée en scolarité prévue N+1");

    const listes = await listElevesFromDb(etab.id, { status: "inscrit" });
    assert.ok(!listes.some((e) => e.id === lea.id), "absente des listes de classe");

    // Second appel : refus propre (déjà préinscrite).
    await assert.rejects(
      revertEleveToPreinscrit({ etablissementId: etab.id, eleveId: lea.id }, { skipHooks: true }),
      (err: unknown) => err instanceof EleveCoreError && err.code === "ELEVE_NOT_INSCRIT",
    );
  } finally {
    await db.delete(etablissement).where(eq(etablissement.id, etab.id));
    await endTestDatabase(closeDb);
  }
});

test("socle élève — scolariser un préinscrit arrivé en cours d’année", async (t) => {
  if (!beginTestDatabase(t)) return;

  const { getDb, closeDb } = await import("@/db/index");
  const { applyClasseCourante, getEleve, revertEleveToPreinscrit, scolariserElevePreinscrit } =
    await import("@/app/lib/eleve-core/port");
  const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");
  const { listElevesFromDb } = await import("@/app/lib/ent-core-db");

  const db = getDb();
  const [etab] = await db
    .insert(etablissement)
    .values({
      slug: `test-scolariser-${randomUUID().slice(0, 8)}`,
      name: "Tenant scolarisation préinscrit",
      dataBucket: "scola-dev",
    })
    .returning({ id: etablissement.id });
  const [[noe], [ines]] = await Promise.all([
    db
      .insert(eleve)
      .values({
        etablissementId: etab.id,
        sourceKey: `test:${randomUUID()}`,
        nom: "TESTSCO",
        prenom: "Noé",
        folderName: "TESTSCO Noé",
        status: "preinscrit",
      })
      .returning({ id: eleve.id }),
    db
      .insert(eleve)
      .values({
        etablissementId: etab.id,
        sourceKey: `test:${randomUUID()}`,
        nom: "TESTSCO",
        prenom: "Inès",
        folderName: "TESTSCO Inès",
        classe: "5E",
        status: "inscrit",
      })
      .returning({ id: eleve.id }),
  ]);

  try {
    // Préinscrit sans classe : classe obligatoire, aucun changement de statut.
    await assert.rejects(
      scolariserElevePreinscrit(
        { etablissementId: etab.id, eleveId: noe.id, classe: "  " },
        { skipHooks: true },
      ),
      (err: unknown) => err instanceof EleveCoreError && err.code === "INVALID_CLASSE",
    );
    assert.equal((await getEleve({ etablissementId: etab.id, eleveId: noe.id }))?.status, "preinscrit");

    const res = await scolariserElevePreinscrit(
      { etablissementId: etab.id, eleveId: noe.id, classe: "4E" },
      { skipHooks: true },
    );
    assert.equal(res.classe, "4E");
    const noeApres = await getEleve({ etablissementId: etab.id, eleveId: noe.id });
    assert.equal(noeApres?.status, "inscrit");
    assert.equal(noeApres?.classe, "4E");
    assert.ok(noeApres?.scolariteId, "scolarité en cours posée");
    const listes = await listElevesFromDb(etab.id, { status: "inscrit" });
    assert.ok(listes.some((e) => e.id === noe.id), "visible dans les listes de classe");

    // Aller-retour : une scolarisation annulée puis refaite ne laisse pas de doublon prévu.
    await applyClasseCourante({ etablissementId: etab.id, eleveId: ines.id, classe: "5E" }, { skipHooks: true });
    await revertEleveToPreinscrit({ etablissementId: etab.id, eleveId: ines.id }, { skipHooks: true });
    await scolariserElevePreinscrit(
      { etablissementId: etab.id, eleveId: ines.id, classe: "5E" },
      { skipHooks: true },
    );
    const inesApres = await getEleve({ etablissementId: etab.id, eleveId: ines.id });
    assert.equal(inesApres?.status, "inscrit");
    assert.ok(inesApres?.scolariteId, "scolarité en cours");
    assert.equal(inesApres?.prevue ?? null, null, "prévue N+1 ramenée sur l’année, pas de doublon");

    // Déjà scolarisé : refus propre.
    await assert.rejects(
      scolariserElevePreinscrit(
        { etablissementId: etab.id, eleveId: noe.id, classe: "4E" },
        { skipHooks: true },
      ),
      (err: unknown) => err instanceof EleveCoreError && err.code === "ELEVE_NOT_PREINSCRIT",
    );
  } finally {
    await db.delete(etablissement).where(eq(etablissement.id, etab.id));
    await endTestDatabase(closeDb);
  }
});

test("sortie de l’établissement sans suppression, puis annulation (intégration)", async (t) => {
  if (!beginTestDatabase(t)) return;

  const { getDb, closeDb } = await import("@/db/index");
  const { applyClasseCourante, getEleve, sortirEleveEtablissement, annulerSortieEleve } =
    await import("@/app/lib/eleve-core/port");
  const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");
  const { listElevesFromDb } = await import("@/app/lib/ent-core-db");
  const { elevesToInternatRosterEntries } = await import("@/app/lib/internat-import");

  const db = getDb();
  const [etab] = await db
    .insert(etablissement)
    .values({
      slug: `test-sortie-${randomUUID().slice(0, 8)}`,
      name: "Tenant sortie élève",
      dataBucket: "scola-dev",
    })
    .returning({ id: etablissement.id });
  const [tom] = await db
    .insert(eleve)
    .values({
      etablissementId: etab.id,
      sourceKey: `test:${randomUUID()}`,
      nom: "TESTSORTIE",
      prenom: "Tom",
      folderName: "TESTSORTIE Tom",
      classe: "2NDE1",
      regime: "Interne",
      status: "inscrit",
    })
    .returning({ id: eleve.id });

  try {
    await applyClasseCourante(
      { etablissementId: etab.id, eleveId: tom.id, classe: "2NDE1" },
      { skipHooks: true },
    );
    const tous = await listElevesFromDb(etab.id);
    assert.equal(elevesToInternatRosterEntries(tous).length, 1, "interne avant la sortie");

    // Date future refusée.
    await assert.rejects(
      sortirEleveEtablissement(
        { etablissementId: etab.id, eleveId: tom.id, dateSortie: "2026-12-10", today: "2026-12-03" },
        { skipHooks: true },
      ),
      (err: unknown) => err instanceof EleveCoreError && err.code === "DATE_SORTIE_FUTURE",
    );

    const res = await sortirEleveEtablissement(
      { etablissementId: etab.id, eleveId: tom.id, dateSortie: "2026-12-01", today: "2026-12-03" },
      { skipHooks: true },
    );
    assert.equal(res.dateSortie, "2026-12-01");

    const apres = await getEleve({ etablissementId: etab.id, eleveId: tom.id });
    assert.ok(apres, "dossier conservé");
    assert.equal(apres?.status, "ancien");
    assert.equal(apres?.scolariteId, null, "plus de scolarité en cours");
    const listes = await listElevesFromDb(etab.id, { status: "inscrit" });
    assert.ok(!listes.some((e) => e.id === tom.id), "absent des listes de classe");
    const tousApres = await listElevesFromDb(etab.id);
    assert.equal(tousApres.find((e) => e.id === tom.id)?.dateSortie, "2026-12-01");
    assert.equal(elevesToInternatRosterEntries(tousApres).length, 0, "plus dans l’internat");

    // Annulation : retour dans la classe et dans l’internat.
    await annulerSortieEleve({ etablissementId: etab.id, eleveId: tom.id }, { skipHooks: true });
    const retour = await getEleve({ etablissementId: etab.id, eleveId: tom.id });
    assert.equal(retour?.status, "inscrit");
    assert.equal(retour?.classe, "2NDE1");
    assert.ok(retour?.scolariteId, "scolarité rouverte");
    const listesRetour = await listElevesFromDb(etab.id, { status: "inscrit" });
    assert.ok(listesRetour.some((e) => e.id === tom.id), "de retour dans les listes");
    assert.equal(elevesToInternatRosterEntries(listesRetour).length, 1, "de retour à l’internat");

    await assert.rejects(
      annulerSortieEleve({ etablissementId: etab.id, eleveId: tom.id }, { skipHooks: true }),
      (err: unknown) => err instanceof EleveCoreError && err.code === "ELEVE_NOT_SORTI",
    );
  } finally {
    await db.delete(etablissement).where(eq(etablissement.id, etab.id));
    await endTestDatabase(closeDb);
  }
});
