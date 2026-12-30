//! Socle 39 (stages), lot ST1 : **offres et candidatures** (`39_STAGES.md` §11.2, §11.3 ; STG-140 à STG-149).
//!
//! * Une offre déposée par une famille ou un élève est **proposée** : rien n'est montré avant qu'un gestionnaire du
//!   carnet (`stages.organismes.gerer`) la rattache à un organisme et la publie.
//! * L'offre publiée ne porte **aucune coordonnée** de contact (S-3904).
//! * Les places sont comptées en transaction, offre verrouillée (CSG-07) ; accepter crée ou complète le dossier.

use ent_auth::{Action, Role};
use ent_types::stages_offres::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::{incrementer, journaliser};

type R<T> = Result<T, EntDbError>;

fn refus(message: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, message)
}

fn saisie(message: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(message)
}

fn borne(v: Option<&str>, max: usize, message: &'static str) -> R<Option<String>> {
    match v.map(str::trim).filter(|v| !v.is_empty()) {
        Some(v) if v.chars().count() > max => Err(saisie(message)),
        v => Ok(v.map(str::to_string)),
    }
}

const OFFRE: &str = "SELECT o.id, o.intitule, coalesce(e.raison_sociale, o.organisme_propose) AS organisme,
        o.entreprise_id, o.commune, o.description, o.conditions, o.dispositif_code, o.places::int4 AS places,
        (o.places - (SELECT count(*) FROM ent_stage_candidature c WHERE c.etablissement_id = o.etablissement_id
                      AND c.offre_id = o.id AND c.etat = 'acceptee'))::int4 AS restantes,
        o.du, o.au, o.etat, o.motif, o.deposee_par_user_id,
        (SELECT count(*) FROM ent_stage_candidature c WHERE c.etablissement_id = o.etablissement_id
          AND c.offre_id = o.id AND c.etat IN ('envoyee', 'vue', 'entretien'))::int4 AS candidatures
   FROM ent_stage_offre o
   LEFT JOIN ent_entreprise e ON e.etablissement_id = o.etablissement_id AND e.id = o.entreprise_id";

fn offre_dto(l: sqlx::postgres::PgRow, equipe: bool, lecteur: Uuid) -> OffreStageDto {
    let mienne = l.get::<Uuid, _>("deposee_par_user_id") == lecteur;
    let n = |c: &str| u32::try_from(l.get::<i32, _>(c)).unwrap_or(0);
    OffreStageDto {
        id: l.get("id"),
        intitule: l.get("intitule"),
        organisme: l.get("organisme"),
        entreprise_id: equipe.then(|| l.get("entreprise_id")).flatten(),
        commune: l.get("commune"),
        description: l.get("description"),
        conditions: l.get("conditions"),
        dispositif_code: l.get("dispositif_code"),
        places: n("places"),
        places_restantes: n("restantes"),
        du: l.get("du"),
        au: l.get("au"),
        etat: l.get("etat"),
        motif: (equipe || mienne).then(|| l.get("motif")).flatten(),
        candidatures: if equipe { n("candidatures") } else { 0 },
    }
}

