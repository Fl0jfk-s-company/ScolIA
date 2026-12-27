//! Socle 39 (stages), lot ST4 : **visites et contacts de suivi** (`39_STAGES.md` §13.5, STG-270 à STG-279).
//!
//! * Deux contacts exigés (convention-type PFMP, art. 18) : la prise de contact au début et une rencontre avec l'élève
//!   et le tuteur. Une visite supplémentaire s'ajoute avec son motif ; aucune exigence ne se retire.
//! * Un échange à distance remplace une visite, avec son motif.
//! * Droits : ceux du suivi (`stages_suivi.rs`). Le compte rendu est interne : référent, `stages.preparer`, direction.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::stages_visites::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents_signature_repo::jour_etab;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_suivi::{texte, Dossier, ETATS_SUIVI};

type R<T> = Result<T, EntDbError>;

/// Passé ce délai après le début, une prise de contact ni prévue ni faite est en retard.
const DELAI_CONTACT_DEBUT: i64 = 7;

const EV_VISITE_PLANIFIEE: &str = "stages.visite_planifiee";
const EV_VISITE_FAITE: &str = "stages.visite_faite";
const EV_ACCUEIL_EVALUE: &str = "stages.accueil_evalue";

const TYPES: [&str; 5] = [
    "debut",
    "suivi",
    "rencontre",
    "evaluation",
    "supplementaire",
];
const A_DISTANCE: [&str; 2] = ["telephone", "visio"];
const MOTIF_LONG: &str = "le motif est trop long (500 caractères au plus)";

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

async fn visites_de(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    interne: bool,
    jour: NaiveDate,
) -> R<Vec<VisiteStageDto>> {
    let l = sqlx::query(
        "SELECT id, type, modalite, statut, prevue_le, faite_le, motif_supplement, motif_distance, motif_annulation,
                compte_rendu, presence_constatee, securite_ok
           FROM ent_stage_visite WHERE etablissement_id = $1 AND stage_id = $2
          ORDER BY prevue_le, cree_le LIMIT 200",
    )
    .bind(etab)
    .bind(stage)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(l.iter()
        .map(|r| {
            let statut: String = r.get("statut");
            let prevue_le: NaiveDate = r.get("prevue_le");
            VisiteStageDto {
                id: r.get("id"),
                type_visite: r.get("type"),
                modalite: r.get("modalite"),
                en_retard: statut == "prevue" && prevue_le < jour,
                statut,
                prevue_le,
                faite_le: r.get("faite_le"),
                motif_supplement: r.get("motif_supplement"),
                motif_distance: r.get("motif_distance"),
                motif_annulation: r.get("motif_annulation"),
                compte_rendu: if interne { r.get("compte_rendu") } else { None },
                presence_constatee: if interne {
                    r.get("presence_constatee")
                } else {
                    None
                },
                securite_ok: if interne { r.get("securite_ok") } else { None },
            }
        })
        .collect())
}

/// Les contacts exigés que personne n'a prévus ni faits.
fn manquantes(visites: &[VisiteStageDto]) -> Vec<String> {
    let a = |types: &[&str]| {
        visites
            .iter()
            .any(|v| v.statut != "annulee" && types.contains(&v.type_visite.as_str()))
    };
    let mut m = Vec::new();
    if !a(&["debut"]) {
        m.push("debut".to_string());
    }
    if !a(&["rencontre", "evaluation"]) {
        m.push("rencontre".to_string());
    }
    m
}

