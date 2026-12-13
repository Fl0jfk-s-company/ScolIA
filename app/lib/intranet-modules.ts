/**
 * ═══════════════════════════════════════════════════════════════════
 *  CATALOGUE UNIQUE DES MODULES INTRANET
 *  Ajouter / modifier un module ICI uniquement :
 *  - tuile dashboard (champ `dashboard`)
 *  - rôles autorisés (`allowedRoles`)
 *  - routes protégées par le middleware (`pathPrefixes`, si module interne)
 * ═══════════════════════════════════════════════════════════════════
 */

import { hasEleveRole, hasGlobalAdminRole, hasMasterRole, hasRole, isEleveOnlyRoleSet, normRole } from "./intranet-role-utils";
import { INTRANET_DIRECTION_SLUGS, intranetRolesExceptParent, rolesFromUserLike } from "./intranet-roles";
import { RGPD_MODULE_ROLES } from "./rgpd-access";
import { scolaImageUrl } from "./scola-image";
import {
  customDefaultModulesForRole,
  hasCustomRoleDefaults,
} from "./module-access-defaults";
import {
  ELEVE_DOSSIER_ENABLED_FOR_PROFESSEURS,
  isProfesseurScopedDossierViewer,
} from "./eleve-dossier-scope";
import {
  canEnterTravelsDetail,
  canOpenEleveDossierDetail,
  isEleveDossierDetailApiPath,
  isEleveDossierDetailPath,
  isTravelsDetailApiPath,
  isTravelsDetailPath,
} from "./accueil-access";

const DIRECTIONS = [...INTRANET_DIRECTION_SLUGS];
const ROLES_EXCEPT_PARENT = intranetRolesExceptParent();

export type DashboardTileVariant =
  | "default"
  | "travels"
  | "prof-room"
  | "agent-ia"
  | "absences"
  | "personnel-ogec"
  | "internat"
  | "week-sheet"
  | "photocopies-couleur";

export type DashboardCategory = {
  id: number;
  moduleId: string;
  name: string;
  link: string;
  img: string;
  description?: string;
  allowedRoles: string[];
  external?: boolean;
  orgAdminOnly?: boolean;
  variant?: DashboardTileVariant;
};

export type ExternalQuickLink = {
  id: string;
  name: string;
  link: string;
  img: string;
  allowedRoles: string[];
};

export type IntranetModule = {
  id: string;
  allowedRoles: string[];
  orgAdminOnly?: boolean;
  /** Routes page + API. Omis pour les liens externes (tuile seulement). */
  pathPrefixes?: string[];
  /** Pages ouvertes à l'adresse exacte seulement : ni leurs sous-pages, ni leurs API. */
  exactPaths?: string[];
  excludePrefixes?: string[];
  /** Tuile sur le dashboard. Omis si module API-only (ex. règle complémentaire). */
  dashboard?: Omit<DashboardCategory, "allowedRoles" | "orgAdminOnly" | "moduleId">;
};

/** Accessible à tout utilisateur connecté (hors contrôle module). */
const INTRANET_ALWAYS_ALLOWED_PREFIXES = [
  "/dashboard",
  "/api/app/context",
  /** Messagerie bulles (overlay global) — auth session dans les routes. */
  "/api/messaging",
  /**
   * ScolIA (historique + upload PDF) — bulle / hub global.
   * Auth + filtre élève bien-être dans les routes.
   * Ne pas inclure /api/chatbot/ingest (réservé module chatbot-knowledge).
   */
  "/api/chatbot/conversations",
  "/api/chatbot/upload",
  "/api/tenant/public",
  "/api/tenant/diagnostics",
  /** Compte : MDP / e-mail / events — sinon « Accès refusé à ce module » au premier login. */
  "/api/account",
  "/api/me/module-access",
  /** Chrome dashboard (météo, actualité) — hors matrice « Droits modules ». */
  "/api/weather",
  "/api/dashboard",
  /**
   * Fenêtre « Anniversaires du jour » (layout admin) — hors matrice « Droits modules ».
   * La route vérifie elle-même session, rôle interne, établissement et supervision.
   */
  "/api/anniversaires",
  /**
   * Remplacements de surveillants — hors matrice « Droits modules » : la gestionnaire est désignée dans les
   * réglages du module. Chaque route vérifie elle-même session, établissement, gestionnaire ou admin.
   */
  "/api/remplacements",
  "/remplacements",
  /**
   * OneDrive partagé (stages, OCR, pilotage) — auth session dans la route.
   * Sans ça : 403 MODULE_FORBIDDEN car aucun module ne déclare /api/onedrive.
   */
  "/api/onedrive",
  /**
   * Notifications navigateur de la messagerie (config, préférences, abonnement).
   * Sans ça : 403 MODULE_FORBIDDEN car aucun module ne déclare /api/push.
   * Chaque route vérifie elle-même session, personnel, établissement et supervision.
   */
  "/api/push",
  /** Photos de profil du personnel — la route vérifie session, personnel, établissement et droits. */
  "/api/avatars",
  /** « Qui appeler ? » (barre de gauche) — la route vérifie session, rôle (pas prof seul), établissement. */
  "/api/annuaire-appel",
  /** Retour OAuth MSAL (popup / redirect) — doit rester accessible hors module OCR. */
  "/agentIAOCR/msal-callback",
  "/onboarding",
  "/configuration-en-cours",
  "/abonnement-suspendu",
  "/api/onboarding/status",
  "/api/billing/tenant/status",
  /** Portail quotidien familles — hors modules intranet staff. */
  "/api/famille",
  "/famille",
  "/quotidien",
  "/api/eleve",
  "/api/mobile",
  "/app-mobile",
];

/** Profil élève : accès minimal (dashboard + bulle bien-être). */
const INTRANET_ELEVE_ALLOWED_PREFIXES = [
  "/dashboard",
  "/bien-etre",
  "/eleve",
  "/api/dashboard",
  "/api/bien-etre",
  "/api/app/context",
  "/api/tenant/public",
  "/sign-in",
  "/sign-up",
  "/sign-out",
  "/sso-callback",
];

