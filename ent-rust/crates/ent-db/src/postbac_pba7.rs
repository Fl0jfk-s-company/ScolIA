//! Socle 51, lot PBA7 : **contrat d'apprentissage en copie de lecture** (modèle M1, R-PBA6), ses faits datés en ajout seul, la
//! période d'essai comptée en jours de formation pratique en entreprise (R-PBA8), la rupture (R-PBA9), les maîtres d'apprentissage
//! sans compte et leurs **liens nominatifs** révocables et journalisés (R-PBA16, R-PBA18). Conception :
//! `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §12, §14.1, §20.6.
//!
//! * Le contrat enregistré est une copie : l'identité (élève, source, début) ne se réécrit jamais ; chaque passage d'état est un
//!   fait daté. Les pièces officielles (CERFA signé, écrit de rupture) sont **importées** : le fait garde la référence du document
//!   (`objet_id`), jamais son contenu.
//! * Aucune route ni écran ici ; les événements `apprentissage.*` ne sont pas encore émis (comme les lots RH).
//! * Le rattachement à l'unité (PBA2), l'alerte envoyée au coordinateur et la tâche d'accompagnement de l'apprenti en rupture
//!   viendront avec leurs socles.

use crate::cahier_c3::{decouper_jeton, empreinte};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Duration, Months, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Durée de la période d'essai, en jours de formation pratique en entreprise (L6222-18).
pub const ESSAI_JOURS: i64 = 45;
/// Seuil d'alerte du coordinateur avant la fin de l'essai.
pub const ESSAI_ALERTE_JOURS: i64 = 10;
/// Motifs légaux de rupture après l'essai (§12.4 ; les motifs marqués [NV] y figurent sous réserve de validation) ;
/// `liquidation_judiciaire` : liquidation sans maintien de l'activité (C. trav. L6222-18).
pub const MOTIFS_RUPTURE: [&str; 8] = [
    "accord",
    "force_majeure",
    "faute_grave",
    "inaptitude",
    "deces",
    "exclusion_cfa",
    "demission_mediateur",
    "liquidation_judiciaire",
];

const ETATS_INITIAUX: [&str; 5] = ["projet", "signe", "transmis_opco", "depose", "en_cours"];
pub(crate) const ETATS_OUVERTS: [&str; 6] = [
    "projet",
    "signe",
    "transmis_opco",
    "depose",
    "refuse_depot",
    "en_cours",
];

#[derive(Debug, Clone)]
pub struct NouveauContrat {
    pub eleve_id: Uuid,
    /// `cfa_externe` (copie du contrat du CFA) ou `scolia`.
    pub source: String,
    pub reference_source: Option<String>,
    pub employeur_entreprise_id: Uuid,
    pub siret_execution: String,
    pub diplome_code: String,
    pub rncp_code: Option<String>,
    pub opco_code: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub debut_formation: Option<NaiveDate>,
    pub numero_depot: Option<String>,
    /// État à l'enregistrement (un contrat copié du CFA arrive souvent déjà déposé).
    pub etat_initial: String,
    /// Durée dérogatoire légale (jusqu'à 4 ans). La raison n'est ni demandée ni enregistrée.
    pub duree_derogatoire: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Contrat {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub source: String,
    pub reference_source: Option<String>,
    pub employeur_entreprise_id: Uuid,
    pub siret_execution: String,
    pub diplome_code: String,
    pub rncp_code: Option<String>,
    pub opco_code: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub debut_formation: Option<NaiveDate>,
    pub numero_depot: Option<String>,
    pub etat: String,
    pub duree_derogatoire: bool,
}

const COLS: &str = "id, eleve_id, source, reference_source, employeur_entreprise_id, siret_execution, diplome_code, rncp_code, \
                    opco_code, debut, fin, debut_formation, numero_depot, etat, duree_derogatoire";

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct FaitContrat {
    pub nature: String,
    pub date_effet: NaiveDate,
    pub motif_code: Option<String>,
    pub objet_id: Option<Uuid>,
    pub detail: Option<String>,
    pub etat_apres: String,
}

/// Étape du cycle de vie (§12.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Etape {
    /// CERFA signé importé (`objet_id` du document obligatoire, R-PBA7).
    Signature,
    Transmission,
    Depot {
        numero: String,
    },
    Refus,
    Debut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Essai {
    pub jours_comptes: i64,
    pub jours_restants: i64,
    /// Date du dernier jour d'essai d'après le calendrier publié (`None` : pas assez de jours en entreprise publiés).
    pub fin_estimee: Option<NaiveDate>,
    pub terminee: bool,
    /// Il reste au plus [`ESSAI_ALERTE_JOURS`] jours d'essai (à signaler au coordinateur).
    pub alerte: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Maitre {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub nom: String,
    pub prenom: String,
    pub email: Option<String>,
}

/// Désignation d'un maître d'apprentissage sans identifiant à coller : un contact de l'organisme employeur, ou un nom saisi.
/// La fiche personne est retrouvée (même nom, même prénom, même courriel) ou créée par le serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoixMaitre {
    Contact(Uuid),
    Saisi {
        nom: String,
        prenom: String,
        email: Option<String>,
    },
}

/// Contact actif de l'organisme employeur, proposé comme maître d'apprentissage.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ContactEmployeur {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub fonction: Option<String>,
    pub email: Option<String>,
}

