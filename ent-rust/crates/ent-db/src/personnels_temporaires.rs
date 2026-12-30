//! Personnels, lot P10 : visites d'une journée (PRS-125, R-P8). Inspection, formateur, tuteur extérieur, contrôle.
//!
//! * Le droit de lire tient à l'accès, jamais au profil du compte : le visiteur ne lit que les cours ouverts, dans une liste
//!   **fermée** (cahier, progression partagée, emploi du temps, liste de la classe). Ni vie scolaire, ni santé, ni dossier.
//! * Une journée, prolongeable à cinq (borne en base) ; l'accès se ferme seul à la fin du dernier jour.
//! * L'enseignant visité est prévenu à l'ouverture, donc avant toute lecture, et voit le journal des lectures.
//! * Une progression reste privée : seule celle que l'enseignant a partagée avec le cours est lue.
//! * Chaque lecture est écrite avant d'être servie.
//!
//! Droit d'ouvrir : `acces.temporaire` (administrateur, direction), hors de l'IA.

use chrono::{Duration, NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use ent_events::types;
use ent_types::cahier_c8::CoursRefDto;
use ent_types::personnels_temporaires::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::cahier_c8::cours_de_agent;
use crate::cahier_c8_acces::{compte_personnel, lire_cours_inspection_tx};
use crate::dossier_personnes::aujourdhui_tx;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::personnels::{
    agent_du_user_tx, agent_tx, conflit, db, ecriture, introuvable, invalide, journal_tx,
    publier_tx,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const KIND_VISITE: &str = "acces.visite";
const MAX_COURS: usize = 40;
/// Une visite se prépare, elle ne s'ouvre pas pour l'année suivante.
const JOURS_A_L_AVANCE_MAX: i64 = 90;

/// Pure : état d'une visite au jour dit.
fn etat_visite(jour: NaiveDate, du: NaiveDate, au: NaiveDate, revoque: bool) -> &'static str {
    if revoque {
        "revoque"
    } else if jour < du {
        "a_venir"
    } else if jour > au {
        "termine"
    } else {
        "actif"
    }
}

fn libelle_nature(nature: &str) -> &'static str {
    match nature {
        "inspection" => "une inspection",
        "formation" => "une visite de formation",
        "tutelle_externe" => "la visite d'un tuteur extérieur",
        _ => "un contrôle",
    }
}

/// Compte rattaché à la fiche d'un agent.
async fn compte_agent_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT p.user_id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(agent)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.and_then(|(u,)| u))
}

#[derive(sqlx::FromRow)]
struct LigneVisite {
    id: Uuid,
    agent_id: Uuid,
    nature: String,
    lectures: Vec<String>,
    jour_du: NaiveDate,
    jour_au: NaiveDate,
    revoque: bool,
    visiteur: String,
    a_un_compte: bool,
    enseignant: String,
    nb_lectures: i64,
}

