//! Socle 23, lot B11 : **livret scolaire du lycée** (`23_BULLETINS.md` §11 et §17.12). Migration 6946.
//!
//! * Le professeur rédige l'appréciation annuelle de ses élèves de première et de terminale ; chaque version est gardée.
//! * La vie scolaire saisit les engagements ; le conseil arrête l'avis pour l'examen (`cns_examen`, lu ici).
//! * Le chef d'établissement vise l'avis : le visa porte sur un avis précis et tombe si l'avis change. Après le visa,
//!   les appréciations de l'élève sont figées.
//! * L'élève (et ses responsables tant qu'il est mineur) ne voit l'avis qu'une fois visé, et peut demander une explication.
//! * La déclaration officielle attend la démarche éditeur (D-2) : ici, seulement une aide à la saisie, jamais pour un
//!   professeur.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_types::lsl::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::evaluations_v16::{classe_periode_tx, niveau_bac};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::voyages::champ_csv;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn texte_borne(t: &str, min: usize, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = t.trim();
    if t.chars().count() < min || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

/// Première ou terminale, toutes voies (le CAP n'a pas de livret) ; `niveau_bac` écarte la voie professionnelle.
pub(crate) fn niveau_lsl(code: &str, libelle: &str) -> Option<&'static str> {
    if let Some(n) = niveau_bac(code, libelle) {
        return Some(n);
    }
    let l = libelle.trim().to_lowercase();
    if l.split(|x: char| !x.is_alphanumeric()).any(|m| m == "cap") {
        return None;
    }
    let debut = l.split(|x: char| !x.is_alphanumeric()).next().unwrap_or("");
    match debut {
        "1re" | "1ère" | "1ere" | "première" | "premiere" => Some("premiere"),
        "terminale" | "tle" => Some("terminale"),
        _ => None,
    }
}

struct Annee {
    id: Uuid,
    jour: NaiveDate,
}

#[derive(sqlx::FromRow)]
struct EleveLigne {
    id: Uuid,
    nom: String,
    prenom: String,
}

async fn annee_tx(conn: &mut PgConnection, etab: Uuid) -> Result<Annee, EntDbError> {
    let l: Option<(Uuid, NaiveDate)> = sqlx::query_as(
        "SELECT id, LEAST(ent_aujourdhui_etab($1), date_fin) FROM public.ent_annee_scolaire
          WHERE etablissement_id = $1 AND date_debut <= ent_aujourdhui_etab($1)
          ORDER BY date_debut DESC LIMIT 1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (id, jour) = l.ok_or_else(|| refus("aucune année scolaire en cours"))?;
    Ok(Annee { id, jour })
}

/// Classes de première et terminale de l'année : (classe, libellé, niveau).
async fn classes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    a: &Annee,
) -> Result<Vec<LslClasseDto>, EntDbError> {
    let l: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT c.id, c.libelle, n.code, n.libelle FROM public.ent_classe c
           LEFT JOIN public.ent_mef m ON m.id = c.mef_id AND m.etablissement_id = c.etablissement_id
           JOIN public.ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = COALESCE(c.niveau_id, m.niveau_id)
          WHERE c.etablissement_id = $1 AND c.annee_id = $2 ORDER BY c.libelle",
    )
    .bind(etab)
    .bind(a.id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .filter_map(|(classe_id, libelle, code, niveau)| {
            niveau_lsl(&code, &niveau).map(|n| LslClasseDto {
                classe_id,
                libelle,
                niveau: n.to_string(),
            })
        })
        .collect())
}

