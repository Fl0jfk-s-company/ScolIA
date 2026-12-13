/**
 * Partenariats & offres — catalogue public + inscriptions (coupon numérique).
 */
import {
  index,
  integer,
  jsonb,
  pgTable,
  text,
  timestamp,
  uniqueIndex,
  uuid,
  type AnyPgColumn,
} from "drizzle-orm/pg-core";
import { etablissement } from "./etablissement-table";

export type PartenariatCtaLink = {
  label: string;
  url: string;
};

/** Question posée aux familles lors de l’inscription en ligne. */
export type PartenariatFormQuestion = {
  id: string;
  label: string;
  help?: string;
  /** texte | oui_non | choix */
  type: string;
  choices?: string[];
  required: boolean;
};

/** Document demandé aux familles lors de l’inscription en ligne. */
export type PartenariatFormDocument = {
  id: string;
  label: string;
  help?: string;
  required: boolean;
};

/** Pièce déposée par la famille (clé S3 privée, jamais exposée telle quelle). */
export type PartenariatInscriptionDocument = {
  docId: string;
  label: string;
  fileName: string;
  contentType: string;
  size: number;
  s3Key: string;
};

export type PartenariatTarif = {
  label: string;
  amountCents?: number | null;
  amountLabel?: string;
  note?: string;
};

/** Une fiche publique (partenaire externe ou offre interne). */
export const partenariatOffre = pgTable(
  "partenariat_offre",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    /** Slug URL unique par établissement. */
    slug: text("slug").notNull(),
    title: text("title").notNull(),
    shortDescription: text("short_description").notNull().default(""),
    body: text("body").notNull().default(""),
    logoS3Key: text("logo_s3_key"),
    /** info | inscription */
    kind: text("kind").notNull().default("info"),
    /** ecole | college | lycee — jsonb string[] */
    cycles: jsonb("cycles").$type<string[]>().notNull().default([]),
    /** Codes niveau libres (3eme, 2nde…) — vide = tous les niveaux des cycles. */
    niveaux: jsonb("niveaux").$type<string[]>().notNull().default([]),
    categoryLabel: text("category_label").notNull().default(""),
    contactName: text("contact_name").notNull().default(""),
    contactRole: text("contact_role").notNull().default(""),
    contactEmail: text("contact_email").notNull().default(""),
    contactPhone: text("contact_phone").notNull().default(""),
    partnerContactName: text("partner_contact_name").notNull().default(""),
    partnerContactRole: text("partner_contact_role").notNull().default(""),
    partnerContactEmail: text("partner_contact_email").notNull().default(""),
    partnerContactPhone: text("partner_contact_phone").notNull().default(""),
    ctaLinks: jsonb("cta_links").$type<PartenariatCtaLink[]>().notNull().default([]),
    tarifs: jsonb("tarifs").$type<PartenariatTarif[]>().notNull().default([]),
    demarche: text("demarche").notNull().default(""),
    formQuestions: jsonb("form_questions").$type<PartenariatFormQuestion[]>().notNull().default([]),
    formDocuments: jsonb("form_documents").$type<PartenariatFormDocument[]>().notNull().default([]),
    engagementText: text("engagement_text")
      .notNull()
      .default(
        "Je m’engage à régler les sommes dues liées à cette inscription selon les modalités communiquées par l’établissement.",
      ),
    requireSignature: integer("require_signature").notNull().default(1),
    notifyEmail: text("notify_email"),
    maxPlaces: integer("max_places"),
    inscriptionOpensAt: timestamp("inscription_opens_at", { withTimezone: true }),
    inscriptionClosesAt: timestamp("inscription_closes_at", { withTimezone: true }),
    enabled: integer("enabled").notNull().default(0),
    sortOrder: integer("sort_order").notNull().default(0),
    /** Créneaux (ex. vols) proposés par le partenaire et choisis par les familles. 0/1 */
    creneauxEnabled: integer("creneaux_enabled").notNull().default(0),
    /** Nom d’un créneau côté familles (« Vol », « Séance »…). */
    creneauxLabel: text("creneaux_label").notNull().default("Créneau"),
    /** Délai minimal (heures) avant le créneau pour qu’une famille le choisisse ou le change. */
    creneauxChangeDeadlineHours: integer("creneaux_change_deadline_hours").notNull().default(168),
    /** Nom du partenaire affiché sur son espace (ex. « Aéro-Club de Rouen Normandie »). */
    partnerLabel: text("partner_label").notNull().default(""),
    /** Empreinte du secret du lien partenaire (jamais le secret lui-même). Null = aucun lien actif. */
    partnerTokenHash: text("partner_token_hash"),
    partnerTokenCreatedAt: timestamp("partner_token_created_at", { withTimezone: true }),
    /** Étape du calendrier en cours (les précédentes sont considérées comme passées). */
    currentEtapeId: uuid("current_etape_id").references((): AnyPgColumn => partenariatEtape.id, {
      onDelete: "set null",
    }),
    publishedAt: timestamp("published_at", { withTimezone: true }),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [
    uniqueIndex("partenariat_offre_etab_slug_uidx").on(t.etablissementId, t.slug),
    index("partenariat_offre_etab_idx").on(t.etablissementId),
    index("partenariat_offre_etab_enabled_idx").on(t.etablissementId, t.enabled),
    index("partenariat_offre_etab_sort_idx").on(t.etablissementId, t.sortOrder),
  ],
);