/// Organisme du carnet, pour le choisir à la validation d'une ligne d'import.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct EmployeurApprentissage {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siret: Option<String>,
}

/// Ce que voit l'employeur par son lien : son apprenti, son contrat et le calendrier à venir. Jamais les notes, absences
/// détaillées ni autres données (R-PBA16, R-PBA18).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VueEmployeur {
    pub contrat_id: Uuid,
    pub apprenti_prenom: String,
    pub apprenti_nom: String,
    pub diplome_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub etat: String,
    pub calendrier: Vec<(NaiveDate, String)>,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Durée légale : 6 mois à 36 mois ; 48 avec la durée dérogatoire légale (service-public.gouv.fr F2918).
fn controler_duree(debut: NaiveDate, fin: NaiveDate, derogatoire: bool) -> Result<(), EntDbError> {
    let min = debut
        .checked_add_months(Months::new(6))
        .map(|d| d - Duration::days(1));
    let max = debut.checked_add_months(Months::new(if derogatoire { 48 } else { 36 }));
    match (min, max) {
        (Some(min), Some(max)) if fin >= min && fin <= max => Ok(()),
        _ => Err(refus(if derogatoire {
            "un contrat d'apprentissage en durée dérogatoire dure de 6 mois à 4 ans"
        } else {
            "un contrat d'apprentissage dure de 6 mois à 3 ans (4 ans avec la durée dérogatoire légale)"
        })),
    }
}