/** Réservé au profil Master (invisible, config plateforme). */
const INTRANET_PLATFORM_MASTER_PREFIXES = [
  "/platform/setup",
  "/api/platform",
  "/plateforme",
];

export const INTRANET_MODULES: IntranetModule[] = [
  {
    id: "documents",
    pathPrefixes: ["/documents", "/api/documents"],
    // Bureautique : routes dédiées (module `office`) — ne pas hériter du cloud personnel.
    excludePrefixes: [
      "/documents/office",
      "/documents/writer",
      "/documents/calc",
      "/documents/impress",
      "/api/documents/office",
    ],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "comptabilite",
      "surveillant",
      "cpe",
      "professeur",
      "maintenance",
      "infirmerie",
      "psychologue",
    ],
    dashboard: {
      id: 1,
      name: "Cloud personnel",
      img: "",
      link: "/documents",
      external: false,
    },
  },
  {
    id: "office",
    pathPrefixes: [
      "/documents/office",
      "/documents/writer",
      "/documents/calc",
      "/documents/impress",
      "/api/documents/office",
    ],
    // Masqué temporairement (serveur Scaleway bureautique coupé / coût) — UI + routes, tous rôles.
    allowedRoles: [],
    dashboard: {
      id: 11,
      name: "Bureautique",
      img: "",
      link: "/documents/office",
      external: false,
      description:
        "Créer et télécharger documents, tableurs et présentations (liés au cloud).",
    },
  },
  {
    id: "faire-demande",
    pathPrefixes: ["/faire-une-demande", "/demande-parents", "/demande/merci"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "comptabilite",
      "surveillant",
      "cpe",
      "professeur",
      "maintenance",
    ],
  },
  {
    id: "travels",
    pathPrefixes: ["/travels", "/api/travels"],
    excludePrefixes: [
      "/api/travels/ingest-from-email",
      "/api/travels/poll-email",
      "/api/travels/support-cleanup-tests",
    ],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "accueil",
      "comptabilite",
      "surveillant",
      "cpe",
      "professeur",
      "infirmerie",
    ],
    dashboard: {
      id: 4,
      name: "Sortie scolaire",
      img: "",
      link: "/travels",
      external: false,
      variant: "travels",
    },
  },
  {
    id: "qrcreator",
    pathPrefixes: ["/qrcreator"],
    allowedRoles: [...ROLES_EXCEPT_PARENT],
    dashboard: {
      id: 501,
      name: "QR Code",
      img: "",
      link: "/qrcreator",
      external: false,
      description: "Créer un QR code personnalisé avec le logo de l'établissement.",
    },
  },
  {
    id: "repartition-classes",
    pathPrefixes: [
      "/toolbox/repartition-classes",
      "/api/toolbox/class-allocation",
      "/repartition-classes",
    ],
    allowedRoles: [...DIRECTIONS, "administratif", "admin", "cpe"],
    // Pas de tuile front — module configurable dans Droits modules uniquement.
  },
  {
    id: "prof-room",
    pathPrefixes: ["/prof-room", "/api/reservation-rooms"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "surveillant",
      "cpe",
      "professeur",
      "maintenance",
    ],
    dashboard: {
      id: 8,
      name: "Réservation de salle",
      img: "",
      link: "/prof-room",
      external: false,
      variant: "prof-room",
    },
  },
  {
    id: "domain-planning",
    pathPrefixes: ["/domain-planning", "/api/domain-planning", "/api/spe-choix"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "surveillant",
      "cpe",
      "professeur",
      "infirmerie",
      "psychologue",
      "maintenance",
    ],
    dashboard: {
      id: 25,
      name: "Enseignements transversaux",
      img: "",
      link: "/domain-planning",
      external: false,
      description: "Positionnements EVARS, séances et validation des intervenants — comme une réservation de salle.",
    },
  },
  {
    id: "agent-ia-ocr",
    pathPrefixes: ["/agentIAOCR", "/api/agentIAOCR", "/api/eleves", "/api/mef-secteurs", "/api/enseignants"],
    allowedRoles: ["administratif", "comptabilite", "surveillant", "cpe", ...DIRECTIONS],
    // Pas de tuile dashboard : dépôt via sidebar + page de suivi /agentIAOCR.
  },
  {
    id: "eleve-dossier",
    pathPrefixes: [
      "/eleves/dossiers",
      "/eleves/dossier",
      "/api/eleves",
      "/preinscription",
      "/api/public/preinscriptions",
    ],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "accueil",
      "comptabilite",
      "surveillant",
      "cpe",
      "professeur",
      "infirmerie",
      "psychologue",
    ],
    dashboard: {
      id: 42,
      name: "Dossiers élèves",
      img: "",
      link: "/eleves/dossiers",
      external: false,
      description: "Fiche élève unique — famille, scolarité, documents cloisonnés.",
    },
  },
  {
    id: "channels",
    pathPrefixes: ["/channels", "/api/channels"],
    // Salons du personnel : pas les élèves (comme la messagerie).
    allowedRoles: [...ROLES_EXCEPT_PARENT].filter((r) => r !== "eleve"),
    dashboard: {
      id: 11,
      name: "Salons",
      img: "",
      link: "/channels",
      external: false,
      description: "Salons d’équipe — personnel : via Messagerie → Salons.",
    },
  },
  {
    id: "messagerie",
    pathPrefixes: ["/messagerie", "/api/messaging"],
    allowedRoles: [...ROLES_EXCEPT_PARENT].filter((r) => r !== "eleve"),
    dashboard: {
      id: 60,
      name: "Messagerie",
      img: "",
      link: "/messagerie",
      external: false,
      description: "Messages privés, groupes et salons — design unifié.",
    },
  },
  {
    id: "absences",
    pathPrefixes: ["/absences", "/api/absences", "/calendrierAbsProfs"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "accueil",
      "surveillant",
      "cpe",
      "comptabilite",
      "professeur",
      "maintenance",
      "infirmerie",
      "psychologue",
    ],
    // Tuile dashboard retirée : module absorbé dans RH (`/rh?tab=absences`).
  },
  {
    id: "organigramme",
    pathPrefixes: ["/organigramme", "/api/organigramme"],
    allowedRoles: [...ROLES_EXCEPT_PARENT].filter((r) => r !== "eleve"),
    dashboard: {
      id: 14,
      name: "Annuaire de l'établissement",
      img: "",
      link: "/organigramme",
      external: false,
      description: "Qui fait quoi — organisation, contacts et missions.",
    },
  },
  {
    id: "evenements",
    pathPrefixes: [
      "/etablissement/evenements",
      "/api/toolbox",
      "/api/invitation/pages",
      "/api/invitation/lookup",
      "/api/invitation/register",
    ],
    excludePrefixes: ["/api/toolbox/class-allocation"],
    allowedRoles: [...ROLES_EXCEPT_PARENT].filter((r) => r !== "eleve"),
    dashboard: {
      id: 30,
      name: "Événements",
      img: "",
      link: "/etablissement/evenements",
      external: false,
      description:
        "Portes ouvertes, rentrée, Secret Santa, RDV inscription et fiches de dialogue.",
    },
  },
  {
    id: "communication",
    pathPrefixes: [
      "/etablissement/communication",
      "/api/document-templates",
      "/api/posters",
      "/api/posters/drafts",
    ],
    allowedRoles: [...DIRECTIONS, "administratif", "admin"],
    dashboard: {
      id: 32,
      name: "Communication",
      img: "",
      link: "/etablissement/communication",
      external: false,
      description: "Création : documents familles + affiches, tarifs et actus site (option vitrine).",
    },
  },
  {
    id: "identite",
    allowedRoles: [],
    orgAdminOnly: true,
    // Tuile retirée : absorbée dans « Paramètres » (`admin-settings`).
  },
  {
    id: "requests-staff",
    pathPrefixes: ["/requests", "/mes-demandes", "/api/requests"],
    excludePrefixes: ["/api/requests/create", "/api/requests/confirm"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "comptabilite",
      "surveillant",
      "cpe",
      "professeur",
      "maintenance",
      "infirmerie",
      "psychologue",
    ],
    dashboard: {
      id: 3,
      name: "Demandes",
      img: "",
      link: "/requests",
      external: false,
    },
  },
  {
    id: "chatbot-knowledge",
    pathPrefixes: ["/chatbot-knowledge", "/api/chatbot/ingest"],
    allowedRoles: ["administratif"],
    dashboard: {
      id: 17,
      name: "Brain AI (training engine)",
      img: "",
      link: "/chatbot-knowledge",
      external: false,
    },
  },
  {
    id: "photocopies-couleur",
    pathPrefixes: ["/photocopies", "/photocopies-couleur", "/api/photocopies-couleur"],
    allowedRoles: [...DIRECTIONS, "administratif", "accueil", "professeur"],
    dashboard: {
      id: 502,
      name: "Photocopies",
      img: "",
      link: "/photocopies",
      external: false,
      variant: "photocopies-couleur",
      description:
        "Photocopies noir et blanc (direct impressions) ou couleur (validation direction).",
    },
  },
  {
    id: "sorties-classe",
    pathPrefixes: ["/autorisations-sortie", "/api/sorties-classe"],
    // Onglet de la page Internat : les professeurs ouvrent la page, jamais les données de l'internat (/api/internat).
    exactPaths: ["/gestion-internat"],
    allowedRoles: [...DIRECTIONS, "professeur"],
    dashboard: {
      id: 503,
      name: "Internat",
      img: "",
      link: "/gestion-internat?tab=sorties",
      external: false,
      variant: "internat",
      description: "Sorties de classe avec des internes : accord des parents et de la direction.",
    },
  },
  {
    id: "secret-santa",
    pathPrefixes: ["/secret-santa", "/api/secret-santa"],
    // Tout le personnel : chacun organise le sien ; les routes limitent chaque Secret Santa à ses membres.
    allowedRoles: [...ROLES_EXCEPT_PARENT].filter((r) => r !== "eleve"),
    dashboard: {
      id: 504,
      name: "Secret Santa",
      img: "",
      link: "/secret-santa",
      external: false,
      description: "Organiser un tirage entre collègues et découvrir ensemble à qui offrir.",
    },
  },
  {
    id: "masques-telephones",
    pathPrefixes: ["/masques"],
    // Tout le personnel. La liste d’élèves est traitée dans le navigateur, sans API.
    allowedRoles: [...ROLES_EXCEPT_PARENT].filter((r) => r !== "eleve"),
    dashboard: {
      id: 505,
      name: "Masques téléphones",
      img: "",
      link: "/masques",
      external: false,
      description: "Imprimer les masques nominatifs des boîtes à téléphones.",
    },
  },
  {
    id: "demandes-hse",
    pathPrefixes: ["/demandes-hse", "/api/demandes-hse"],
    // administratif / comptabilité : dépôt « pour le compte d'un enseignant » (voir demandes-hse-access).
    allowedRoles: [...DIRECTIONS, "professeur", "administratif", "comptabilite"],
    // Tuile dashboard retirée : module absorbé dans RH (`/rh?tab=hse`).
    // Visibilité métier : soi (prof) + déposant + direction établissement uniquement.
  },
  {
    id: "conformite-rgpd",
    pathPrefixes: ["/conformite-rgpd", "/api/rgpd"],
    allowedRoles: [...RGPD_MODULE_ROLES],
    dashboard: {
      id: 29,
      name: "Conformité RGPD",
      img: "",
      link: "/conformite-rgpd",
      external: false,
    },
  },
  {
    id: "admin-settings",
    pathPrefixes: [
      "/parametres",
      "/api/settings",
      "/api/admin/auth",
      "/membres",
      "/api/members",
      "/api/supervision",
      "/api/nomenclature",
      "/api/annees-scolaires",
      "/api/identite",
      "/api/mef-secteurs",
    ],
    allowedRoles: [...DIRECTIONS, "admin"],
    dashboard: {
      id: 21,
      name: "Paramètres",
      img: "",
      link: "/parametres",
      external: false,
      description: "Utilisateurs, établissement, liste des élèves et réglages globaux du SaaS.",
    },
  },
  {
    id: "rh",
    pathPrefixes: ["/rh", "/personnel", "/api/personnel", "/api/rh"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "accueil",
      "comptabilite",
      "surveillant",
      "cpe",
      "maintenance",
      "professeur",
      "infirmerie",
      "psychologue",
    ],
    dashboard: {
      id: 23,
      name: "Module RH",
      img: "",
      link: "/rh",
      external: false,
      variant: "personnel-ogec",
    },
  },
  {
    id: "mon-planning",
    pathPrefixes: ["/mon-planning", "/edt-classe", "/edt-etablissement", "/api/edt"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "accueil",
      "comptabilite",
      "surveillant",
      "cpe",
      "maintenance",
      "professeur",
      "infirmerie",
      "psychologue",
    ],
    dashboard: {
      id: 32,
      name: "Mon planning",
      img: "",
      link: "/mon-planning",
      external: false,
      description: "Emploi du temps semaine — A/B, missions, quota.",
    },
  },
  {
    id: "pilotage-eleves",
    pathPrefixes: ["/pilotage-eleves", "/api/pilotage-eleves"],
    // Module masqué (UI + raccourcis) — API conservée pour OCR / jobs internes.
    allowedRoles: [],
  },
  {
    id: "internat",
    pathPrefixes: ["/gestion-internat", "/api/internat"],
    allowedRoles: [...DIRECTIONS, "administratif", "surveillant", "internat", "cpe", "infirmerie"],
    dashboard: {
      id: 24,
      name: "Internat",
      img: "",
      link: "/gestion-internat",
      external: false,
      variant: "internat",
    },
  },
  {
    id: "vs-calendrier",
    pathPrefixes: ["/vie-scolaire/calendrier", "/api/vie-scolaire/calendrier"],
    allowedRoles: [...DIRECTIONS, "administratif", "cpe", "professeur"],
    dashboard: {
      id: 241,
      name: "Calendrier & EDT",
      img: "",
      link: "/vie-scolaire/calendrier",
      external: false,
      description: "Vacances scolaires et créneaux EDT classe",
    },
  },
  {
    id: "accueil-absences",
    pathPrefixes: ["/accueil/absences", "/api/accueil/absences", "/vie-scolaire/absences"],
    allowedRoles: [...DIRECTIONS, "administratif", "accueil", "cpe", "comptabilite", "surveillant"],
    dashboard: {
      id: 243,
      name: "Absences",
      img: "",
      link: "/vie-scolaire/absences",
      external: false,
      description:
        "Déclarer au standard, consulter les saisies et appels — onglets selon les droits",
    },
  },
  {
    id: "accueil-portes-ouvertes",
    pathPrefixes: [
      "/accueil/portes-ouvertes",
      "/api/accueil/portes-ouvertes",
      "/api/portes-ouvertes/follow-up",
    ],
    allowedRoles: [...DIRECTIONS, "administratif", "accueil"],
    dashboard: {
      id: 244,
      name: "Portes ouvertes",
      img: "",
      link: "/accueil/portes-ouvertes",
      external: false,
      description:
        "Planning du jour et paramétrage — Établissement (si activé)",
    },
  },
  {
    id: "rdv-inscription",
    pathPrefixes: [
      "/etablissement/rdv-inscription",
      "/api/rdv-inscription",
    ],
    allowedRoles: [...DIRECTIONS, "administratif", "accueil", "admin"],
    dashboard: {
      id: 245,
      name: "RDV inscription direction",
      img: "",
      link: "/etablissement/rdv-inscription",
      external: false,
      description: "Prise de rendez-vous automatique direction via Google Agenda",
    },
  },
  {
    id: "partenariats",
    pathPrefixes: [
      "/etablissement/partenariats",
      "/api/partenariats",
    ],
    excludePrefixes: [
      "/api/partenariats/public",
    ],
    allowedRoles: [...DIRECTIONS, "administratif", "admin"],
    dashboard: {
      id: 246,
      name: "Partenariats & offres",
      img: "",
      link: "/etablissement/partenariats",
      external: false,
      description: "Catalogue public des partenariats et offres (inscriptions en ligne)",
    },
  },
  {
    id: "absences-accueil-consultation",
    pathPrefixes: [
      "/vie-scolaire/absences-accueil",
      "/api/vie-scolaire/absences-accueil",
      "/vie-scolaire/absences",
    ],
    allowedRoles: [...DIRECTIONS, "cpe", "surveillant", "administratif"],
    // Tuile dashboard absorbée dans « Absences » (accueil-absences) — onglets selon droits.
  },
  {
    id: "vs-appels",
    pathPrefixes: [
      "/vie-scolaire/presence",
      "/vie-scolaire/appels",
      "/vie-scolaire/absences",
      "/api/vie-scolaire/appels",
      "/api/vie-scolaire/presence-jour",
    ],
    // Réactivé après socle occupancy : l’appel lit en_sortie / stage (hors bulletin pour sortie).
    // Feuille du jour = lecture occupancy « où est X ».
    allowedRoles: [...DIRECTIONS, "cpe", "professeur", "surveillant", "administratif", "accueil"],
    dashboard: {
      id: 244,
      name: "Appels",
      img: "",
      link: "/vie-scolaire/presence",
      external: false,
      description: "Appel + feuille du jour (où est X) — occupancy, sortie ≠ bulletin.",
    },
  },
  {
    id: "vs-absences",
    pathPrefixes: ["/api/vie-scolaire/absences"],
    // Suivi CPE des absents + justificatifs familles (onglet Présence).
    // Registre VS = ScolIA (`vs_absence_eleve`) ; Charlemagne = immigration only.
    allowedRoles: [...DIRECTIONS, "cpe", "administratif", "surveillant", "admin"],
  },
  {
    id: "vs-sanctions",
    pathPrefixes: ["/vie-scolaire/sanctions", "/api/vie-scolaire/sanctions"],
    // Réactivé : saisie CPE + lecture familles (matin ENT). Catalogue court, pas Charlemagne-parité.
    allowedRoles: [...DIRECTIONS, "cpe", "administratif", "surveillant", "admin"],
    dashboard: {
      id: 62,
      name: "Sanctions",
      img: "",
      link: "/vie-scolaire/sanctions",
      external: false,
      description: "Avertissements, colles, exclusions de cours — visibles familles.",
    },
  },
  {
    id: "vs-carnet",
    pathPrefixes: [
      "/vie-scolaire/carnet",
      "/api/vie-scolaire/carnet",
      "/vie-scolaire/messages-foyer",
      "/api/vie-scolaire/messages-foyer",
    ],
    // Réactivé : carnet de liaison unidirectionnel établissement → famille + accusé.
    // Messages-foyer = canal texte bi-directionnel (Value Gate communication familles).
    allowedRoles: [...DIRECTIONS, "cpe", "administratif", "professeur", "surveillant", "admin"],
    dashboard: {
      id: 63,
      name: "Carnet de liaison",
      img: "",
      link: "/vie-scolaire/carnet",
      external: false,
      description: "Messages aux familles et accusés de lecture.",
    },
  },
  {
    id: "messages-foyer",
    pathPrefixes: ["/vie-scolaire/messages-foyer", "/api/vie-scolaire/messages-foyer"],
    allowedRoles: [...DIRECTIONS, "cpe", "administratif", "admin"],
    dashboard: {
      id: 64,
      name: "Messages familles",
      img: "",
      link: "/vie-scolaire/messages-foyer",
      external: false,
      description: "Échanges texte établissement ↔ foyer (hors Messenger staff).",
    },
  },
  {
    id: "stages",
    pathPrefixes: ["/stages", "/api/stages"],
    excludePrefixes: ["/stages/eleve", "/stages/signer", "/stages/candidater", "/stages/preconvention", "/api/stages/public"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "professeur",
      "surveillant",
      "cpe",
      "accueil",
      "parent",
    ],
    dashboard: {
      id: 28,
      name: "Stages & conventions",
      img: "",
      link: "/stages",
      external: false,
      description: "Offres parents, préconventions, signatures PFMP et jobs d'été",
    },
  },
  {
    id: "fiches-dialogue",
    pathPrefixes: ["/fiches-dialogue", "/api/fiches-dialogue"],
    excludePrefixes: ["/fiches-dialogue/remplir", "/api/fiches-dialogue/public"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "professeur",
      "cpe",
      "surveillant",
      "parent",
    ],
    dashboard: {
      id: 53,
      name: "Fiches de dialogue",
      img: "",
      link: "/fiches-dialogue",
      external: false,
      description:
        "Orientation année suivante — vœux familles, conseils, signatures et appels",
    },
  },
  {
    id: "certificates",
    pathPrefixes: ["/certificates", "/api/certificates"],
    excludePrefixes: ["/certificates/verify", "/api/certificates/verify"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "professeur",
      "cpe",
    ],
    dashboard: {
      id: 29,
      name: "Parcours & certificats",
      img: "",
      link: "/certificates",
      external: false,
      description: "Certificats de parcours, lignes personnalisées, signatures et PDF",
    },
  },
  {
    id: "covoiturage",
    pathPrefixes: ["/covoiturage", "/api/covoiturage"],
    allowedRoles: ["parent", ...DIRECTIONS, "administratif", "admin"],
    // Pas de tuile front — module configurable dans Droits modules uniquement.
  },
  {
    id: "assistance",
    pathPrefixes: ["/assistance", "/api/assistance"],
    allowedRoles: [...ROLES_EXCEPT_PARENT],
    dashboard: {
      id: 27,
      name: "Assistance",
      img: "",
      link: "/assistance",
      external: false,
      description: "Signaler un problème technique",
    },
  },
  {
    id: "notes",
    pathPrefixes: ["/notes", "/api/notes"],
    // Professeur : saisie du quotidien (face app native plus tard ; intranet staff en attendant).
    allowedRoles: [...DIRECTIONS, "administratif", "admin", "cpe", "professeur"],
    dashboard: {
      id: 51,
      name: "Notes & bulletins",
      img: "",
      link: "/notes/espace",
      external: false,
      description: "Référentiels, saisie, compétences LSU collège et bulletins PDF.",
    },
  },
  {
    id: "cahier-texte",
    pathPrefixes: ["/cahier-texte", "/api/cahier-texte"],
    allowedRoles: [...DIRECTIONS, "administratif", "admin", "cpe", "professeur"],
    dashboard: {
      id: 53,
      name: "Cahier de textes",
      img: "",
      link: "/cahier-texte",
      external: false,
      description: "Leçon et travail à faire — visible familles.",
    },
  },
  {
    id: "remplacements",
    // Tuile seulement : /remplacements et ses API restent ouverts au proxy et sont gardés côté
    // serveur (gestionnaire désignée ou admin). La gestionnaire reçoit la tuile via /api/me/module-access.
    allowedRoles: [],
    orgAdminOnly: true,
    dashboard: {
      id: 506,
      name: "Remplacements",
      img: "",
      link: "/remplacements",
      external: false,
      description: "Trouver un surveillant pour remplacer un absent, par e-mail ou SMS.",
    },
  },
  {
    id: "groupes-pedagogiques",
    pathPrefixes: ["/groupes-pedagogiques", "/api/groupes-pedagogiques"],
    allowedRoles: [...DIRECTIONS, "professeur", "administratif", "cpe", "surveillant", "admin"],
    dashboard: {
      id: 52,
      name: "Groupes pédagogiques",
      img: "",
      link: "/groupes-pedagogiques",
      external: false,
      description: "Options, LV2, groupes transversaux Notes + Vie scolaire.",
    },
  },
  {
    id: "facturation-familles",
    pathPrefixes: ["/facturation", "/api/facturation"],
    allowedRoles: [...DIRECTIONS, "comptabilite", "administratif", "admin"],
    dashboard: {
      id: 70,
      name: "Facturation familles",
      img: "",
      link: "/facturation",
      external: false,
      description: "Tarifs, factures, encaissements — foyer payeur.",
    },
  },
  {
    id: "compta-etablissement",
    pathPrefixes: ["/compta", "/api/compta"],
    allowedRoles: [...DIRECTIONS, "comptabilite", "administratif", "admin"],
    dashboard: {
      id: 71,
      name: "Compta établissement",
      img: "",
      link: "/compta",
      external: false,
      description: "Caisse, banque, dépenses — partie simple.",
    },
  },
  {
    id: "paie-etablissement",
    pathPrefixes: ["/paie", "/api/paie"],
    allowedRoles: [...DIRECTIONS, "comptabilite", "administratif", "admin"],
    dashboard: {
      id: 72,
      name: "Paie établissement",
      img: "",
      link: "/paie",
      external: false,
      description: "Périodes et éléments — pas de DSN.",
    },
  },
  {
    id: "sante",
    pathPrefixes: ["/sante", "/api/sante"],
    allowedRoles: [
      ...DIRECTIONS,
      "admin",
      "administratif",
      "cpe",
      "surveillant",
      "infirmerie",
      "psychologue",
    ],
    dashboard: {
      id: 52,
      name: "Espace santé",
      img: "",
      link: "/sante/espace",
      external: false,
      description: "Passages infirmerie, PAI, extraits, médicaments, accidents.",
    },
  },
  {
    id: "passages",
    pathPrefixes: ["/passages", "/api/passages"],
    allowedRoles: [
      ...DIRECTIONS,
      "admin",
      "administratif",
      "accueil",
      "cpe",
      "surveillant",
    ],
    dashboard: {
      id: 53,
      name: "Passages & cantine",
      img: "",
      link: "/passages",
      external: false,
      description: "Portail, self et prévision repas (droit / pris).",
    },
  },
  {
    id: "bien-etre-referent",
    pathPrefixes: ["/bien-etre/referent", "/bien-etre/config", "/api/bien-etre/config", "/api/bien-etre/signalements"],
    allowedRoles: [...DIRECTIONS, "administratif", "surveillant", "cpe", "infirmerie", "psychologue"],
    // Tuile dashboard masquée pour l’instant (module pas encore prêt).
  },
  {
    id: "dashboard-week-sheet",
    pathPrefixes: [
      "/api/dashboard/week-sheet",
      "/api/dashboard/links",
      "/api/dashboard/signals",
      "/api/weather",
    ],
    allowedRoles: [...ROLES_EXCEPT_PARENT],
    // Plus de tuile dashboard : contenu exposé via le ticker « Actualité du jour ».
  },
  {
    id: "pillar-administratif",
    pathPrefixes: ["/administratif"],
    allowedRoles: [...DIRECTIONS, "administratif", "accueil", "admin", "professeur"],
  },
  {
    id: "pillar-etablissement",
    pathPrefixes: ["/etablissement"],
    allowedRoles: [...DIRECTIONS, "administratif", "admin", "professeur"],
  },
  {
    id: "pillar-services",
    pathPrefixes: ["/services", "/toolbox"],
    allowedRoles: [
      ...DIRECTIONS,
      "administratif",
      "accueil",
      "professeur",
      "cpe",
      "surveillant",
      "comptabilite",
      "maintenance",
      "admin",
    ],
  },
  {
    id: "pillar-vie-scolaire",
    pathPrefixes: ["/vie-scolaire"],
    allowedRoles: [...DIRECTIONS, "cpe", "surveillant", "administratif", "accueil", "admin", "professeur"],
  },
  {
    id: "pillar-compta-rh",
    pathPrefixes: ["/compta-rh"],
    allowedRoles: [
      ...DIRECTIONS,
      "comptabilite",
      "administratif",
      "accueil",
      "admin",
      "maintenance",
      "professeur",
    ],
  },
  {
    id: "scolia-ai",
    // `/api/chatbot` = la route des questions elle-même : sans elle, le proxy (fail-closed)
    // refusait tous les messages, admin compris (« Accès refusé à ce module »).
    // L'alimentation de la base de connaissances reste réservée à chatbot-knowledge.
    pathPrefixes: ["/scolia-ai", "/api/chatbot"],
    excludePrefixes: ["/api/chatbot/ingest"],
    allowedRoles: [...ROLES_EXCEPT_PARENT],
  },
  {
    id: "legacy-hub-redirects",
    pathPrefixes: ["/eleves", "/rh"],
    allowedRoles: [...ROLES_EXCEPT_PARENT],
  },
  {
    id: "rh-paie-spec",
    pathPrefixes: ["/rh/paie", "/api/rh/paie-spec"],
    allowedRoles: [...DIRECTIONS, "comptabilite", "administratif", "admin"],
  },
];