/** Réunion d’information / événement lié à une offre. */
export const partenariatEvenement = pgTable(
  "partenariat_evenement",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    offreId: uuid("offre_id")
      .notNull()
      .references(() => partenariatOffre.id, { onDelete: "cascade" }),
    title: text("title").notNull(),
    startsAt: timestamp("starts_at", { withTimezone: true }).notNull(),
    endsAt: timestamp("ends_at", { withTimezone: true }),
    location: text("location").notNull().default(""),
    notes: text("notes").notNull().default(""),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [
    index("partenariat_evenement_etab_idx").on(t.etablissementId),
    index("partenariat_evenement_offre_idx").on(t.etablissementId, t.offreId),
    index("partenariat_evenement_starts_idx").on(t.offreId, t.startsAt),
  ],
);

/** Coupon numérique d’inscription (sans paiement). */
export const partenariatInscription = pgTable(
  "partenariat_inscription",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    offreId: uuid("offre_id")
      .notNull()
      .references(() => partenariatOffre.id, { onDelete: "cascade" }),
    eleveFirstName: text("eleve_first_name").notNull(),
    eleveLastName: text("eleve_last_name").notNull(),
    eleveNiveau: text("eleve_niveau").notNull().default(""),
    eleveClasse: text("eleve_classe").notNull().default(""),
    eleveBirthDate: text("eleve_birth_date"),
    parentFirstName: text("parent_first_name").notNull(),
    parentLastName: text("parent_last_name").notNull(),
    parentEmail: text("parent_email").notNull(),
    parentPhone: text("parent_phone").notNull().default(""),
    engagementAcceptedAt: timestamp("engagement_accepted_at", { withTimezone: true }).notNull(),
    signatureS3Key: text("signature_s3_key"),
    /** Élève de l’établissement (FK base : ON DELETE SET NULL). */
    eleveId: uuid("eleve_id"),
    /** Réponses aux questions de l’offre : id question → réponse. */
    answers: jsonb("answers").$type<Record<string, string>>().notNull().default({}),
    documents: jsonb("documents").$type<PartenariatInscriptionDocument[]>().notNull().default([]),
    /** Moment où l’e-mail du parent a été prouvé par code (preuve de la signature). */
    emailVerifiedAt: timestamp("email_verified_at", { withTimezone: true }),
    /** soumise | validee | refusee | annulee */
    status: text("status").notNull().default("soumise"),
    adminNote: text("admin_note").notNull().default(""),
    /** Empreintes des secrets du lien « mon dossier » (les liens renvoyés restent valables). */
    familyTokenHashes: text("family_token_hashes").array().notNull().default([]),
    /** en_attente | regle | exonere */
    paymentStatus: text("payment_status").notNull().default("en_attente"),
    /** "" (aucun) | a_verser | verse */
    refundStatus: text("refund_status").notNull().default(""),
    refundLabel: text("refund_label").notNull().default(""),
    creneauId: uuid("creneau_id").references((): AnyPgColumn => partenariatCreneau.id, {
      onDelete: "set null",
    }),
    /** famille | partenaire | etablissement */
    creneauSetBy: text("creneau_set_by"),
    creneauSetAt: timestamp("creneau_set_at", { withTimezone: true }),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [
    index("partenariat_inscription_etab_idx").on(t.etablissementId),
    index("partenariat_inscription_offre_idx").on(t.etablissementId, t.offreId),
    index("partenariat_inscription_status_idx").on(t.offreId, t.status),
    index("partenariat_inscription_email_idx").on(t.offreId, t.parentEmail),
    index("partenariat_inscription_creneau_idx").on(t.creneauId),
    index("partenariat_inscription_eleve_idx").on(t.offreId, t.eleveId),
  ],
);

