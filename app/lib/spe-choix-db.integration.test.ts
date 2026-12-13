/**
 * Choix de spécialités — test d'intégration sur PGlite (vraies migrations, vrai SQL).
 * Couvre : règles côté base, places, QR, validation, historique, routes publiques.
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import { test } from "node:test";
import { PGlite } from "@electric-sql/pglite";
import { drizzle } from "drizzle-orm/pglite";
import { eq } from "drizzle-orm";
import * as schema from "@/db/schema";
import { eleve, etablissement, speChoix, speHistorique } from "@/db/schema";
import { closeDb, setIntegrationTestDb, type Db } from "@/db/index";
import { runWithTenant } from "@/app/lib/tenant-context";
import type { TenantConfig } from "@/app/lib/tenant-types";
import {
  addCreneaux,
  createCampagne,
  deleteCampagne,
  deleteCreneau,
  eleveChoose,
  eleveRemove,
  eleveSetValidation,
  getEleveDossier,
  getOverview,
  issueEleveLinks,
  listClassesActives,
  planImport,
  staffRemoveChoix,
  updateCampagne,
  updateCreneau,
} from "@/app/lib/spe-choix-db";

process.env.SCOLIA_TEST_MODE = "1";
process.env.SCOLA_TEST_DB = "1";
process.env.ENT_CORE_DB = "1";

const tenant = { slug: "spe-test", hostnames: ["spe.exemple.test"], appUrl: "https://spe.exemple.test" } as unknown as TenantConfig;

async function makeDb() {
  const client = new PGlite();
  const j = JSON.parse(fs.readFileSync("drizzle/meta/_journal.json", "utf8"));
  for (const e of j.entries as Array<{ tag: string }>) {
    const sql = fs.readFileSync(`drizzle/${e.tag}.sql`, "utf8");
    for (const st of sql.split(/--> statement-breakpoint\n?/g).map((s) => s.trim()).filter(Boolean)) {
      // Quelques migrations historiques visent des tables absentes d'une base vierge : sans effet ici.
      await client.exec(st).catch(() => undefined);
    }
  }
  const db = drizzle(client, { schema }) as unknown as Db;
  return { client, db };
}

const slot = (day: string, a: string, b: string) => ({
  startsAt: `${day}T${a}:00Z`,
  endsAt: `${day}T${b}:00Z`,
});
const DAY = "2026-12-10";
const tokenOf = (url: string) => url.split("/choix-specialites/")[1];

test("choix de spécialités — parcours complet", async () => {
  const { client, db } = await makeDb();
  setIntegrationTestDb(db);
  try {
    const [etab] = await db.insert(etablissement).values({ slug: "spe", name: "Spé test", dataBucket: "scola-dev" }).returning();
    process.env.SCOLA_TEST_ETAB_ID = etab.id;
    const mk = (nom: string, classe: string, extra: Partial<typeof eleve.$inferInsert> = {}) =>
      ({ etablissementId: etab.id, sourceKey: `p:${nom}`, nom, prenom: "Léa", folderName: nom, classe, status: "inscrit", ...extra }) as typeof eleve.$inferInsert;
    const rows = await db
      .insert(eleve)
      .values([
        mk("A", "2NDE1"), mk("B", "2NDE1"), mk("C", "2NDE1"), mk("D", "2NDE1"), mk("E", "2NDE1"),
        mk("SORTI", "2NDE1", { dateSortie: "2020-01-01" }),
        mk("AUTRE", "1ERE1"),
      ])
      .returning();
    const id = (nom: string) => rows.find((r) => r.nom === nom)!.id;

    await runWithTenant(tenant, async () => {
      /* — classes actives : l'élève sorti n'apparaît pas — */
      assert.deepEqual(await listClassesActives(), ["1ERE1", "2NDE1"]);

      /* — campagne : bornes — */
      await assert.rejects(() => createCampagne({ title: "" }), /titre/i);
      const camp = await createCampagne({ title: "Orientation", classes: ["2NDE1"], minChoix: 4, maxChoix: 4, eventDate: DAY });
      assert.equal(camp.eventDate, DAY);
      assert.equal(camp.status, "brouillon");
      await assert.rejects(() => updateCampagne(camp.id, { minChoix: 5, maxChoix: 4 }), /maximum/i);
      await assert.rejects(() => updateCampagne(camp.id, { eventDate: "pas-une-date" }), /invalide/i);

      /* — import Excel simulé : découpage 30 min, STSS 60 — */
      const plan = planImport(
        [
          { prof: "Jean BANCE", spe: "SVT", horaire: "9h30-10h30" },
          { prof: "Stéphanie AUZOU", spe: "STSS", horaire: "10h30-12h30" },
          { prof: "X", spe: "SES", horaire: "n'importe quoi" },
        ],
        { date: DAY, dureeMin: 30, dureeParSpe: { STSS: 60 }, places: 8, utcOffsetMinutes: 0 },
      );
      assert.equal(plan.creneaux.length, 2 + 2);
      assert.equal(plan.erreurs.length, 1);
      await addCreneaux(camp.id, plan.creneaux);

      const extras = await addCreneaux(camp.id, [
        { spe: "MATHS", prof: "Élise FAUCHEUX", ...slot(DAY, "09:30", "10:00"), places: 8 }, // chevauche SVT 9h30
        { spe: "SES", prof: "Victor LE DUEY", ...slot(DAY, "10:00", "10:30"), places: 8 },
        { spe: "HLP", prof: "Thibault MALHERBE", ...slot(DAY, "12:30", "13:00"), places: 8 },
        { spe: "LLCE", prof: "Sarra BELABED", ...slot(DAY, "13:00", "13:30"), places: 1 }, // 1 seule place
      ]);
      assert.equal(extras, 4);
      await assert.rejects(() => addCreneaux(camp.id, [{ spe: "X", ...slot(DAY, "10:00", "09:00") }]), /fin/i);

      let ov = await getOverview(camp.id);
      assert.equal(ov.eleves.length, 5, "5 élèves actifs de 2NDE1 (ni sorti, ni autre classe)");
      const cr = (spe: string, hhmm: string) =>
        ov.creneaux.find((c) => c.spe === spe && c.startsAt.includes(`T${hhmm}`))!;
      const svt1 = cr("SVT", "09:30"), svt2 = cr("SVT", "10:00");
      const maths = cr("MATHS", "09:30"), ses = cr("SES", "10:00");
      const stss = cr("STSS", "10:30"), hlp = cr("HLP", "12:30"), llce = cr("LLCE", "13:00");

      /* — brouillon : aucun accès élève — */
      const links = await issueEleveLinks(camp.id, { onlyMissing: false }, "staff");
      assert.equal(links.length, 5);
      assert.ok(links.every((l) => l.url.startsWith("https://spe.exemple.test/choix-specialites/")));
      const tok: Record<string, string> = {};
      for (const l of links) tok[l.nom] = tokenOf(l.url);
      const brouillon = await getEleveDossier(tok.A);
      assert.equal(brouillon?.campagne.status, "brouillon", "QR reconnu avant l'ouverture");
      assert.equal(brouillon!.creneaux.length, 0, "créneaux cachés en brouillon");
      await assert.rejects(() => eleveChoose(tok.A, svt1.id), /fermés/i);
      await assert.rejects(() => eleveSetValidation(tok.A, true), /fermés/i);

      /* — ouverture — */
      await updateCampagne(camp.id, { status: "ouverte" });
      const d0 = await getEleveDossier(tok.A);
      assert.ok(d0);
      assert.equal(d0!.eleve.prenom, "Léa");
      assert.equal(d0!.nbChoix, 0);
      assert.equal(await getEleveDossier(tok.A + "x"), null, "mauvais secret");
      assert.equal(await getEleveDossier("n-importe-quoi"), null);

      /* — règles : même spé, chevauchement, maximum — */
      await eleveChoose(tok.A, svt1.id);
      await assert.rejects(() => eleveChoose(tok.A, svt1.id), /déjà/i);
      await assert.rejects(() => eleveChoose(tok.A, svt2.id), /déjà choisi SVT/i);
      await assert.rejects(() => eleveChoose(tok.A, maths.id), /chevauche/i);
      await eleveChoose(tok.A, ses.id); // 10h00-10h30 : bout à bout avec SVT 9h30-10h00
      await assert.rejects(() => eleveSetValidation(tok.A, true), /manque 2/i);
      await eleveChoose(tok.A, stss.id);
      await eleveChoose(tok.A, hlp.id);
      await assert.rejects(() => eleveChoose(tok.A, llce.id), /4 choix/i);
      await eleveSetValidation(tok.A, true);
      let dA = (await getEleveDossier(tok.A))!;
      assert.equal(dA.valide, true);
      assert.equal(dA.nbChoix, 4);
      // le dossier explique les blocages
      assert.match(dA.creneaux.find((c) => c.id === llce.id)!.blocage || "", /4 choix/);

      /* — modifier après validation lève la validation — */
      await eleveRemove(tok.A, hlp.id);
      dA = (await getEleveDossier(tok.A))!;
      assert.equal(dA.valide, false);
      assert.equal(dA.nbChoix, 3);
      await eleveChoose(tok.A, hlp.id);
      await eleveSetValidation(tok.A, true);
      await eleveSetValidation(tok.A, false);
      assert.equal((await getEleveDossier(tok.A))!.valide, false);

      /* — places : un créneau à 1 place, 4 élèves en parallèle — */
      const results = await Promise.allSettled(["B", "C", "D", "E"].map((n) => eleveChoose(tok[n], llce.id)));
      assert.equal(results.filter((r) => r.status === "fulfilled").length, 1, "une seule place");
      assert.equal(results.filter((r) => r.status === "rejected").length, 3);
      assert.match(String((results.find((r) => r.status === "rejected") as PromiseRejectedResult).reason), /complet/i);
      const dB = (await getEleveDossier(tok.B))!;
      assert.equal(dB.creneaux.find((c) => c.id === llce.id)!.inscrits, 1);

      /* — même spé : garantie en base (index unique), même hors règles applicatives — */
      await assert.rejects(
        () => db.insert(speChoix).values({ etablissementId: etab.id, campagneId: camp.id, eleveId: id("A"), creneauId: svt2.id, spe: "SVT" }),
      );

      /* — QR : régénération invalide l'ancien, onlyMissing épargne les existants — */
      assert.equal((await issueEleveLinks(camp.id, { onlyMissing: true }, "staff")).length, 0);
      const [newA] = await issueEleveLinks(camp.id, { eleveIds: [id("A")], onlyMissing: false }, "staff");
      assert.equal(await getEleveDossier(tok.A), null, "ancien QR invalide");
      assert.ok(await getEleveDossier(tokenOf(newA.url)));
      assert.ok(await getEleveDossier(tok.B), "les autres QR restent valables");
      tok.A = tokenOf(newA.url);

      /* — adultes : retrait, places, suppression — */
      ov = await getOverview(camp.id);
      const choixLlce = ov.inscritsParCreneau[llce.id][0];
      await staffRemoveChoix(camp.id, choixLlce.choixId, "staff");
      assert.equal((await getOverview(camp.id)).inscritsParCreneau[llce.id]?.length ?? 0, 0);
      await eleveChoose(tok.B, svt1.id);
      await assert.rejects(() => updateCreneau(camp.id, svt1.id, { places: 1 }), /déjà inscrits/i, "A et B sont inscrits");
      await assert.rejects(() => updateCreneau(camp.id, svt1.id, { spe: "AUTRE" }), /inscrits/i);
      await updateCreneau(camp.id, svt1.id, { places: 5 });
      await assert.rejects(() => deleteCreneau(camp.id, svt1.id, false), /inscrits/i);
      const retires = await deleteCreneau(camp.id, svt1.id, true);
      assert.equal(retires, 2);
      assert.equal((await getEleveDossier(tok.A))!.nbChoix, 3, "A perd son créneau supprimé");
      assert.equal((await getEleveDossier(tok.A))!.valide, false);

      /* — historique tracé — */
      const hist = await db.select().from(speHistorique).where(eq(speHistorique.campagneId, camp.id));
      const actions = new Set(hist.map((h) => h.action));
      for (const a of ["choisir", "retirer", "valider", "devalider", "qr", "staff_retirer"]) assert.ok(actions.has(a), `historique : ${a}`);

      /* — date limite dépassée / fermeture : plus de modification — */
      await updateCampagne(camp.id, { deadline: "2020-01-01T00:00:00Z" });
      assert.equal((await getEleveDossier(tok.A))!.campagne.editable, false);
      await assert.rejects(() => eleveChoose(tok.A, hlp.id), /fermés/i);
      await assert.rejects(() => eleveRemove(tok.A, ses.id), /fermés/i);
      await assert.rejects(() => eleveSetValidation(tok.A, true), /fermés/i);
      await updateCampagne(camp.id, { deadline: null, status: "close" });
      await assert.rejects(() => eleveChoose(tok.A, hlp.id), /fermés/i);
      assert.ok(await getEleveDossier(tok.A), "fermée mais consultable");

      /* — isolation : jeton d'une campagne ≠ autre campagne ; suppression en cascade — */
      await deleteCampagne(camp.id);
      assert.equal(await getEleveDossier(tok.B), null);
      assert.equal((await db.select().from(speChoix)).length, 0);
    });
  } finally {
    delete process.env.SCOLA_TEST_ETAB_ID;
    await closeDb();
    await client.close();
  }
});