/** Raccourcis externes sous le slider (mêmes règles de rôles, pas de route interne). */
const INTRANET_EXTERNAL_QUICK_LINKS: ExternalQuickLink[] = [
  {
    id: "ecole-directe",
    name: "École Directe",
    img: scolaImageUrl("categories/Ecole direct.png"),
    link: "https://www.ecoledirecte.com/login?cameFrom=%2FAccueil",
    allowedRoles: [
      "direction_college",
      "administratif",
      "professeur",
      "direction_ecole",
      "direction_lycee",
      "maintenance",
      "comptabilite",
      "infirmerie",
      "surveillant",
      "cpe",
    ],
  },
  {
    id: "zeendoc",
    name: "ZeenDoc",
    img: scolaImageUrl("categories/zeendoc.png"),
    link: "https://armoires.zeendoc.com/_Login/Login.php",
    allowedRoles: [
      "administratif",
      "comptabilite",
      "direction_college",
      "direction_ecole",
      "direction_lycee",
    ],
  },
  {
    id: "arena",
    name: "Arena Ac-Normandie",
    img: scolaImageUrl("categories/MIN_Education_Nationale_et_Jeunesse_RVB.jpg"),
    link: "https://arena.ac-normandie.fr/arena/",
    allowedRoles: ["administratif", "direction_college", "direction_ecole", "direction_lycee"],
  },
];

