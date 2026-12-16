import { NextResponse } from "next/server";
import { after } from "next/server";
import { and, asc, desc, eq, inArray } from "drizzle-orm";
import { getDb } from "@/db/index";
import {
  anneeScolaire,
  documentAccessRequest,
  eleve,
  eleveDocument,
  eleveFoyerLink,
  eleveScolarite,
  etablissementSite,
  foyer,
  foyerResponsable,
  foyerResponsableLien,
} from "@/db/schema";
import { getAppSession, requireAppUser } from "@/app/lib/intranet-session";
import {
  resolveCurrentEtablissementId,
  syncEleveScolariteFromEleveRow,
  ensureEleveFoyerFromParentContacts,
  eleveSourceKey,
} from "@/app/lib/ent-core-db";
import {
  canDecideDocumentAccessGrant,
  canDeleteEleveAccompagnementDocument,
  canDeleteEleveDocument,
  canDeleteSpecificEleveDocument,
  canOpenDocumentWithoutGrant,
  canRegisterEleveDocument,
  eleveDocCategoriesMetaForRoles,
  eleveDocTiroirsForRoles,
  listEleveDocumentsForViewer,
  getLatestAccompagnementDocumentsForEleve,
  recordEleveAccessAudit,
  type EleveDocConfidentialite,
  type EleveDocTiroir,
} from "@/app/lib/eleve-dossier-access";
import { normalizeDocumentAccessDurationDays } from "@/app/lib/eleve-document-access-duration";
import {
  documentAccessOwnerKind,
  notifyDocumentAccessOwner,
} from "@/app/lib/eleve-document-access-notify";
import {
  accompagnementKindDef,
  detectAccompagnementKind,
  isAccompagnementDocumentTitle,
} from "@/app/lib/eleve-pap";
import {
  eleveDocumentFileProxyPath,
  resolveEleveDocumentS3Key,
} from "@/app/lib/eleve-document-file";
import { getTenantDataS3Client } from "@/app/lib/s3-clients";
import { getBucketName } from "@/app/lib/s3-storage";
import { DeleteObjectCommand } from "@aws-sdk/client-s3";
import { s3Key } from "@/app/lib/s3-path";
import {
  isProfesseurScopedDossierViewer,
  listAssignedClassesForTeacher,
  listClassmatesForEleve,
  sanitizeEleveRowForProfViewer,
  teacherCanAccessEleveClasse,
} from "@/app/lib/eleve-dossier-prof";
import { hasGlobalAdminRole, INTRANET_DIRECTION_SLUGS } from "@/app/lib/intranet-roles";
import { hasRole } from "@/app/lib/intranet-role-utils";
import {
  buildEleveDossierClassCatalog,
  dossierClassOptionsForSite,
  type EleveDossierClassCatalog,
} from "@/app/lib/eleve-dossier-catalog";
import { listObservedClassNames } from "@/app/lib/classe-site-mapping";
import {
  filterObservedClassesForCurrentYearUi,
  loadOfficialSchoolClasses,
} from "@/app/lib/nomenclature-classes";
import {
  buildEleveMealWeek,
  buildEleveSyntheseSnapshot,
  eleveInitials,
  type EleveSyntheseSnapshot,
} from "@/app/lib/eleve-dossier-synthese";
import { eleveStatusLabel } from "@/app/lib/eleve-dossier-labels";
import { elevePhotoProxyPath, getElevePhotoUrl } from "@/app/lib/eleve-photos";
import { isMissingRelationError } from "@/app/lib/foyers-import/lien-parente";
import { lookupMefLabel } from "@/app/lib/nomenclature-import/enrich-eleves-mef";
import {
  countMidiFromGrille,
  parseEleveGrilleRepas,
} from "@/app/lib/eleve-grille-repas";
import { listMoyennesForEleve } from "@/app/lib/notes-saisie-db";
import { COMPETENCE_NIVEAUX, listCompetencesForEleve } from "@/app/lib/notes-competences-db";
import { listAbsencesForEleve } from "@/app/lib/vs-absences-db";
import { listSanctionsForEleve } from "@/app/lib/vs-sanctions-db";
import { listCarnetForEleve } from "@/app/lib/vs-carnet-db";
import { countFacturesEnRetardForEleve } from "@/app/lib/facturation-db";
import { listGroupesForEleve } from "@/app/lib/groupes-pedagogiques-db";
import { parisDateKey } from "@/app/lib/paris-time";
import { chunkArray } from "@/app/lib/db-in-chunks";

type Ctx = { params: Promise<{ id: string }> };

const TIROIRS: EleveDocTiroir[] = [
  "scolaire",
  "inscription",
  "facturation",
  "voyages",
  "sante",
  "vie_scolaire",
  "orientation",
  "psychologue",
];
const CONFIDS: EleveDocConfidentialite[] = ["standard", "restreint", "sante"];

function isExactAdmin(roles: string[]): boolean {
  return roles.includes("admin") || hasGlobalAdminRole(roles);
}

function isDirection(roles: string[]): boolean {
  return INTRANET_DIRECTION_SLUGS.some((slug) => roles.includes(slug));
}

function minimalDossierSynthese(
  eleveId: string,
  row: {
    nom: string;
    prenom: string;
    classe: string | null;
    status: string;
    mef?: string | null;
    ine?: string | null;
  },
): EleveSyntheseSnapshot {
  return {
    statusLabel: eleveStatusLabel(row.status),
    classeLabel: row.classe,
    siteLabel: null,
    initials: eleveInitials(row.prenom, row.nom),
    photoUrl: elevePhotoProxyPath(eleveId),
    mef: row.mef?.trim() || null,
    ine: row.ine?.trim() || null,
    groupesAcademiques: [],
    groupesInternes: [],
    groupesEdt: [],
    restauration: buildEleveMealWeek({
      demiPension: false,
      repasParSemaine: null,
      interne: false,
    }),
    internat: { actif: false, roomLabel: null },
    notesTrimestre: {
      available: false,
      label: "Notes — trimestre en cours",
      value: "—",
      detail: "Chargement allégé.",
    },
    absences: {
      available: false,
      label: "Absences & retards",
      value: "—",
      detail: "Chargement allégé.",
    },
    finances: {
      available: false,
      label: "Facturation famille",
      detail: "Chargement allégé.",
    },
  };
}

function canEditStructure(
  roles: string[],
  opts: { orgAdmin?: boolean; platformAdmin?: boolean },
): boolean {
  return Boolean(
    opts.orgAdmin ||
      opts.platformAdmin ||
      isExactAdmin(roles) ||
      isDirection(roles) ||
      hasRole(roles, "administratif"),
  );
}