impl PgEnt {
    async fn equipe_offres(&self, a: &Acteur<'_>) -> R<bool> {
        for action in [Action::StagesOrganismesGerer, Action::StagesPreparer] {
            if self
                .a_action_etablissement(a.etablissement_id, a.user_id, a.role, action)
                .await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// L'équipe voit toutes les offres ; les familles et les élèves, les offres publiées et non pourvues, et les leurs
    /// quel que soit leur état (avec le motif d'un refus).
    pub async fn offres_stage_for_actor(&self, a: &Acteur<'_>) -> R<Vec<OffreStageDto>> {
        let equipe = self.equipe_offres(a).await?
            || self
                .peut_lire_stages_etablissement(a.etablissement_id, a.user_id, a.role)
                .await?;
        if !equipe && !matches!(Role::parse(a.role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = tenant(self.pool(), a.etablissement_id).await?;
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let lignes = sqlx::query(&format!(
            "{OFFRE} WHERE o.etablissement_id = $1
               AND ($2 OR o.deposee_par_user_id = $4 OR (o.etat = 'publiee' AND (o.au IS NULL OR o.au >= $3)
                           AND (e.id IS NULL OR e.etat NOT IN ('deconseille', 'interdit', 'ferme'))))
             ORDER BY o.etat, o.du NULLS LAST, o.intitule, o.id LIMIT 300"
        ))
        .bind(a.etablissement_id)
        .bind(equipe)
        .bind(jour)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        fin(tx).await?;
        Ok(lignes
            .into_iter()
            .map(|l| offre_dto(l, equipe, a.user_id))
            .collect())
    }

    /// STG-140 : déposer une offre (équipe, famille ou élève). Toujours « proposée ».
    pub async fn deposer_offre_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        b: DeposerOffreBody,
    ) -> R<Uuid> {
        let equipe = self.equipe_offres(a).await?;
        if !equipe && !matches!(Role::parse(a.role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let intitule = borne(Some(&b.intitule), 160, "intitulé trop long")?
            .ok_or_else(|| saisie("l'intitulé est obligatoire"))?;
        let organisme = borne(
            b.organisme_propose.as_deref(),
            200,
            "nom d'organisme trop long",
        )?;
        let commune = borne(b.commune.as_deref(), 120, "commune trop longue")?;
        let description = borne(b.description.as_deref(), 2000, "description trop longue")?;
        let conditions = borne(b.conditions.as_deref(), 500, "conditions trop longues")?;
        // Le carnet d'organismes n'est pas ouvert aux familles : elles nomment l'organisme.
        let entreprise = b.entreprise_id.filter(|_| equipe);
        if entreprise.is_none() && organisme.is_none() {
            return Err(saisie("indiquez l'organisme d'accueil"));
        }
        if !(1..=100).contains(&b.places) {
            return Err(saisie("de 1 à 100 places"));
        }
        if b.du.is_some() != b.au.is_some() || b.du.zip(b.au).is_some_and(|(d, f)| f < d) {
            return Err(saisie("dates incomplètes ou inversées"));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        if !equipe {
            // Frein à l'envoi répété : dix offres en attente par compte.
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_stage_offre WHERE etablissement_id = $1 AND deposee_par_user_id = $2
                    AND etat = 'proposee'",
            )
            .bind(etab)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n >= 10 {
                return Err(refus("vous avez déjà dix offres en attente de validation"));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_offre (id, etablissement_id, entreprise_id, organisme_propose, commune, intitule,
                    description, conditions, dispositif_code, places, du, au, deposee_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(id)
        .bind(etab)
        .bind(entreprise)
        .bind(organisme)
        .bind(commune)
        .bind(intitule)
        .bind(description)
        .bind(conditions)
        .bind(b.dispositif_code.filter(|c| !c.is_empty()))
        .bind(i16::try_from(b.places).unwrap_or(1))
        .bind(b.du)
        .bind(b.au)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(crate::stage_repo::ecriture)?;
        evenement(
            &mut tx,
            etab,
            "stages.offre_proposee",
            id,
            a.user_id,
            serde_json::json!({ "offre_id": id }),
        )
        .await?;
        fin(tx).await?;
        Ok(id)
    }

    /// STG-142 : publier (avec un organisme du carnet), refuser ou clore.
    pub async fn decider_offre_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: DeciderOffreBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesOrganismesGerer)
            .await?;
        let motif = borne(b.motif.as_deref(), 300, "motif trop long")?;
        let mut tx = tenant(self.pool(), etab).await?;
        let (etat, entreprise): (String, Option<Uuid>) = sqlx::query_as(
            "SELECT etat, entreprise_id FROM ent_stage_offre WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let nouvel = match (b.decision.as_str(), etat.as_str()) {
            ("publier", "proposee" | "close") => "publiee",
            ("refuser", "proposee") => "refusee",
            ("clore", "publiee" | "pourvue") => "close",
            _ => {
                return Err(refus(
                    "cette décision n'est pas possible dans l'état de l'offre",
                ))
            }
        };
        if nouvel == "refusee" && motif.is_none() {
            return Err(saisie("indiquez le motif du refus"));
        }
        let entreprise = b.entreprise_id.or(entreprise);
        if nouvel == "publiee" {
            let e = entreprise.ok_or_else(|| {
                saisie("rattachez l'offre à un organisme du carnet avant de la publier")
            })?;
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_entreprise WHERE etablissement_id = $1 AND id = $2
                                   AND etat NOT IN ('deconseille', 'interdit', 'ferme'))",
            )
            .bind(etab)
            .bind(e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(refus(
                    "cet organisme n'est pas recommandé pour accueillir un élève",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_stage_offre SET etat = $3, entreprise_id = $4, motif = $5, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(nouvel)
        .bind(entreprise)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(crate::stage_repo::ecriture)?;
        if nouvel == "publiee" {
            evenement(
                &mut tx,
                etab,
                "stages.offre_publiee",
                id,
                a.user_id,
                serde_json::json!({ "offre_id": id }),
            )
            .await?;
        }
        fin(tx).await
    }

    /// STG-146 : l'élève (ou son responsable) candidate.
    pub async fn candidater_offre_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        offre: Uuid,
        b: CandidaterBody,
    ) -> R<Uuid> {
        if self.auteur_recherche(a, b.eleve_id).await?.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let message = borne(b.message.as_deref(), 1000, "message trop long")?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let ouverte: Option<(bool,)> = sqlx::query_as(
            "SELECT o.places > (SELECT count(*) FROM ent_stage_candidature c WHERE c.etablissement_id = o.etablissement_id
                                   AND c.offre_id = o.id AND c.etat = 'acceptee')
               FROM ent_stage_offre o
              WHERE o.etablissement_id = $1 AND o.id = $2 AND o.etat = 'publiee' AND (o.au IS NULL OR o.au >= $3)
              FOR UPDATE",
        )
        .bind(etab)
        .bind(offre)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte != Some((true,)) {
            return Err(refus("cette offre n'est plus ouverte"));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_stage_candidature (id, etablissement_id, offre_id, eleve_id, message)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, offre_id, eleve_id) WHERE etat <> 'retiree' DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(offre)
        .bind(b.eleve_id)
        .bind(message)
        .execute(&mut *tx)
        .await
        .map_err(crate::stage_repo::ecriture)?;
        if r.rows_affected() != 1 {
            return Err(refus("une candidature existe déjà pour cette offre"));
        }
        evenement(
            &mut tx,
            etab,
            "stages.candidature_envoyee",
            id,
            a.user_id,
            serde_json::json!({ "offre_id": offre }),
        )
        .await?;
        fin(tx).await?;
        Ok(id)
    }

    /// STG-147 : les candidatures des élèves du compte (famille, élève), ou toutes celles de l'offre pour l'équipe.
    pub async fn candidatures_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        offre: Option<Uuid>,
    ) -> R<Vec<CandidatureStageDto>> {
        let etab = a.etablissement_id;
        let equipe = self.equipe_offres(a).await?;
        let mes: Vec<Uuid> = if equipe {
            Vec::new()
        } else {
            self.mes_eleves_recherche_stage_for_actor(a)
                .await?
                .into_iter()
                .map(|e| e.eleve_id)
                .collect()
        };
        let mut tx = tenant(self.pool(), etab).await?;
        let lignes = sqlx::query(
            "SELECT c.id, c.offre_id, o.intitule, coalesce(x.raison_sociale, o.organisme_propose) AS organisme,
                    c.eleve_id, trim(concat_ws(' ', e.prenom, e.nom)) AS eleve, c.message, c.etat,
                    c.cree_le::date AS cree_le, c.stage_id
               FROM ent_stage_candidature c
               JOIN ent_stage_offre o ON o.etablissement_id = c.etablissement_id AND o.id = c.offre_id
               LEFT JOIN ent_entreprise x ON x.etablissement_id = o.etablissement_id AND x.id = o.entreprise_id
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND ($2 OR c.eleve_id = ANY($3))
                AND ($4::uuid IS NULL OR c.offre_id = $4)
              ORDER BY c.cree_le DESC, c.id LIMIT 500",
        )
        .bind(etab)
        .bind(equipe)
        .bind(&mes)
        .bind(offre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for l in lignes {
            let eleve: Uuid = l.get("eleve_id");
            // Un élève protégé ne se lit que par qui peut le voir.
            if equipe
                && self
                    .exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
                    .await
                    .is_err()
            {
                continue;
            }
            sortie.push(CandidatureStageDto {
                id: l.get("id"),
                offre_id: l.get("offre_id"),
                intitule: l.get("intitule"),
                organisme: l.get("organisme"),
                eleve_id: eleve,
                eleve: l.get("eleve"),
                message: l.get("message"),
                etat: l.get("etat"),
                cree_le: l.get("cree_le"),
                stage_id: l.get("stage_id"),
            });
        }
        fin(tx).await?;
        Ok(sortie)
    }

    /// STG-147, STG-148 : l'élève retire ; l'équipe marque vue, entretien, acceptée ou refusée.
    pub async fn changer_candidature_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: EtatCandidatureBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let (offre, eleve, etat): (Uuid, Uuid, String) = sqlx::query_as(
            "SELECT offre_id, eleve_id, etat FROM ent_stage_candidature WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        fin(tx).await?;
        if !["envoyee", "vue", "entretien"].contains(&etat.as_str()) {
            return Err(refus("cette candidature est déjà close"));
        }
        if b.etat == "retiree" {
            if self.auteur_recherche(a, eleve).await?.is_none() {
                return Err(EntDbError::Forbidden);
            }
        } else {
            if !self.equipe_offres(a).await? {
                return Err(EntDbError::Forbidden);
            }
            let mut tx = tenant(self.pool(), etab).await?;
            self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
                .await?;
            fin(tx).await?;
            if !["vue", "entretien", "acceptee", "refusee"].contains(&b.etat.as_str()) {
                return Err(saisie("état de candidature inconnu"));
            }
        }
        let mut tx = tenant(self.pool(), etab).await?;
        // L'offre d'abord : deux acceptations de la dernière place se suivent (CSG-07).
        sqlx::query(
            "SELECT 1 FROM ent_stage_offre WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(offre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_stage_candidature SET etat = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('envoyee', 'vue', 'entretien')",
        )
        .bind(etab)
        .bind(id)
        .bind(&b.etat)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() != 1 {
            return Err(refus("cette candidature vient de changer"));
        }
        if b.etat == "acceptee" {
            self.accepter_candidature_tx(&mut tx, a, id, offre, eleve)
                .await?;
        }
        fin(tx).await
    }

    async fn accepter_candidature_tx(
        &self,
        tx: &mut PgConnection,
        a: &Acteur<'_>,
        candidature: Uuid,
        offre: Uuid,
        eleve: Uuid,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let l = sqlx::query(
            "SELECT o.entreprise_id, o.dispositif_code, o.du, o.au, o.places::int4 AS places,
                    (SELECT count(*) FROM ent_stage_candidature c WHERE c.etablissement_id = o.etablissement_id
                      AND c.offre_id = o.id AND c.etat = 'acceptee')::int4 AS prises
               FROM ent_stage_offre o WHERE o.etablissement_id = $1 AND o.id = $2",
        )
        .bind(etab)
        .bind(offre)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (places, prises): (i32, i32) = (l.get("places"), l.get("prises"));
        if prises > places {
            return Err(refus("toutes les places de cette offre sont prises"));
        }
        let entreprise: Uuid = l
            .get::<Option<Uuid>, _>("entreprise_id")
            .ok_or_else(|| refus("l'offre n'est pas rattachée à un organisme"))?;
        let dispositif: Option<String> = l.get("dispositif_code");
        let (du, au): (Option<chrono::NaiveDate>, Option<chrono::NaiveDate>) =
            (l.get("du"), l.get("au"));
        let personne = personne_de(&mut *tx, etab, a.user_id).await?;
        // Le dossier « en recherche » de l'élève reçoit le lieu ; à défaut, un dossier est ouvert.
        let ouvert: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_stage WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'recherche'
                AND ($3::text IS NULL OR dispositif_code = $3)
              ORDER BY du NULLS LAST, cree_le LIMIT 1 FOR UPDATE",
        )
        .bind(etab)
        .bind(eleve)
        .bind(&dispositif)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let stage = match ouvert {
            Some((s,)) => {
                sqlx::query(
                    "UPDATE ent_stage SET entreprise_id = $3, etat = 'trouve',
                            du = coalesce(du, $4), au = coalesce(au, $5)
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(s)
                .bind(entreprise)
                .bind(du)
                .bind(au)
                .execute(&mut *tx)
                .await
                .map_err(crate::stage_repo::ecriture)?;
                incrementer(&mut *tx, etab, s).await?;
                s
            }
            None => {
                let dispositif = dispositif.ok_or_else(|| {
                    refus("ouvrez d'abord le dossier de l'élève : l'offre ne dit pas le type de stage")
                })?;
                let s = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_stage (id, etablissement_id, eleve_id, dispositif_code, entreprise_id, du, au,
                            etat, cree_par_personne_id)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,'trouve',$8)",
                )
                .bind(s)
                .bind(etab)
                .bind(eleve)
                .bind(dispositif)
                .bind(entreprise)
                .bind(du)
                .bind(au)
                .bind(personne)
                .execute(&mut *tx)
                .await
                .map_err(crate::stage_repo::ecriture)?;
                s
            }
        };
        journaliser(
            &mut *tx,
            etab,
            stage,
            "candidature_acceptee",
            None,
            Some("trouve"),
            None,
            personne,
        )
        .await?;
        sqlx::query("UPDATE ent_stage_candidature SET stage_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(candidature)
            .bind(stage)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        // STG-149 : à zéro place, l'offre est pourvue et les autres candidatures sont refusées.
        if prises >= places {
            sqlx::query("UPDATE ent_stage_offre SET etat = 'pourvue', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(offre)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query(
                "UPDATE ent_stage_candidature SET etat = 'refusee', modifie_le = now()
                  WHERE etablissement_id = $1 AND offre_id = $2 AND etat IN ('envoyee', 'vue', 'entretien')",
            )
            .bind(etab)
            .bind(offre)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        evenement(
            &mut *tx,
            etab,
            "stages.candidature_acceptee",
            candidature,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await
    }
}
