/**
 * Choix de spécialités (enseignements transversaux) : campagnes, créneaux, accès élève par QR, choix.
 * Additif : n'altère aucune table existante.
 */
import { date, index, integer, pgTable, text, timestamp, uniqueIndex, uuid } from "drizzle-orm/pg-core";
import { etablissement } from "./etablissement-table";

export const speCampagne = pgTable(
  "spe_campagne",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    title: text("title").notNull(),
    description: text("description").notNull().default(""),
    /** Classes concernées (valeur de eleve.classe). */
    classes: text("classes").array().notNull().default([]),
    minChoix: integer("min_choix").notNull().default(4),
    maxChoix: integer("max_choix").notNull().default(4),
    /** Jour de l'événement (AAAA-MM-JJ). */
    eventDate: date("event_date"),
    deadline: timestamp("deadline", { withTimezone: true }),
    /** brouillon | ouverte | close */
    status: text("status").notNull().default("brouillon"),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [index("spe_campagne_etab_idx").on(t.etablissementId)],
);

export const speCreneau = pgTable(
  "spe_creneau",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    campagneId: uuid("campagne_id")
      .notNull()
      .references(() => speCampagne.id, { onDelete: "cascade" }),
    spe: text("spe").notNull(),
    prof: text("prof").notNull().default(""),
    startsAt: timestamp("starts_at", { withTimezone: true }).notNull(),
    endsAt: timestamp("ends_at", { withTimezone: true }).notNull(),
    places: integer("places").notNull().default(8),
    location: text("location").notNull().default(""),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [index("spe_creneau_campagne_idx").on(t.campagneId, t.startsAt)],
);

/** Accès personnel d'un élève (QR) + état de validation. Seule l'empreinte du secret est stockée. */
export const speEleveAcces = pgTable(
  "spe_eleve_acces",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    campagneId: uuid("campagne_id")
      .notNull()
      .references(() => speCampagne.id, { onDelete: "cascade" }),
    eleveId: uuid("eleve_id").notNull(), // FK vers eleve dans la migration SQL
    tokenHash: text("token_hash"),
    tokenIssuedAt: timestamp("token_issued_at", { withTimezone: true }),
    validatedAt: timestamp("validated_at", { withTimezone: true }),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [uniqueIndex("spe_eleve_acces_uidx").on(t.campagneId, t.eleveId)],
);

export const speChoix = pgTable(
  "spe_choix",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    campagneId: uuid("campagne_id")
      .notNull()
      .references(() => speCampagne.id, { onDelete: "cascade" }),
    eleveId: uuid("eleve_id").notNull(), // FK vers eleve dans la migration SQL
    creneauId: uuid("creneau_id")
      .notNull()
      .references(() => speCreneau.id, { onDelete: "cascade" }),
    /** Copie de la spécialité : garantit en base « jamais deux fois la même ». */
    spe: text("spe").notNull(),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [
    uniqueIndex("spe_choix_eleve_spe_uidx").on(t.campagneId, t.eleveId, t.spe),
    uniqueIndex("spe_choix_eleve_creneau_uidx").on(t.campagneId, t.eleveId, t.creneauId),
    index("spe_choix_creneau_idx").on(t.creneauId),
  ],
);

/** Historique : qui a fait quoi (élève ou adulte). */
export const speHistorique = pgTable(
  "spe_historique",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    campagneId: uuid("campagne_id")
      .notNull()
      .references(() => speCampagne.id, { onDelete: "cascade" }),
    eleveId: uuid("eleve_id"), // FK vers eleve dans la migration SQL
    /** choisir | retirer | valider | devalider | qr | staff_* */
    action: text("action").notNull(),
    detail: text("detail").notNull().default(""),
    acteur: text("acteur").notNull().default("eleve"),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [index("spe_historique_campagne_idx").on(t.campagneId, t.createdAt)],
);

export const speChoixSchema = { speCampagne, speCreneau, speEleveAcces, speChoix, speHistorique };