/// Visites, la plus récente d'abord. `visiteur` et `enseignant` restreignent à un agent ; `une` à une visite.
async fn visites_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    visiteur: Option<Uuid>,
    enseignant: Option<Uuid>,
    une: Option<Uuid>,
) -> Result<Vec<VisiteDto>, EntDbError> {
    let jour = aujourdhui_tx(&mut *conn, etab).await?;
    let lignes: Vec<LigneVisite> = sqlx::query_as(
        "SELECT x.id, x.agent_id, x.nature, x.lectures, x.jour_du, x.jour_au, x.revoque_le IS NOT NULL AS revoque,
                btrim(coalesce(pv.prenom || ' ', '') || pv.nom) AS visiteur, pv.user_id IS NOT NULL AS a_un_compte,
                btrim(coalesce(pc.prenom || ' ', '') || pc.nom) AS enseignant,
                (SELECT count(*) FROM ent_acces_temporaire_lecture l
                  WHERE l.etablissement_id = x.etablissement_id AND l.acces_id = x.id) AS nb_lectures
           FROM ent_acces_temporaire x
           JOIN ent_agent av ON av.etablissement_id = x.etablissement_id AND av.id = x.agent_id
           JOIN ent_personne pv ON pv.etablissement_id = av.etablissement_id AND pv.id = av.personne_id
           JOIN ent_agent ac ON ac.etablissement_id = x.etablissement_id AND ac.id = x.agent_concerne_id
           JOIN ent_personne pc ON pc.etablissement_id = ac.etablissement_id AND pc.id = ac.personne_id
          WHERE x.etablissement_id = $1 AND ($2::uuid IS NULL OR x.agent_id = $2)
            AND ($3::uuid IS NULL OR x.agent_concerne_id = $3) AND ($4::uuid IS NULL OR x.id = $4)
          ORDER BY x.jour_du DESC, x.cree_le DESC, x.id LIMIT 200",
    )
    .bind(etab)
    .bind(visiteur)
    .bind(enseignant)
    .bind(une)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
    let cours: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
        "SELECT ac.acces_id, c.id, c.libelle, COALESCE(cl.code, g.code, '')
           FROM ent_acces_temporaire_cours ac
           JOIN ent_cours c ON c.etablissement_id = ac.etablissement_id AND c.id = ac.cours_id
           LEFT JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id
           LEFT JOIN ent_groupe g ON g.etablissement_id = c.etablissement_id AND g.id = c.groupe_id
          WHERE ac.etablissement_id = $1 AND ac.acces_id = ANY($2) ORDER BY c.libelle, c.id",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|l| {
            let etat = etat_visite(jour, l.jour_du, l.jour_au, l.revoque);
            VisiteDto {
                cours: cours
                    .iter()
                    .filter(|c| c.0 == l.id)
                    .map(|c| CoursRefDto {
                        cours_id: c.1,
                        libelle: c.2.clone(),
                        public: c.3.clone(),
                    })
                    .collect(),
                id: l.id,
                visiteur: l.visiteur,
                visiteur_a_un_compte: l.a_un_compte,
                visiteur_agent_id: l.agent_id,
                nature: l.nature,
                enseignant: l.enseignant,
                lectures: l.lectures,
                jour_du: l.jour_du,
                jour_au: l.jour_au,
                prolongeable: matches!(etat, "a_venir" | "actif")
                    && (l.jour_au - l.jour_du).num_days() + 1 < VISITE_JOURS_MAX,
                etat: etat.into(),
                nb_lectures: l.nb_lectures,
            }
        })
        .collect())
}

async fn visite_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<VisiteDto, EntDbError> {
    visites_tx(conn, etab, None, None, Some(id))
        .await?
        .pop()
        .ok_or_else(introuvable)
}

async fn prevenir_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    visite: Uuid,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    let avis = Uuid::new_v4();
    notifier_personne(
        conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: KIND_VISITE,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "systeme",
            source_id: visite,
            cle_dedup: format!("acces:visite:{avis}"),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        avis,
        Utc::now(),
    )
    .await?;
    Ok(())
}

