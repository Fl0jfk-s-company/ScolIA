//! Passages quotidiens branchés sur le planificateur d'`ent-api` (suites du 18 novembre) :
//!
//! 1. **alertes d'échéance des acomptes fournisseurs** des voyages (V2a, VOY-270) ;
//! 2. **purge des exports CSV de l'argent des voyages** à 30 jours (catégorie de conservation
//!    `sor.export_argent`, F7) ;
//! 3. **balayage des objets orphelins** : un objet écrit au magasin et inscrit au registre (`ent_objet`) mais
//!    jamais référencé par sa ligne métier parce que le processus s'est arrêté entre l'écriture et le commit
//!    (photos d'élèves, F2 d'E9 ; exports de l'argent des voyages, F7) ;
//! 4. **arrêt automatique des notes** à la date d'arrêt de la période (socle 21, `arret_auto`, M8) : chaque classe
//!    encore ouverte passe en `notes_arretees` avec l'origine `auto`, au jour de l'établissement, une seule fois
//!    (une classe rouverte par la direction n'est jamais ré-arrêtée) ; puis la **fin de période** du lot V8
//!    (`eva_v8_passage_au`) : réouvertures échues, publication à l'arrêt et instantané, clôture des appréciations la
//!    veille du conseil, rappels J-7 / J-2.
//!
//! Même modèle que `tache_nocturne_eleves` : **idempotent**, lancé toutes les heures (le jour dépend du fuseau de
//! chaque établissement), désactivable par `ENT_TACHES_VOYAGES_OBJETS=0`, un échec sur un établissement ne bloque
//! pas les autres. Aucune horloge réelle n'est exigée : [`PgEnt::passages_quotidiens`] prend le jour à utiliser
//! (`None` : le jour de chaque établissement), ce qui permet aux tests de choisir le jour.
//!
//! **Balayage** (sûreté avant tout) :
//! * **délai de grâce** : un objet n'est jamais supprimé avant [`GRACE_OBJETS_JOURS`] jours de l'établissement après
//!   son inscription au registre (une écriture encore en cours ou un commit lent ne sont jamais touchés) ;
//! * **borné** : au plus [`LOT_BALAYAGE`] objets par famille, par établissement et par passage (le reste attend le
//!   passage suivant) ;
//! * **périmètre fermé** : seules les familles de clés ci-dessous sont balayées (dont les fichiers CROUS `{etab}/postbac-crous/…`), chacune avec sa table de référence — photos
//!   d'élèves de forme immuable `{etab}/trombi/{eleve}/{uuid}.{ext}` (la forme historique n'est jamais touchée),
//!   exports `{etab}/voyages-argent/{uuid}.csv` et copies de bulletin faites pour un lien court
//!   `{etab}/documents-copies/{uuid}.pdf` (jamais référencées : le lien expire en quelques minutes), pièces de voyage
//!   déposées par les familles ou reçues par courrier, une fois leur ligne purgée ou remplacée ;
//! * **jamais un objet référencé** : la requête exclut toute clé présente dans la table de référence ;
//! * **journalisé** : une ligne de journal d'application par passage, par établissement et par famille (nombres
//!   seulement, jamais de clé : celle d'une photo contient l'identifiant de l'élève) ; la trace durable de chaque
//!   objet balayé est la date `supprime_le` du registre des objets (immuable) ;
//! * **ordre** : l'objet physique est supprimé d'abord, puis le registre est marqué ; une suppression qui échoue
//!   laisse la ligne du registre intacte, l'objet est repris au passage suivant.

use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

use crate::objets::marquer_objet_supprime;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// Retard maximal d'une publication programmée (F7) : période de la boucle dédiée d'`ent-api` (5 minutes) + une minute
/// de temps de passage. Une évaluation programmée à l'heure H est publiée au plus tard à H + ce délai.
pub const RETARD_MAX_PUBLICATION_PROGRAMMEE_SECONDES: i64 = 6 * 60;

/// Jours (de l'établissement) pendant lesquels un objet inscrit au registre mais non référencé n'est jamais supprimé.
pub const GRACE_OBJETS_JOURS: i32 = 2;
/// Objets balayés au plus, par famille, par établissement et par passage.
pub const LOT_BALAYAGE: i64 = 200;

/// Une famille d'objets balayée : requête **statique** qui rend `(id du registre, clé)` des objets non référencés
/// passé le délai de grâce. `$1` établissement, `$2` jour de référence (`NULL` : jour de l'établissement),
/// `$3` délai de grâce en jours, `$4` borne.
struct Famille {
    nom: &'static str,
    sql: &'static str,
}