pub(crate) async fn lieux_sur(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Vec<(NaiveDate, String)>, EntDbError> {
    if au < du || (au - du).num_days() > 1200 {
        return Err(refus("période de calendrier trop longue"));
    }
    sqlx::query_as(
        "SELECT j::date AS jour, COALESCE(ex.lieu, cal.lieu) AS lieu \
           FROM generate_series($3::date, $4::date, interval '1 day') AS j \
           LEFT JOIN ent_alternance_exception ex ON ex.etablissement_id = $1 AND ex.eleve_id = $2 AND ex.jour = j::date \
           LEFT JOIN LATERAL (SELECT jr.lieu FROM ent_groupes_eleve_jour($1, j::date, $2) g \
                JOIN ent_alternance_calendrier c ON c.etablissement_id = $1 AND c.groupe_id = g.groupe_id AND c.publie_le IS NOT NULL \
                JOIN ent_alternance_jour jr ON jr.etablissement_id = c.etablissement_id AND jr.calendrier_id = c.id AND jr.jour = j::date \
               ORDER BY c.version DESC LIMIT 1) cal ON true \
          WHERE COALESCE(ex.lieu, cal.lieu) IS NOT NULL ORDER BY 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn ecrire_fait(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    contrat: Uuid,
    nature: &str,
    date_effet: NaiveDate,
    motif: Option<&str>,
    objet: Option<Uuid>,
    acteur: Uuid,
    detail: Option<&str>,
    etat_apres: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_apprentissage_contrat_fait \
            (id, etablissement_id, contrat_id, nature, date_effet, motif_code, objet_id, acteur_user_id, detail, etat_apres) \
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(contrat)
    .bind(nature)
    .bind(date_effet)
    .bind(motif)
    .bind(objet)
    .bind(acteur)
    .bind(detail)
    .bind(etat_apres)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn contrat_verrou(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    contrat: Uuid,
) -> Result<Contrat, EntDbError> {
    sqlx::query_as(&format!("SELECT {COLS} FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

fn court(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

impl PgEnt {
    async fn contrats_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageContrats)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-190 : enregistre un contrat (copie du CFA ou contrat ScolIA). Durée de 6 mois à 3 ans ; SIRET d'exécution à clé valide et
    /// de la même entreprise (même SIREN) ; pas de chevauchement avec un autre contrat ouvert du même élève.
    pub async fn contrat_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouveauContrat,
    ) -> Result<Uuid, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        if !["cfa_externe", "scolia"].contains(&n.source.as_str()) {
            return Err(refus("source inconnue (cfa_externe ou scolia)"));
        }
        if !ETATS_INITIAUX.contains(&n.etat_initial.as_str()) {
            return Err(refus("état initial inconnu"));
        }
        if !domain_eleve::siret_cle_valide(&n.siret_execution) {
            return Err(refus(
                "SIRET d'exécution invalide (14 chiffres, clé de contrôle)",
            ));
        }
        let diplome = court(
            &n.diplome_code,
            40,
            "diplôme visé requis (40 caractères au plus)",
        )?;
        controler_duree(n.debut, n.fin, n.duree_derogatoire)?;
        if let Some(f) = n.debut_formation {
            if f < n.debut - Duration::days(90) || f > n.fin {
                return Err(refus("début de formation incohérent avec le contrat"));
            }
        }
        let numero = match (&n.numero_depot, n.etat_initial.as_str()) {
            (Some(x), "depose" | "en_cours") => Some(court(x, 60, "numéro de dépôt invalide")?),
            (None, "depose" | "en_cours") => {
                return Err(refus("un contrat déposé porte son numéro de dépôt"))
            }
            (Some(_), _) => {
                return Err(refus(
                    "le numéro de dépôt n'existe qu'une fois le contrat déposé",
                ))
            }
            (None, _) => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ent: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT siret FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(n.employeur_entreprise_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (siret_ent,) = ent.ok_or_else(introuvable)?;
        if let Some(s) = siret_ent {
            if s.get(..9) != n.siret_execution.get(..9) {
                return Err(refus(
                    "le SIRET d'exécution n'est pas celui d'un établissement de cet employeur",
                ));
            }
        }
        let (chevauche,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND eleve_id = $2 \
               AND etat = ANY($5) AND daterange(debut, fin, '[]') && daterange($3, $4, '[]'))",
        )
        .bind(etab)
        .bind(n.eleve_id)
        .bind(n.debut)
        .bind(n.fin)
        .bind(ETATS_OUVERTS.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(conflit(
                "l'élève a déjà un contrat ouvert sur cette période",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_contrat (id, etablissement_id, eleve_id, source, reference_source, employeur_entreprise_id, \
                siret_execution, diplome_code, rncp_code, opco_code, debut, fin, debut_formation, numero_depot, etat, cree_par_user_id, duree_derogatoire) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.eleve_id)
        .bind(&n.source)
        .bind(n.reference_source.as_deref())
        .bind(n.employeur_entreprise_id)
        .bind(&n.siret_execution)
        .bind(&diplome)
        .bind(n.rncp_code.as_deref())
        .bind(n.opco_code.as_deref())
        .bind(n.debut)
        .bind(n.fin)
        .bind(n.debut_formation)
        .bind(numero.as_deref())
        .bind(&n.etat_initial)
        .bind(acteur)
        .bind(n.duree_derogatoire)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce numéro de dépôt est déjà attribué"),
            _ => db(e),
        })?;
        ecrire_fait(
            &mut tx,
            etab,
            id,
            "enregistrement",
            n.debut,
            None,
            None,
            acteur,
            n.reference_source.as_deref(),
            &n.etat_initial,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-191 et PBA-193 : fait passer le contrat à l'étape suivante, avec sa date d'effet et sa pièce.
    pub async fn contrat_avancer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        etape: &Etape,
        date_effet: NaiveDate,
        piece: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let (nature, depuis, vers): (&str, &[&str], &str) = match etape {
            Etape::Signature => ("signature", &["projet"], "signe"),
            Etape::Transmission => ("transmission", &["signe", "refuse_depot"], "transmis_opco"),
            Etape::Depot { .. } => ("depot", &["transmis_opco"], "depose"),
            Etape::Refus => ("refus", &["transmis_opco"], "refuse_depot"),
            Etape::Debut => ("debut", &["depose"], "en_cours"),
        };
        if matches!(etape, Etape::Signature) && piece.is_none() {
            return Err(refus("le CERFA signé doit être importé (R-PBA7)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_verrou(&mut tx, etab, contrat).await?;
        if !depuis.contains(&c.etat.as_str()) {
            return Err(conflit(
                "cette étape n'est pas possible dans l'état actuel du contrat",
            ));
        }
        if date_effet < c.debut - Duration::days(365) || date_effet > c.fin {
            return Err(refus("date d'effet hors de la vie du contrat"));
        }
        let numero = match etape {
            Etape::Depot { numero } => Some(court(numero, 60, "numéro de dépôt requis")?),
            _ => None,
        };
        sqlx::query("UPDATE ent_apprentissage_contrat SET etat = $3, numero_depot = COALESCE($4, numero_depot) WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(contrat)
            .bind(vers)
            .bind(numero.as_deref())
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce numéro de dépôt est déjà attribué"),
                _ => db(e),
            })?;
        ecrire_fait(
            &mut tx,
            etab,
            contrat,
            nature,
            date_effet,
            None,
            piece,
            acteur,
            numero.as_deref(),
            vers,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-194 : avenant (nouvelle date de fin ; un changement de maître se déclare par [`PgEnt::maitre_declarer`]).
    /// `duree_derogatoire` pose la case « durée dérogatoire légale » (jamais retirée par un avenant).
    pub async fn contrat_avenant(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        date_effet: NaiveDate,
        nouvelle_fin: Option<NaiveDate>,
        detail: &str,
        piece: Option<Uuid>,
        duree_derogatoire: bool,
    ) -> Result<(), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let detail = court(
            detail,
            500,
            "l'objet de l'avenant est requis (500 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_verrou(&mut tx, etab, contrat).await?;
        if !["depose", "en_cours"].contains(&c.etat.as_str()) {
            return Err(conflit(
                "un avenant ne s'enregistre que sur un contrat déposé ou en cours",
            ));
        }
        let derogatoire = c.duree_derogatoire || duree_derogatoire;
        if derogatoire != c.duree_derogatoire {
            sqlx::query("UPDATE ent_apprentissage_contrat SET duree_derogatoire = true WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(contrat)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if let Some(f) = nouvelle_fin {
            controler_duree(c.debut, f, derogatoire)?;
            sqlx::query("UPDATE ent_apprentissage_contrat SET fin = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(contrat)
                .bind(f)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        ecrire_fait(
            &mut tx,
            etab,
            contrat,
            "avenant",
            date_effet,
            None,
            piece,
            acteur,
            Some(&detail),
            &c.etat,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-196 : rupture à la date d'effet, écrit importé obligatoire (R-PBA7). Pendant l'essai (45 jours de formation pratique en
    /// entreprise) : `rompu_essai`, sans motif ; ensuite : motif légal obligatoire. Les liens employeur du contrat sont révoqués (R-PBA9).
    pub async fn contrat_rompre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        date_effet: NaiveDate,
        motif: Option<&str>,
        piece: Uuid,
    ) -> Result<String, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_verrou(&mut tx, etab, contrat).await?;
        if !["depose", "en_cours"].contains(&c.etat.as_str()) {
            return Err(conflit(
                "seul un contrat déposé ou en cours peut être rompu",
            ));
        }
        if date_effet < c.debut || date_effet > c.fin {
            return Err(refus("la date de rupture est hors de la vie du contrat"));
        }
        let essai = essai_a(&mut tx, etab, &c, date_effet).await?;
        let (etat, motif_ecrit) = if !essai.terminee {
            (
                "rompu_essai",
                motif
                    .filter(|m| MOTIFS_RUPTURE.contains(m))
                    .unwrap_or("essai"),
            )
        } else {
            match motif {
                Some(m) if MOTIFS_RUPTURE.contains(&m) => ("rompu", m),
                _ => return Err(refus("un motif légal est requis après la période d'essai")),
            }
        };
        sqlx::query("UPDATE ent_apprentissage_contrat SET etat = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(contrat)
            .bind(etat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_apprentissage_lien SET revoque_le = now() WHERE etablissement_id = $1 AND contrat_id = $2 AND revoque_le IS NULL")
            .bind(etab)
            .bind(contrat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        ecrire_fait(
            &mut tx,
            etab,
            contrat,
            "rupture",
            date_effet,
            Some(motif_ecrit),
            Some(piece),
            acteur,
            None,
            etat,
        )
        .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        crate::postbac_pba7_suite::ouvrir_accompagnement(
            self, &mut tx, etab, contrat, c.eleve_id, jour, acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(etat.to_string())
    }

    /// Fin normale du contrat (le contrat est clos, ses liens sont révoqués).
    pub async fn contrat_terminer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        date_effet: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_verrou(&mut tx, etab, contrat).await?;
        if c.etat != "en_cours" {
            return Err(conflit("seul un contrat en cours peut se terminer"));
        }
        if date_effet < c.debut {
            return Err(refus("date de fin antérieure au début du contrat"));
        }
        sqlx::query("UPDATE ent_apprentissage_contrat SET etat = 'termine' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(contrat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_apprentissage_lien SET revoque_le = now() WHERE etablissement_id = $1 AND contrat_id = $2 AND revoque_le IS NULL")
            .bind(etab)
            .bind(contrat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        ecrire_fait(
            &mut tx, etab, contrat, "fin", date_effet, None, None, acteur, None, "termine",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn contrat_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<(Contrat, Vec<FaitContrat>), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c: Contrat = sqlx::query_as(&format!(
            "SELECT {COLS} FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let faits = sqlx::query_as(
            "SELECT nature, date_effet, motif_code, objet_id, detail, etat_apres FROM ent_apprentissage_contrat_fait \
              WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY a, id",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok((c, faits))
    }

    /// PBA-195 : période d'essai à la date `a` (R-PBA8) : les jours où le calendrier (exception comprise) attend l'apprenti en
    /// entreprise, depuis le début du contrat.
    pub async fn contrat_essai(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        a: NaiveDate,
    ) -> Result<Essai, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c: Contrat = sqlx::query_as(&format!(
            "SELECT {COLS} FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        essai_a(&mut tx, etab, &c, a).await
    }

    /// PBA-201 : déclare un maître d'apprentissage (personne sans compte du carnet de l'établissement) à partir d'une date.
    pub async fn maitre_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        personne: Uuid,
        du: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_verrou(&mut tx, etab, contrat).await?;
        if !ETATS_OUVERTS.contains(&c.etat.as_str()) {
            return Err(conflit("le contrat est clos"));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_apprentissage_maitre (id, etablissement_id, contrat_id, personne_id, du, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(contrat)
            .bind(personne)
            .bind(du)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce maître est déjà déclaré à cette date"),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Déclare le maître à partir d'un contact de l'employeur ou d'un nom saisi (voir [`ChoixMaitre`]).
    pub async fn maitre_declarer_choix(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        choix: &ChoixMaitre,
        du: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_verrou(&mut tx, etab, contrat).await?;
        if !ETATS_OUVERTS.contains(&c.etat.as_str()) {
            return Err(conflit("le contrat est clos"));
        }
        let (nom, prenom, email) = match choix {
            ChoixMaitre::Contact(id) => sqlx::query_as::<_, (String, String, Option<String>)>(
                "SELECT nom, COALESCE(prenom, ''), email FROM ent_entreprise_contact
                  WHERE etablissement_id = $1 AND id = $2 AND entreprise_id = $3 AND actif",
            )
            .bind(etab)
            .bind(id)
            .bind(c.employeur_entreprise_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?,
            ChoixMaitre::Saisi { nom, prenom, email } => {
                (nom.clone(), prenom.clone(), email.clone())
            }
        };
        let nom = nom.trim().to_string();
        let prenom = prenom.trim().to_string();
        let email = email
            .map(|e| e.trim().to_lowercase())
            .filter(|e| !e.is_empty());
        if nom.is_empty() || nom.chars().count() > 100 || prenom.chars().count() > 100 {
            return Err(refus(
                "le nom du maître d'apprentissage est obligatoire (100 caractères au plus)",
            ));
        }
        if email
            .as_deref()
            .is_some_and(|e| !e.contains('@') || e.chars().count() > 200)
        {
            return Err(refus("adresse e-mail du maître d'apprentissage invalide"));
        }
        // Une fiche existante n'est reprise que si le courriel ET le nom concordent ; jamais une fiche d'élève.
        let connue: Option<Uuid> = match &email {
            Some(e) => sqlx::query_scalar(
                "SELECT id FROM ent_personne
                  WHERE etablissement_id = $1 AND fusionnee_dans IS NULL AND eleve_id IS NULL
                    AND lower(email) = $2 AND lower(nom) = lower($3) AND lower(COALESCE(prenom, '')) = lower($4)
                  ORDER BY created_at, id LIMIT 1",
            )
            .bind(etab)
            .bind(e)
            .bind(&nom)
            .bind(&prenom)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?,
            None => None,
        };
        let personne = match connue {
            Some(p) => p,
            None => {
                let id = Uuid::new_v4();
                crate::dossier_personnes::attribuer_acteur_tx(
                    &mut tx,
                    acteur,
                    "personnel",
                    "changement_declare",
                )
                .await?;
                sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email, source) VALUES ($1,$2,$3,$4,$5,'saisie')")
                    .bind(id)
                    .bind(etab)
                    .bind(&nom)
                    .bind(&prenom)
                    .bind(&email)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                id
            }
        };
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_apprentissage_maitre (id, etablissement_id, contrat_id, personne_id, du, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(contrat)
            .bind(personne)
            .bind(du)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce maître est déjà déclaré à cette date"),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les contacts actifs de l'employeur du contrat.
    pub async fn contacts_employeur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<ContactEmployeur>, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let employeur: Uuid = sqlx::query_scalar("SELECT employeur_entreprise_id FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(contrat)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        sqlx::query_as(
            "SELECT id, nom, COALESCE(prenom, '') AS prenom, fonction, email FROM ent_entreprise_contact
              WHERE etablissement_id = $1 AND entreprise_id = $2 AND actif ORDER BY nom, prenom, id",
        )
        .bind(etab)
        .bind(employeur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// Les organismes du carnet proposés à la validation d'une ligne d'import.
    pub async fn employeurs_apprentissage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<EmployeurApprentissage>, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT id, raison_sociale, siret FROM ent_entreprise WHERE etablissement_id = $1 AND etat = 'actif' ORDER BY lower(raison_sociale), id LIMIT 2000")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// Termine la mission d'un maître (changement de maître par avenant) et révoque ses liens ouverts.
    pub async fn maitre_terminer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maitre: Uuid,
        au: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(
            &mut tx,
            etab,
            acteur,
            role,
            "ent_apprentissage_maitre",
            maitre,
        )
        .await?;
        let m: Option<(Uuid, Uuid, NaiveDate)> =
            sqlx::query_as("SELECT contrat_id, personne_id, du FROM ent_apprentissage_maitre WHERE etablissement_id = $1 AND id = $2 AND au IS NULL FOR UPDATE")
                .bind(etab)
                .bind(maitre)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (contrat, personne, du) = m.ok_or_else(introuvable)?;
        if au < du {
            return Err(refus("fin de mission antérieure à son début"));
        }
        sqlx::query(
            "UPDATE ent_apprentissage_maitre SET au = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(maitre)
        .bind(au)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_apprentissage_lien SET revoque_le = now() WHERE etablissement_id = $1 AND contrat_id = $2 AND personne_id = $3 AND revoque_le IS NULL")
            .bind(etab)
            .bind(contrat)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn maitres_du_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<Maitre>, EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        sqlx::query_as(
            "SELECT m.id, m.personne_id, m.du, m.au, p.nom, COALESCE(p.prenom, '') AS prenom, p.email
               FROM ent_apprentissage_maitre m
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
              WHERE m.etablissement_id = $1 AND m.contrat_id = $2 ORDER BY m.du, m.id",
        )
            .bind(etab)
            .bind(contrat)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// PBA-201 : ouvre un lien nominatif pour un maître d'apprentissage **en fonction** sur un contrat non clos. Le jeton
    /// (`{établissement}-{secret}`) n'est rendu qu'une fois ; seule son empreinte SHA-256 est conservée (R-PBA16).
    pub async fn lien_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        personne: Uuid,
        valide_jours: i64,
    ) -> Result<(Uuid, String), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        if !(1..=180).contains(&valide_jours) {
            return Err(refus("un lien est valable de 1 à 180 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        let c = contrat_verrou(&mut tx, etab, contrat).await?;
        if !ETATS_OUVERTS.contains(&c.etat.as_str()) {
            return Err(conflit(
                "le contrat est clos : aucun lien ne peut être ouvert",
            ));
        }
        let (en_fonction,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_apprentissage_maitre WHERE etablissement_id = $1 AND contrat_id = $2 AND personne_id = $3 \
               AND du <= ent_aujourdhui_etab($1, now()) AND (au IS NULL OR au >= ent_aujourdhui_etab($1, now())))",
        )
        .bind(etab)
        .bind(contrat)
        .bind(personne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !en_fonction {
            return Err(refus(
                "cette personne n'est pas maître d'apprentissage en fonction sur ce contrat",
            ));
        }
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_lien (id, etablissement_id, contrat_id, personne_id, empreinte_jeton, expire_le, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5, now() + make_interval(days => $6::int), $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(personne)
        .bind(empreinte(&secret))
        .bind(valide_jours as i32)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok((id, format!("{}-{}", etab.simple(), secret)))
    }

    /// PBA-202 : révoque un lien (effet immédiat).
    pub async fn lien_revoquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lien: Uuid,
    ) -> Result<(), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(&mut tx, etab, acteur, role, "ent_apprentissage_lien", lien)
            .await?;
        let r = sqlx::query("UPDATE ent_apprentissage_lien SET revoque_le = now() WHERE etablissement_id = $1 AND id = $2 AND revoque_le IS NULL")
            .bind(etab)
            .bind(lien)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Consultation par l'employeur (route publique, sans session). Tout échec (jeton mal formé, inconnu, révoqué, expiré, maître
    /// sorti, contrat clos) est le même « introuvable ». Chaque consultation réussie est journalisée.
    pub async fn lien_consulter(&self, jeton: &str) -> Result<VueEmployeur, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT l.id, l.contrat_id, l.personne_id FROM ent_apprentissage_lien l \
              WHERE l.etablissement_id = $1 AND l.empreinte_jeton = $2 AND l.revoque_le IS NULL AND l.expire_le > now()",
        )
        .bind(etab)
        .bind(empreinte(secret))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (lien, contrat, personne) = ligne.ok_or_else(introuvable)?;
        let (aujourdhui,): (NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let (en_fonction,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_apprentissage_maitre WHERE etablissement_id = $1 AND contrat_id = $2 AND personne_id = $3 \
               AND du <= $4 AND (au IS NULL OR au >= $4))",
        )
        .bind(etab)
        .bind(contrat)
        .bind(personne)
        .bind(aujourdhui)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let c: Contrat = sqlx::query_as(&format!(
            "SELECT {COLS} FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !en_fonction || !ETATS_OUVERTS.contains(&c.etat.as_str()) {
            return Err(introuvable());
        }
        let (prenom, nom): (String, String) = sqlx::query_as(
            "SELECT prenom, nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let calendrier = lieux_sur(
            &mut tx,
            etab,
            c.eleve_id,
            aujourdhui,
            aujourdhui + Duration::days(60),
        )
        .await?;
        for objet in ["contrat", "calendrier"] {
            sqlx::query("INSERT INTO ent_apprentissage_lien_acces (id, etablissement_id, lien_id, objet_consulte) VALUES ($1,$2,$3,$4)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(lien)
                .bind(objet)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(VueEmployeur {
            contrat_id: c.id,
            apprenti_prenom: prenom,
            apprenti_nom: nom,
            diplome_code: c.diplome_code,
            debut: c.debut,
            fin: c.fin,
            etat: c.etat,
            calendrier,
        })
    }

    /// Journal des consultations d'un lien (nombre et dernier accès), pour le coordinateur.
    pub async fn lien_acces_resume(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lien: Uuid,
    ) -> Result<(i64, Option<chrono::DateTime<chrono::Utc>>), EntDbError> {
        self.contrats_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(&mut tx, etab, acteur, role, "ent_apprentissage_lien", lien)
            .await?;
        sqlx::query_as("SELECT count(*), max(a) FROM ent_apprentissage_lien_acces WHERE etablissement_id = $1 AND lien_id = $2")
            .bind(etab)
            .bind(lien)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)
    }
}

impl PgEnt {
    /// PBA-195 : avise une fois les coordinateurs des périodes d'essai qui se terminent bientôt. Passage quotidien.
    pub(crate) async fn apprentissage_essais_alerter(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let contrats: Vec<Contrat> = sqlx::query_as(&format!(
            "SELECT {COLS} FROM ent_apprentissage_contrat \
              WHERE etablissement_id = $1 AND etat IN ('depose', 'en_cours') AND debut <= $2 AND debut >= $3 ORDER BY debut, id"
        ))
        .bind(etab)
        .bind(jour)
        .bind(jour - Duration::days(365))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut alertes = 0usize;
        let mut comptes: Option<Vec<Uuid>> = None;
        for c in contrats {
            let e = essai_a(&mut tx, etab, &c, jour).await?;
            let Some(fin) = e.fin_estimee.filter(|_| e.alerte) else {
                continue;
            };
            if comptes.is_none() {
                comptes = Some(
                    crate::acces_controle::comptes_avec_action(
                        self,
                        &mut tx,
                        etab,
                        jour,
                        Action::ApprentissageContrats,
                    )
                    .await?,
                );
            }
            let corps = format!(
                "La période d'essai d'un apprenti se termine vers le {}.",
                fin.format("%d/%m/%Y")
            );
            let avis = crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "apprentissage.essai_fin_proche",
                titre: "Fin de période d'essai proche",
                corps: &corps,
                eleve_id: Some(c.eleve_id),
                objet_id: c.id,
                cle: format!("cfa-essai:{}", c.id),
            };
            crate::notif_modules::notifier_comptes(
                &mut tx,
                &avis,
                comptes.as_deref().unwrap_or_default(),
            )
            .await?;
            alertes += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(alertes)
    }
}

async fn essai_a(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    c: &Contrat,
    a: NaiveDate,
) -> Result<Essai, EntDbError> {
    let fin = c.fin.min(c.debut + Duration::days(1199));
    let lieux = lieux_sur(conn, etab, c.eleve_id, c.debut, fin).await?;
    let jours: Vec<NaiveDate> = lieux
        .into_iter()
        .filter(|(_, l)| l == "entreprise")
        .map(|(j, _)| j)
        .collect();
    let comptes = jours
        .iter()
        .take(ESSAI_JOURS as usize)
        .filter(|j| **j <= a)
        .count() as i64;
    let restants = ESSAI_JOURS - comptes;
    let fin_estimee = jours.get(ESSAI_JOURS as usize - 1).copied();
    // Le 45e jour fait encore partie de l'essai : il se termine le lendemain.
    let terminee = fin_estimee.is_some_and(|f| a > f);
    Ok(Essai {
        jours_comptes: comptes,
        jours_restants: restants,
        fin_estimee,
        terminee,
        alerte: !terminee && restants <= ESSAI_ALERTE_JOURS,
    })
}