test("routes publiques /api/spe-choix/public/[token]", async () => {
  const { client, db } = await makeDb();
  setIntegrationTestDb(db);
  try {
    const [etab] = await db.insert(etablissement).values({ slug: "spe2", name: "Spé test 2", dataBucket: "scola-dev" }).returning();
    process.env.SCOLA_TEST_ETAB_ID = etab.id;
    await db.insert(eleve).values({ etablissementId: etab.id, sourceKey: "p:Z", nom: "Z", prenom: "Zoé", folderName: "Z", classe: "2NDE1", status: "inscrit" });
    const { GET, POST } = await import("@/app/api/spe-choix/public/[token]/route");
    await runWithTenant(tenant, async () => {
      const camp = await createCampagne({ title: "T", classes: ["2NDE1"] });
      await addCreneaux(camp.id, [{ spe: "SVT", ...slot(DAY, "09:00", "09:30"), places: 2 }]);
      await updateCampagne(camp.id, { status: "ouverte" });
      const [l] = await issueEleveLinks(camp.id, { onlyMissing: false }, "staff");
      const token = tokenOf(l.url);
      const ctx = (t: string) => ({ params: Promise.resolve({ token: t }) });
      const post = (t: string, body: unknown) =>
        POST(new Request("http://x", { method: "POST", body: JSON.stringify(body) }), ctx(t));

      const bad = await GET(new Request("http://x"), ctx("jeton-invalide"));
      assert.equal(bad.status, 404);
      assert.equal(bad.headers.get("cache-control"), "no-store");

      const g = await GET(new Request("http://x"), ctx(token));
      assert.equal(g.status, 200);
      const cid = (await g.json()).dossier.creneaux[0].id as string;

      assert.equal((await post(token, { action: "n-importe-quoi" })).status, 400);
      assert.equal((await post(token, { action: "choisir", creneauId: "pas-un-uuid" })).status, 400);
      const ok = await post(token, { action: "choisir", creneauId: cid });
      assert.equal(ok.status, 200);
      assert.equal((await ok.json()).dossier.nbChoix, 1);
      const refus = await post(token, { action: "valider" });
      assert.equal(refus.status, 400);
      assert.match((await refus.json()).error, /manque 3/i);
      assert.equal((await post("jeton-invalide", { action: "valider" })).status, 400);
    });
  } finally {
    delete process.env.SCOLA_TEST_ETAB_ID;
    await closeDb();
    await client.close();
  }
});