const PHOTOS: Famille = Famille {
    nom: "photos_eleves",
    sql: "SELECT o.id, o.cle_objet FROM ent_objet o
           WHERE o.etablissement_id = $1 AND o.supprime_le IS NULL
             AND o.cle_objet LIKE $1::text || '/trombi/%/%'
             AND ent_aujourdhui_etab($1, o.cree_le) + $3::int <= COALESCE($2::date, ent_aujourdhui_etab($1, now()))
             AND NOT EXISTS (SELECT 1 FROM ent_eleve_photo p
                              WHERE p.etablissement_id = $1 AND p.object_key = o.cle_objet)
             AND NOT EXISTS (SELECT 1 FROM ent_eleve e
                              WHERE e.etablissement_id = $1 AND e.photo_key = o.cle_objet)
           ORDER BY o.cree_le, o.id LIMIT $4",
};

const EXPORTS_ARGENT: Famille = Famille {
    nom: "exports_argent_voyages",
    sql: "SELECT o.id, o.cle_objet FROM ent_objet o
           WHERE o.etablissement_id = $1 AND o.supprime_le IS NULL
             AND o.cle_objet LIKE $1::text || '/voyages-argent/%'
             AND ent_aujourdhui_etab($1, o.cree_le) + $3::int <= COALESCE($2::date, ent_aujourdhui_etab($1, now()))
             AND NOT EXISTS (SELECT 1 FROM ent_sortie_argent_export x
                              WHERE x.etablissement_id = $1 AND x.cle_objet = o.cle_objet)
           ORDER BY o.cree_le, o.id LIMIT $4",
};

/// Pièces déposées par les familles ou un agent, pièces du bilan pédagogique et pièces de courrier entrant dont la ligne n'existe plus (purgée à échéance, ou remplacée) mais
/// dont le fichier n'a pas pu être détruit sur le moment.
const FICHIERS_VOYAGES: Famille = Famille {
    nom: "fichiers_voyages",
    sql: "SELECT o.id, o.cle_objet FROM ent_objet o
           WHERE o.etablissement_id = $1 AND o.supprime_le IS NULL
             AND (o.cle_objet LIKE $1::text || '/sortie\\_piece\\_famille/%' OR o.cle_objet LIKE $1::text || '/sortie\\_piece\\_agent/%'
                  OR o.cle_objet LIKE $1::text || '/voyages\\_bilan/%' OR o.cle_objet LIKE $1::text || '/courrier/%')
             AND ent_aujourdhui_etab($1, o.cree_le) + $3::int <= COALESCE($2::date, ent_aujourdhui_etab($1, now()))
             AND NOT EXISTS (SELECT 1 FROM ent_sortie_piece_depot d
                              WHERE d.etablissement_id = $1 AND d.cle_objet = o.cle_objet)
             AND NOT EXISTS (SELECT 1 FROM ent_sortie_bilan_piece b
                              WHERE b.etablissement_id = $1 AND b.cle_objet = o.cle_objet AND b.retire_le IS NULL)
             AND NOT EXISTS (SELECT 1 FROM ent_courrier_piece c
                              WHERE c.etablissement_id = $1 AND c.cle_objet = o.cle_objet)
             AND NOT EXISTS (SELECT 1 FROM ent_sortie_document x
                              WHERE x.etablissement_id = $1 AND x.cle_objet = o.cle_objet)
           ORDER BY o.cree_le, o.id LIMIT $4",
};

/// Copies de bulletin sans la rubrique « accompagnements », écrites pour un seul lien court
/// (`lien_document_for_actor`) : aucune ligne métier ne les référence, elles partent toutes après le délai de grâce.
const COPIES_DOCUMENTS: Famille = Famille {
    nom: "copies_documents",
    sql: "SELECT o.id, o.cle_objet FROM ent_objet o
           WHERE o.etablissement_id = $1 AND o.supprime_le IS NULL
             AND o.cle_objet LIKE $1::text || '/documents-copies/%'
             AND ent_aujourdhui_etab($1, o.cree_le) + $3::int <= COALESCE($2::date, ent_aujourdhui_etab($1, now()))
           ORDER BY o.cree_le, o.id LIMIT $4",
};