async fn eleves_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: Uuid,
    a: &Annee,
) -> Result<Vec<EleveLigne>, EntDbError> {
    sqlx::query_as(
        "SELECT DISTINCT e.id, e.nom, e.prenom FROM public.ent_affectation f
           JOIN public.ent_eleve e ON e.id = f.eleve_id AND e.etablissement_id = f.etablissement_id
          WHERE f.etablissement_id = $1 AND f.classe_id = $2 AND f.date_debut <= $3
            AND (f.date_fin IS NULL OR f.date_fin >= $3)
          ORDER BY e.nom, e.prenom, e.id",
    )
    .bind(etab)
    .bind(classe)
    .bind(a.jour)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Classe de l'élève au jour, si elle est concernée par le livret.
async fn classe_eleve_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    a: &Annee,
) -> Result<Option<LslClasseDto>, EntDbError> {
    let classe: Option<Uuid> = sqlx::query_scalar(
        "SELECT classe_id FROM public.ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL
            AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3) ORDER BY date_debut DESC, id LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(a.jour)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(match classe {
        Some(c) => classes_tx(conn, etab, a)
            .await?
            .into_iter()
            .find(|x| x.classe_id == c),
        None => None,
    })
}

/// Enseignements suivis par l'élève : (cours, matière).
async fn suivis_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    a: &Annee,
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT co.id, mt.libelle FROM public.ent_cours co
           JOIN public.ent_matiere mt ON mt.id = co.matiere_id AND mt.etablissement_id = co.etablissement_id
           LEFT JOIN public.ent_offre_enseignement o ON o.id = co.offre_id AND o.etablissement_id = co.etablissement_id
          WHERE co.etablissement_id = $1 AND co.annee_id = $2
            AND COALESCE(o.modalite, 'commun') NOT IN ('dispositif', 'accompagnement', 'autre')
            AND EXISTS (SELECT 1 FROM public.ent_public_cours_jour($1, $3, co.id, NULL, $4))
          ORDER BY mt.libelle, co.id",
    )
    .bind(etab)
    .bind(a.id)
    .bind(a.jour)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Dernier avis arrêté par un conseil de l'année : (examen, avis).
async fn avis_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: Uuid,
) -> Result<Option<(Uuid, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT x.id, x.avis_examen FROM public.cns_examen x
           JOIN public.cns_conseil c ON c.id = x.conseil_id AND c.etablissement_id = x.etablissement_id
           JOIN public.ent_periode p ON p.id = c.periode_id AND p.etablissement_id = c.etablissement_id
          WHERE x.etablissement_id = $1 AND x.eleve_id = $2 AND p.annee_id = $3 AND x.etat = 'arrete' AND x.avis_examen IS NOT NULL
          ORDER BY c.debut DESC, x.id LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

async fn visa_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: Uuid,
) -> Result<Option<(Uuid, String, DateTime<Utc>)>, EntDbError> {
    sqlx::query_as(
        "SELECT examen_id, avis_examen, vise_le FROM public.lsl_visa WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

/// Le visa vaut-il pour l'avis en cours ?
fn visa_en_cours(
    avis: &Option<(Uuid, String)>,
    visa: &Option<(Uuid, String, DateTime<Utc>)>,
) -> bool {
    matches!((avis, visa), (Some((x, a)), Some((vx, va, _))) if x == vx && a == va)
}

async fn engagements_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: Uuid,
) -> Result<Vec<LslEngagementDto>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, libelle FROM public.lsl_engagement WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3
            AND retire_le IS NULL ORDER BY cree_le, id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle)| LslEngagementDto { id, libelle })
        .collect())
}

async fn demandes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: Uuid,
    demandeur: Option<Uuid>,
) -> Result<Vec<LslDemandeDto>, EntDbError> {
    let l: Vec<(Uuid, String, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT id, message, demandee_le, reponse FROM public.lsl_demande_explication
          WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND ($4::uuid IS NULL OR demandeur_user_id = $4)
          ORDER BY demandee_le, id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .bind(demandeur)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, message, demandee_le, reponse)| LslDemandeDto {
            id,
            message,
            demandee_le,
            reponse,
        })
        .collect())
}

