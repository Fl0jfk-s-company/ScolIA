//! Socle 39 (stages), lot ST2 : contrôles réglementaires complets (`domain-eleve::stage_reglementaire`).
//! Relevé des faits du dossier (lu par `stages_st1b::charger`), dérogations, avis d'aptitude (oui / non / à
//! revoir, jamais de donnée médicale), habilitations, nuit d'un majeur, dérogations non légales, parapheur.
//!
//! Droits : déclaration de l'établissement `stages.parametrer` ou `stages.periodes.gerer` ; compléments et
//! habilitations `stages.preparer` ; avis d'aptitude `sante.saisir` (infirmerie) seulement ; nuit et dérogation
//! d'exigence `stages.parametrer` (direction).

use chrono::{Datelike, NaiveDate};
use domain_eleve::stage_dossier::{age_au, etat, Horaires, DEROGATION_SEMAINE_MAX_MIN};
use domain_eleve::stage_reglementaire::{
    annee_enseignement, echeance, indicateur_risque, minutes_presence, regles_au, AvisAptitude,
    FaitsReglementaires, FaitsRisque, Habilitation,
};
use domain_eleve::StageErreur;
use ent_auth::Action;
use ent_types::stages::VersionBody;
use ent_types::stages_reglementaire::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents_signature_repo::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::{ecriture, refus_stage};
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::{incrementer, journaliser, lire_horaires, verrouiller};

type R<T> = Result<T, EntDbError>;

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

/// Texte facultatif nettoyé et borné.
fn texte(t: Option<&str>, max: usize) -> R<Option<String>> {
    match t.map(str::trim).filter(|x| !x.is_empty()) {
        Some(x) if x.chars().count() > max => Err(invalide("un texte est trop long")),
        x => Ok(x.map(str::to_string)),
    }
}

fn requis(t: &str, max: usize) -> R<String> {
    texte(Some(t), max)?.ok_or_else(|| invalide("un champ obligatoire est vide"))
}

/// Compléments réglementaires enregistrés (valeurs vides si aucune ligne).
#[derive(Debug, Clone, Default, sqlx::FromRow)]
pub(crate) struct Reglement {
    pub travaux_description: Option<String>,
    pub derogation_organisme_le: Option<NaiveDate>,
    pub habilitation_requise: bool,
    pub gratification_horaire_centimes: Option<i32>,
    pub derogation_duree_minutes: i16,
    pub derogation_duree_reference: Option<String>,
    pub nuit_autorisee_le: Option<NaiveDate>,
}