/// Fichiers joints aux listes CROUS et aux demandes de justificatif : détruits dès qu'aucune ligne ne les désigne plus
/// (liste effacée à échéance), et repris à chaque passage tant que la destruction échoue.
const FICHIERS_CROUS: Famille = Famille {
    nom: "fichiers_crous",
    sql: "SELECT o.id, o.cle_objet FROM ent_objet o
           WHERE o.etablissement_id = $1 AND o.supprime_le IS NULL
             AND o.cle_objet LIKE $1::text || '/postbac-crous/%'
             AND ent_aujourdhui_etab($1, o.cree_le) + $3::int <= COALESCE($2::date, ent_aujourdhui_etab($1, now()))
             AND NOT EXISTS (SELECT 1 FROM ent_postbac_liste_crous l
                              WHERE l.etablissement_id = $1 AND l.objet_id = o.id)
             AND NOT EXISTS (SELECT 1 FROM ent_postbac_justificatif_demande d
                              WHERE d.etablissement_id = $1 AND d.objet_id = o.id)
             AND NOT EXISTS (SELECT 1 FROM ent_postbac_dispense_assiduite a
                              WHERE a.etablissement_id = $1 AND a.objet_id = o.id)
           ORDER BY o.cree_le, o.id LIMIT $4",
};

/// Bilan d'un passage (tous établissements).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct BilanPassagesQuotidiens {
    pub etablissements: usize,
    /// Conseils de classe dont le rappel de préparation (J-3) a été passé (rejoué sans doublon d'avis).
    pub conseils_rappels: usize,
    /// Bilans de fin de cycle dont les responsables ont été relancés (J+15, J+30).
    pub bilans_relances: usize,
    /// Alertes d'échéance d'acomptes fournisseurs émises.
    pub acomptes_alertes: usize,
    /// Fichiers d'export de l'argent des voyages détruits (30 jours).
    pub exports_purges: usize,
    /// Publications du journal de voyage détruites à la fin du séjour + 15 jours (VOY-179 ; audit 2026-12-19, G1).
    pub journaux_voyage_purges: usize,
    /// Lignes de voyage purgées à échéance : contacts de chauffeur, courriers non rattachés, pièces déposées par les familles (socle 42, V15).
    pub conservation_voyages_purgees: usize,
    /// Fichiers de voyage sans ligne (destruction manquée) balayés.
    pub fichiers_voyages: usize,
    /// Objets de photo orphelins balayés.
    pub photos_orphelines: usize,
    /// Objets d'export orphelins balayés.
    pub exports_orphelins: usize,
    /// Copies de bulletin faites pour un lien court, détruites.
    pub copies_documents: usize,
    /// Fichiers CROUS sans ligne (liste effacée, destruction manquée) détruits.
    pub fichiers_crous: usize,
    /// Classes dont les notes ont été arrêtées automatiquement à la date d'arrêt de la période (socle 21, M8).
    pub periodes_arretees: usize,
    /// Évaluations publiées automatiquement (programmées ou au délai maximal) et rappels envoyés (socle 21, V3).
    pub publications_automatiques: usize,
    /// Fin de période (socle 21, V8) : réouvertures échues refermées, arrêts finalisés (publication et instantané),
    /// appréciations closes la veille du conseil, rappels J-7 / J-2 aux professeurs.
    pub fin_de_periode: usize,
    /// Avis « trousse à renouveler » émis (socle 34, lot S2c : périmée ou à J-30, une fois par date de péremption).
    pub trousses_a_renouveler: usize,
    /// Volets soins de PAI suspendus (socle 34, lot S3a : ordonnance échue ou absente, une fois par échéance).
    pub pai_soins_suspendus: usize,
    /// Avis « PAI à renouveler » émis (socle 34, lot S3b : échéance à J-30, une fois par date).
    pub pai_a_renouveler: usize,
    /// Calculs d'indicateurs de pilotage écrits (socle 47, lot PI4 : calcul de nuit et file « à recalculer »).
    pub pilotage_calculs: usize,
    pub pilotage_alertes: usize,
    /// Envois (e-mail, push) de relance de prêts du CDI en retard (socle 45, R-CDI4 : à l'emprunteur lui-même).
    pub cdi_relances: usize,
    /// Socle 44 : rappels de prêts de matériel en retard.
    pub materiel_rappels: usize,
    /// Liens nominatifs de prêts du CDI rendus, déliés après le délai réglé (R-CDI2, CDI-247).
    pub cdi_prets_delies: usize,
    /// Mises de côté du CDI non retirées, expirées (CDI-156).
    pub cdi_reservations_expirees: usize,
    /// Échéances reportées à la prochaine ouverture du CDI (R-CDI8, CDI-168).
    pub cdi_echeances_reportees: usize,
    /// Relances de justificatifs de régie d'avances en retard (socle 48, CG4b ; CGA-187).
    pub regie_relances: usize,
    /// Rappels à l'organisateur et relances d'autorisation aux familles des sorties (socle 42).
    pub voyages_rappels_relances: usize,
    /// Incohérences accord / usage nouvellement détectées (socle 18, lot FO5 ; FRM-214).
    pub incoherences_accords: usize,
    /// Avis de fin de période d'essai d'apprentissage proche (socle 51, PBA-195).
    pub essais_apprentissage_alertes: usize,
    /// Avis d'échéance de dérogation pour travaux réglementés (socle 51, PBA-228).
    pub derogations_alertes: usize,
    /// Rappels de campagne SOLTéA à la direction (socle 51, PBA-256).
    pub rappels_soltea: usize,
    /// Étapes en échec (journalisées ; l'étape suivante et l'établissement suivant sont traités).
    pub erreurs: usize,
}