export function getDashboardCategories(): DashboardCategory[] {
  return INTRANET_MODULES.filter((m) => m.dashboard)
    .map((m) => ({
      ...m.dashboard!,
      moduleId: m.id,
      allowedRoles: m.allowedRoles,
      orgAdminOnly: m.orgAdminOnly,
    }))
    .sort((a, b) => a.id - b.id);
}

function getExternalQuickLinks(): ExternalQuickLink[] {
  return INTRANET_EXTERNAL_QUICK_LINKS;
}

function normalizePathname(pathname: string): string {
  const p = pathname.split("?")[0] || "/";
  if (p.length > 1 && p.endsWith("/")) return p.slice(0, -1);
  return p;
}

function isExcluded(pathname: string, excludePrefixes?: string[]): boolean {
  if (!excludePrefixes?.length) return false;
  return excludePrefixes.some((ex) => pathname === ex || pathname.startsWith(`${ex}/`));
}

function moduleMatchesPath(module: IntranetModule, pathname: string): boolean {
  if (module.exactPaths?.includes(pathname)) return true;
  if (!module.pathPrefixes?.length) return false;
  if (isExcluded(pathname, module.excludePrefixes)) return false;
  return module.pathPrefixes.some(
    (prefix) => pathname === prefix || pathname.startsWith(`${prefix}/`),
  );
}