pub(crate) async fn lire_reglement(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
) -> R<Reglement> {
    let r: Option<Reglement> = sqlx::query_as(
        "SELECT travaux_description, derogation_organisme_le, habilitation_requise, gratification_horaire_centimes,
                derogation_duree_minutes, derogation_duree_reference, nuit_autorisee_le
           FROM ent_stage_reglement WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    Ok(r.unwrap_or_default())
}

/// Le minimum horaire applicable à un jour : la date d'effet la plus récente, puis la version la plus haute (celle de
/// l'établissement prime à date égale). Avant la première date connue, la plus ancienne.
async fn gratification_minimum(conn: &mut PgConnection, etab: Uuid, jour: NaiveDate) -> R<i32> {
    let (m,): (i32,) = sqlx::query_as(
        "SELECT horaire_min_centimes
           FROM (SELECT depuis, 0 AS version, horaire_min_centimes FROM ref_stage_gratification
                 UNION ALL
                 SELECT depuis, version, horaire_min_centimes FROM ent_stage_gratification
                  WHERE etablissement_id = $1) g
          ORDER BY (depuis <= $2) DESC, abs(depuis - $2), version DESC LIMIT 1",
    )
    .bind(etab)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(ecriture)?;
    Ok(m)
}

/// Codes d'exigences non légales dérogées sur ce stage.
pub(crate) async fn exigences_derogees(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
) -> R<Vec<String>> {
    let l: Vec<(String,)> = sqlx::query_as(
        "SELECT code FROM ent_stage_exigence_derogation WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.into_iter().map(|(c,)| c).collect())
}

/// Ce que le dossier sait déjà du stage (évite une seconde lecture).
pub(crate) struct DossierReglementaire {
    pub stage_id: Uuid,
    pub eleve_id: Uuid,
    pub entreprise_id: Option<Uuid>,
    pub referent_personne_id: Option<Uuid>,
    pub naissance: NaiveDate,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub observation_seule: bool,
    pub travaux_reglementes: bool,
}

pub(crate) async fn relever_faits(
    conn: &mut PgConnection,
    etab: Uuid,
    d: &DossierReglementaire,
    h: &Horaires,
    reglement: &Reglement,
) -> R<FaitsReglementaires> {
    let derogations: Vec<(NaiveDate,)> = sqlx::query_as(
        "SELECT declaree_le FROM ent_stage_derogation_etab WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let aptitude: Option<(String, NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT avis, rendu_le, valide_jusqu_au FROM ent_stage_aptitude
          WHERE etablissement_id = $1 AND eleve_id = $2 AND avis IS NOT NULL
          ORDER BY rendu_le DESC, cree_le DESC, id DESC LIMIT 1",
    )
    .bind(etab)
    .bind(d.eleve_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let habilitations: Vec<(NaiveDate, Option<NaiveDate>, bool)> = sqlx::query_as(
        "SELECT delivree_le, valide_jusqu_au, carnet_formation FROM ent_stage_habilitation
          WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(d.eleve_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let quotas: Option<(Option<i16>, Option<i16>)> = sqlx::query_as(
        "SELECT max_stagiaires_referent, max_stagiaires_organisme FROM ent_stage_parametre
          WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let (quota_referent, quota_organisme) = quotas.unwrap_or((None, None));

    // Cumul L124-5 / L124-6 : les stages antérieurs, et ceux déjà engagés, chez le même organisme sur l'année.
    let mut minutes_autres = 0u32;
    if let Some(org) = d.entreprise_id {
        let (debut, fin_annee) = annee_enseignement(d.du);
        let autres: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT id, du, au FROM ent_stage
              WHERE etablissement_id = $1 AND eleve_id = $2 AND entreprise_id = $3 AND id <> $4
                AND etat <> 'annule' AND du IS NOT NULL AND du BETWEEN $5 AND $6
                AND (du < $7 OR etat IN ('a_signer', 'signe', 'en_cours', 'interrompu', 'rompu', 'termine', 'evalue', 'clos'))",
        )
        .bind(etab)
        .bind(d.eleve_id)
        .bind(org)
        .bind(d.stage_id)
        .bind(debut)
        .bind(fin_annee)
        .bind(d.du)
        .fetch_all(&mut *conn)
        .await
        .map_err(ecriture)?;
        for (autre, du, au) in autres {
            let horaires = lire_horaires(&mut *conn, etab, autre).await?;
            minutes_autres = minutes_autres.saturating_add(minutes_presence(&horaires, du, au));
        }
    }
    let (par_referent,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT eleve_id) FROM ent_stage
          WHERE etablissement_id = $1 AND referent_personne_id = $2 AND etat <> 'annule' AND du <= $3 AND au >= $4",
    )
    .bind(etab)
    .bind(d.referent_personne_id)
    .bind(d.au)
    .bind(d.du)
    .fetch_one(&mut *conn)
    .await
    .map_err(ecriture)?;
    let (par_organisme,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT eleve_id) FROM ent_stage
          WHERE etablissement_id = $1 AND entreprise_id = $2 AND etat <> 'annule' AND du <= $3 AND au >= $4",
    )
    .bind(etab)
    .bind(d.entreprise_id)
    .bind(d.au)
    .bind(d.du)
    .fetch_one(&mut *conn)
    .await
    .map_err(ecriture)?;

    let gratification_min_debut = gratification_minimum(&mut *conn, etab, d.du).await?;
    let gratification_min_fin = gratification_minimum(&mut *conn, etab, d.au).await?;

    Ok(FaitsReglementaires {
        naissance: d.naissance,
        du: d.du,
        au: d.au,
        observation_seule: d.observation_seule,
        travaux_reglementes: d.travaux_reglementes,
        derogations_etablissement: derogations.into_iter().map(|(x,)| x).collect(),
        derogation_organisme: reglement.derogation_organisme_le,
        aptitude: aptitude.map(|(avis, rendu_le, valide_jusqu_au)| AvisAptitude {
            favorable: avis == "oui",
            rendu_le,
            valide_jusqu_au,
        }),
        habilitation_requise: reglement.habilitation_requise,
        habilitations: habilitations
            .into_iter()
            .map(
                |(delivree_le, valide_jusqu_au, carnet_formation)| Habilitation {
                    delivree_le,
                    valide_jusqu_au,
                    carnet_formation,
                },
            )
            .collect(),
        gratification_horaire_centimes: reglement.gratification_horaire_centimes,
        gratification_min_debut,
        gratification_min_fin,
        minutes_stage: minutes_presence(h, d.du, d.au),
        minutes_autres,
        stagiaires_referent: u32::try_from(par_referent).unwrap_or(u32::MAX),
        quota_referent,
        stagiaires_organisme: u32::try_from(par_organisme).unwrap_or(u32::MAX),
        quota_organisme,
    })
}

const COLS_APTITUDE: &str = "SELECT a.id, a.stage_id, a.eleve_id, e.nom, e.prenom, r.travaux_description,
        a.demandee_le, a.avis, a.rendu_le, a.valide_jusqu_au
   FROM ent_stage_aptitude a
   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
   LEFT JOIN ent_stage_reglement r ON r.etablissement_id = a.etablissement_id AND r.stage_id = a.stage_id";

type LigneAptitude = (
    Uuid,
    Uuid,
    Uuid,
    String,
    String,
    Option<String>,
    NaiveDate,
    Option<String>,
    Option<NaiveDate>,
    Option<NaiveDate>,
);

fn aptitude_dto(l: LigneAptitude) -> AptitudeStageDto {
    let (
        id,
        stage_id,
        eleve_id,
        eleve_nom,
        eleve_prenom,
        travaux_description,
        demandee_le,
        avis,
        rendu_le,
        valide_jusqu_au,
    ) = l;
    AptitudeStageDto {
        id,
        stage_id,
        eleve_id,
        eleve_nom,
        eleve_prenom,
        travaux_description,
        demandee_le,
        avis,
        rendu_le,
        valide_jusqu_au,
    }
}

/// Mineur, travaux réglementés, organisme jamais accueilli, aucune visite prévue (STG-343).
async fn risque(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<(String, Vec<String>)> {
    let (naissance, du, travaux, organisme_nouveau, visite): (Option<NaiveDate>, Option<NaiveDate>, bool, bool, bool) =
        sqlx::query_as(
            "SELECT e.date_naissance, s.du, s.travaux_reglementes,
                    s.entreprise_id IS NOT NULL AND NOT EXISTS (
                        SELECT 1 FROM ent_stage x WHERE x.etablissement_id = s.etablissement_id
                           AND x.entreprise_id = s.entreprise_id AND x.id <> s.id
                           AND x.etat IN ('signe', 'en_cours', 'termine', 'evalue', 'clos')),
                    EXISTS (SELECT 1 FROM ent_stage_visite v WHERE v.etablissement_id = s.etablissement_id
                              AND v.stage_id = s.id AND v.statut <> 'annulee')
               FROM ent_stage s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(conn)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
    // Naissance inconnue : on suppose un mineur.
    let mineur = naissance.zip(du).is_none_or(|(n, d)| age_au(n, d) < 18);
    let (niveau, facteurs) = indicateur_risque(FaitsRisque {
        mineur,
        travaux_reglementes: travaux,
        organisme_nouveau,
        visite_prevue: visite,
    });
    Ok((
        niveau.to_string(),
        facteurs.into_iter().map(str::to_string).collect(),
    ))
}

impl PgEnt {
    async fn peut_declarer_derogation(&self, etab: Uuid, acteur: Uuid, role: &str) -> R<bool> {
        for a in [Action::StagesParametrer, Action::StagesPeriodesGerer] {
            if self.a_action_etablissement(etab, acteur, role, a).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// STG-104, STG-353 : déclarations de l'établissement avec leur échéance à trois ans.
    pub async fn derogations_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> R<Vec<DerogationEtabDto>> {
        if !self
            .peut_lire_stages_etablissement(etab, acteur, role)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l: Vec<(Uuid, NaiveDate, String, String, Option<String>)> = sqlx::query_as(
            "SELECT id, declaree_le, formations, lieux, reference FROM ent_stage_derogation_etab
              WHERE etablissement_id = $1 ORDER BY declaree_le DESC, id LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.into_iter()
            .map(|(id, declaree_le, formations, lieux, reference)| {
                let fin_validite = echeance(declaree_le, regles_au(declaree_le).derogation_mois);
                DerogationEtabDto {
                    id,
                    declaree_le,
                    formations,
                    lieux,
                    reference,
                    echeance: fin_validite,
                    en_cours: declaree_le <= jour && fin_validite >= jour,
                }
            })
            .collect())
    }

    /// STG-104 : enregistre une déclaration de l'établissement (ajout, jamais de réécriture).
    pub async fn declarer_derogation_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: DeclarerDerogationBody,
    ) -> R<Vec<DerogationEtabDto>> {
        if !self.peut_declarer_derogation(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let formations = requis(&b.formations, 500)?;
        let lieux = requis(&b.lieux, 500)?;
        let reference = texte(b.reference.as_deref(), 120)?;
        let mut tx = tenant(self.pool(), etab).await?;
        if b.declaree_le > jour_etab(&mut tx, etab).await? {
            return Err(invalide(
                "la date de déclaration ne peut pas être dans le futur",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_derogation_etab (id, etablissement_id, declaree_le, formations, lieux, reference,
                                                    cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.declaree_le)
        .bind(formations)
        .bind(lieux)
        .bind(reference)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            "stages.derogation_etablissement",
            id,
            acteur,
            json!({ "derogation_id": id, "declaree_le": b.declaree_le.to_string() }),
        )
        .await?;
        fin(tx).await?;
        self.derogations_stage_for_actor(etab, acteur, role).await
    }

    /// Minimums horaires de gratification : référence et versions de l'établissement, la plus récente d'abord.
    pub async fn gratifications_minimales_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> R<Vec<GratificationMinimumDto>> {
        if !self
            .peut_lire_stages_etablissement(etab, acteur, role)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let l: Vec<(NaiveDate, i32, i32, String)> = sqlx::query_as(
            "SELECT depuis, 0, horaire_min_centimes, texte_source FROM ref_stage_gratification
             UNION ALL
             SELECT depuis, version, horaire_min_centimes, texte_source FROM ent_stage_gratification
              WHERE etablissement_id = $1
             ORDER BY 1 DESC, 2 DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let actuelle = l.iter().position(|x| x.0 <= jour);
        Ok(l.into_iter()
            .enumerate()
            .map(
                |(n, (depuis, version, horaire_min_centimes, source))| GratificationMinimumDto {
                    depuis,
                    version,
                    horaire_min_centimes,
                    source,
                    en_vigueur: actuelle == Some(n),
                },
            )
            .collect())
    }

    /// Une nouvelle version du minimum (direction) : les précédentes restent.
    pub async fn ajouter_gratification_minimale_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: NouvelleGratificationBody,
    ) -> R<Vec<GratificationMinimumDto>> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::StagesParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !(1..=100_000).contains(&b.horaire_min_centimes) {
            return Err(invalide(
                "le montant horaire de la gratification est invalide",
            ));
        }
        if !(2015..=2200).contains(&b.depuis.year()) {
            return Err(invalide("la date d'effet est invalide"));
        }
        let source = requis(&b.source, 300)?;
        let mut tx = tenant(self.pool(), etab).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_gratification
                (id, etablissement_id, depuis, version, horaire_min_centimes, texte_source, saisi_par)
             SELECT $1, $2, $3, COALESCE(MAX(version), 0) + 1, $4, $5, $6 FROM ent_stage_gratification
              WHERE etablissement_id = $2 AND depuis = $3",
        )
        .bind(id)
        .bind(etab)
        .bind(b.depuis)
        .bind(b.horaire_min_centimes)
        .bind(source)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            "stages.gratification_minimum",
            id,
            acteur,
            json!({ "depuis": b.depuis.to_string(), "horaire_min_centimes": b.horaire_min_centimes }),
        )
        .await?;
        fin(tx).await?;
        self.gratifications_minimales_stage_for_actor(etab, acteur, role)
            .await
    }

    /// Compléments réglementaires, avis, habilitations et indicateur de risque d'un dossier.
    pub async fn reglement_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> R<ReglementStageDto> {
        if !self.peut_lire_dossiers(etab, acteur, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let (eleve, version): (Uuid, i32) = sqlx::query_as(
            "SELECT eleve_id, version FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let r = lire_reglement(&mut tx, etab, id).await?;
        let aptitudes: Vec<LigneAptitude> = sqlx::query_as(&format!(
            "{COLS_APTITUDE} WHERE a.etablissement_id = $1 AND a.eleve_id = $2 ORDER BY a.demandee_le DESC, a.cree_le DESC"
        ))
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let habilitations: Vec<(
            Uuid,
            String,
            NaiveDate,
            Option<NaiveDate>,
            bool,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT id, titre, delivree_le, valide_jusqu_au, carnet_formation, copie_reference
               FROM ent_stage_habilitation WHERE etablissement_id = $1 AND eleve_id = $2
              ORDER BY delivree_le DESC, id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (risque_niveau, risque_facteurs) = risque(&mut tx, etab, id).await?;
        fin(tx).await?;
        Ok(ReglementStageDto {
            stage_id: id,
            version,
            travaux_description: r.travaux_description,
            derogation_organisme_le: r.derogation_organisme_le,
            habilitation_requise: r.habilitation_requise,
            gratification_horaire_centimes: r.gratification_horaire_centimes,
            derogation_duree_minutes: r.derogation_duree_minutes,
            derogation_duree_reference: r.derogation_duree_reference,
            nuit_autorisee_le: r.nuit_autorisee_le,
            aptitudes: aptitudes.into_iter().map(aptitude_dto).collect(),
            habilitations: habilitations
                .into_iter()
                .map(
                    |(
                        id,
                        titre,
                        delivree_le,
                        valide_jusqu_au,
                        carnet_formation,
                        copie_reference,
                    )| HabilitationStageDto {
                        id,
                        titre,
                        delivree_le,
                        valide_jusqu_au,
                        carnet_formation,
                        copie_reference,
                    },
                )
                .collect(),
            risque_niveau,
            risque_facteurs,
        })
    }

    /// STG-171, STG-189 et clause de gratification (`stages.preparer`, dossier modifiable).
    pub async fn modifier_reglement_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: ModifierReglementBody,
    ) -> R<ReglementStageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let description = texte(b.travaux_description.as_deref(), 500)?;
        let reference = texte(b.derogation_duree_reference.as_deref(), 200)?;
        let max = DEROGATION_SEMAINE_MAX_MIN as i16;
        if !(0..=max).contains(&b.derogation_duree_minutes) {
            return Err(invalide(
                "la dérogation de durée ne dépasse pas 5 heures par semaine",
            ));
        }
        if b.derogation_duree_minutes > 0 && reference.is_none() {
            return Err(invalide(
                "une dérogation de durée exige sa référence (inspection du travail)",
            ));
        }
        if b.gratification_horaire_centimes
            .is_some_and(|m| !(1..=100_000).contains(&m))
        {
            return Err(invalide(
                "le montant horaire de la gratification est invalide",
            ));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, id, b.version).await?;
        if !etat::modifiable(&courant) {
            return Err(refus_stage(StageErreur::StageNonModifiable));
        }
        let (eleve,): (Uuid,) = sqlx::query_as(
            "SELECT eleve_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if b.derogation_organisme_le.is_some_and(|d| d > jour) {
            return Err(invalide(
                "la date de dérogation de l'organisme ne peut pas être dans le futur",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_stage_reglement (id, etablissement_id, stage_id, travaux_description, derogation_organisme_le,
                    habilitation_requise, gratification_horaire_centimes, derogation_duree_minutes, derogation_duree_reference)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET
                    travaux_description = EXCLUDED.travaux_description,
                    derogation_organisme_le = EXCLUDED.derogation_organisme_le,
                    habilitation_requise = EXCLUDED.habilitation_requise,
                    gratification_horaire_centimes = EXCLUDED.gratification_horaire_centimes,
                    derogation_duree_minutes = EXCLUDED.derogation_duree_minutes,
                    derogation_duree_reference = EXCLUDED.derogation_duree_reference,
                    modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(description)
        .bind(b.derogation_organisme_le)
        .bind(b.habilitation_requise)
        .bind(b.gratification_horaire_centimes)
        .bind(b.derogation_duree_minutes)
        .bind(reference)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        incrementer(&mut tx, etab, id).await?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "reglement",
            Some(&courant),
            Some(&courant),
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.reglement_modifie",
            id,
            acteur,
            json!({ "stage_id": id }),
        )
        .await?;
        fin(tx).await?;
        self.reglement_stage_for_actor(etab, acteur, role, id).await
    }

    /// STG-172 : demande l'avis d'aptitude (une seule demande en attente par stage).
    pub async fn demander_aptitude_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> R<ReglementStageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let (eleve, travaux, courant): (Uuid, bool, String) = sqlx::query_as(
            "SELECT eleve_id, travaux_reglementes, etat FROM ent_stage
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if !travaux || courant == etat::ANNULE {
            return Err(conflit("ce stage ne prévoit pas de travaux réglementés"));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let demande = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_stage_aptitude (id, etablissement_id, eleve_id, stage_id, demandee_le, demandee_par)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, stage_id) WHERE avis IS NULL DO NOTHING",
        )
        .bind(demande)
        .bind(etab)
        .bind(eleve)
        .bind(id)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if n.rows_affected() == 1 {
            let personne = personne_de(&mut tx, etab, acteur).await?;
            journaliser(
                &mut tx,
                etab,
                id,
                "aptitude_demandee",
                Some(&courant),
                Some(&courant),
                None,
                personne,
            )
            .await?;
            evenement(
                &mut tx,
                etab,
                "stages.aptitude_demandee",
                id,
                acteur,
                json!({ "stage_id": id, "demande_id": demande }),
            )
            .await?;
        }
        fin(tx).await?;
        self.reglement_stage_for_actor(etab, acteur, role, id).await
    }

    /// STG-172 : la liste des avis à rendre (infirmerie) ou suivis (`stages.preparer`).
    pub async fn aptitudes_a_rendre_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> R<Vec<AptitudeStageDto>> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::SanteSaisir)
            .await?
            && !self
                .a_action_etablissement(etab, acteur, role, Action::StagesPreparer)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<LigneAptitude> = sqlx::query_as(&format!(
            "{COLS_APTITUDE} WHERE a.etablissement_id = $1 AND a.avis IS NULL ORDER BY a.demandee_le, a.cree_le LIMIT 500"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let mut v: Vec<AptitudeStageDto> = l.into_iter().map(aptitude_dto).collect();
        self.retirer_eleves_caches(etab, acteur, role, &mut v, |a| a.eleve_id)
            .await?;
        Ok(v)
    }

    /// STG-173 : rend l'avis (oui, non, à revoir), valable un an. Infirmerie seulement, aucun motif médical.
    pub async fn rendre_aptitude_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        b: RendreAptitudeBody,
    ) -> R<()> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::SanteSaisir)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !AVIS_APTITUDE.iter().any(|(c, _)| *c == b.avis) {
            return Err(invalide("l'avis est « oui », « non » ou « à revoir »"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let (eleve, stage, avis): (Uuid, Uuid, Option<String>) = sqlx::query_as(
            "SELECT eleve_id, stage_id, avis FROM ent_stage_aptitude
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(demande)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        if avis.is_some() {
            return Err(conflit("cet avis est déjà rendu"));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query(
            "UPDATE ent_stage_aptitude SET avis = $3, rendu_le = $4, valide_jusqu_au = $5, rendu_par = $6
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande)
        .bind(&b.avis)
        .bind(jour)
        .bind(echeance(jour, regles_au(jour).aptitude_mois))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "aptitude_rendue",
            None,
            None,
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.aptitude_rendue",
            stage,
            acteur,
            json!({ "stage_id": stage, "demande_id": demande }),
        )
        .await?;
        fin(tx).await
    }

    /// STG-352 : habilitation électrique et carnet de formation de l'élève du stage.
    pub async fn ajouter_habilitation_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: AjouterHabilitationBody,
    ) -> R<ReglementStageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let titre = requis(&b.titre, 60)?;
        let copie = texte(b.copie_reference.as_deref(), 200)?;
        if b.valide_jusqu_au.is_some_and(|x| x < b.delivree_le) {
            return Err(invalide("la fin de validité précède la délivrance"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let (eleve,): (Uuid,) = sqlx::query_as(
            "SELECT eleve_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve)
            .await?;
        let habilitation = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_habilitation (id, etablissement_id, eleve_id, titre, delivree_le, valide_jusqu_au,
                    carnet_formation, copie_reference, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(habilitation)
        .bind(etab)
        .bind(eleve)
        .bind(titre)
        .bind(b.delivree_le)
        .bind(b.valide_jusqu_au)
        .bind(b.carnet_formation)
        .bind(copie)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "habilitation",
            None,
            None,
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.habilitation_ajoutee",
            id,
            acteur,
            json!({ "stage_id": id }),
        )
        .await?;
        fin(tx).await?;
        self.reglement_stage_for_actor(etab, acteur, role, id).await
    }

    /// STG-188, STG-354 : autorise nommément la nuit (direction). Donnée à l'avance, elle ne prend effet qu'à
    /// la majorité : la nuit reste interdite à un mineur, jour par jour.
    pub async fn autoriser_nuit_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: VersionBody,
    ) -> R<ReglementStageDto> {
        self.exiger_stage(etab, acteur, role, Action::StagesParametrer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, id, b.version).await?;
        if courant == etat::ANNULE {
            return Err(refus_stage(StageErreur::StageNonModifiable));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        sqlx::query(
            "INSERT INTO ent_stage_reglement (id, etablissement_id, stage_id, nuit_autorisee_le, nuit_autorisee_par)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET
                    nuit_autorisee_le = EXCLUDED.nuit_autorisee_le, nuit_autorisee_par = EXCLUDED.nuit_autorisee_par,
                    modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        incrementer(&mut tx, etab, id).await?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "nuit_autorisee",
            Some(&courant),
            Some(&courant),
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.nuit_autorisee",
            id,
            acteur,
            json!({ "stage_id": id }),
        )
        .await?;
        fin(tx).await?;
        self.reglement_stage_for_actor(etab, acteur, role, id).await
    }

    /// STG-193 : la direction déroge à une exigence **non légale** avec un motif.
    pub async fn deroger_exigence_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: DerogerExigenceBody,
    ) -> R<()> {
        self.exiger_stage(etab, acteur, role, Action::StagesParametrer)
            .await?;
        if !["periode", "activites"].contains(&b.code.as_str()) {
            return Err(invalide("une exigence légale ne se déroge jamais"));
        }
        let motif = requis(&b.motif, 500)?;
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query("SELECT id FROM ent_stage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?
            .ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_stage_exigence_derogation (id, etablissement_id, stage_id, code, motif, accordee_par)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, stage_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&b.code)
        .bind(&motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let personne = personne_de(&mut tx, etab, acteur).await?;
        journaliser(
            &mut tx,
            etab,
            id,
            "exigence_derogee",
            None,
            None,
            Some(&motif),
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            "stages.derogation",
            id,
            acteur,
            json!({ "stage_id": id, "code": b.code }),
        )
        .await?;
        fin(tx).await
    }

    /// STG-343 : parapheur (à valider et à signer), trié par date de départ, avec l'indicateur de risque.
    pub async fn parapheur_stage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> R<Vec<ParapheurStageDto>> {
        self.exiger_stage(etab, acteur, role, Action::StagesPreparer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(Uuid, Uuid, String, String, Option<String>, Option<NaiveDate>, String)> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, e.nom, e.prenom, o.raison_sociale, s.du, s.etat
               FROM ent_stage s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
               LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
              WHERE s.etablissement_id = $1 AND s.etat IN ('a_valider', 'a_signer')
              ORDER BY s.du NULLS LAST, e.nom, s.id
              LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let mut v = Vec::with_capacity(l.len());
        for (stage_id, eleve_id, eleve_nom, eleve_prenom, organisme, du, etat_stage) in l {
            let (risque_niveau, risque_facteurs) = risque(&mut tx, etab, stage_id).await?;
            v.push(ParapheurStageDto {
                stage_id,
                eleve_id,
                eleve_nom,
                eleve_prenom,
                organisme,
                du,
                etat: etat_stage,
                risque_niveau,
                risque_facteurs,
            });
        }
        fin(tx).await?;
        self.retirer_eleves_caches(etab, acteur, role, &mut v, |x| x.eleve_id)
            .await?;
        Ok(v)
    }
}