impl BilanPassagesQuotidiens {
    fn ajouter(&mut self, autre: &Self) {
        self.conseils_rappels += autre.conseils_rappels;
        self.bilans_relances += autre.bilans_relances;
        self.acomptes_alertes += autre.acomptes_alertes;
        self.exports_purges += autre.exports_purges;
        self.journaux_voyage_purges += autre.journaux_voyage_purges;
        self.conservation_voyages_purgees += autre.conservation_voyages_purgees;
        self.fichiers_voyages += autre.fichiers_voyages;
        self.photos_orphelines += autre.photos_orphelines;
        self.exports_orphelins += autre.exports_orphelins;
        self.copies_documents += autre.copies_documents;
        self.fichiers_crous += autre.fichiers_crous;
        self.periodes_arretees += autre.periodes_arretees;
        self.publications_automatiques += autre.publications_automatiques;
        self.fin_de_periode += autre.fin_de_periode;
        self.trousses_a_renouveler += autre.trousses_a_renouveler;
        self.pai_soins_suspendus += autre.pai_soins_suspendus;
        self.pai_a_renouveler += autre.pai_a_renouveler;
        self.pilotage_calculs += autre.pilotage_calculs;
        self.pilotage_alertes += autre.pilotage_alertes;
        self.cdi_relances += autre.cdi_relances;
        self.materiel_rappels += autre.materiel_rappels;
        self.cdi_prets_delies += autre.cdi_prets_delies;
        self.cdi_reservations_expirees += autre.cdi_reservations_expirees;
        self.cdi_echeances_reportees += autre.cdi_echeances_reportees;
        self.regie_relances += autre.regie_relances;
        self.voyages_rappels_relances += autre.voyages_rappels_relances;
        self.incoherences_accords += autre.incoherences_accords;
        self.essais_apprentissage_alertes += autre.essais_apprentissage_alertes;
        self.derogations_alertes += autre.derogations_alertes;
        self.rappels_soltea += autre.rappels_soltea;
        self.erreurs += autre.erreurs;
    }
}

impl PgEnt {
    /// Passages quotidiens de tous les établissements, au jour `jour` (`None` : le jour de chaque établissement).
    /// Idempotent. Une étape en échec est comptée et journalisée sans bloquer les suivantes.
    pub async fn passages_quotidiens(&self, jour: Option<NaiveDate>) -> Result<BilanPassagesQuotidiens, EntDbError> {
        self.passages_quotidiens_a(jour, None).await
    }