function findMatchingModules(pathname: string): IntranetModule[] {
  const normalized = normalizePathname(pathname);
  return INTRANET_MODULES.filter((m) => moduleMatchesPath(m, normalized));
}

/**
 * Modules hors matrice Paramètres → Droits modules.
 * Ils ne doivent PAS être bloqués par une fiche byUser / byRole
 * (sinon météo / hubs legacy passent en 403 dès qu’on personnalise les cases).
 */
const MODULES_IGNORE_ACCESS_OVERRIDES = new Set([
  // Nouveau module absent des matrices déjà enregistrées : le rôle métier (prof, direction) fait foi.
  "sorties-classe",
  "secret-santa",
  "masques-telephones",
  "dashboard-week-sheet",
  "legacy-hub-redirects",
  "scolia-ai",
  "pillar-administratif",
  "pillar-etablissement",
  "pillar-services",
  "pillar-vie-scolaire",
  "pillar-compta-rh",
  "rh-paie-spec",
]);

export function rolesAllowModule(
  roles: string[],
  module: IntranetModule,
  isOrgAdmin: boolean,
  access?: {
    byRole?: Record<string, { modules?: string[] }>;
    byUser?: Record<string, { modules?: string[] }>;
  } | null,
  userRef?: string | { userId?: string | null; businessUserId?: string | null } | null,
  /** Garde anti-cycle (absences→rh / pillar→enfants). */
  _stack?: Set<string>,
): boolean {
  // Bureautique : masquée temporairement (serveur Scaleway coupé / coût), tous rôles y compris orgAdmin / master.
  if (module.id === "office") return false;

  if (hasMasterRole(roles)) return true;
  // Admin établissement (flag ou rôle) : tous les modules du tenant.
  if (isOrgAdmin || hasGlobalAdminRole(roles)) return true;
  if (module.orgAdminOnly) return false;

  const stack = _stack ?? new Set<string>();
  if (stack.has(module.id)) return false;
  stack.add(module.id);

  try {
    // Absences / HSE absorbés dans le hub RH : l’accès RH suffit si le rôle métier le permet.
    if (module.id === "absences" || module.id === "demandes-hse") {
      const rhModule = getIntranetModuleById("rh");
      if (
        rhModule &&
        module.allowedRoles.some((r) => hasRole(roles, r)) &&
        rolesAllowModule(roles, rhModule, isOrgAdmin, access, userRef, stack)
      ) {
        return true;
      }
    }

    // Pilotage élèves : masqué (pas d’accès rôle métier, hors orgAdmin).
    if (module.id === "pilotage-eleves") return false;

    // Dossiers élèves : masqué pour les profs si le flag d’accès est désactivé.
    if (
      module.id === "eleve-dossier" &&
      isProfesseurScopedDossierViewer({ roles, orgAdmin: isOrgAdmin }) &&
      !ELEVE_DOSSIER_ENABLED_FOR_PROFESSEURS
    ) {
      return false;
    }

    // Hubs piliers : accessible dès qu’un module du pilier l’est (matrice / defaults).
    if (module.id.startsWith("pillar-")) {
      const childIds = PILLAR_HUB_CHILD_MODULES[module.id];
      if (childIds?.length) {
        return childIds.some((id) => {
          const child = getIntranetModuleById(id);
          return child ? rolesAllowModule(roles, child, isOrgAdmin, access, userRef, stack) : false;
        });
      }
    }

    if (!module.allowedRoles.length) return false;

    // Infra / hors UI : uniquement le rôle métier natif (pas la fiche individuelle).
    if (MODULES_IGNORE_ACCESS_OVERRIDES.has(module.id)) {
      return module.allowedRoles.some((r) => hasRole(roles, r));
    }

    const byRole = access?.byRole;
    const byUser = access?.byUser;
    const candidateIds =
      typeof userRef === "string"
        ? [userRef.trim()].filter(Boolean)
        : [userRef?.userId, userRef?.businessUserId]
            .map((x) => (typeof x === "string" ? x.trim() : ""))
            .filter(Boolean);
    let userOv: { modules?: string[] } | undefined;
    if (byUser && candidateIds.length) {
      for (const id of candidateIds) {
        if (byUser[id]) {
          userOv = byUser[id];
          break;
        }
      }
    }
    if (userOv) {
      return (userOv.modules ?? []).includes(module.id);
    }

    const hasRoleOverrides = Boolean(byRole && Object.keys(byRole).length > 0);
    if (hasRoleOverrides) {
      for (const role of roles) {
        if (role === "admin") return true;
        const override = byRole![role];
        if (override) {
          if ((override.modules ?? []).includes(module.id)) return true;
          continue;
        }
        if (module.allowedRoles.some((r) => hasRole([role], r))) return true;
      }
      return false;
    }

    // Defaults métier explicites (ex. professeur) = source de vérité.
    const fromCustom = new Set<string>();
    let anyCustom = false;
    for (const role of roles) {
      if (!hasCustomRoleDefaults(role)) continue;
      anyCustom = true;
      for (const id of customDefaultModulesForRole(role) ?? []) fromCustom.add(id);
    }
    if (anyCustom) {
      for (const role of roles) {
        if (hasCustomRoleDefaults(role)) continue;
        if (role === "admin") return true;
        if (module.allowedRoles.some((r) => hasRole([role], r))) return true;
      }
      return fromCustom.has(module.id);
    }

    return module.allowedRoles.some((r) => hasRole(roles, r));
  } finally {
    stack.delete(module.id);
  }
}