/// Comptes rattachés à l'élève pour le livret : lui-même, et ses responsables tant qu'il est mineur, si la rubrique
/// « notes » leur est ouverte (interdiction, accès fermé ou droit retiré : rien, comme pour les bulletins).
async fn mes_eleves_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    role: &str,
) -> Result<Vec<EleveLigne>, EntDbError> {
    let filtre = match Role::parse(role) {
        Some(Role::Eleve) => "e.id IN (SELECT eleve_id FROM public.ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)",
        Some(Role::Parent) => "e.id IN (SELECT eleve_id FROM public.ent_eleve_lien_rubrique WHERE rubrique = 'notes' AND etablissement_id = $1 AND user_id = $2 AND autorite_parentale)
            AND NOT coalesce(e.date_naissance IS NOT NULL AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)), false)",
        _ => return Err(EntDbError::Forbidden),
    };
    sqlx::query_as(&format!(
        "SELECT e.id, e.nom, e.prenom FROM public.ent_eleve e WHERE e.etablissement_id = $1 AND {filtre} ORDER BY e.prenom, e.id"
    ))
    .bind(etab)
    .bind(acteur)
    .fetch_all(conn)
    .await
    .map_err(db)
}

struct DroitsSuivi {
    controle: bool,
    viser: bool,
    engagements: bool,
    exporter: bool,
}