    /// Comme [`Self::passages_quotidiens`], avec l'instant `maintenant` **fourni** pour les publications automatiques
    /// des évaluations (`None` : l'horloge réelle si `jour` est `None`, sinon la FIN du jour demandé, heure de
    /// l'établissement : un jour explicite veut dire « tout ce qui est dû d'ici la fin de ce jour »).
    pub async fn passages_quotidiens_a(
        &self,
        jour: Option<NaiveDate>,
        maintenant: Option<DateTime<Utc>>,
    ) -> Result<BilanPassagesQuotidiens, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("passages_quotidiens"))
            .await
            .map_err(EntDbError::from)?;
        let mut b = BilanPassagesQuotidiens { etablissements: etabs.len(), ..Default::default() };
        for etab in etabs {
            b.ajouter(&self.passages_quotidiens_etablissement_a(etab, jour, maintenant).await);
        }
        Ok(b)
    }

    /// Publications automatiques des évaluations pour TOUS les établissements à l'instant fourni (F7). Planificateur
    /// dédié, **toutes les 5 minutes** (`ent-api`) : une publication programmée sort au plus
    /// [`RETARD_MAX_PUBLICATION_PROGRAMMEE_SECONDES`] après l'heure choisie (période de la boucle + temps de passage),
    /// et non plus jusqu'à une heure plus tard comme avec le passage horaire.
    pub async fn eva_v3_publications_automatiques_tous(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<crate::evaluations_v3_eval::BilanPublications, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("publications_evaluations"))
            .await
            .map_err(EntDbError::from)?;
        let mut total = crate::evaluations_v3_eval::BilanPublications::default();
        for etab in etabs {
            let jour = match self.aujourdhui_etablissement(etab).await {
                Ok(j) => j,
                Err(e) => {
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "publications automatiques : jour de l'établissement illisible");
                    continue;
                }
            };
            match self.eva_v3_publications_automatiques_au(etab, maintenant, jour).await {
                Ok(b) => {
                    total.programmees += b.programmees;
                    total.delai_max += b.delai_max;
                    total.rappels += b.rappels;
                }
                Err(e) => tracing::warn!(%etab, erreur = classe_erreur(&e), "publications automatiques des évaluations en échec"),
            }
        }
        Ok(total)
    }

    /// Lot V15 (EVA-247) : mises en ligne programmées des bulletins, pour TOUS les établissements à l'instant fourni.
    /// Même boucle que les publications automatiques des évaluations (toutes les 5 minutes). Idempotent.
    pub async fn eva_v15_publications_programmees_tous(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<ent_types::evaluations_v15::RapportProgrammationsDto, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("publications_bulletins"))
            .await
            .map_err(EntDbError::from)?;
        let mut total = ent_types::evaluations_v15::RapportProgrammationsDto::default();
        for etab in etabs {
            match self.eva_v15_executer_programmations(etab, maintenant).await {
                Ok(b) => {
                    total.executees += b.executees;
                    total.echouees += b.echouees;
                    total.bulletins_publies += b.bulletins_publies;
                }
                Err(e) => tracing::warn!(%etab, erreur = classe_erreur(&e), "mises en ligne programmées des bulletins en échec"),
            }
        }
        Ok(total)
    }

    /// Passages quotidiens d'**un** établissement (les étapes sont indépendantes : une étape en échec est comptée et
    /// journalisée, les suivantes s'exécutent).
    pub async fn passages_quotidiens_etablissement(&self, etab: Uuid, jour: Option<NaiveDate>) -> BilanPassagesQuotidiens {
        self.passages_quotidiens_etablissement_a(etab, jour, None).await
    }

    /// Voir [`Self::passages_quotidiens_a`] pour `maintenant`.
    pub async fn passages_quotidiens_etablissement_a(
        &self,
        etab: Uuid,
        jour: Option<NaiveDate>,
        maintenant: Option<DateTime<Utc>>,
    ) -> BilanPassagesQuotidiens {
        let mut b = BilanPassagesQuotidiens { etablissements: 1, ..Default::default() };
        match self.voyages_acomptes_alertes_traiter_au(etab, jour).await {
            Ok(n) => b.acomptes_alertes += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : alertes d'acomptes en échec");
            }
        }
        match self.voyages_argent_exports_purger_au(etab, jour).await {
            Ok(n) => b.exports_purges += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : purge des exports en échec");
            }
        }
        // Audit 2026-12-19 (G1) : photos d'enfants du journal de voyage, détruites à la fin du séjour + 15 jours (§21.3).
        match self.voyages_journal_purger(etab).await {
            Ok(n) => b.journaux_voyage_purges += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : purge du journal de voyage en échec");
            }
        }
        // Socle 42, V15 : durées de conservation (contacts de chauffeur, courriers non rattachés, pièces des familles).
        match self.voyages_conservation_passage(etab).await {
            Ok(n) => b.conservation_voyages_purgees += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : purge de conservation des voyages en échec");
            }
        }
        // Socle 42, V8b : états civils FIJAIS restants effacés (avis reçu, sortie close, année terminée).
        match self.voyages_fijais_effacer_echus(etab).await {
            Ok(n) => b.conservation_voyages_purgees += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : effacement des états civils FIJAIS en échec");
            }
        }
        // Socle 42 : rappels de l'organisateur et relances J-21, J-10, J-5 (jamais de rattrapage en masse).
        let instant = match (maintenant, jour) {
            (Some(m), _) => Ok(m),
            (None, None) => Ok(Utc::now()),
            (None, Some(j)) => self.fin_du_jour_etablissement(etab, j).await,
        };
        match instant {
            Ok(m) => match self.voyages_rappels_et_relances_planifies(etab, m).await {
                Ok(n) => b.voyages_rappels_relances += n,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : rappels et relances des sorties en échec");
                }
            },
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : fin du jour de l'établissement illisible");
            }
        }
        // Socle 18 (FO5) : contrôle de rattrapage des usages déclarés.
        match self.accords_coherence_passage(etab, jour).await {
            Ok(n) => b.incoherences_accords += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : cohérence des accords en échec");
            }
        }
        // Arrêt automatique des notes à la date d'arrêt (réglage `arret_auto`), au jour de l'établissement.
        match self.eva_v1_arret_auto_au(etab, jour).await {
            Ok(n) => b.periodes_arretees += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : arrêt automatique des notes en échec");
            }
        }
        // Publications automatiques des évaluations (programmées, délai maximal, rappels) : horloge fournie.
        let jour_eval = match jour {
            Some(j) => Ok(j),
            None => self.aujourdhui_etablissement(etab).await,
        };
        // F7 : l'instant est celui qu'on fournit ; à défaut, l'horloge réelle (jour implicite) ou la FIN du jour demandé
        // à l'heure de l'établissement (jour explicite). Avant, un jour explicite figeait « maintenant » à 12 h UTC :
        // une publication programmée à 14 h ne sortait pas ce jour-là.
        let maintenant = match (maintenant, jour) {
            (Some(m), _) => m,
            (None, None) => Utc::now(),
            (None, Some(j)) => match self.fin_du_jour_etablissement(etab, j).await {
                Ok(m) => m,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : fin du jour de l'établissement illisible");
                    Utc::now()
                }
            },
        };
        if let Ok(j) = jour_eval.as_ref().copied() {
            match self.c4_relances_automatiques(etab, j).await {
                Ok(n) => b.bilans_relances += n,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : relances des bilans en échec");
                }
            }
        }
        match self.conseils_rappels_preparation(etab, maintenant).await {
            Ok(n) => b.conseils_rappels += n,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : rappels des conseils en échec");
            }
        }
        // V8 : réouvertures échues, publication et instantané des classes arrêtées, clôture des appréciations la veille
        // du conseil, rappels J-7 / J-2 (après l'arrêt automatique, pour finaliser les classes qu'il vient d'arrêter).
        match self.eva_v8_passage_au(etab, jour, maintenant).await {
            Ok(bilan) => b.fin_de_periode += bilan.total(),
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : fin de période des évaluations en échec");
            }
        }
        match jour_eval {
            Ok(j) => match self.eva_v3_publications_automatiques_au(etab, maintenant, j).await {
                Ok(bilan) => b.publications_automatiques += bilan.programmees + bilan.delai_max + bilan.rappels,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : publications automatiques des évaluations en échec");
                }
            },
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : jour de l'établissement illisible");
            }
        }
        // Socle 34, lot S2c (SAN-215) : trousses d'élève périmées ou à J-30 (rien si le niveau N-1 n'est pas actif).
        let jour_trousses = match jour {
            Some(j) => Ok(j),
            None => self.aujourdhui_etablissement(etab).await,
        };
        match jour_trousses {
            Ok(j) => {
                match self.sante_trousses_peremptions_au(etab, j).await {
                    Ok(n) => b.trousses_a_renouveler += n,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : trousses à renouveler en échec");
                    }
                }
                // Socle 34, lot S3a (SAN-187, CS-22) : ordonnances de PAI échues, volet soins suspendu.
                match self.sante_pai_ordonnances_echues_au(etab, j).await {
                    Ok(n) => b.pai_soins_suspendus += n,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : ordonnances de PAI en échec");
                    }
                }
                // Socle 34, lot S1 (SAN-305) : plus aucun soignant en fonction.
                if let Err(e) = self.sante_cercle_alerter(etab).await {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : alerte de cercle vide en échec");
                }
                // Socle 34, lot S3b (SAN-185) : PAI et ordonnances à renouveler.
                match self.sante_pai_renouvellements_au(etab, j).await {
                    Ok(n) => b.pai_a_renouveler += n,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : renouvellements de PAI en échec");
                    }
                }
                // Socle 47, lot PI4 (§24) : calcul des indicateurs de pilotage (une fois par jour et par période) puis file « à recalculer ».
                match self.pilotage_calcul_nuit_systeme(etab, j).await {
                    Ok(n) => b.pilotage_calculs += n,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : calcul de pilotage en échec");
                    }
                }
                match self.pilotage_traiter_a_recalculer_systeme(etab, 100).await {
                    Ok((faits, echecs)) => {
                        b.pilotage_calculs += faits;
                        b.erreurs += echecs;
                    }
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : file de recalcul de pilotage en échec");
                    }
                }
                // Socle 46, DEM7 : avis des mandats qui finissent dans trente jours.
                if let Err(e) = self.mandats_avis_fin_systeme(etab, j).await {
                    tracing::warn!(etablissement = %etab, erreur = %e, "avis de fin de mandat non envoyés");
                }
                // Socle 46, IVD-259 : le journal des accès aux listes électorales se garde douze mois.
                if let Err(e) = self.election_acces_purger_systeme(etab, j).await {
                    tracing::warn!(etablissement = %etab, erreur = %e, "journal des listes électorales non purgé");
                }
                // Socle 47, lot PI6 : rappel des réponses d'enquête à 15 et 3 jours de l'échéance.
                if let Err(e) = self.pilotage_enquetes_rappels_systeme(etab, j).await {
                    tracing::warn!(etablissement = %etab, erreur = %e, "rappels d'enquêtes non envoyés");
                }
                // Socle 47, lot PI8 : les vigies sont confrontées au mois en cours chaque jour, sans attendre qu'on ouvre l'écran.
                match self.pilotage_vigies_passage_systeme(etab, j).await {
                    Ok(n) => b.pilotage_alertes += n,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : vigies de pilotage en échec");
                    }
                }
                // Socle 45 (CDI) : échéances reportées, mises de côté expirées, historiques déliés (avant les relances).
                match self.cdi_echeances_reporter(etab, j).await {
                    Ok(n) => b.cdi_echeances_reportees += n as usize,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : report des échéances du CDI en échec");
                    }
                }
                match self.cdi_reservations_expirer(etab, maintenant).await {
                    Ok(n) => b.cdi_reservations_expirees += n as usize,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : expiration des réservations du CDI en échec");
                    }
                }
                match self.cdi_prets_delier(etab).await {
                    Ok(n) => b.cdi_prets_delies += n as usize,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : déliement des prêts du CDI en échec");
                    }
                }
                // Socle 44 (RSM-133) : rappel des prêts de matériel en retard.
                match self.materiel_rappels_retard_au(etab, j).await {
                    Ok(n) => b.materiel_rappels += n,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : rappels de prêts de matériel en échec");
                    }
                }
                // Socle 45 (CDI) : relance des prêts en retard, à l'emprunteur lui-même (ENT, e-mail, push).
                match self.cdi_relances_retard_au(etab, j).await {
                    Ok(n) => b.cdi_relances += n,
                    Err(e) => {
                        b.erreurs += 1;
                        tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : relances de prêts du CDI en échec");
                    }
                }
            }
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : jour de l'établissement illisible");
            }
        }
        // Socle 48, CG4b (CGA-187) : relance des régisseurs dont un justificatif manque après le délai (24 h entre deux relances).
        match self.cg_relancer_retards_regie_systeme(etab, Utc::now()).await {
            Ok(r) => b.regie_relances += r.nb_relancees as usize,
            Err(e) => {
                b.erreurs += 1;
                tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : relances de la régie d'avances en échec");
            }
        }
        // Socle 51 : fin d'essai d'apprentissage proche (PBA-195) et dérogations qui arrivent à échéance (PBA-228).
        let jour_etab = match jour {
            Some(j) => Ok(j),
            None => self.aujourdhui_etablissement(etab).await,
        };
        if let Ok(j) = jour_etab {
            match self.apprentissage_essais_alerter(etab, j).await {
                Ok(n) => b.essais_apprentissage_alertes += n,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : avis de fin d'essai en échec");
                }
            }
            match self.taxe_rappel_passage(etab, j).await {
                Ok(n) => b.rappels_soltea += n,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : rappel de campagne SOLTéA en échec");
                }
            }
            match self.derogations_alerter(etab, j).await {
                Ok(n) => b.derogations_alertes += n,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, erreur = classe_erreur(&e), "passage quotidien : échéances de dérogation en échec");
                }
            }
        }
        for (famille, compteur) in [
            (&PHOTOS, &mut b.photos_orphelines),
            (&EXPORTS_ARGENT, &mut b.exports_orphelins),
            (&COPIES_DOCUMENTS, &mut b.copies_documents),
            (&FICHIERS_VOYAGES, &mut b.fichiers_voyages),
            (&FICHIERS_CROUS, &mut b.fichiers_crous),
        ] {
            match self.balayer_objets_orphelins(etab, famille, jour).await {
                Ok(n) => *compteur += n,
                Err(e) => {
                    b.erreurs += 1;
                    tracing::warn!(%etab, famille = famille.nom, erreur = classe_erreur(&e), "passage quotidien : balayage des objets en échec");
                }
            }
        }
        b
    }

    /// Dernière seconde du jour `jour`, heure de l'établissement, en UTC.
    async fn fin_du_jour_etablissement(&self, etab: Uuid, jour: NaiveDate) -> Result<DateTime<Utc>, EntDbError> {
        let mut t = TenantTx::begin(self.pool(), etab).await?;
        let m: DateTime<Utc> = sqlx::query_scalar(
            "SELECT (($1::date + 1)::timestamp AT TIME ZONE COALESCE(
                       (SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $2), 'Europe/Paris'))
                    - interval '1 second'",
        )
        .bind(jour)
        .bind(etab)
        .fetch_one(&mut *t)
        .await?;
        Ok(m)
    }

    /// Détruit les fichiers CROUS que plus rien ne désigne (juste après un effacement de listes ; sinon au passage quotidien).
    pub(crate) async fn balayer_fichiers_crous(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        self.balayer_objets_orphelins(etab, &FICHIERS_CROUS, Some(jour)).await
    }

    /// Balaie les objets orphelins d'une famille pour un établissement (voir la documentation du module).
    /// Retourne le nombre d'objets supprimés.
    async fn balayer_objets_orphelins(
        &self,
        etab: Uuid,
        famille: &Famille,
        jour: Option<NaiveDate>,
    ) -> Result<usize, EntDbError> {
        let candidats: Vec<(Uuid, String)> = {
            let mut t = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query_as(famille.sql)
                .bind(etab)
                .bind(jour)
                .bind(GRACE_OBJETS_JOURS)
                .bind(LOT_BALAYAGE)
                .fetch_all(&mut *t)
                .await?
        };
        let mut balayes = 0usize;
        let mut echecs = 0usize;
        for (_, cle) in &candidats {
            // L'objet physique d'abord ; le registre n'est marqué qu'une fois la suppression faite.
            if let Err(e) = self.objet_supprimer(cle).await {
                echecs += 1;
                tracing::warn!(%etab, famille = famille.nom, erreur = classe_erreur(&e), "objet orphelin non supprimé : repris au prochain passage");
                continue;
            }
            let mut t = TenantTx::begin(self.pool(), etab).await?;
            marquer_objet_supprime(&mut *t, etab, cle).await?;
            t.commit().await?;
            balayes += 1;
        }
        if balayes > 0 || echecs > 0 {
            // Nombres seulement : la clé d'une photo porte l'identifiant de l'élève.
            tracing::info!(
                %etab,
                famille = famille.nom,
                balayes,
                echecs,
                borne = LOT_BALAYAGE,
                reste_possible = candidats.len() as i64 >= LOT_BALAYAGE,
                "balayage des objets orphelins"
            );
        }
        Ok(balayes)
    }
}