/** Modules enfants des hubs piliers (alignés sur DASHBOARD_PILLARS.moduleIds). */
const PILLAR_HUB_CHILD_MODULES: Record<string, string[]> = {
  "pillar-administratif": [
    "eleve-dossier",
    "notes",
    "cahier-texte",
    "groupes-pedagogiques",
    "stages",
    "fiches-dialogue",
    "certificates",
  ],
  "pillar-etablissement": [
    "admin-settings",
    "organigramme",
    "evenements",
    "accueil-portes-ouvertes",
    "rdv-inscription",
    "communication",
    "conformite-rgpd",
    "chatbot-knowledge",
  ],
  "pillar-services": [
    "travels",
    "secret-santa",
    "prof-room",
    "requests-staff",
    "domain-planning",
    "documents",
    "qrcreator",
    "masques-telephones",
    "assistance",
    "photocopies-couleur",
  ],
  "pillar-vie-scolaire": [
    "internat",
    "sorties-classe",
    "vs-calendrier",
    "remplacements",
    "vs-appels",
    "vs-sanctions",
    "vs-carnet",
    "accueil-absences",
    "groupes-pedagogiques",
    "passages",
  ],
  "pillar-compta-rh": ["rh", "mon-planning", "absences", "demandes-hse", "facturation-familles", "compta-etablissement", "paie-etablissement"],
};