impl PgEnt {
    async fn lsl_droits(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
        jour: NaiveDate,
    ) -> Result<DroitsSuivi, EntDbError> {
        Self::exiger_staff(role)?;
        let viser = self
            .a_action_etablissement(etab, acteur, role, Action::LslViser)
            .await?;
        let exporter = self
            .a_action_etablissement(etab, acteur, role, Action::ExportsOfficiels)
            .await?;
        let engagements = self
            .a_action_etablissement(etab, acteur, role, Action::LslEngagements)
            .await?;
        let pp: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.ent_service_enseignement s
                              JOIN public.ent_annee_scolaire y ON y.id = s.annee_id AND y.etablissement_id = s.etablissement_id
                             WHERE s.etablissement_id = $1 AND s.prof_user_id = $2 AND s.classe_id = $3 AND s.professeur_principal
                               AND y.date_debut <= $4 AND y.date_fin >= $4 AND s.etat <> 'annule'
                               AND (s.du IS NULL OR s.du <= $4) AND (s.au IS NULL OR s.au >= $4))",
        )
        .bind(etab)
        .bind(acteur)
        .bind(classe)
        .bind(jour)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        let controle = viser || exporter || pp;
        if !controle && !engagements {
            return Err(EntDbError::Forbidden);
        }
        Ok(DroitsSuivi {
            controle,
            viser,
            engagements,
            exporter,
        })
    }

    /// Cours du professeur dont le public compte des élèves de première ou de terminale.
    pub async fn lsl_mes_cours_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LslCoursDto>, EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::LslSaisir)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        let cours: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT co.id, co.libelle FROM public.ent_cours co
               LEFT JOIN public.ent_offre_enseignement o ON o.id = co.offre_id AND o.etablissement_id = co.etablissement_id
              WHERE co.etablissement_id = $1 AND co.annee_id = $2 AND co.matiere_id IS NOT NULL
                AND COALESCE(o.modalite, 'commun') NOT IN ('dispositif', 'accompagnement', 'autre')
                AND ent_prof_sur_cours($1, co.id, $3, $4, true)
              ORDER BY co.libelle, co.id",
        )
        .bind(etab)
        .bind(a.id)
        .bind(acteur)
        .bind(a.jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let classes: HashMap<Uuid, String> = classes_tx(&mut tx, etab, &a)
            .await?
            .into_iter()
            .map(|c| (c.classe_id, c.libelle))
            .collect();
        let mut sortie = Vec::new();
        for (cours_id, libelle) in cours {
            type Ligne = (
                Uuid,
                String,
                String,
                Uuid,
                Option<String>,
                Option<String>,
                Option<i32>,
            );
            let l: Vec<Ligne> = sqlx::query_as(
                "SELECT DISTINCT e.id, e.nom, e.prenom, f.classe_id, x.texte, x.etat, x.version
                   FROM public.ent_public_cours_jour($1, $2, $3) p
                   JOIN public.ent_eleve e ON e.id = p.eleve_id AND e.etablissement_id = $1
                   JOIN public.ent_affectation f ON f.etablissement_id = $1 AND f.eleve_id = e.id AND f.classe_id IS NOT NULL
                        AND f.date_debut <= $2 AND (f.date_fin IS NULL OR f.date_fin >= $2)
                   LEFT JOIN public.lsl_appreciation_annuelle x ON x.etablissement_id = $1 AND x.eleve_id = e.id AND x.cours_id = $3
                  ORDER BY e.nom, e.prenom, e.id",
            )
            .bind(etab)
            .bind(a.jour)
            .bind(cours_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let eleves: Vec<LslAppreciationDto> = l
                .into_iter()
                .filter_map(|(eleve_id, nom, prenom, classe, texte, etat, version)| {
                    classes.get(&classe).map(|c| LslAppreciationDto {
                        eleve_id,
                        nom,
                        prenom,
                        classe: c.clone(),
                        texte,
                        etat,
                        version: version.unwrap_or(0),
                    })
                })
                .collect();
            if !eleves.is_empty() {
                sortie.push(LslCoursDto {
                    cours_id,
                    libelle,
                    eleves,
                });
            }
        }
        tx.commit().await.map_err(db)?;
        // Les fiches masquées à ce compte ne paraissent pas.
        let ids: Vec<Uuid> = sortie
            .iter()
            .flat_map(|c| c.eleves.iter().map(|e| e.eleve_id))
            .collect();
        let caches = self.eva_v16_caches(etab, acteur, role, &ids).await?;
        for c in &mut sortie {
            c.eleves.retain(|e| !caches.contains(&e.eleve_id));
        }
        sortie.retain(|c| !c.eleves.is_empty());
        Ok(sortie)
    }

    /// Une fiche masquée à ce compte est introuvable, en lecture comme en écriture.
    async fn lsl_eleve_visible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        if self
            .eva_v16_caches(etab, acteur, role, &[eleve])
            .await?
            .contains(&eleve)
        {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Enregistre une appréciation annuelle (brouillon ou validée). Refusé après le visa.
    pub async fn lsl_appreciation_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        s: LslAppreciationSaisieDto,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::LslSaisir)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.lsl_eleve_visible(etab, acteur, role, s.eleve_id)
            .await?;
        let texte = texte_borne(
            &s.texte,
            1,
            600,
            "appréciation de 1 à 600 caractères requise",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        let matiere: Option<Uuid> = sqlx::query_scalar(
            "SELECT co.matiere_id FROM public.ent_cours co WHERE co.etablissement_id = $1 AND co.id = $2 AND co.annee_id = $3
                AND co.matiere_id IS NOT NULL AND ent_prof_sur_cours($1, co.id, $4, $5, true)
                AND EXISTS (SELECT 1 FROM public.ent_public_cours_jour($1, $5, co.id, NULL, $6))",
        )
        .bind(etab)
        .bind(s.cours_id)
        .bind(a.id)
        .bind(acteur)
        .bind(a.jour)
        .bind(s.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let matiere = matiere.ok_or(EntDbError::Forbidden)?;
        if classe_eleve_tx(&mut tx, etab, s.eleve_id, &a)
            .await?
            .is_none()
        {
            return Err(refus(
                "le livret ne concerne que la première et la terminale",
            ));
        }
        // Verrou sur l'élève : un visa et une saisie ne se croisent pas.
        sqlx::query("SELECT id FROM public.ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab)
            .bind(s.eleve_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let avis = avis_tx(&mut tx, etab, s.eleve_id, a.id).await?;
        let visa = visa_tx(&mut tx, etab, s.eleve_id, a.id).await?;
        if visa_en_cours(&avis, &visa) {
            return Err(conflit(
                "le livret de cet élève est visé : les appréciations sont figées",
            ));
        }
        let actuelle: Option<(Uuid, i32)> = sqlx::query_as(
            "SELECT id, version FROM public.lsl_appreciation_annuelle WHERE etablissement_id = $1 AND eleve_id = $2 AND cours_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(s.eleve_id)
        .bind(s.cours_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if actuelle.map_or(0, |x| x.1) != s.version {
            return Err(conflit(
                "l'appréciation a changé entre-temps : rechargez la page",
            ));
        }
        let etat = if s.valider { "validee" } else { "brouillon" };
        let (id, version) = match actuelle {
            Some((id, v)) => {
                sqlx::query(
                    "UPDATE public.lsl_appreciation_annuelle SET texte = $3, etat = $4, auteur_user_id = $5, version = $6, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&texte)
                .bind(etat)
                .bind(acteur)
                .bind(v + 1)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (id, v + 1)
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO public.lsl_appreciation_annuelle (id, etablissement_id, eleve_id, annee_id, cours_id, matiere_id, texte, etat, auteur_user_id)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                )
                .bind(id)
                .bind(etab)
                .bind(s.eleve_id)
                .bind(a.id)
                .bind(s.cours_id)
                .bind(matiere)
                .bind(&texte)
                .bind(etat)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (id, 1)
            }
        };
        sqlx::query(
            "INSERT INTO public.lsl_appreciation_historique (id, etablissement_id, appreciation_id, version, texte, etat, par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(version)
        .bind(&texte)
        .bind(etat)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Classes de première et terminale que le compte peut suivre.
    pub async fn lsl_classes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LslClasseDto>, EntDbError> {
        Self::exiger_staff(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        let mut sortie = Vec::new();
        for c in classes_tx(&mut tx, etab, &a).await? {
            match self
                .lsl_droits(&mut tx, etab, acteur, role, c.classe_id, a.jour)
                .await
            {
                Ok(_) => sortie.push(c),
                Err(EntDbError::Forbidden) => {}
                Err(e) => return Err(e),
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    /// État du livret d'une classe (pré-contrôle). Sans droit de contrôle, seuls les engagements sont rendus.
    pub async fn lsl_suivi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<LslSuiviDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        let droits = self
            .lsl_droits(&mut tx, etab, acteur, role, classe, a.jour)
            .await?;
        let c = classes_tx(&mut tx, etab, &a)
            .await?
            .into_iter()
            .find(|c| c.classe_id == classe)
            .ok_or_else(introuvable)?;
        // Moyennes annuelles : même règle que le contrôle du baccalauréat (V16), voies générale et technologique.
        let mut moyennes: HashMap<Uuid, Vec<String>> = HashMap::new();
        let periode: Option<Uuid> = sqlx::query_scalar(
            "SELECT p.id FROM public.ent_periode p WHERE p.etablissement_id = $1 AND p.annee_id = $2
                AND p.periodisation_id = ent_periodisation_pour_classe($1, $3) ORDER BY p.date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(a.id)
        .bind(classe)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let gt: Option<(String, String)> = sqlx::query_as(
            "SELECT n.code, n.libelle FROM public.ent_classe c
               LEFT JOIN public.ent_mef m ON m.id = c.mef_id AND m.etablissement_id = c.etablissement_id
               JOIN public.ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = COALESCE(c.niveau_id, m.niveau_id)
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(classe)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if droits.controle && gt.is_some_and(|(code, lib)| niveau_bac(&code, &lib).is_some()) {
            if let Some(periode) = periode {
                let cp = classe_periode_tx(&mut tx, etab, periode, classe).await?;
                for m in Self::eva_v16_manques_bac_tx(&mut tx, etab, &cp).await? {
                    moyennes.entry(m.eleve_id).or_default().push(m.matiere);
                }
            }
        }
        let mut eleves = Vec::new();
        for e in eleves_tx(&mut tx, etab, classe, &a).await? {
            let engagements = engagements_tx(&mut tx, etab, e.id, a.id).await?;
            let mut ligne = LslEleveDto {
                eleve_id: e.id,
                nom: e.nom,
                prenom: e.prenom,
                moyennes_manquantes: moyennes.remove(&e.id).unwrap_or_default(),
                appreciations_manquantes: Vec::new(),
                avis: None,
                vise: false,
                a_revoir: false,
                engagements,
                demandes: Vec::new(),
            };
            if droits.controle {
                let validees: HashSet<Uuid> = sqlx::query_scalar(
                    "SELECT cours_id FROM public.lsl_appreciation_annuelle WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND etat = 'validee'",
                )
                .bind(etab)
                .bind(e.id)
                .bind(a.id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .collect();
                ligne.appreciations_manquantes = suivis_tx(&mut tx, etab, e.id, &a)
                    .await?
                    .into_iter()
                    .filter(|(cours, _)| !validees.contains(cours))
                    .map(|(_, matiere)| matiere)
                    .collect();
                let avis = avis_tx(&mut tx, etab, e.id, a.id).await?;
                let visa = visa_tx(&mut tx, etab, e.id, a.id).await?;
                ligne.vise = visa_en_cours(&avis, &visa);
                ligne.a_revoir = visa.is_some() && !ligne.vise;
                ligne.avis = avis.map(|(_, v)| v);
                ligne.demandes = demandes_tx(&mut tx, etab, e.id, a.id, None).await?;
            }
            eleves.push(ligne);
        }
        tx.commit().await.map_err(db)?;
        // Les fiches masquées à ce compte ne paraissent pas.
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.eleve_id).collect();
        let caches = self.eva_v16_caches(etab, acteur, role, &ids).await?;
        eleves.retain(|e| !caches.contains(&e.eleve_id));
        Ok(LslSuiviDto {
            classe_id: classe,
            libelle: c.libelle,
            avis_attendu: c.niveau == "terminale",
            controle: droits.controle,
            peut_viser: droits.viser,
            peut_engagements: droits.engagements,
            peut_exporter: droits.exporter,
            eleves,
        })
    }

    pub async fn lsl_engagement_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        libelle: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::LslEngagements)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.lsl_eleve_visible(etab, acteur, role, eleve).await?;
        let libelle = texte_borne(libelle, 2, 200, "engagement de 2 à 200 caractères requis")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        if classe_eleve_tx(&mut tx, etab, eleve, &a).await?.is_none() {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO public.lsl_engagement (id, etablissement_id, eleve_id, annee_id, libelle, saisi_par) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(a.id)
        .bind(libelle)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Retire un engagement (la ligne reste, datée et signée).
    pub async fn lsl_engagement_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        engagement: Uuid,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::LslEngagements)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE public.lsl_engagement SET retire_par = $3, retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(engagement)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Visa du chef d'établissement sur l'avis pour l'examen qu'il a sous les yeux.
    pub async fn lsl_viser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        avis_lu: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::LslViser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.lsl_eleve_visible(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        if classe_eleve_tx(&mut tx, etab, eleve, &a).await?.is_none() {
            return Err(introuvable());
        }
        sqlx::query("SELECT id FROM public.ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (examen, avis) = avis_tx(&mut tx, etab, eleve, a.id)
            .await?
            .ok_or_else(|| conflit("le conseil n'a pas encore arrêté d'avis pour cet élève"))?;
        if avis != avis_lu {
            return Err(conflit("l'avis a changé : relisez-le avant de viser"));
        }
        sqlx::query(
            "INSERT INTO public.lsl_visa (id, etablissement_id, eleve_id, annee_id, examen_id, avis_examen, vise_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, eleve_id, annee_id) DO UPDATE
                SET examen_id = EXCLUDED.examen_id, avis_examen = EXCLUDED.avis_examen, vise_par = EXCLUDED.vise_par,
                    vise_le = now(), version = lsl_visa.version + 1",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(a.id)
        .bind(examen)
        .bind(avis)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Ce que l'élève ou le responsable d'un mineur voit de son livret.
    pub async fn lsl_moi_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LslMoiDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        let mut sortie = Vec::new();
        for e in mes_eleves_tx(&mut tx, etab, acteur, role).await? {
            if classe_eleve_tx(&mut tx, etab, e.id, &a).await?.is_none() {
                continue;
            }
            let avis = avis_tx(&mut tx, etab, e.id, a.id).await?;
            let visa = visa_tx(&mut tx, etab, e.id, a.id).await?;
            let vise = visa_en_cours(&avis, &visa);
            sortie.push(LslMoiDto {
                eleve_id: e.id,
                nom: e.nom,
                prenom: e.prenom,
                avis: avis.filter(|_| vise).map(|(_, v)| v),
                vise_le: visa.filter(|_| vise).map(|(_, _, le)| le),
                engagements: engagements_tx(&mut tx, etab, e.id, a.id)
                    .await?
                    .into_iter()
                    .map(|x| x.libelle)
                    .collect(),
                demandes: demandes_tx(&mut tx, etab, e.id, a.id, Some(acteur)).await?,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    /// Demande d'explication sur l'avis, une seule en attente par demandeur.
    pub async fn lsl_demander_explication_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        message: &str,
    ) -> Result<(), EntDbError> {
        let message = texte_borne(message, 3, 800, "message de 3 à 800 caractères requis")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        if !mes_eleves_tx(&mut tx, etab, acteur, role)
            .await?
            .iter()
            .any(|e| e.id == eleve)
        {
            return Err(introuvable());
        }
        sqlx::query("SELECT id FROM public.ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let avis = avis_tx(&mut tx, etab, eleve, a.id).await?;
        let visa = visa_tx(&mut tx, etab, eleve, a.id).await?;
        if !visa_en_cours(&avis, &visa) {
            return Err(conflit("l'avis n'est pas encore visé"));
        }
        if demandes_tx(&mut tx, etab, eleve, a.id, Some(acteur))
            .await?
            .iter()
            .any(|d| d.reponse.is_none())
        {
            return Err(conflit("votre demande précédente attend encore sa réponse"));
        }
        sqlx::query(
            "INSERT INTO public.lsl_demande_explication (id, etablissement_id, eleve_id, annee_id, demandeur_user_id, message)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(a.id)
        .bind(acteur)
        .bind(message)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Réponse du chef d'établissement.
    pub async fn lsl_repondre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        reponse: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::LslViser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let reponse = texte_borne(reponse, 3, 800, "réponse de 3 à 800 caractères requise")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE public.lsl_demande_explication SET reponse = $3, repondue_par = $4, repondue_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND reponse IS NULL",
        )
        .bind(etab)
        .bind(demande)
        .bind(reponse)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Aide à la saisie du livret officiel : une ligne par élève et par enseignement. Jamais pour un professeur.
    pub async fn lsl_export_csv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<String, EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ExportsOfficiels)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let suivi = self.lsl_suivi_for_actor(etab, acteur, role, classe).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annee_tx(&mut tx, etab).await?;
        let mut sortie =
            String::from("Nom;Prénom;Avis visé;Engagements;Enseignement;Appréciation annuelle\r\n");
        for e in suivi.eleves {
            let avis = if e.vise {
                e.avis.as_deref().map(libelle_avis).unwrap_or("")
            } else {
                ""
            };
            let engagements = e
                .engagements
                .iter()
                .map(|x| x.libelle.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let textes: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
                "SELECT cours_id, texte FROM public.lsl_appreciation_annuelle WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND etat = 'validee'",
            )
            .bind(etab)
            .bind(e.eleve_id)
            .bind(a.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .collect();
            for (cours, matiere) in suivis_tx(&mut tx, etab, e.eleve_id, &a).await? {
                let texte = textes.get(&cours).map(String::as_str).unwrap_or("");
                let ligne = [
                    e.nom.as_str(),
                    e.prenom.as_str(),
                    avis,
                    engagements.as_str(),
                    matiere.as_str(),
                    texte,
                ];
                sortie.push_str(&ligne.map(champ_csv).join(";"));
                sortie.push_str("\r\n");
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }
}

#[cfg(test)]
mod tests {
    use super::niveau_lsl;

    #[test]
    fn niveaux_du_livret_toutes_voies_sauf_cap() {
        assert_eq!(niveau_lsl("1G", "Première générale"), Some("premiere"));
        assert_eq!(
            niveau_lsl("TPRO", "Terminale professionnelle"),
            Some("terminale")
        );
        assert_eq!(niveau_lsl("1PRO", "1re bac pro commerce"), Some("premiere"));
        assert_eq!(niveau_lsl("CAP1", "1re année de CAP"), None);
        assert_eq!(niveau_lsl("2GT", "Seconde générale"), None);
    }
}