/// V3c : ce qu'un passage quotidien journalise d'une erreur. **Jamais le message** : un message d'erreur de base
/// (clé dupliquée, ligne en cause, « DETAIL ») ou un refus métier peut citer un nom, un identifiant d'élève ou une
/// valeur. On ne garde qu'une famille et, pour la base, le code SQLSTATE (5 caractères, sans donnée).
pub(crate) fn classe_erreur(e: &EntDbError) -> String {
    match e {
        EntDbError::Sqlx(sqlx::Error::Database(d)) => {
            format!("base:{}", d.code().as_deref().unwrap_or("?"))
        }
        EntDbError::Sqlx(_) => "base".to_string(),
        EntDbError::Forbidden => "interdit".to_string(),
        EntDbError::SaisieInvalide(_) => "saisie_invalide".to_string(),
        EntDbError::ConflitDossier(_) => "conflit".to_string(),
        _ => "autre".to_string(),
    }
}

#[cfg(test)]
mod tests_journaux {
    use super::*;

    /// V3c : un passage quotidien ne journalise jamais le message d'une erreur (donnée d'élève possible), seulement une
    /// famille et, pour la base, le code SQLSTATE.
    #[test]
    fn la_classe_d_erreur_ne_contient_aucune_donnee_personnelle() {
        let e = EntDbError::SaisieInvalide("Dupont Marie, élève de 4A, absente le 12");
        let c = classe_erreur(&e);
        assert_eq!(c, "saisie_invalide");
        assert!(!c.contains("Dupont"));
        assert_eq!(classe_erreur(&EntDbError::Forbidden), "interdit");
        assert_eq!(classe_erreur(&EntDbError::ConflitDossier("Dupont")), "conflit");
        assert_eq!(classe_erreur(&EntDbError::Sqlx(sqlx::Error::RowNotFound)), "base");
    }
}