impl PgEnt {
    /// Le droit d'écrire : référent, `stages.preparer` ou direction, sur un stage en cours de suivi.
    async fn droits_visite(&self, a: &Acteur<'_>, stage: Uuid) -> R<Dossier> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !(droits.suivre || droits.valider) {
            return Err(EntDbError::Forbidden);
        }
        if !ETATS_SUIVI.contains(&d.etat.as_str()) || d.etat == "clos" {
            return Err(refus(
                RefusMetier::Conflit,
                "ce stage n'est pas en cours de suivi",
            ));
        }
        Ok(d)
    }

    pub async fn visites_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<VisitesStageDto> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.lire {
            return Err(EntDbError::Forbidden);
        }
        let interne = droits.suivre || droits.valider;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let visites = visites_de(&mut tx, etab, stage, interne, jour).await?;
        let accueil: Option<(i16, i16, i16, Option<String>)> = sqlx::query_as(
            "SELECT encadrement, securite, activites, commentaire FROM ent_stage_accueil_eval
              WHERE etablissement_id = $1 AND stage_id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let autres = sqlx::query(
            "SELECT s.id, COALESCE(o.raison_sociale, '') AS organisme, s.du, s.au, s.etat
               FROM ent_stage s
               LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
              WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.id <> $3
                AND s.etat NOT IN ('recherche', 'annule')
              ORDER BY s.du DESC LIMIT 20",
        )
        .bind(etab)
        .bind(d.eleve_id)
        .bind(stage)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let mut historique = Vec::with_capacity(autres.len());
        for r in &autres {
            let id: Uuid = r.get("id");
            historique.push(HistoriqueSuiviStageDto {
                stage_id: id,
                organisme: r.get("organisme"),
                du: r.get("du"),
                au: r.get("au"),
                etat: r.get("etat"),
                visites: visites_de(&mut tx, etab, id, interne, jour).await?,
            });
        }
        fin(tx).await?;
        Ok(VisitesStageDto {
            manquantes: manquantes(&visites),
            visites,
            accueil: accueil.map(|(encadrement, securite, activites, commentaire)| {
                AccueilStageDto {
                    encadrement,
                    securite,
                    activites,
                    commentaire,
                }
            }),
            historique,
            peut_agir: interne,
        })
    }

    /// Mes visites à faire (référent), ou toutes pour qui lit les stages de l'établissement. Les retards d'abord.
    pub async fn visites_a_faire_for_actor(&self, a: &Acteur<'_>) -> R<Vec<VisiteAFaireDto>> {
        let etab = a.etablissement_id;
        let tout = self
            .peut_lire_stages_etablissement(etab, a.user_id, a.role)
            .await?
            || self
                .a_action_etablissement(etab, a.user_id, a.role, Action::StagesPreparer)
                .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let moi = personne_de(&mut tx, etab, a.user_id).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        // Les visites prévues, puis les contacts exigés que personne n'a prévus (début passé d'une semaine,
        // rencontre d'un stage fini).
        let l = sqlx::query(
            "WITH mes AS (
                SELECT s.id, s.du, s.au, s.etat, e.nom, e.prenom || ' ' || e.nom AS eleve,
                       COALESCE(o.raison_sociale, '') AS organisme, t.code_postal, t.commune
                  FROM ent_stage s
                  JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
                  LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
                  LEFT JOIN ent_entreprise_site t ON t.etablissement_id = s.etablissement_id AND t.id = s.site_id
                 WHERE s.etablissement_id = $1 AND s.etat IN ('signe', 'en_cours', 'interrompu', 'termine', 'evalue')
                   AND ($3 OR ($2::uuid IS NOT NULL AND s.referent_personne_id = $2))
             )
             SELECT m.id AS stage_id, v.id AS visite_id, m.eleve, m.organisme, m.code_postal, m.commune, m.nom,
                    v.type AS type_visite, v.modalite, v.prevue_le, v.prevue_le < $4 AS en_retard
               FROM mes m JOIN ent_stage_visite v ON v.etablissement_id = $1 AND v.stage_id = m.id AND v.statut = 'prevue'
             UNION ALL
             SELECT m.id, NULL, m.eleve, m.organisme, m.code_postal, m.commune, m.nom, x.type, 'sur_place', NULL, TRUE
               FROM mes m
               CROSS JOIN (VALUES ('debut'), ('rencontre')) AS x(type)
              WHERE ((x.type = 'debut' AND m.du < $5) OR (x.type = 'rencontre' AND m.au < $4))
                AND NOT EXISTS (
                    SELECT 1 FROM ent_stage_visite v
                     WHERE v.etablissement_id = $1 AND v.stage_id = m.id AND v.statut <> 'annulee'
                       AND (v.type = x.type OR (x.type = 'rencontre' AND v.type = 'evaluation')))
             ORDER BY en_retard DESC, prevue_le NULLS FIRST, code_postal, nom
             LIMIT 500",
        )
        .bind(etab)
        .bind(moi)
        .bind(tout)
        .bind(jour)
        .bind(jour - Duration::days(DELAI_CONTACT_DEBUT))
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.iter()
            .map(|r| VisiteAFaireDto {
                stage_id: r.get("stage_id"),
                visite_id: r.get("visite_id"),
                eleve: r.get("eleve"),
                organisme: r.get("organisme"),
                code_postal: r.get("code_postal"),
                commune: r.get("commune"),
                type_visite: r.get("type_visite"),
                modalite: r.get("modalite"),
                prevue_le: r.get("prevue_le"),
                en_retard: r.get("en_retard"),
            })
            .collect())
    }

    pub async fn planifier_visite_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: PlanifierVisiteStageBody,
    ) -> R<Uuid> {
        let d = self.droits_visite(a, stage).await?;
        if !TYPES.contains(&b.type_visite.as_str()) {
            return Err(refus(RefusMetier::Invalide, "type de visite inconnu"));
        }
        let distance = A_DISTANCE.contains(&b.modalite.as_str());
        if !distance && b.modalite != "sur_place" {
            return Err(refus(RefusMetier::Invalide, "modalité inconnue"));
        }
        if d.du.is_some_and(|du| b.prevue_le < du - Duration::days(30))
            || d.au.is_some_and(|au| b.prevue_le > au + Duration::days(60))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "cette date est trop loin des dates du stage",
            ));
        }
        let motif = texte(b.motif.as_deref(), 500, MOTIF_LONG)?;
        let supplement = b.type_visite == "supplementaire";
        if supplement && motif.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "dites pourquoi une visite supplémentaire est nécessaire",
            ));
        }
        // La prise de contact se fait librement à distance ; le reste remplace une visite et se motive.
        let remplace = distance && b.type_visite != "debut" && !supplement;
        if remplace && motif.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "dites pourquoi l'échange se fait à distance",
            ));
        }
        let etab = a.etablissement_id;
        let id = Uuid::new_v4();
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_stage_visite
                (id, etablissement_id, stage_id, type, modalite, prevue_le, motif_supplement, motif_distance, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(stage)
        .bind(&b.type_visite)
        .bind(&b.modalite)
        .bind(b.prevue_le)
        .bind(if supplement { motif.clone() } else { None })
        .bind(if remplace { motif } else { None })
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_VISITE_PLANIFIEE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage, "visite_id": id }),
        )
        .await?;
        fin(tx).await?;
        Ok(id)
    }

    /// Enregistre le compte rendu. Renvoyer le même deux fois (réseau coupé) ne change rien.
    pub async fn compte_rendu_visite_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        visite: Uuid,
        b: CompteRenduVisiteBody,
    ) -> R<()> {
        self.droits_visite(a, stage).await?;
        let compte_rendu = texte(
            Some(&b.compte_rendu),
            3000,
            "le compte rendu est trop long (3 000 caractères au plus)",
        )?
        .ok_or_else(|| refus(RefusMetier::Invalide, "écrivez le compte rendu"))?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let faite_le = b.faite_le.unwrap_or(jour);
        if faite_le > jour {
            return Err(refus(
                RefusMetier::Invalide,
                "une visite à venir ne peut pas être faite",
            ));
        }
        let v: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT statut, compte_rendu FROM ent_stage_visite
              WHERE etablissement_id = $1 AND stage_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(stage)
        .bind(visite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (statut, deja) = v.ok_or_else(introuvable)?;
        if statut == "faite" && deja.as_deref() == Some(compte_rendu.as_str()) {
            return fin(tx).await;
        }
        if statut != "prevue" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette visite est déjà faite ou annulée",
            ));
        }
        sqlx::query(
            "UPDATE ent_stage_visite SET statut = 'faite', faite_le = $3, compte_rendu = $4, presence_constatee = $5,
                    securite_ok = $6, faite_par = $7, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(visite)
        .bind(faite_le)
        .bind(compte_rendu)
        .bind(b.presence_constatee)
        .bind(b.securite_ok)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_VISITE_FAITE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage, "visite_id": visite }),
        )
        .await?;
        fin(tx).await
    }

    pub async fn remplacer_visite_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        visite: Uuid,
        b: RemplacerVisiteStageBody,
    ) -> R<()> {
        self.droits_visite(a, stage).await?;
        if !A_DISTANCE.contains(&b.modalite.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "choisissez le téléphone ou la visio",
            ));
        }
        let motif = texte(Some(&b.motif), 500, MOTIF_LONG)?.ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "dites pourquoi l'échange se fait à distance",
            )
        })?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_visite SET modalite = $4, motif_distance = $5, modifie_le = now()
              WHERE etablissement_id = $1 AND stage_id = $2 AND id = $3 AND statut = 'prevue'",
        )
        .bind(etab)
        .bind(stage)
        .bind(visite)
        .bind(&b.modalite)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(refus(
                RefusMetier::Conflit,
                "cette visite n'est plus à faire",
            ));
        }
        fin(tx).await
    }

    pub async fn annuler_visite_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        visite: Uuid,
        b: AnnulerVisiteStageBody,
    ) -> R<()> {
        self.droits_visite(a, stage).await?;
        let motif = texte(Some(&b.motif), 500, MOTIF_LONG)?.ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "dites pourquoi la visite est annulée",
            )
        })?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_visite SET statut = 'annulee', motif_annulation = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND stage_id = $2 AND id = $3 AND statut = 'prevue'",
        )
        .bind(etab)
        .bind(stage)
        .bind(visite)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(refus(
                RefusMetier::Conflit,
                "cette visite n'est plus à faire",
            ));
        }
        fin(tx).await
    }

    /// Évaluation de l'accueil par le référent (ou la direction) ; elle se corrige en la renvoyant.
    pub async fn evaluer_accueil_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: AccueilStageDto,
    ) -> R<()> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.valider {
            return Err(EntDbError::Forbidden);
        }
        if !ETATS_SUIVI.contains(&d.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "ce stage n'est pas en cours de suivi",
            ));
        }
        if [b.encadrement, b.securite, b.activites]
            .iter()
            .any(|n| !(1..=4).contains(n))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "chaque critère se note de 1 à 4",
            ));
        }
        let commentaire = texte(
            b.commentaire.as_deref(),
            1000,
            "le commentaire est trop long (1 000 caractères au plus)",
        )?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_stage_accueil_eval
                (id, etablissement_id, stage_id, encadrement, securite, activites, commentaire, evalue_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (etablissement_id, stage_id) DO UPDATE SET encadrement = EXCLUDED.encadrement,
                securite = EXCLUDED.securite, activites = EXCLUDED.activites, commentaire = EXCLUDED.commentaire,
                evalue_par = EXCLUDED.evalue_par, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(b.encadrement)
        .bind(b.securite)
        .bind(b.activites)
        .bind(commentaire)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_ACCUEIL_EVALUE,
            stage,
            a.user_id,
            serde_json::json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }
}