export async function GET(req: Request, ctx: Ctx) {
  try {
  const gate = await requireAppUser();
  if (!gate.ok) {
    return NextResponse.json({ error: "Non autorisé.", code: "AUTH_REQUIRED" }, { status: 401 });
  }

  const { id } = await ctx.params;
  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) {
    return NextResponse.json({ error: "Établissement introuvable." }, { status: 400 });
  }

  const authUserId = gate.user.id;
  const businessUserId = gate.user.businessUserId;
  const roles = Array.isArray(gate.user.roles) ? gate.user.roles : [];
  const orgAdmin = Boolean(gate.user.orgAdmin);
  const platformAdmin = Boolean(gate.user.platformAdmin);
  const { canOpenEleveDossierDetail } = await import("@/app/lib/accueil-access");
  if (!canOpenEleveDossierDetail({ roles, orgAdmin, platformAdmin })) {
    return NextResponse.json(
      { error: "Consultation liste uniquement.", code: "DOSSIER_DETAIL_FORBIDDEN" },
      { status: 403 },
    );
  }
  const { loadModuleAccess } = await import("@/app/lib/module-access-store");
  const { dossierSectionsForRolesWithAccess } = await import("@/app/lib/module-access");
  const access = await loadModuleAccess();
  const sections = [
    ...dossierSectionsForRolesWithAccess(
      roles,
      { orgAdmin, platformAdmin },
      access,
      { userId: authUserId, businessUserId },
    ),
  ];
  const profRestrictedView = isProfesseurScopedDossierViewer({ roles, orgAdmin, platformAdmin });

  const db = getDb();
  const [row] = await db
    .select()
    .from(eleve)
    .where(and(eq(eleve.etablissementId, etabId), eq(eleve.id, id)))
    .limit(1);
  if (!row) {
    return NextResponse.json({ error: "Élève introuvable." }, { status: 404 });
  }

  let assignedClassesForProf: string[] | undefined;
  if (profRestrictedView) {
    assignedClassesForProf = await listAssignedClassesForTeacher(businessUserId);
    // Hors classe = invisible (même réponse qu’introuvable), pas un 403.
    if (!teacherCanAccessEleveClasse(row.classe, assignedClassesForProf)) {
      return NextResponse.json({ error: "Élève introuvable." }, { status: 404 });
    }
    // Consulter la fiche = acquitter les alertes PAP/PAI/PPS de cet élève.
    after(async () => {
      try {
        const { markAccompagnementAlertsSeenForEleve } = await import(
          "@/app/lib/eleve-accompagnement-alerts"
        );
        await markAccompagnementAlertsSeenForEleve({
          etablissementId: etabId,
          businessUserId,
          eleveId: id,
        });
      } catch (err) {
        console.warn("[eleves/dossier] mark accompagnement alerts seen", err);
      }
    });
  }

  const needDocs = sections.includes("documents");
  const needNotes = sections.includes("notes");
  const needVs = sections.includes("vie_scolaire");
  const needScol = sections.includes("scolarite");
  const needFactu = sections.includes("facturation");
  const needFamille = sections.includes("famille");
  const dossierUrl = new URL(req.url);
  const loadExtras = dossierUrl.searchParams.get("part") === "extras";
  const focus = dossierUrl.searchParams.get("focus")?.trim().toLowerCase() ?? "";
  const inscriptionFocus =
    loadExtras && (focus === "inscription" || focus === "documents");
  const loadHeavyExtras = loadExtras && !inscriptionFocus;

  // Rattrapage hors chemin critique : sync scolarité en arrière-plan.
  after(async () => {
    try {
      await syncEleveScolariteFromEleveRow(etabId, {
        id: row.id,
        classe: row.classe,
        regime: row.regime,
        status: row.status,
        dateSortie: row.dateSortie,
      });
    } catch (e) {
      console.warn("[eleves/dossier] sync scolarité", e);
    }
  });

  // GET ?part=extras = notes / VS / docs / camarades / factu / foyers.
  // GET socle = identité + scolarité + sites (premier écran).
  const [scolarites, links, sites, annees, groupesEleve, extrasPack] = await Promise.all([
    db
      .select()
      .from(eleveScolarite)
      .where(and(eq(eleveScolarite.etablissementId, etabId), eq(eleveScolarite.eleveId, id)))
      .orderBy(desc(eleveScolarite.createdAt)),
    needFamille && loadHeavyExtras
      ? db
          .select()
          .from(eleveFoyerLink)
          .where(and(eq(eleveFoyerLink.etablissementId, etabId), eq(eleveFoyerLink.eleveId, id)))
      : Promise.resolve([] as (typeof eleveFoyerLink.$inferSelect)[]),
    db
      .select({
        siteId: etablissementSite.siteId,
        label: etablissementSite.label,
        kind: etablissementSite.kind,
      })
      .from(etablissementSite)
      .where(eq(etablissementSite.etablissementId, etabId))
      .orderBy(asc(etablissementSite.label)),
    db
      .select({
        id: anneeScolaire.id,
        label: anneeScolaire.label,
        isCurrent: anneeScolaire.isCurrent,
      })
      .from(anneeScolaire)
      .where(eq(anneeScolaire.etablissementId, etabId))
      .orderBy(desc(anneeScolaire.label)),
    listGroupesForEleve(etabId, id).catch(() => []),
    loadExtras
      ? Promise.all([
          needDocs
            ? listEleveDocumentsForViewer({
                etablissementId: etabId,
                eleveId: id,
                userId: authUserId,
                roles,
                orgAdmin,
                platformAdmin,
              }).catch((err) => {
                console.error("[eleves/dossier] documents viewer", err);
                return [];
              })
            : Promise.resolve([]),
          loadHeavyExtras && needNotes
            ? listMoyennesForEleve(etabId, id).catch(() => [])
            : Promise.resolve([]),
          loadHeavyExtras && needNotes
            ? listCompetencesForEleve(etabId, id).catch(() => [])
            : Promise.resolve([]),
          loadHeavyExtras && needVs
            ? listAbsencesForEleve(etabId, id, { limit: 40 }).catch(() => [])
            : Promise.resolve([]),
          loadHeavyExtras && needVs
            ? listSanctionsForEleve(etabId, id, { limit: 30 }).catch(() => [])
            : Promise.resolve([]),
          loadHeavyExtras && needVs
            ? listCarnetForEleve(etabId, id, { limit: 30 }).catch(() => [])
            : Promise.resolve([]),
          loadHeavyExtras && needFactu
            ? countFacturesEnRetardForEleve(etabId, id, parisDateKey(new Date()))
                .then((enRetard) => ({
                  available: true as const,
                  label: enRetard > 0 ? `${enRetard} facture(s) en retard` : "Facturation à jour",
                  detail:
                    enRetard > 0
                      ? "Échéance dépassée — voir l’onglet Finances"
                      : "Aucune facture émise en retard pour ce foyer.",
                }))
                .catch(() => undefined)
            : Promise.resolve(undefined),
          loadHeavyExtras && row.classe
            ? listClassmatesForEleve(etabId, row.classe, {
                excludeEleveId: id,
                assignedClasses: assignedClassesForProf,
              }).catch(() => [])
            : Promise.resolve([]),
          loadHeavyExtras
            ? getLatestAccompagnementDocumentsForEleve({
                etablissementId: etabId,
                eleveId: id,
              }).catch(() => [])
            : Promise.resolve([]),
        ])
      : Promise.resolve(null),
  ]);
  const documentsRaw = extrasPack?.[0] ?? [];
  const notesRaw = extrasPack?.[1] ?? [];
  const competencesRaw = extrasPack?.[2] ?? [];
  const absencesRaw = extrasPack?.[3] ?? [];
  const sanctionsRaw = extrasPack?.[4] ?? [];
  const carnetRaw = extrasPack?.[5] ?? [];
  const financesSynthese = extrasPack?.[6];
  const classmates = extrasPack?.[7] ?? [];
  const accompagnementDocs = extrasPack?.[8] ?? [];

  // Foyers : 2 requêtes max au lieu de N+1
  const foyers: Array<{
    id: string;
    label: string;
    adresse: string | null;
    codePostal: string | null;
    ville: string | null;
    payeurEstFoyer: boolean;
    relation: string;
    /** Tous les enfants du foyer (personnel habilité uniquement, lecture seule). */
    enfants?: Array<{
      id: string;
      nom: string;
      prenom: string;
      classe: string | null;
      /** URL pré-signée courte (photo élève), jamais une URL publique permanente. */
      photoUrl?: string | null;
    }>;
    responsables: Array<{
      id: string;
      nom: string;
      prenom: string;
      email: string | null;
      telephone: string | null;
      autoriteParentale: boolean;
      contactUrgence: boolean;
      payeur: boolean;
      rang: number;
      compteFamille?: boolean;
      peutRecuperer?: boolean;
      /** Lien de parenté avec CET élève (personnel habilité uniquement). */
      lien?: string | null;
    }>;
  }> = [];
  if (links.length) {
    const foyerIds = [...new Set(links.map((l) => l.foyerId))];
    const foyerRows: (typeof foyer.$inferSelect)[] = [];
    const respRows: (typeof foyerResponsable.$inferSelect)[] = [];
    for (const batch of chunkArray(foyerIds)) {
      const [batchFoyers, batchResps] = await Promise.all([
        db
          .select()
          .from(foyer)
          .where(and(eq(foyer.etablissementId, etabId), inArray(foyer.id, batch))),
        db
          .select()
          .from(foyerResponsable)
          .where(
            and(
              eq(foyerResponsable.etablissementId, etabId),
              inArray(foyerResponsable.foyerId, batch),
            ),
          )
          .orderBy(asc(foyerResponsable.rang)),
      ]);
      foyerRows.push(...batchFoyers);
      respRows.push(...batchResps);
    }
    const foyerById = new Map(foyerRows.map((f) => [f.id, f]));
    // Fratrie / rapprochement par famille : réservé au personnel qui gère la structure (pas aux profs).
    const enfantsByFoyer = new Map<
      string,
      Array<{ id: string; nom: string; prenom: string; classe: string | null; photoUrl?: string | null }>
    >();
    const structureView = canEditStructure(roles, { orgAdmin, platformAdmin }) && !profRestrictedView;
    // Liens de parenté avec cet élève (table absente tant que la migration 0074 n'est pas appliquée).
    const lienByResp = new Map<string, string>();
    if (structureView && respRows.length) {
      try {
        for (const batch of chunkArray(respRows.map((r) => r.id))) {
          const rows = await db
            .select({ responsableId: foyerResponsableLien.responsableId, lien: foyerResponsableLien.lien })
            .from(foyerResponsableLien)
            .where(
              and(
                eq(foyerResponsableLien.etablissementId, etabId),
                eq(foyerResponsableLien.eleveId, id),
                inArray(foyerResponsableLien.responsableId, batch),
              ),
            );
          for (const r of rows) lienByResp.set(r.responsableId, r.lien);
        }
      } catch (e) {
        if (!isMissingRelationError(e)) console.warn("[eleves/dossier] liens de parenté", e);
      }
    }
    if (structureView) {
      for (const batch of chunkArray(foyerIds)) {
        const kids = await db
          .select({
            foyerId: eleveFoyerLink.foyerId,
            id: eleve.id,
            nom: eleve.nom,
            prenom: eleve.prenom,
            classe: eleve.classe,
            ine: eleve.ine,
            photoKey: eleve.photoKey,
            folderName: eleve.folderName,
          })
          .from(eleveFoyerLink)
          .innerJoin(eleve, eq(eleve.id, eleveFoyerLink.eleveId))
          .where(and(eq(eleveFoyerLink.etablissementId, etabId), inArray(eleveFoyerLink.foyerId, batch)))
          .orderBy(asc(eleve.nom), asc(eleve.prenom));
        // Photos : URL pré-signées courtes générées ici, en lot (le cache d'index est partagé).
        const photos = await Promise.all(
          kids.map((k) =>
            getElevePhotoUrl({
              nom: k.nom,
              prenom: k.prenom,
              ine: k.ine || "",
              photoKey: k.photoKey ?? undefined,
              folderName: k.folderName || "",
            }).catch(() => null),
          ),
        );
        kids.forEach((k, i) => {
          const l = enfantsByFoyer.get(k.foyerId) ?? [];
          l.push({ id: k.id, nom: k.nom, prenom: k.prenom, classe: k.classe, photoUrl: photos[i] ?? null });
          enfantsByFoyer.set(k.foyerId, l);
        });
      }
    }
    const respByFoyer = new Map<string, typeof respRows>();
    for (const r of respRows) {
      const list = respByFoyer.get(r.foyerId) || [];
      list.push(r);
      respByFoyer.set(r.foyerId, list);
    }
    for (const link of links) {
      const f = foyerById.get(link.foyerId);
      if (!f) continue;
      const responsables = respByFoyer.get(f.id) || [];
      foyers.push({
        id: f.id,
        label: f.label,
        adresse: f.adresse,
        codePostal: f.codePostal,
        ville: f.ville,
        payeurEstFoyer: f.payeurEstFoyer,
        relation: link.relation,
        ...(enfantsByFoyer.has(f.id) ? { enfants: enfantsByFoyer.get(f.id) } : {}),
        responsables: responsables.map((r) => ({
          id: r.id,
          nom: r.nom,
          prenom: r.prenom,
          email: r.email,
          telephone: r.telephone,
          autoriteParentale: r.autoriteParentale,
          contactUrgence: r.contactUrgence,
          payeur: r.payeur,
          rang: r.rang,
          ...(structureView
            ? { compteFamille: !!r.userId, peutRecuperer: r.peutRecuperer, lien: lienByResp.get(r.id) ?? null }
            : {}),
        })),
      });
    }
  }

  const documents = documentsRaw.map((d) => ({
    ...d,
    createdAt:
      d.createdAt instanceof Date ? d.createdAt.toISOString() : String(d.createdAt ?? ""),
  }));

  let pendingAccessRequests: Array<{
    id: string;
    documentId: string;
    requesterUserId: string;
    durationDays: number;
    note: string | null;
    createdAt: string;
    docTitle: string;
  }> = [];
  if (needDocs && loadHeavyExtras) {
    try {
      pendingAccessRequests = await db
        .select({
          id: documentAccessRequest.id,
          documentId: documentAccessRequest.documentId,
          requesterUserId: documentAccessRequest.requesterUserId,
          durationDays: documentAccessRequest.durationDays,
          note: documentAccessRequest.note,
          createdAt: documentAccessRequest.createdAt,
          docTitle: eleveDocument.title,
          docTiroir: eleveDocument.tiroir,
          docConfidentialite: eleveDocument.confidentialite,
        })
        .from(documentAccessRequest)
        .innerJoin(eleveDocument, eq(documentAccessRequest.documentId, eleveDocument.id))
        .where(
          and(
            eq(documentAccessRequest.etablissementId, etabId),
            eq(eleveDocument.eleveId, id),
            eq(documentAccessRequest.status, "pending"),
          ),
        )
        .orderBy(desc(documentAccessRequest.createdAt))
        .limit(50)
        .then((rows) =>
          rows
            .filter((r) =>
              canDecideDocumentAccessGrant(
                {
                  tiroir: r.docTiroir,
                  title: r.docTitle,
                  confidentialite: r.docConfidentialite,
                },
                roles,
                { orgAdmin, platformAdmin },
              ),
            )
            .map((r) => ({
              id: r.id,
              documentId: r.documentId,
              requesterUserId: r.requesterUserId,
              durationDays: r.durationDays,
              note: r.note,
              createdAt:
                r.createdAt instanceof Date
                  ? r.createdAt.toISOString()
                  : String(r.createdAt ?? ""),
              docTitle: r.docTitle,
            })),
        );
    } catch (pendingErr) {
      console.error("[eleves/dossier] pendingAccessRequests", pendingErr);
      pendingAccessRequests = [];
    }
  }

  type AccompagnementPayload = {
    kind: "pap" | "pai" | "pps" | "gevasco";
    code: string;
    label: string;
    id: string;
    title: string;
    fileUrl: string | null;
    mimeType: string | null;
    createdAt: string;
    canOpen: boolean;
  };
  const accompagnementsPayload: AccompagnementPayload[] = [];
  for (const row of accompagnementDocs) {
    const asDoc = {
      tiroir: "sante" as const,
      confidentialite: "standard" as const,
      title: row.title,
    };
    const canOpen = canOpenDocumentWithoutGrant(asDoc, roles, {
      orgAdmin,
      platformAdmin,
    });
    const def = accompagnementKindDef(row.kind);
    accompagnementsPayload.push({
      kind: row.kind,
      code: def.code,
      label: def.fullLabel,
      id: row.id,
      title: row.title,
      fileUrl: canOpen ? eleveDocumentFileProxyPath(id, row.id) : null,
      mimeType: row.mimeType,
      createdAt:
        row.createdAt instanceof Date
          ? row.createdAt.toISOString()
          : String(row.createdAt ?? ""),
      canOpen,
    });
  }
  /** Compat : dernier PAP seul (clients qui lisent encore `pap`). */
  const papPayload = accompagnementsPayload.find((a) => a.kind === "pap") ?? null;

  // Audit non bloquant
  after(() => {
    void recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "fiche_eleve",
      resourceId: id,
      eleveId: id,
      action: "view",
    }).catch((auditErr) => console.error("[eleves/dossier] audit view", auditErr));
  });

  const catalogFallback: EleveDossierClassCatalog = {
    sites: sites.map((s) => ({ siteId: s.siteId, label: s.label, kind: s.kind })),
    siteLabelById: new Map(sites.map((s) => [s.siteId, s.label])),
    classToSiteId: new Map<string, string>(),
    classOptions: [],
  };
  let catalog: EleveDossierClassCatalog = catalogFallback;
  /** Catalogue classes : toujours si édition structure (changement de classe synthèse)
   *  ou extras lourds (enrichissement liste / site). Cache Valkey / mémoire côté catalog. */
  const needClassCatalog =
    loadHeavyExtras || canEditStructure(roles, { orgAdmin, platformAdmin });
  if (needClassCatalog) {
    try {
      catalog = await buildEleveDossierClassCatalog(sites, { etablissementId: etabId });
    } catch (catalogErr) {
      console.error("[eleves/dossier] catalog", catalogErr);
      catalog = catalogFallback;
    }
  }
  let classOptionsForUi = catalog.classOptions.map((o) => ({
    value: o.value,
    label: o.label,
    siteId: o.siteId ?? null,
  }));
  if (needClassCatalog) {
    try {
      const [observedRaw, official] = await Promise.all([
        listObservedClassNames(etabId).catch(() => [] as string[]),
        loadOfficialSchoolClasses(etabId).catch(() => null),
      ]);
      const extraClasses = filterObservedClassesForCurrentYearUi(observedRaw, official);
      classOptionsForUi = dossierClassOptionsForSite(catalog, undefined, extraClasses).map(
        (o) => ({
          value: o.value,
          label: o.label,
          siteId: o.siteId ?? null,
        }),
      );
    } catch (classOptsErr) {
      console.warn("[eleves/dossier] classOptions année en cours", classOptsErr);
    }
  }
  const currentScolarite = scolarites[0] ?? null;
  const siteIdFromScolarite = currentScolarite?.siteId ?? null;

  const notesMoyennes = notesRaw.map((r) => ({
    matiereLibelle: r.matiereLibelle,
    moyenne: r.moyenne,
    nbNotes: r.nbNotes,
    periodeId: r.periodeId,
    periodeLibelle: r.periodeLibelle,
    periodeStatut: r.periodeStatut,
  }));

  const competences = competencesRaw.map((r) => ({
    domaineLibelle: r.domaineLibelle,
    itemLibelle: r.itemLibelle,
    niveau: r.niveau,
    niveauLabel: COMPETENCE_NIVEAUX.find((n) => n.code === r.niveau)?.label || "—",
    periodeId: r.periodeId,
  }));

  const absencesEleve = absencesRaw.map((r) => ({
    id: r.id,
    dateDebut: String(r.dateDebut),
    dateFin: String(r.dateFin),
    heureDebut: r.heureDebut,
    heureFin: r.heureFin,
    type: r.type,
    statut: r.statut,
    justifie: r.justifie,
    motif: r.motif,
    source: r.source,
    canal: r.canal,
    createdByNom: r.createdByNom,
  }));
  const sanctionsEleve = sanctionsRaw.map((r) => ({
    id: r.id,
    typeLibelle: r.typeLibelle,
    dateSanction: r.dateSanction,
    motif: r.motif,
    createdByNom: r.createdByNom,
  }));
  const carnetEleve = carnetRaw.map((r) => ({
    id: r.id,
    dateEntree: r.dateEntree,
    categorie: r.categorie,
    titre: r.titre,
    corps: r.corps,
    signeAt: r.signeAt ? r.signeAt.toISOString() : null,
    signeParNom: r.signeParNom,
    createdByNom: r.createdByNom,
  }));

  let absencesSynthese: {
    available: boolean;
    label: string;
    value: string;
    detail: string;
  } | undefined;
  if (needVs) {
    const aTraiter = absencesEleve.filter((a) => a.statut === "a_traiter").length;
    const totalAbs = absencesEleve.filter((a) => a.type === "absence").length;
    const totalRetards = absencesEleve.filter((a) => a.type === "retard").length;
    absencesSynthese = {
      available: true,
      label:
        totalAbs + totalRetards === 0
          ? "Aucune absence récente"
          : `${totalAbs} absence(s) · ${totalRetards} retard(s)`,
      value: String(totalAbs + totalRetards),
      detail:
        aTraiter > 0
          ? `${aTraiter} à traiter · ${sanctionsEleve.length} sanction(s) active(s)`
          : `${sanctionsEleve.length} sanction(s) active(s)`,
    };
  }

  let mefLabel = row.mef;
  if (loadHeavyExtras) {
    try {
      mefLabel = (await lookupMefLabel(etabId, row.mef)) || row.mef;
    } catch (mefErr) {
      console.warn("[eleves/dossier] lookup MEF", mefErr);
      mefLabel = row.mef;
    }
  }

  // Régime en vigueur aujourd'hui (périodes), à défaut celui de la fiche.
  let regimeEnVigueur: string | null = row.regime ?? null;
  if (!inscriptionFocus) {
    try {
      const { getRegimeAtDate } = await import("@/app/lib/eleve-core/port");
      regimeEnVigueur =
        (await getRegimeAtDate({
          etablissementId: etabId,
          eleveId: id,
          on: parisDateKey(new Date()),
        })) ?? regimeEnVigueur;
    } catch (regimeErr) {
      console.warn("[eleves/dossier] régime en vigueur", regimeErr);
    }
  }

  let synthese: EleveSyntheseSnapshot;
  if (inscriptionFocus) {
    synthese = minimalDossierSynthese(row.id, row);
  } else {
    try {
      synthese = await buildEleveSyntheseSnapshot({
        eleveId: row.id,
        eleve: {
          nom: row.nom,
          prenom: row.prenom,
          classe: row.classe,
          status: row.status,
          ine: row.ine,
          mef: mefLabel,
          folderName: row.folderName,
          siteId: siteIdFromScolarite,
        },
        scolarite: currentScolarite
          ? {
              demiPension: currentScolarite.demiPension,
              repasParSemaine: currentScolarite.repasParSemaine,
              siteId: currentScolarite.siteId,
              grilleRepas: currentScolarite.grilleRepas,
            }
          : null,
        catalog,
        notesMoyennes,
        absences: absencesSynthese,
        finances: financesSynthese,
        groupes: groupesEleve,
        regime: regimeEnVigueur,
        includeHeavyExtras: false,
      });
    } catch (syntheseErr) {
      console.error("[eleves/dossier] synthese", syntheseErr);
      synthese = minimalDossierSynthese(row.id, { ...row, mef: mefLabel });
    }
  }

  let canDeleteElevePermanent = false;
  try {
    canDeleteElevePermanent = (
      await import("@/app/lib/eleve-delete-permanent")
    ).canDeleteElevePermanently(roles, { orgAdmin, platformAdmin });
  } catch (permErr) {
    console.warn("[eleves/dossier] canDeleteElevePermanent", permErr);
  }

  const elevePayload = profRestrictedView ? sanitizeEleveRowForProfViewer(row) : row;
  const scolaritesPayload = scolarites.map((s) => ({
    ...s,
    createdAt:
      s.createdAt instanceof Date ? s.createdAt.toISOString() : String(s.createdAt ?? ""),
    updatedAt:
      s.updatedAt instanceof Date ? s.updatedAt.toISOString() : String(s.updatedAt ?? ""),
  }));

  return NextResponse.json({
    part: loadExtras ? "extras" : "core",
    focus: inscriptionFocus ? focus : undefined,
    eleve: elevePayload,
    sections,
    scolarites: scolaritesPayload,
    groupes: needScol ? groupesEleve : [],
    foyers: needFamille ? foyers : [],
    classmates,
    notes: needNotes ? notesMoyennes : [],
    competences: needNotes ? competences : [],
    absences: needVs ? absencesEleve : [],
    sanctions: needVs ? sanctionsEleve : [],
    carnet: needVs ? carnetEleve : [],
    documents,
    accompagnements: accompagnementsPayload,
    pap: papPayload,
    meta: {
      sites,
      annees,
      canEditStructure: canEditStructure(roles, { orgAdmin, platformAdmin }),
      canUploadPap: canRegisterEleveDocument("sante", "standard", roles, {
        orgAdmin,
        platformAdmin,
      }),
      canUploadAccompagnement: canRegisterEleveDocument("sante", "standard", roles, {
        orgAdmin,
        platformAdmin,
      }),
      canDeleteAccompagnement: canDeleteEleveAccompagnementDocument(roles, {
        orgAdmin,
        platformAdmin,
      }),
      canDeleteDocuments: canDeleteEleveDocument(roles, {
        orgAdmin,
        platformAdmin,
      }),
      canDeleteElevePermanent,
      profRestrictedView,
      /** Classes officiels Siècle + observées année (même filtre que Voyages / liste dossiers). */
      classOptions: classOptionsForUi,
      tiroirs: [...eleveDocTiroirsForRoles(roles, { orgAdmin, platformAdmin })],
      docCategories: eleveDocCategoriesMetaForRoles(roles, { orgAdmin, platformAdmin }),
    },
    pendingAccessRequests,
    enCoursMaintenant: {
      activity: null,
      reason: "pas_edt" as const,
      label: "Emploi du temps indisponible",
    },
    synthese,
  });
  } catch (error) {
    console.error("[eleves/dossier GET]", error);
    return NextResponse.json(
      {
        error: "Impossible de charger le dossier élève.",
        code: "DOSSIER_GET_ERROR",
        detail: error instanceof Error ? error.message : String(error),
      },
      { status: 500 },
    );
  }
}