impl PgEnt {
    /// Ouvre une visite et prévient l'enseignant visité, dans la même transaction.
    pub async fn visite_ouvrir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &OuvrirVisiteBody,
    ) -> Result<VisiteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesTemporaire)
            .await?;
        if !NATURES_VISITE.contains(&b.nature.as_str()) {
            return Err(invalide("Nature de visite inconnue."));
        }
        let mut lectures: Vec<String> = LECTURES_VISITE
            .iter()
            .filter(|l| b.lectures.iter().any(|x| x == *l))
            .map(|l| l.to_string())
            .collect();
        lectures.dedup();
        if lectures.is_empty()
            || b.lectures
                .iter()
                .any(|l| !LECTURES_VISITE.contains(&l.as_str()))
        {
            return Err(invalide("Choisissez ce que le visiteur pourra lire."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if b.jour < jour || b.jour > jour + Duration::days(JOURS_A_L_AVANCE_MAX) {
            return Err(invalide(
                "Le jour de la visite est entre aujourd'hui et dans trois mois.",
            ));
        }
        let visiteur = agent_tx(&mut tx, etab, b.agent_id, false).await?;
        let concerne = agent_tx(&mut tx, etab, b.agent_concerne_id, false).await?;
        if visiteur.fusionne_dans_agent_id.is_some() || concerne.fusionne_dans_agent_id.is_some() {
            return Err(conflit("Cette fiche est fusionnée dans une autre."));
        }
        if visiteur.personne_id == concerne.personne_id {
            return Err(invalide(
                "Le visiteur et l'enseignant visité sont la même personne.",
            ));
        }
        // On n'ouvre pas une visite à soi-même.
        if let Some(u) = compte_agent_tx(&mut tx, etab, b.agent_id).await? {
            if crate::individu::meme_individu(&mut tx, etab, u, actor).await? {
                return Err(EntDbError::Forbidden);
            }
            if compte_personnel(&mut tx, etab, u).await? == Some(false) {
                return Err(invalide(
                    "Un élève ou un responsable ne peut pas recevoir une visite.",
                ));
            }
        }
        let compte_concerne = compte_agent_tx(&mut tx, etab, b.agent_concerne_id).await?;
        // Un compte absent ne correspond à aucun service : l'identifiant nul n'est celui de personne.
        let siens = cours_de_agent(
            &mut tx,
            etab,
            b.agent_concerne_id,
            compte_concerne.unwrap_or(Uuid::nil()),
            b.jour,
            b.jour,
        )
        .await?;
        let cours = if b.cours_ids.is_empty() {
            siens
        } else {
            if b.cours_ids.iter().any(|c| !siens.contains(c)) {
                return Err(invalide(
                    "Un des cours n'est pas un cours de l'enseignant visité.",
                ));
            }
            siens
                .into_iter()
                .filter(|c| b.cours_ids.contains(c))
                .collect()
        };
        if cours.is_empty() {
            return Err(conflit("Cet enseignant n'a aucun cours ce jour-là."));
        }
        if cours.len() > MAX_COURS {
            return Err(invalide(
                "Quarante cours au plus : choisissez ceux de la visite.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_acces_temporaire
                (id, etablissement_id, agent_id, nature, agent_concerne_id, lectures, jour_du, jour_au, ouvert_par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.agent_id)
        .bind(&b.nature)
        .bind(b.agent_concerne_id)
        .bind(&lectures)
        .bind(b.jour)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        sqlx::query(
            "INSERT INTO ent_acces_temporaire_cours (etablissement_id, acces_id, cours_id) SELECT $1, $2, c FROM unnest($3::uuid[]) AS c",
        )
        .bind(etab)
        .bind(id)
        .bind(&cours)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let dto = visite_tx(&mut tx, etab, id).await?;
        if let Some(u) = compte_concerne {
            let mut corps = format!(
                "La direction a prévu {} le {}. Le visiteur pourra lire, ce jour-là seulement, ce qui est indiqué dans « Visites ».",
                libelle_nature(&b.nature),
                b.jour.format("%d/%m/%Y")
            );
            if lectures.iter().any(|l| l == "progression") {
                corps.push_str(" Vos progressions restent privées, sauf celles que vous avez partagées avec le cours.");
            }
            prevenir_tx(
                &mut tx,
                etab,
                u,
                id,
                "Une visite est prévue dans votre classe",
                &corps,
            )
            .await?;
        }
        self.visite_noter_tx(
            &mut tx,
            etab,
            actor,
            &dto,
            b.agent_id,
            "acces_visite_ouvert",
            "Accès de visite ouvert",
            types::ACCES_TEMPORAIRE_OUVERT,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    #[allow(clippy::too_many_arguments)]
    async fn visite_noter_tx(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        v: &VisiteDto,
        agent: Uuid,
        action: &str,
        libelle: &str,
        evenement: &'static str,
    ) -> Result<(), EntDbError> {
        let p = json!({ "acces_id": v.id, "agent_id": agent, "nature": v.nature, "lectures": v.lectures,
                        "cours": v.cours.len(), "jour_du": v.jour_du, "jour_au": v.jour_au });
        journal_tx(&mut *conn, etab, action, libelle, p.clone(), actor).await?;
        publier_tx(&mut *conn, etab, evenement, agent, p, actor).await
    }

    /// Un jour de plus, cinq au total.
    pub async fn visite_prolonger_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<VisiteDto, EntDbError> {
        self.visite_changer(etab, actor, role, id, true).await
    }

    /// Met fin à la visite : effet immédiat, la trace reste.
    pub async fn visite_revoquer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<VisiteDto, EntDbError> {
        self.visite_changer(etab, actor, role, id, false).await
    }

    async fn visite_changer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        prolonger: bool,
    ) -> Result<VisiteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesTemporaire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT agent_id, agent_concerne_id FROM ent_acces_temporaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((agent, concerne)) = r else {
            return Err(introuvable());
        };
        // Le visiteur ne prolonge pas sa propre visite.
        if let (true, Some(u)) = (prolonger, compte_agent_tx(&mut tx, etab, agent).await?) {
            if crate::individu::meme_individu(&mut tx, etab, u, actor).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        let avant = visite_tx(&mut tx, etab, id).await?;
        if !matches!(avant.etat.as_str(), "a_venir" | "actif") {
            return Err(conflit("Cette visite est terminée : ouvrez-en une autre."));
        }
        let (sql, action, libelle, evenement) = if prolonger {
            if !avant.prolongeable {
                return Err(conflit("Cinq jours au plus : ouvrez une autre visite."));
            }
            (
                "UPDATE ent_acces_temporaire SET jour_au = jour_au + 1 WHERE etablissement_id = $1 AND id = $2 AND $3::uuid IS NOT NULL",
                "acces_visite_prolonge",
                "Accès de visite prolongé d'un jour",
                types::ACCES_TEMPORAIRE_PROLONGE,
            )
        } else {
            (
                "UPDATE ent_acces_temporaire SET revoque_le = now(), revoque_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2",
                "acces_visite_clos",
                "Accès de visite clos",
                types::ACCES_TEMPORAIRE_CLOS,
            )
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        let dto = visite_tx(&mut tx, etab, id).await?;
        if let Some(u) = compte_agent_tx(&mut tx, etab, concerne).await? {
            let (titre, corps) = if prolonger {
                (
                    "La visite prévue dans votre classe est prolongée",
                    format!(
                        "L'accès du visiteur dure maintenant jusqu'au {}.",
                        dto.jour_au.format("%d/%m/%Y")
                    ),
                )
            } else {
                (
                    "La visite prévue dans votre classe est close",
                    "Le visiteur ne peut plus rien lire.".to_string(),
                )
            };
            prevenir_tx(&mut tx, etab, u, id, titre, &corps).await?;
        }
        self.visite_noter_tx(
            &mut tx, etab, actor, &dto, agent, action, libelle, evenement,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Visites : toutes pour qui les ouvre, celles qui le concernent pour l'enseignant visité.
    pub async fn visites_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<VisiteDto>, EntDbError> {
        let toutes = self
            .a_action_etablissement(etab, actor, role, Action::AccesTemporaire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if toutes {
            return visites_tx(&mut tx, etab, None, None, None).await;
        }
        match agent_du_user_tx(&mut tx, etab, actor).await? {
            Some(a) => visites_tx(&mut tx, etab, None, Some(a), None).await,
            None => Ok(Vec::new()),
        }
    }

    /// Visites dont l'appelant est le visiteur.
    pub async fn mes_visites(&self, etab: Uuid, actor: Uuid) -> Result<Vec<VisiteDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match agent_du_user_tx(&mut tx, etab, actor).await? {
            Some(a) => visites_tx(&mut tx, etab, Some(a), None, None).await,
            None => Ok(Vec::new()),
        }
    }

    /// Lectures faites pendant une visite : direction et enseignant visité. 404 sinon, sans révéler la visite.
    pub async fn visite_journal_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<VisiteLectureDto>, EntDbError> {
        let toutes = self
            .a_action_etablissement(etab, actor, role, Action::AccesTemporaire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !toutes {
            let moi = agent_du_user_tx(&mut tx, etab, actor)
                .await?
                .ok_or_else(introuvable)?;
            if visites_tx(&mut tx, etab, None, Some(moi), Some(id))
                .await?
                .is_empty()
            {
                return Err(introuvable());
            }
        } else {
            visite_tx(&mut tx, etab, id).await?;
        }
        let l: Vec<(chrono::DateTime<Utc>, String, String)> = sqlx::query_as(
            "SELECT l.lu_le, l.lecture, c.libelle FROM ent_acces_temporaire_lecture l
               JOIN ent_cours c ON c.etablissement_id = l.etablissement_id AND c.id = l.cours_id
              WHERE l.etablissement_id = $1 AND l.acces_id = $2 ORDER BY l.lu_le DESC, l.id LIMIT 500",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(le, lecture, cours)| VisiteLectureDto { le, lecture, cours })
            .collect())
    }

    /// Le visiteur lit un cours. Accès à venir, terminé, clos, d'un autre, cours ou lecture hors de l'accès : 403.
    pub async fn visite_lire(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        cours: Uuid,
        lecture: &str,
    ) -> Result<ContenuVisiteDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        // `FOR SHARE` : une clôture au même instant précède la lecture, ou attend sa fin.
        let r: Option<(NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT x.jour_du, x.jour_au FROM ent_acces_temporaire x
               JOIN ent_agent a ON a.etablissement_id = x.etablissement_id AND a.id = x.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
               JOIN ent_acces_temporaire_cours c ON c.etablissement_id = x.etablissement_id AND c.acces_id = x.id
              WHERE x.etablissement_id = $1 AND x.id = $2 AND p.user_id = $3 AND c.cours_id = $4 AND $5 = ANY(x.lectures)
                AND x.revoque_le IS NULL AND $6 BETWEEN x.jour_du AND x.jour_au
              FOR SHARE OF x",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(cours)
        .bind(lecture)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((du, au)) = r else {
            return Err(EntDbError::Forbidden);
        };
        // L'appartenance se revérifie à chaque lecture : un compte devenu parent ou élève ne lit plus rien.
        if compte_personnel(&mut tx, etab, actor).await? != Some(true) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "INSERT INTO ent_acces_temporaire_lecture (id, etablissement_id, acces_id, lecture, cours_id) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(lecture)
        .bind(cours)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let mut contenu = ContenuVisiteDto {
            lecture: lecture.to_string(),
            ..Default::default()
        };
        match lecture {
            "cahier" => {
                let (rentree,): (NaiveDate,) = sqlx::query_as(
                    "SELECT an.date_debut FROM ent_cours c
                       JOIN ent_annee_scolaire an ON an.etablissement_id = c.etablissement_id AND an.id = c.annee_id
                      WHERE c.etablissement_id = $1 AND c.id = $2",
                )
                .bind(etab)
                .bind(cours)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                (contenu.entrees, contenu.travaux) =
                    lire_cours_inspection_tx(&mut tx, etab, cours, rentree, jour).await?;
            }
            "progression" => {
                let l: Vec<(String, String, String, i16)> = sqlx::query_as(
                    "SELECT p.titre, e.titre, e.notions, e.duree_seances
                       FROM ent_cdt_progression p
                       JOIN ent_cdt_progression_etape e ON e.etablissement_id = p.etablissement_id AND e.progression_id = p.id
                      WHERE p.etablissement_id = $1 AND p.archivee_le IS NULL
                        AND EXISTS (SELECT 1 FROM ent_cdt_progression_partage s
                                     WHERE s.etablissement_id = p.etablissement_id AND s.progression_id = p.id
                                       AND s.cours_id = $2 AND s.jusqu_au IS NULL)
                      ORDER BY p.titre, p.id, e.ordre",
                )
                .bind(etab)
                .bind(cours)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                contenu.etapes = l
                    .into_iter()
                    .map(
                        |(progression, titre, notions, duree_seances)| EtapeVisiteDto {
                            progression,
                            titre,
                            notions,
                            duree_seances,
                        },
                    )
                    .collect();
            }
            "edt" => {
                let l: Vec<(NaiveDate, NaiveTime, NaiveTime, Option<String>, String)> = sqlx::query_as(
                    "SELECT jour, heure_debut, heure_fin, salle, statut FROM ent_edt_seance
                      WHERE etablissement_id = $1 AND cours_id = $2 AND jour BETWEEN $3 AND $4 AND retiree_le IS NULL
                      ORDER BY jour, heure_debut, id",
                )
                .bind(etab)
                .bind(cours)
                .bind(du)
                .bind(au)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                contenu.seances = l
                    .into_iter()
                    .map(
                        |(jour, heure_debut, heure_fin, salle, statut)| SeanceVisiteDto {
                            jour,
                            heure_debut,
                            heure_fin,
                            salle,
                            statut,
                        },
                    )
                    .collect();
            }
            _ => {
                let l: Vec<(String, String)> = sqlx::query_as(
                    "SELECT e.nom, e.prenom FROM ent_eleve e
                      WHERE e.etablissement_id = $1
                        AND e.id IN (SELECT p.eleve_id FROM ent_public_cours_jour($1, $3, $2, NULL, NULL, false) p)
                      ORDER BY e.nom, e.prenom, e.id",
                )
                .bind(etab)
                .bind(cours)
                .bind(jour)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                contenu.eleves = l
                    .into_iter()
                    .map(|(nom, prenom)| EleveVisiteDto { nom, prenom })
                    .collect();
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(contenu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_visite_se_ferme_seule_a_la_fin_du_dernier_jour() {
        let j = |d| NaiveDate::from_ymd_opt(2026, 3, d).expect("date");
        for (jour, revoque, etat) in [
            (9, false, "a_venir"),
            (10, false, "actif"),
            (11, false, "actif"),
            (12, false, "termine"),
            (10, true, "revoque"),
        ] {
            assert_eq!(etat_visite(j(jour), j(10), j(11), revoque), etat, "{jour}");
        }
    }
}