export function canAccessIntranetPath(
  pathname: string,
  roles: string[],
  isOrgAdmin: boolean,
  access?: {
    byRole?: Record<string, { modules?: string[] }>;
    byUser?: Record<string, { modules?: string[] }>;
  } | null,
  userRef?: string | { userId?: string | null; businessUserId?: string | null } | null,
): boolean {
  const normalized = normalizePathname(pathname);

  if (
    INTRANET_PLATFORM_MASTER_PREFIXES.some(
      (p) => normalized === p || normalized.startsWith(`${p}/`),
    )
  ) {
    return hasMasterRole(roles);
  }

  if (isEleveOnlyRoleSet(roles)) {
    return INTRANET_ELEVE_ALLOWED_PREFIXES.some(
      (p) => normalized === p || normalized.startsWith(`${p}/`),
    );
  }

  /** Un compte multi-rôles (élève + personnel) garde l’accès à son espace élève. */
  if (
    hasEleveRole(roles) &&
    INTRANET_ELEVE_ALLOWED_PREFIXES.some(
      (p) => normalized === p || normalized.startsWith(`${p}/`),
    )
  ) {
    return true;
  }

  if (
    INTRANET_ALWAYS_ALLOWED_PREFIXES.some(
      (p) => normalized === p || normalized.startsWith(`${p}/`),
    )
  ) {
    return true;
  }

  const modules = findMatchingModules(normalized);
  if (modules.length === 0) return false;

  const allowed = modules.some((m) => rolesAllowModule(roles, m, isOrgAdmin, access, userRef));
  if (!allowed) return false;

  const scopeOpts = { roles, orgAdmin: isOrgAdmin };
  if (
    (isTravelsDetailPath(normalized) || isTravelsDetailApiPath(normalized)) &&
    !canEnterTravelsDetail(scopeOpts)
  ) {
    return false;
  }
  if (
    (isEleveDossierDetailPath(normalized) || isEleveDossierDetailApiPath(normalized)) &&
    !canOpenEleveDossierDetail(scopeOpts)
  ) {
    return false;
  }

  return true;
}

export function getIntranetModuleById(moduleId: string): IntranetModule | undefined {
  return INTRANET_MODULES.find((m) => m.id === moduleId);
}

/** Module intranet correspondant à un chemin (préfixe le plus spécifique). */
export function resolveModuleIdFromPath(pathname: string): string | null {
  const normalized = normalizePathname(pathname);
  const matches = findMatchingModules(normalized);
  if (!matches.length) return null;

  let best: IntranetModule = matches[0]!;
  let bestLen = 0;
  for (const m of matches) {
    for (const prefix of m.pathPrefixes ?? []) {
      if (normalized === prefix || normalized.startsWith(`${prefix}/`)) {
        if (prefix.length > bestLen) {
          bestLen = prefix.length;
          best = m;
        }
      }
    }
  }
  return best.id;
}

export function isOrgAdminFromSession(
  orgRole: string | null | undefined,
  publicMetadata: Record<string, unknown> | undefined,
): boolean {
  const roleArr = rolesFromUserLike({ publicMetadata });
  return (
    orgRole === "org:admin" ||
    roleArr.includes("admin") ||
    roleArr.includes("master") ||
    publicMetadata?.org_admin === true ||
    publicMetadata?.platform_admin === true
  );
}