type DossierBody = {
  action?: string;
  /** Sortie de l’établissement : AAAA-MM-JJ. */
  dateSortie?: string;
  title?: string;
  anneeLabel?: string;
  label?: string;
  adresse?: string;
  codePostal?: string;
  ville?: string;
  payeurEstFoyer?: boolean;
  relation?: string;
  foyerId?: string;
  responsable?: {
    nom?: string;
    prenom?: string;
    email?: string | null;
    telephone?: string | null;
    autoriteParentale?: boolean;
    contactUrgence?: boolean;
    payeur?: boolean;
  };
  siteId?: string | null;
  classe?: string | null;
  anneeScolaireId?: string | null;
  statut?: string;
  demiPension?: boolean;
  etablissementPrecedent?: string | null;
  closePrevious?: boolean;
  updateEleveClasse?: boolean;
  scolariteId?: string;
  grilleRepas?: unknown;
  regime?: string;
  effectiveOn?: string;
  documentId?: string;
  durationDays?: number;
  note?: string | null;
  requestId?: string;
  decision?: "approved" | "rejected";
  tiroir?: string;
  confidentialite?: string;
  s3Key?: string | null;
  fileUrl?: string | null;
  mimeType?: string | null;
  source?: string;
  /** Identité élève (nom / prénom / date / lieu de naissance). */
  nom?: string;
  prenom?: string;
  dateNaissance?: string | null;
  lieuNaissance?: string | null;
  /** Confirmation textuelle pour delete_eleve_permanent. */
  confirmation?: string;
};