/** Étape du calendrier commun d’une offre (dossier rectorat, examen, résultats…). */
export const partenariatEtape = pgTable(
  "partenariat_etape",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    offreId: uuid("offre_id")
      .notNull()
      .references((): AnyPgColumn => partenariatOffre.id, { onDelete: "cascade" }),
    title: text("title").notNull(),
    /** Période libre affichée aux familles (« Mi-mai », « Nov. – déc. »). */
    periodLabel: text("period_label").notNull().default(""),
    description: text("description").notNull().default(""),
    sortOrder: integer("sort_order").notNull().default(0),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [index("partenariat_etape_offre_idx").on(t.etablissementId, t.offreId, t.sortOrder)],
);

/** Créneau proposé par le partenaire (ex. un vol), sur lequel les familles placent leur enfant. */
export const partenariatCreneau = pgTable(
  "partenariat_creneau",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    offreId: uuid("offre_id")
      .notNull()
      .references((): AnyPgColumn => partenariatOffre.id, { onDelete: "cascade" }),
    startsAt: timestamp("starts_at", { withTimezone: true }).notNull(),
    endsAt: timestamp("ends_at", { withTimezone: true }),
    places: integer("places").notNull().default(1),
    location: text("location").notNull().default(""),
    notes: text("notes").notNull().default(""),
    /** ouvert | annule */
    status: text("status").notNull().default("ouvert"),
    cancelReason: text("cancel_reason").notNull().default(""),
    /** partenaire | etablissement */
    createdBy: text("created_by").notNull().default("partenaire"),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [index("partenariat_creneau_offre_idx").on(t.etablissementId, t.offreId, t.startsAt)],
);

/** Accès d’une famille à l’inscription : code envoyé par e-mail, puis session courte. */
export const partenariatAccesFamille = pgTable(
  "partenariat_acces_famille",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    offreId: uuid("offre_id")
      .notNull()
      .references((): AnyPgColumn => partenariatOffre.id, { onDelete: "cascade" }),
    email: text("email").notNull(),
    codeHash: text("code_hash").notNull(),
    attempts: integer("attempts").notNull().default(0),
    codeExpiresAt: timestamp("code_expires_at", { withTimezone: true }).notNull(),
    sessionHash: text("session_hash"),
    sessionExpiresAt: timestamp("session_expires_at", { withTimezone: true }),
    verifiedAt: timestamp("verified_at", { withTimezone: true }),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [
    index("partenariat_acces_famille_email_idx").on(t.offreId, t.email, t.createdAt),
    uniqueIndex("partenariat_acces_famille_session_uidx").on(t.sessionHash),
  ],
);

export const partenariatsSchema = {
  partenariatAccesFamille,
  partenariatOffre,
  partenariatEvenement,
  partenariatInscription,
  partenariatEtape,
  partenariatCreneau,
};
