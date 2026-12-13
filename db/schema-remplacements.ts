/**
 * Remplacements de surveillants (demandes, créneaux, invitations par lien personnel, réponses,
 * attributions) + journal SMS générique. Additif : n'altère aucune table existante.
 */
import { boolean, date, index, integer, pgTable, primaryKey, text, timestamp, uniqueIndex, uuid } from "drizzle-orm/pg-core";
import { etablissement } from "./etablissement-table";

export const remplacementReglages = pgTable("remplacement_reglages", {
  etablissementId: uuid("etablissement_id")
    .primaryKey()
    .references(() => etablissement.id, { onDelete: "cascade" }),
  /** Identifiant externe du compte de la gestionnaire (comme externalUserId des membres d'annuaire). */
  gestionnaireUserId: text("gestionnaire_user_id"),
  smsExpediteur: text("sms_expediteur").notNull().default(""),
  smsActif: boolean("sms_actif").notNull().default(false),
  smsModeEssai: boolean("sms_mode_essai").notNull().default(true),
  updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  updatedBy: text("updated_by").notNull().default(""),
});

export const remplacementDestinataire = pgTable(
  "remplacement_destinataire",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    userId: text("user_id").notNull(),
    displayName: text("display_name").notNull(),
    email: text("email").notNull().default(""),
    phoneMobile: text("phone_mobile"),
    actif: boolean("actif").notNull().default(true),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [uniqueIndex("remplacement_destinataire_user_uidx").on(t.etablissementId, t.userId)],
);

export const remplacementDemande = pgTable(
  "remplacement_demande",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    /** Jour concerné (AAAA-MM-JJ). */
    date: date("date").notNull(),
    remplaceLabel: text("remplace_label").notNull().default(""),
    remplaceUserId: text("remplace_user_id"),
    note: text("note").notNull().default(""),
    /** ouverte | pourvue | annulee | expiree */
    statut: text("statut").notNull().default("ouverte"),
    deadline: timestamp("deadline", { withTimezone: true }),
    createdBy: text("created_by").notNull().default(""),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
    decidedAt: timestamp("decided_at", { withTimezone: true }),
  },
  (t) => [
    index("remplacement_demande_etab_idx").on(t.etablissementId, t.date),
    index("remplacement_demande_statut_idx").on(t.etablissementId, t.statut),
  ],
);

export const remplacementCreneau = pgTable(
  "remplacement_creneau",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    demandeId: uuid("demande_id")
      .notNull()
      .references(() => remplacementDemande.id, { onDelete: "cascade" }),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    /** HH:MM */
    debut: text("debut").notNull(),
    fin: text("fin").notNull(),
    mission: text("mission").notNull().default(""),
    lieu: text("lieu").notNull().default(""),
    ordre: integer("ordre").notNull().default(0),
  },
  (t) => [index("remplacement_creneau_demande_idx").on(t.demandeId, t.ordre)],
);

/** Invitation personnelle : seule l'empreinte du secret du lien est stockée. */
export const remplacementInvitation = pgTable(
  "remplacement_invitation",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    demandeId: uuid("demande_id")
      .notNull()
      .references(() => remplacementDemande.id, { onDelete: "cascade" }),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    destinataireId: uuid("destinataire_id")
      .notNull()
      .references(() => remplacementDestinataire.id, { onDelete: "cascade" }),
    tokenHash: text("token_hash").notNull(),
    expiresAt: timestamp("expires_at", { withTimezone: true }).notNull(),
    sentAt: timestamp("sent_at", { withTimezone: true }),
    canaux: text("canaux").array().notNull().default([]),
    openedAt: timestamp("opened_at", { withTimezone: true }),
    respondedAt: timestamp("responded_at", { withTimezone: true }),
    refusTotal: boolean("refus_total").notNull().default(false),
    /** retenu | non_retenu | annule */
    issue: text("issue"),
    notifiedAt: timestamp("notified_at", { withTimezone: true }),
  },
  (t) => [
    uniqueIndex("remplacement_invitation_uidx").on(t.demandeId, t.destinataireId),
    uniqueIndex("remplacement_invitation_token_uidx").on(t.tokenHash),
    index("remplacement_invitation_etab_idx").on(t.etablissementId),
  ],
);

export const remplacementReponse = pgTable(
  "remplacement_reponse",
  {
    invitationId: uuid("invitation_id")
      .notNull()
      .references(() => remplacementInvitation.id, { onDelete: "cascade" }),
    creneauId: uuid("creneau_id")
      .notNull()
      .references(() => remplacementCreneau.id, { onDelete: "cascade" }),
    disponible: boolean("disponible").notNull(),
    updatedAt: timestamp("updated_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [
    primaryKey({ columns: [t.invitationId, t.creneauId] }),
    index("remplacement_reponse_creneau_idx").on(t.creneauId),
  ],
);

export const remplacementAttribution = pgTable(
  "remplacement_attribution",
  {
    creneauId: uuid("creneau_id")
      .notNull()
      .references(() => remplacementCreneau.id, { onDelete: "cascade" }),
    destinataireId: uuid("destinataire_id")
      .notNull()
      .references(() => remplacementDestinataire.id, { onDelete: "cascade" }),
    decidedBy: text("decided_by").notNull().default(""),
    decidedAt: timestamp("decided_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [primaryKey({ columns: [t.creneauId, t.destinataireId] })],
);

/** Journal générique des SMS : jamais de numéro en clair ni de texte du message. */
export const smsEnvoi = pgTable(
  "sms_envoi",
  {
    id: uuid("id").primaryKey().defaultRandom(),
    etablissementId: uuid("etablissement_id")
      .notNull()
      .references(() => etablissement.id, { onDelete: "cascade" }),
    finalite: text("finalite").notNull(),
    referenceId: text("reference_id"),
    destinataireMasque: text("destinataire_masque").notNull().default(""),
    segments: integer("segments").notNull().default(1),
    /** reel | essai */
    mode: text("mode").notNull().default("essai"),
    /** envoye | echec | non_configure */
    statut: text("statut").notNull(),
    providerId: text("provider_id"),
    erreur: text("erreur"),
    createdAt: timestamp("created_at", { withTimezone: true }).notNull().defaultNow(),
  },
  (t) => [
    index("sms_envoi_etab_idx").on(t.etablissementId, t.createdAt),
    index("sms_envoi_statut_idx").on(t.etablissementId, t.statut, t.createdAt),
  ],
);

export const remplacementsSchema = {
  remplacementReglages,
  remplacementDestinataire,
  remplacementDemande,
  remplacementCreneau,
  remplacementInvitation,
  remplacementReponse,
  remplacementAttribution,
  smsEnvoi,
};