export async function POST(req: Request, ctx: Ctx) {
  const gate = await requireAppUser();
  if (!gate.ok) {
    return NextResponse.json({ error: "Non autorisé.", code: "AUTH_REQUIRED" }, { status: 401 });
  }
  const { id } = await ctx.params;
  const etabId = await resolveCurrentEtablissementId();
  if (!etabId) {
    return NextResponse.json({ error: "Établissement introuvable." }, { status: 400 });
  }

  const authUserId = gate.user.id;
  const businessUserId = gate.user.businessUserId;
  const roles = Array.isArray(gate.user.roles) ? gate.user.roles : [];
  const orgAdmin = Boolean(gate.user.orgAdmin);
  const platformAdmin = Boolean(gate.user.platformAdmin);
  const { loadModuleAccess } = await import("@/app/lib/module-access-store");
  const { dossierSectionsForRolesWithAccess } = await import("@/app/lib/module-access");
  const access = await loadModuleAccess();
  const sections = dossierSectionsForRolesWithAccess(
    roles,
    { orgAdmin, platformAdmin },
    access,
    { userId: authUserId, businessUserId },
  );
  const body = (await req.json()) as DossierBody;
  const action = String(body.action || "");

  const { cacheInvalidateElevesDossiers } = await import("@/app/lib/valkey-cache");
  void cacheInvalidateElevesDossiers(etabId);

  const db = getDb();
  const [row] = await db
    .select()
    .from(eleve)
    .where(and(eq(eleve.etablissementId, etabId), eq(eleve.id, id)))
    .limit(1);
  if (!row) return NextResponse.json({ error: "Élève introuvable." }, { status: 404 });

  if (isProfesseurScopedDossierViewer({ roles, orgAdmin, platformAdmin })) {
    const assignedClasses = await listAssignedClassesForTeacher(businessUserId);
    // Hors classe = invisible, pas un 403.
    if (!teacherCanAccessEleveClasse(row.classe, assignedClasses)) {
      return NextResponse.json({ error: "Élève introuvable." }, { status: 404 });
    }
  }

  if (action === "ensure_foyer_from_contacts") {
    if (!sections.has("famille") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const created = await ensureEleveFoyerFromParentContacts(etabId, id, {
      nom: row.nom,
      prenom: row.prenom,
      parentEmail: row.parentEmail,
      parent1Email: row.parent1Email,
      parent2Email: row.parent2Email,
      parentPhone: row.parentPhone,
      parent1Phone: row.parent1Phone,
      parent2Phone: row.parent2Phone,
    });
    if (!created) {
      return NextResponse.json(
        { error: "Aucun contact importé exploitable, ou foyer déjà existant." },
        { status: 400 },
      );
    }
    return NextResponse.json({ success: true, created: true });
  }

  if (action === "create_foyer") {
    if (!sections.has("famille") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const resp = body.responsable;
    const nom = String(resp?.nom || "").trim();
    const prenom = String(resp?.prenom || "").trim();
    if (!nom || !prenom) {
      return NextResponse.json({ error: "Responsable : nom et prénom requis." }, { status: 400 });
    }
    const [f] = await db
      .insert(foyer)
      .values({
        etablissementId: etabId,
        label: String(body.label || `Foyer ${nom}`).trim() || "Foyer",
        adresse: body.adresse?.trim() || null,
        codePostal: body.codePostal?.trim() || null,
        ville: body.ville?.trim() || null,
        payeurEstFoyer: body.payeurEstFoyer !== false,
      })
      .returning();

    await db.insert(foyerResponsable).values({
      etablissementId: etabId,
      foyerId: f.id,
      nom,
      prenom,
      email: resp?.email?.trim() || null,
      telephone: resp?.telephone?.trim() || null,
      autoriteParentale: Boolean(resp?.autoriteParentale),
      contactUrgence: Boolean(resp?.contactUrgence),
      payeur: body.payeurEstFoyer !== false ? false : Boolean(resp?.payeur),
      rang: 1,
    });

    await db.insert(eleveFoyerLink).values({
      etablissementId: etabId,
      eleveId: id,
      foyerId: f.id,
      relation: String(body.relation || "principal").trim() || "principal",
    });

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "fiche_foyer",
      resourceId: f.id,
      eleveId: id,
      action: "create",
    });
    const { recordFoyerChanged } = await import("@/app/lib/eleve-core/port");
    await recordFoyerChanged(
      { etablissementId: etabId, eleveId: id, foyerId: f.id, action: "create_foyer" },
      { actorUserId: authUserId },
    );
    return NextResponse.json({ success: true, foyerId: f.id });
  }

  if (action === "add_responsable") {
    if (!sections.has("famille") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const foyerId = String(body.foyerId || "");
    if (!foyerId) {
      return NextResponse.json({ error: "foyerId requis." }, { status: 400 });
    }
    const [link] = await db
      .select()
      .from(eleveFoyerLink)
      .where(
        and(
          eq(eleveFoyerLink.etablissementId, etabId),
          eq(eleveFoyerLink.eleveId, id),
          eq(eleveFoyerLink.foyerId, foyerId),
        ),
      )
      .limit(1);
    if (!link) {
      return NextResponse.json({ error: "Foyer non lié à cet élève." }, { status: 404 });
    }
    const existing = await db
      .select({ id: foyerResponsable.id, rang: foyerResponsable.rang })
      .from(foyerResponsable)
      .where(
        and(eq(foyerResponsable.etablissementId, etabId), eq(foyerResponsable.foyerId, foyerId)),
      );
    if (existing.length >= 4) {
      return NextResponse.json({ error: "Maximum 4 responsables par foyer." }, { status: 400 });
    }
    const resp = body.responsable;
    const nom = String(resp?.nom || "").trim();
    const prenom = String(resp?.prenom || "").trim();
    if (!nom || !prenom) {
      return NextResponse.json({ error: "Responsable : nom et prénom requis." }, { status: 400 });
    }
    const usedRangs = new Set(existing.map((r) => r.rang));
    let rang = 1;
    while (usedRangs.has(rang) && rang <= 4) rang += 1;

    const [created] = await db
      .insert(foyerResponsable)
      .values({
        etablissementId: etabId,
        foyerId,
        nom,
        prenom,
        email: resp?.email?.trim() || null,
        telephone: resp?.telephone?.trim() || null,
        autoriteParentale: Boolean(resp?.autoriteParentale),
        contactUrgence: Boolean(resp?.contactUrgence),
        payeur: Boolean(resp?.payeur),
        rang,
      })
      .returning();

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "fiche_foyer",
      resourceId: foyerId,
      eleveId: id,
      action: "update",
      metadata: { responsableId: created.id },
    });
    return NextResponse.json({ success: true, responsable: created });
  }

  if (action === "create_scolarite") {
    if (!sections.has("scolarite") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const classe = body.classe?.trim() || null;
    const siteId = body.siteId?.trim() || null;
    const statut = String(body.statut || "en_cours").trim() || "en_cours";
    const { applyClasseCourante, openPrevueScolarite } = await import("@/app/lib/eleve-core/port");
    const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");

    try {
      if (statut === "prevue") {
        const { scolariteId } = await openPrevueScolarite(
          {
            etablissementId: etabId,
            eleveId: id,
            classe,
            siteId,
            anneeScolaireId: body.anneeScolaireId || null,
            etablissementPrecedent: body.etablissementPrecedent?.trim() || null,
            demiPension: Boolean(body.demiPension),
          },
          { actorUserId: authUserId },
        );
        const [sc] = await db
          .select()
          .from(eleveScolarite)
          .where(eq(eleveScolarite.id, scolariteId))
          .limit(1);
        await recordEleveAccessAudit({
          etablissementId: etabId,
          actorUserId: authUserId,
          resourceType: "fiche_eleve",
          resourceId: id,
          eleveId: id,
          action: "create_scolarite",
          metadata: { scolariteId, siteId, classe, statut: "prevue" },
        });
        return NextResponse.json({ success: true, scolarite: sc });
      }

      if (!classe) {
        return NextResponse.json({ error: "Classe requise pour une scolarité en cours." }, { status: 400 });
      }
      const { scolariteId } = await applyClasseCourante(
        {
          etablissementId: etabId,
          eleveId: id,
          classe,
          siteId,
          anneeScolaireId: body.anneeScolaireId || null,
          etablissementPrecedent: body.etablissementPrecedent?.trim() || null,
        },
        { actorUserId: authUserId },
      );
      const [sc] = await db
        .select()
        .from(eleveScolarite)
        .where(eq(eleveScolarite.id, scolariteId))
        .limit(1);
      await recordEleveAccessAudit({
        etablissementId: etabId,
        actorUserId: authUserId,
        resourceType: "fiche_eleve",
        resourceId: id,
        eleveId: id,
        action: "create_scolarite",
        metadata: { scolariteId, siteId, classe },
      });
      return NextResponse.json({ success: true, scolarite: sc });
    } catch (error) {
      if (error instanceof EleveCoreError) {
        return NextResponse.json({ error: error.message, code: error.code }, { status: 400 });
      }
      throw error;
    }
  }

  if (action === "update_regime") {
    if (!sections.has("scolarite") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const regime = String(body.regime || "").trim();
    const effectiveOn = String(body.effectiveOn || "").trim();
    if (!regime || !effectiveOn) {
      return NextResponse.json(
        { error: "Régime et date d’effet (AAAA-MM-JJ) requis." },
        { status: 400 },
      );
    }
    const { applyRegimeChange } = await import("@/app/lib/eleve-core/port");
    const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");
    try {
      const result = await applyRegimeChange(
        {
          etablissementId: etabId,
          eleveId: id,
          regime,
          effectiveOn,
          scolariteId: body.scolariteId || undefined,
        },
        { actorUserId: authUserId },
      );
      if (result.noop) {
        // Régime déjà enregistré : aucun événement, donc pas de synchro internat.
        // On la relance pour remettre l'élève dans la liste de l'internat (appel).
        try {
          const { invalidateElevesRegistryCache } = await import("@/app/lib/eleves-registry");
          await invalidateElevesRegistryCache(etabId);
          const { listElevesFromDb } = await import("@/app/lib/ent-core-db");
          const one = (await listElevesFromDb(etabId)).find((e) => e.id === id);
          if (one) {
            const { syncOneEleveInternatRegime } = await import("@/app/lib/internat-import");
            await syncOneEleveInternatRegime(one, "dossier:update_regime");
          }
        } catch (syncErr) {
          console.error("[eleves/dossier] resync internat régime", syncErr);
        }
      }
      await recordEleveAccessAudit({
        etablissementId: etabId,
        actorUserId: authUserId,
        resourceType: "fiche_eleve",
        resourceId: id,
        eleveId: id,
        action: "update_regime",
        metadata: { ...result, regime, effectiveOn },
      });
      return NextResponse.json({ success: true, ...result });
    } catch (error) {
      if (error instanceof EleveCoreError) {
        return NextResponse.json({ error: error.message, code: error.code }, { status: 400 });
      }
      throw error;
    }
  }

  if (action === "update_grille_repas") {
    if (!sections.has("scolarite") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const grille = parseEleveGrilleRepas(body.grilleRepas, { allowEmpty: true });
    if (!grille) {
      return NextResponse.json({ error: "Grille repas invalide." }, { status: 400 });
    }

    const { ensureEleveScolariteGrilleRepasColumn } = await import(
      "@/app/lib/eleve-scolarite-schema"
    );
    await ensureEleveScolariteGrilleRepasColumn();

    let scolariteId = String(body.scolariteId || "").trim();
    if (!scolariteId) {
      const [current] = await db
        .select({ id: eleveScolarite.id })
        .from(eleveScolarite)
        .where(
          and(
            eq(eleveScolarite.etablissementId, etabId),
            eq(eleveScolarite.eleveId, id),
            eq(eleveScolarite.statut, "en_cours"),
          ),
        )
        .limit(1);
      scolariteId = current?.id || "";
    }
    if (!scolariteId) {
      return NextResponse.json(
        { error: "Aucune scolarité en cours — créez-en une avant la grille repas." },
        { status: 400 },
      );
    }

    const midiCount = countMidiFromGrille(grille);
    const [updated] = await db
      .update(eleveScolarite)
      .set({
        grilleRepas: grille,
        repasParSemaine: midiCount,
        demiPension: midiCount > 0,
        updatedAt: new Date(),
      })
      .where(
        and(
          eq(eleveScolarite.etablissementId, etabId),
          eq(eleveScolarite.eleveId, id),
          eq(eleveScolarite.id, scolariteId),
        ),
      )
      .returning();

    if (!updated) {
      return NextResponse.json({ error: "Scolarité introuvable." }, { status: 404 });
    }

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "fiche_eleve",
      resourceId: id,
      eleveId: id,
      action: "update_grille_repas",
      metadata: { scolariteId, repasParSemaine: midiCount },
    });
    const { recordMetierEvent } = await import("@/app/lib/eleve-core/journal");
    const { METIER_EVENT_TYPES } = await import("@/app/lib/eleve-core/events");
    const { runEleveCoreHooks } = await import("@/app/lib/eleve-core/hooks");
    const grilleEvent = {
      etablissementId: etabId,
      type: METIER_EVENT_TYPES.SCOLARITE_GRILLE_REPAS_CHANGED,
      aggregate: "scolarite" as const,
      aggregateId: scolariteId,
      eleveId: id,
      payload: { repasParSemaine: midiCount },
      actorUserId: authUserId,
    };
    await recordMetierEvent(grilleEvent);
    await runEleveCoreHooks(grilleEvent);
    return NextResponse.json({ success: true, scolarite: updated });
  }

  if (action === "register_document") {
    if (!sections.has("documents")) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const tiroir = String(body.tiroir || "") as EleveDocTiroir;
    if (!TIROIRS.includes(tiroir)) {
      return NextResponse.json({ error: "Tiroir invalide." }, { status: 400 });
    }
    const confidentialite = String(
      body.confidentialite || "standard",
    ) as EleveDocConfidentialite;
    if (!CONFIDS.includes(confidentialite)) {
      return NextResponse.json({ error: "Confidentialité invalide." }, { status: 400 });
    }
    const title = String(body.title || "").trim();
    if (!title) {
      return NextResponse.json({ error: "Titre requis." }, { status: 400 });
    }
    if (
      !canRegisterEleveDocument(tiroir, confidentialite, roles, {
        orgAdmin,
        platformAdmin,
      })
    ) {
      return NextResponse.json(
        { error: "Tiroir ou confidentialité non autorisé pour votre rôle." },
        { status: 403 },
      );
    }
    // Administratif / direction : tiroir santé = dispositifs d’accompagnement uniquement
    // (le médical reste à l’infirmerie).
    if (
      tiroir === "sante" &&
      !isAccompagnementDocumentTitle(title) &&
      !hasRole(roles, "infirmerie") &&
      !platformAdmin
    ) {
      return NextResponse.json(
        {
          error:
            "Pour le tiroir santé hors PAP/PAI/PPS/GEVASCO, seul l’infirmerie peut déposer. Utilisez le dépôt accompagnement pour un PAP.",
        },
        { status: 403 },
      );
    }

    // PAP / PAI / PPS / GEVASCO : retirer silencieusement les versos blancs (scans recto-verso).
    const registeredS3Key = body.s3Key ? String(body.s3Key) : null;
    if (registeredS3Key && isAccompagnementDocumentTitle(title)) {
      try {
        const { looksLikePdfUpload, stripBlankPagesInS3Object } = await import(
          "@/app/lib/pdf-strip-blank-pages"
        );
        if (
          looksLikePdfUpload({
            mimeType: body.mimeType,
            s3Key: registeredS3Key,
          })
        ) {
          await stripBlankPagesInS3Object(registeredS3Key);
        }
      } catch (stripErr) {
        console.warn("[eleves/dossier] strip blank pages (non bloquant)", stripErr);
      }
    }

    const [doc] = await db
      .insert(eleveDocument)
      .values({
        etablissementId: etabId,
        eleveId: id,
        tiroir,
        title,
        mimeType: body.mimeType || null,
        s3Key: registeredS3Key,
        fileUrl: body.fileUrl || null,
        anneeLabel: body.anneeLabel || null,
        confidentialite,
        source: body.source || "upload",
        createdByUserId: authUserId,
      })
      .returning();

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "document",
      resourceId: doc.id,
      eleveId: id,
      action: "create",
      metadata: { tiroir, source: doc.source },
    });
    return NextResponse.json({ success: true, document: doc });
  }

  if (action === "request_document_access") {
    if (!sections.has("documents")) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const documentId = String(body.documentId || "");
    if (!documentId) {
      return NextResponse.json({ error: "documentId requis." }, { status: 400 });
    }
    const [doc] = await db
      .select()
      .from(eleveDocument)
      .where(
        and(
          eq(eleveDocument.etablissementId, etabId),
          eq(eleveDocument.eleveId, id),
          eq(eleveDocument.id, documentId),
        ),
      )
      .limit(1);
    if (!doc) {
      return NextResponse.json({ error: "Document introuvable." }, { status: 404 });
    }

    // PAP / accompagnement : pas de demande — accès direct pédagogique.
    if (isAccompagnementDocumentTitle(doc.title)) {
      return NextResponse.json(
        {
          error:
            "Les dispositifs d’accompagnement (PAP, PAI, PPS, GEVASCO) sont accessibles directement — aucune demande requise.",
        },
        { status: 400 },
      );
    }

    const ownerKind = documentAccessOwnerKind(doc);
    if (ownerKind === "direction") {
      return NextResponse.json(
        { error: "Ce document n’utilise pas le circuit de demande d’accès." },
        { status: 400 },
      );
    }

    // Le propriétaire du silo n’a pas à demander.
    if (canDecideDocumentAccessGrant(doc, roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json(
        { error: "Vous avez déjà accès à ce document." },
        { status: 400 },
      );
    }

    const durationDays = normalizeDocumentAccessDurationDays(body.durationDays, 7);
    const [created] = await db
      .insert(documentAccessRequest)
      .values({
        etablissementId: etabId,
        documentId,
        requesterUserId: authUserId,
        status: "pending",
        durationDays,
        note: body.note?.trim() || null,
      })
      .returning();

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "document",
      resourceId: documentId,
      eleveId: id,
      action: "request",
      metadata: { requestId: created.id, durationDays, ownerKind },
    });

    after(async () => {
      try {
        const session = await getAppSession();
        const u = session?.user;
        const requesterName =
          [u?.name, u?.firstName && u?.lastName ? `${u.firstName} ${u.lastName}` : null, u?.email]
            .filter(Boolean)
            .join(" — ") || authUserId;
        await notifyDocumentAccessOwner({
          etablissementId: etabId,
          ownerKind,
          eleveNom: row.nom,
          elevePrenom: row.prenom,
          classe: row.classe,
          documentTitle: doc.title,
          documentTiroir: doc.tiroir,
          requesterName,
          requesterEmail: u?.email ?? null,
          durationDays,
          note: body.note,
        });
      } catch (err) {
        console.error("[eleves/dossier] notify document access", err);
      }
    });

    return NextResponse.json({ success: true, request: created });
  }

  if (action === "decide_document_access") {
    if (body.decision !== "approved" && body.decision !== "rejected") {
      return NextResponse.json({ error: "Décision invalide." }, { status: 400 });
    }
    const requestId = String(body.requestId || "");
    const [reqRow] = await db
      .select()
      .from(documentAccessRequest)
      .where(
        and(
          eq(documentAccessRequest.etablissementId, etabId),
          eq(documentAccessRequest.id, requestId),
          eq(documentAccessRequest.status, "pending"),
        ),
      )
      .limit(1);
    if (!reqRow) {
      return NextResponse.json({ error: "Demande introuvable." }, { status: 404 });
    }

    const [doc] = await db
      .select()
      .from(eleveDocument)
      .where(
        and(
          eq(eleveDocument.etablissementId, etabId),
          eq(eleveDocument.id, reqRow.documentId),
          eq(eleveDocument.eleveId, id),
        ),
      )
      .limit(1);
    if (!doc) {
      return NextResponse.json({ error: "Document introuvable." }, { status: 404 });
    }
    if (!canDecideDocumentAccessGrant(doc, roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json(
        { error: "Réservé au propriétaire du silo (psychologue / infirmerie)." },
        { status: 403 },
      );
    }

    const now = new Date();
    let expiresAt: Date | null = null;
    let durationDays = reqRow.durationDays;
    if (body.decision === "approved") {
      durationDays = normalizeDocumentAccessDurationDays(
        body.durationDays ?? reqRow.durationDays,
        7,
      );
      expiresAt = new Date(now.getTime() + durationDays * 24 * 60 * 60 * 1000);
    }

    const [updated] = await db
      .update(documentAccessRequest)
      .set({
        status: body.decision,
        durationDays,
        decidedByUserId: authUserId,
        decidedAt: now,
        expiresAt,
      })
      .where(eq(documentAccessRequest.id, reqRow.id))
      .returning();

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "document",
      resourceId: reqRow.documentId,
      eleveId: id,
      action: body.decision === "approved" ? "grant" : "deny",
      metadata: {
        requestId: reqRow.id,
        durationDays,
        expiresAt: expiresAt?.toISOString() ?? null,
      },
    });
    return NextResponse.json({ success: true, request: updated });
  }

  if (action === "delete_document" || action === "delete_accompagnement_document") {
    if (!canDeleteEleveDocument(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json(
        { error: "Suppression réservée à la direction, l’admin et l’administratif." },
        { status: 403 },
      );
    }
    if (!sections.has("documents")) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const documentId = String(body.documentId || "").trim();
    if (!documentId) {
      return NextResponse.json({ error: "documentId requis." }, { status: 400 });
    }
    const [doc] = await db
      .select()
      .from(eleveDocument)
      .where(
        and(
          eq(eleveDocument.etablissementId, etabId),
          eq(eleveDocument.eleveId, id),
          eq(eleveDocument.id, documentId),
        ),
      )
      .limit(1);
    if (!doc) {
      return NextResponse.json({ error: "Document introuvable." }, { status: 404 });
    }

    const tiroir = doc.tiroir as EleveDocTiroir;
    const confidentialite = doc.confidentialite as EleveDocConfidentialite;
    const isAccompagnement =
      tiroir === "sante" && isAccompagnementDocumentTitle(doc.title);

    // Ancienne action : restreinte aux PAP / PAI / PPS / GEVASCO.
    if (action === "delete_accompagnement_document" && !isAccompagnement) {
      return NextResponse.json(
        { error: "Seuls les documents PAP / PAI / PPS / GEVASCO peuvent être supprimés ici." },
        { status: 400 },
      );
    }

    if (
      !canDeleteSpecificEleveDocument(
        { tiroir, confidentialite },
        roles,
        { orgAdmin, platformAdmin },
      )
    ) {
      return NextResponse.json(
        {
          error:
            "Vous n’avez pas le droit de supprimer une pièce de ce tiroir / cette confidentialité.",
        },
        { status: 403 },
      );
    }

    const s3KeyResolved = await resolveEleveDocumentS3Key(doc).catch(() => null);
    await db
      .delete(eleveDocument)
      .where(
        and(
          eq(eleveDocument.etablissementId, etabId),
          eq(eleveDocument.eleveId, id),
          eq(eleveDocument.id, documentId),
        ),
      );

    if (s3KeyResolved) {
      try {
        const s3Client = await getTenantDataS3Client();
        await s3Client.send(
          new DeleteObjectCommand({
            Bucket: await getBucketName(),
            Key: s3Key(s3KeyResolved),
          }),
        );
      } catch (s3Err) {
        console.warn("[eleves/dossier] delete S3 document", s3Err);
      }
    }

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "document",
      resourceId: documentId,
      eleveId: id,
      action: "delete",
      metadata: {
        title: doc.title,
        tiroir: doc.tiroir,
        confidentialite: doc.confidentialite,
        kind: isAccompagnement ? detectAccompagnementKind(doc.title) : null,
      },
    });
    return NextResponse.json({ success: true, deletedId: documentId });
  }

  if (action === "update_identite") {
    if (!canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const {
      buildEleveFolderName,
      normalizeEleveDateNaissance,
    } = await import("@/app/lib/eleves-config");

    const [current] = await db
      .select({
        id: eleve.id,
        nom: eleve.nom,
        prenom: eleve.prenom,
        ine: eleve.ine,
        sourceKey: eleve.sourceKey,
        dateNaissance: eleve.dateNaissance,
        lieuNaissance: eleve.lieuNaissance,
      })
      .from(eleve)
      .where(and(eq(eleve.etablissementId, etabId), eq(eleve.id, id)))
      .limit(1);
    if (!current) {
      return NextResponse.json({ error: "Élève introuvable." }, { status: 404 });
    }

    const patch: {
      nom?: string;
      prenom?: string;
      folderName?: string;
      sourceKey?: string;
      dateNaissance?: string | null;
      lieuNaissance?: string | null;
      updatedAt: Date;
    } = { updatedAt: new Date() };

    const hasNom = "nom" in body;
    const hasPrenom = "prenom" in body;
    if (hasNom || hasPrenom) {
      const nextNom = hasNom ? String(body.nom ?? "").trim() : current.nom.trim();
      const nextPrenom = hasPrenom ? String(body.prenom ?? "").trim() : current.prenom.trim();
      if (!nextNom || !nextPrenom) {
        return NextResponse.json(
          { error: "Nom et prénom sont obligatoires." },
          { status: 400 },
        );
      }
      if (nextNom.length > 120 || nextPrenom.length > 120) {
        return NextResponse.json(
          { error: "Nom ou prénom trop long (120 caractères max)." },
          { status: 400 },
        );
      }
      patch.nom = nextNom;
      patch.prenom = nextPrenom;
      patch.folderName = buildEleveFolderName(nextNom, nextPrenom);

      // Clé d’upsert sans INE : garder sourceKey aligné sur l’identité affichée.
      if (!current.ine?.trim() && current.sourceKey.startsWith("person:")) {
        const nextSourceKey = eleveSourceKey({ nom: nextNom, prenom: nextPrenom });
        if (nextSourceKey !== current.sourceKey) {
          const [conflict] = await db
            .select({ id: eleve.id })
            .from(eleve)
            .where(
              and(
                eq(eleve.etablissementId, etabId),
                eq(eleve.sourceKey, nextSourceKey),
              ),
            )
            .limit(1);
          if (conflict && conflict.id !== id) {
            return NextResponse.json(
              {
                error:
                  "Un autre élève porte déjà cette identité (nom / prénom). Vérifiez les homonymes.",
              },
              { status: 409 },
            );
          }
          patch.sourceKey = nextSourceKey;
        }
      }
    }

    if ("dateNaissance" in body) {
      const raw = body.dateNaissance;
      if (raw == null || String(raw).trim() === "") {
        patch.dateNaissance = null;
      } else {
        const dob = normalizeEleveDateNaissance(raw);
        if (!dob) {
          return NextResponse.json(
            { error: "Date de naissance invalide (JJ/MM/AAAA ou AAAA-MM-JJ)." },
            { status: 400 },
          );
        }
        patch.dateNaissance = dob;
      }
    }

    if ("lieuNaissance" in body) {
      const lieu = String(body.lieuNaissance ?? "").trim();
      patch.lieuNaissance = lieu || null;
    }

    if (
      !hasNom &&
      !hasPrenom &&
      !("dateNaissance" in body) &&
      !("lieuNaissance" in body)
    ) {
      return NextResponse.json(
        { error: "Aucune donnée d’identité à mettre à jour." },
        { status: 400 },
      );
    }

    const [updated] = await db
      .update(eleve)
      .set(patch)
      .where(and(eq(eleve.etablissementId, etabId), eq(eleve.id, id)))
      .returning({
        id: eleve.id,
        nom: eleve.nom,
        prenom: eleve.prenom,
        folderName: eleve.folderName,
        dateNaissance: eleve.dateNaissance,
        lieuNaissance: eleve.lieuNaissance,
      });

    await recordEleveAccessAudit({
      etablissementId: etabId,
      actorUserId: authUserId,
      resourceType: "fiche_eleve",
      resourceId: id,
      eleveId: id,
      action: "update_identite",
      metadata: {
        nom: updated?.nom ?? null,
        prenom: updated?.prenom ?? null,
        dateNaissance: updated?.dateNaissance ?? null,
        lieuNaissance: updated?.lieuNaissance ?? null,
      },
    });
    return NextResponse.json({
      success: true,
      eleve: {
        id,
        nom: updated?.nom ?? null,
        prenom: updated?.prenom ?? null,
        dateNaissance: updated?.dateNaissance ?? null,
        lieuNaissance: updated?.lieuNaissance ?? null,
      },
    });
  }

  if (action === "revert_to_preinscrit") {
    if (!sections.has("scolarite") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const { revertEleveToPreinscrit } = await import("@/app/lib/eleve-core/port");
    const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");
    try {
      const result = await revertEleveToPreinscrit(
        { etablissementId: etabId, eleveId: id },
        { actorUserId: authUserId },
      );
      await recordEleveAccessAudit({
        etablissementId: etabId,
        actorUserId: authUserId,
        resourceType: "fiche_eleve",
        resourceId: id,
        eleveId: id,
        action: "revert_to_preinscrit",
        metadata: { statusAvant: row.status, ...result },
      });
      return NextResponse.json({ success: true, ...result });
    } catch (error) {
      if (error instanceof EleveCoreError) {
        return NextResponse.json({ error: error.message, code: error.code }, { status: 400 });
      }
      throw error;
    }
  }

  if (action === "scolariser_preinscrit") {
    if (!sections.has("scolarite") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const { scolariserElevePreinscrit } = await import("@/app/lib/eleve-core/port");
    const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");
    try {
      const result = await scolariserElevePreinscrit(
        {
          etablissementId: etabId,
          eleveId: id,
          classe: String(body.classe ?? ""),
          siteId: body.siteId?.trim() || null,
        },
        { actorUserId: authUserId },
      );
      await recordEleveAccessAudit({
        etablissementId: etabId,
        actorUserId: authUserId,
        resourceType: "fiche_eleve",
        resourceId: id,
        eleveId: id,
        action: "scolariser_preinscrit",
        metadata: { statusAvant: row.status, ...result },
      });
      return NextResponse.json({ success: true, ...result });
    } catch (error) {
      if (error instanceof EleveCoreError) {
        return NextResponse.json({ error: error.message, code: error.code }, { status: 400 });
      }
      throw error;
    }
  }

  if (action === "sortie_etablissement" || action === "annuler_sortie") {
    if (!sections.has("scolarite") || !canEditStructure(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json({ error: "Non autorisé." }, { status: 403 });
    }
    const { sortirEleveEtablissement, annulerSortieEleve } = await import(
      "@/app/lib/eleve-core/port"
    );
    const { EleveCoreError } = await import("@/app/lib/eleve-core/invariants");
    const { parisDateKey } = await import("@/app/lib/paris-time");
    try {
      const result =
        action === "sortie_etablissement"
          ? await sortirEleveEtablissement(
              {
                etablissementId: etabId,
                eleveId: id,
                dateSortie: String(body.dateSortie ?? ""),
                today: parisDateKey(new Date()),
              },
              { actorUserId: authUserId },
            )
          : await annulerSortieEleve({ etablissementId: etabId, eleveId: id }, { actorUserId: authUserId });
      await recordEleveAccessAudit({
        etablissementId: etabId,
        actorUserId: authUserId,
        resourceType: "fiche_eleve",
        resourceId: id,
        eleveId: id,
        action,
        metadata: { statusAvant: row.status, dateSortieAvant: row.dateSortie ?? null, ...result },
      });
      return NextResponse.json({ success: true, ...result });
    } catch (error) {
      if (error instanceof EleveCoreError) {
        return NextResponse.json({ error: error.message, code: error.code }, { status: 400 });
      }
      throw error;
    }
  }

  if (action === "delete_eleve_permanent") {
    const {
      canDeleteElevePermanently,
      deleteElevePermanently,
      EleveDeleteNotFoundError,
      ELEVE_DELETE_PERMANENT_CONFIRM_WORD,
      isEleveDeletePermanentConfirmation,
    } = await import("@/app/lib/eleve-delete-permanent");

    if (!canDeleteElevePermanently(roles, { orgAdmin, platformAdmin })) {
      return NextResponse.json(
        {
          error:
            "Suppression définitive réservée à la direction et à l’administration.",
        },
        { status: 403 },
      );
    }
    if (!isEleveDeletePermanentConfirmation(body.confirmation)) {
      return NextResponse.json(
        {
          error: `Pour confirmer, tapez exactement « ${ELEVE_DELETE_PERMANENT_CONFIRM_WORD} ».`,
        },
        { status: 400 },
      );
    }

    const [before] = await db
      .select({ id: eleve.id, nom: eleve.nom, prenom: eleve.prenom, status: eleve.status })
      .from(eleve)
      .where(and(eq(eleve.etablissementId, etabId), eq(eleve.id, id)))
      .limit(1);
    if (!before) {
      return NextResponse.json({ error: "Élève introuvable." }, { status: 404 });
    }

    try {
      const result = await deleteElevePermanently({
        etablissementId: etabId,
        eleveId: id,
      });

      await recordEleveAccessAudit({
        etablissementId: etabId,
        actorUserId: authUserId,
        resourceType: "fiche_eleve",
        resourceId: id,
        eleveId: null,
        action: "delete_permanent",
        metadata: {
          nom: result.nom,
          prenom: result.prenom,
          statusAvant: before.status,
          documentsRemoved: result.documentsRemoved,
          s3ObjectsRemoved: result.s3ObjectsRemoved,
        },
      });

      return NextResponse.json({
        success: true,
        deleted: true,
        deletedId: result.deletedId,
        redirectTo: "/eleves/dossiers",
      });
    } catch (err) {
      if (err instanceof EleveDeleteNotFoundError) {
        return NextResponse.json({ error: "Élève introuvable." }, { status: 404 });
      }
      console.error("[eleves/dossier] delete_eleve_permanent", err);
      return NextResponse.json(
        {
          error: "Impossible de supprimer définitivement cet élève.",
          detail: err instanceof Error ? err.message : String(err),
        },
        { status: 500 },
      );
    }
  }

  return NextResponse.json({ error: "Action inconnue." }, { status: 400 });
}
