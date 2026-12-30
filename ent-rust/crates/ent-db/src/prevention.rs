//! Prévention des atteintes aux élèves (migration 7010 ; décret 2026-954, art. R470-1 à R470-4 ; grille harcèlement ;
//! art. R442-6-1 pour les faits graves).
//!
//! **Aucune réponse d'élève** n'entre dans l'ENT : le questionnaire se passe sur papier (numérique proscrit par le guide
//! ministériel) et son analyse ne passe par aucun logiciel. Ce module porte l'organisation et la preuve.
//!
//! **Accès** : `prevention.gerer` (direction par défaut) pour tout ; une personne **désignée** sur une campagne la lit
//! et tient ses séances, oppositions et enveloppes ; les entretiens ne s'ouvrent qu'à la direction, aux personnes
//! formées et aux examinateurs. L'enseignant du binôme ne voit et ne tient que **ses** séances : les autres classes, la liste des
//! oppositions et l'endroit des autres enveloppes ne le regardent pas. Le registre des faits graves est réservé à `prevention.gerer`. Les responsables
//! titulaires de l'autorité parentale voient la campagne annoncée de leurs enfants, jamais une séance ni un entretien.
//! L'identité de l'établissement et celle de l'appelant viennent de la session.

use chrono::{Datelike, NaiveDate};
use ent_auth::{Action, Role};
use ent_types::prevention::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::discipline_d5::aujourdhui;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, m)
}

fn personnel(role: &str) -> bool {
    Role::parse(role).is_some_and(|r| r.is_staff())
}

fn parmi(valeur: &str, admis: &[&str], refus: &'static str) -> Result<(), EntDbError> {
    if admis.contains(&valeur) {
        Ok(())
    } else {
        Err(invalide(refus))
    }
}

fn texte(valeur: &str, max: usize, refus: &'static str) -> Result<String, EntDbError> {
    let v = valeur.trim();
    if v.is_empty() || v.chars().count() > max {
        return Err(invalide(refus));
    }
    Ok(v.to_string())
}

/// Date jusqu'à laquelle une enveloppe se garde : fin de l'année scolaire de la campagne pour les copies sans situation
/// de violence ; au plus `ans` années après le scellement pour celles qui en révèlent une.
pub fn date_destruction(
    nature_enveloppe: &str,
    annee_campagne: i16,
    scellee_le: NaiveDate,
    ans: i16,
) -> NaiveDate {
    let fin_annee =
        NaiveDate::from_ymd_opt(i32::from(annee_campagne) + 1, 8, 31).unwrap_or(scellee_le);
    if nature_enveloppe != "violence" {
        return fin_annee;
    }
    let an = scellee_le.year() + i32::from(ans);
    NaiveDate::from_ymd_opt(an, scellee_le.month(), scellee_le.day())
        .or_else(|| NaiveDate::from_ymd_opt(an, scellee_le.month(), 28))
        .unwrap_or(fin_annee)
}

#[derive(sqlx::FromRow)]
struct LigneCampagne {
    id: Uuid,
    nature: String,
    annee: i16,
    passation_debut: NaiveDate,
    passation_fin: NaiveDate,
    familles_informees_le: Option<NaiveDate>,
    close: bool,
}

impl From<LigneCampagne> for CampagneDto {
    fn from(l: LigneCampagne) -> Self {
        CampagneDto {
            id: l.id,
            nature: l.nature,
            annee: l.annee,
            passation_debut: l.passation_debut,
            passation_fin: l.passation_fin,
            familles_informees_le: l.familles_informees_le,
            close: l.close,
        }
    }
}

const COLONNES_CAMPAGNE: &str =
    "id, nature, annee, passation_debut, passation_fin, familles_informees_le, close_le IS NOT NULL AS close";

/// Ce que l'appelant peut sur une campagne.
struct Acces {
    gerer: bool,
    qualites: Vec<String>,
}

impl Acces {
    fn voit_entretiens(&self) -> bool {
        self.gerer || self.qualites.iter().any(|q| q != "enseignant")
    }
}

async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    objet: &str,
    id: Uuid,
    action: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_prev_journal (id, etablissement_id, objet_type, objet_id, action, acteur_user_id)
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(objet)
    .bind(id)
    .bind(action)
    .bind(acteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Campagne verrouillée, pour un geste : une clôture concurrente attend, puis le geste la voit.
async fn lire_campagne(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CampagneDto, EntDbError> {
    lire_campagne_avec(conn, etab, id, " FOR UPDATE").await
}

async fn lire_campagne_avec(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: &str,
) -> Result<CampagneDto, EntDbError> {
    let l: Option<LigneCampagne> = sqlx::query_as(&format!(
        "SELECT {COLONNES_CAMPAGNE} FROM ent_prev_campagne WHERE etablissement_id = $1 AND id = $2{verrou}"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.map(Into::into).ok_or_else(introuvable)
}

fn ouverte(c: &CampagneDto) -> Result<(), EntDbError> {
    if c.close {
        Err(conflit("La campagne est close."))
    } else {
        Ok(())
    }
}

async fn exiger_personnel(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<(), EntDbError> {
    let roles: Vec<String> = sqlx::query_scalar(
        "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    if roles.iter().any(|r| personnel(r)) {
        Ok(())
    } else {
        Err(invalide(
            "Seul un personnel de l'établissement peut être désigné.",
        ))
    }
}

/// L'élève est-il, à la date donnée, dans une classe qui a une séance dans la campagne ?
async fn exiger_eleve_concerne(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let ok: Option<i32> = sqlx::query_scalar(
        "SELECT 1 FROM ent_prev_seance s
           JOIN ent_affectation a ON a.etablissement_id = s.etablissement_id AND a.classe_id = s.classe_id
          WHERE s.etablissement_id = $1 AND s.campagne_id = $2 AND a.eleve_id = $3 AND s.etat <> 'annulee'
            AND a.date_debut <= s.prevue_le AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
          LIMIT 1",
    )
    .bind(etab)
    .bind(campagne)
    .bind(eleve)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    ok.map(|_| ()).ok_or_else(introuvable)
}

async fn reglages(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglagesPreventionDto, EntDbError> {
    let l: Option<(bool, i16, i16)> = sqlx::query_as(
        "SELECT opposition_en_ligne, conservation_vss_ans, conservation_harcelement_ans
           FROM ent_prev_reglages WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (opposition_en_ligne, conservation_vss_ans, conservation_harcelement_ans) =
        l.unwrap_or((true, 5, 3));
    Ok(ReglagesPreventionDto {
        opposition_en_ligne,
        conservation_vss_ans,
        conservation_harcelement_ans,
    })
}

const NOM_ELEVE: &str = "btrim(e.prenom || ' ' || e.nom)";

impl PgEnt {
    async fn prev_gere(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<bool, EntDbError> {
        if !personnel(role) {
            return Ok(false);
        }
        self.a_action_etablissement(etab, acteur, role, Action::PreventionGerer)
            .await
    }

    pub(crate) async fn prev_exiger_gestion(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self.prev_gere(etab, acteur, role).await? {
            Ok(())
        } else {
            Err(interdit())
        }
    }

    /// Accès à une campagne : qui la dirige, ou une désignation active. Sinon la campagne est « introuvable ».
    async fn prev_acces(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Acces, EntDbError> {
        if !personnel(role) {
            return Err(interdit());
        }
        let gerer = self.prev_gere(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let qualites: Vec<String> = sqlx::query_scalar(
            "SELECT qualite FROM ent_prev_designe
              WHERE etablissement_id = $1 AND campagne_id = $2 AND user_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(campagne)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if !gerer && qualites.is_empty() {
            return Err(introuvable());
        }
        Ok(Acces { gerer, qualites })
    }

    // ── Réglages ───────────────────────────────────────────────────────────────────────────────────────────

    pub async fn prev_reglages_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglagesPreventionDto, EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = reglages(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn prev_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: &ReglagesPreventionDto,
    ) -> Result<ReglagesPreventionDto, EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        if !(1..=5).contains(&r.conservation_vss_ans)
            || !(1..=3).contains(&r.conservation_harcelement_ans)
        {
            return Err(invalide(
                "Conservation : 1 à 5 ans pour le questionnaire, 1 à 3 ans pour la grille.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_prev_reglages (etablissement_id, opposition_en_ligne, conservation_vss_ans,
                                            conservation_harcelement_ans, modifie_par)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id) DO UPDATE SET opposition_en_ligne = EXCLUDED.opposition_en_ligne,
                 conservation_vss_ans = EXCLUDED.conservation_vss_ans,
                 conservation_harcelement_ans = EXCLUDED.conservation_harcelement_ans,
                 modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.opposition_en_ligne)
        .bind(r.conservation_vss_ans)
        .bind(r.conservation_harcelement_ans)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "reglages", etab, "modifies", acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(r.clone())
    }

    // ── Campagnes ──────────────────────────────────────────────────────────────────────────────────────────

    /// Les campagnes que l'appelant dirige, ou sur lesquelles il est désigné.
    pub async fn prev_campagnes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CampagneDto>, EntDbError> {
        if !personnel(role) {
            return Err(interdit());
        }
        let gerer = self.prev_gere(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneCampagne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CAMPAGNE} FROM ent_prev_campagne c
              WHERE c.etablissement_id = $1 AND ($2 OR EXISTS (SELECT 1 FROM ent_prev_designe d
                    WHERE d.etablissement_id = c.etablissement_id AND d.campagne_id = c.id AND d.user_id = $3
                      AND d.retire_le IS NULL))
              ORDER BY annee DESC, nature"
        ))
        .bind(etab)
        .bind(gerer)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    pub async fn prev_creer_campagne_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &NouvelleCampagneBody,
    ) -> Result<CampagneDto, EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        parmi(
            &b.nature,
            &["vss", "harcelement"],
            "Nature de campagne inconnue.",
        )?;
        if !(2020..=2100).contains(&b.annee) || b.passation_fin < b.passation_debut {
            return Err(invalide("Année ou période de passation invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_prev_campagne (id, etablissement_id, nature, annee, passation_debut, passation_fin,
                                            cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, nature, annee) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.nature)
        .bind(b.annee)
        .bind(b.passation_debut)
        .bind(b.passation_fin)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("Cette campagne existe déjà pour l'année."));
        }
        journaliser(&mut tx, etab, "campagne", id, "creee", acteur).await?;
        let c = lire_campagne(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    pub async fn prev_campagne_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<CampagneDetailDto, EntDbError> {
        let acces = self.prev_acces(etab, acteur, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne = lire_campagne_avec(&mut tx, etab, id, "").await?;
        let tout = acces.voit_entretiens();
        let designes: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT d.id, d.user_id, u.display_name, d.qualite FROM ent_prev_designe d
               JOIN ent_user u ON u.id = d.user_id
              WHERE d.etablissement_id = $1 AND d.campagne_id = $2 AND d.retire_le IS NULL
              ORDER BY u.display_name, d.qualite",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        type LigneSeance = (
            Uuid,
            Uuid,
            String,
            NaiveDate,
            Option<String>,
            Option<String>,
            String,
            Option<i32>,
            Option<i32>,
            Option<i32>,
            bool,
        );
        let seances: Vec<LigneSeance> = sqlx::query_as(
            "SELECT s.id, s.classe_id, c.libelle, s.prevue_le, u1.display_name, u2.display_name, s.etat,
                    s.recueillis, s.nominatifs, s.preoccupants, s.familles_informees_le IS NOT NULL
               FROM ent_prev_seance s
               JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
               LEFT JOIN ent_user u1 ON u1.id = s.enseignant_user_id
               LEFT JOIN ent_user u2 ON u2.id = s.formee_user_id
              WHERE s.etablissement_id = $1 AND s.campagne_id = $2
                AND ($3 OR $4 IN (s.enseignant_user_id, s.formee_user_id))
              ORDER BY s.prevue_le, c.libelle",
        )
        .bind(etab)
        .bind(id)
        .bind(tout)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let opposes: Vec<(Uuid, String)> = sqlx::query_as(&format!(
            "SELECT DISTINCT a.classe_id, {NOM_ELEVE} FROM ent_prev_opposition o
               JOIN ent_eleve e ON e.etablissement_id = o.etablissement_id AND e.id = o.eleve_id
               JOIN ent_affectation a ON a.etablissement_id = o.etablissement_id AND a.eleve_id = o.eleve_id
              WHERE o.etablissement_id = $1 AND o.campagne_id = $2 AND o.retiree_le IS NULL
                AND a.classe_id IS NOT NULL
                AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
              ORDER BY 2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let oppositions: Vec<(Uuid, Uuid, String, String, NaiveDate)> = sqlx::query_as(&format!(
            "SELECT o.id, o.eleve_id, {NOM_ELEVE}, o.origine, o.recue_le FROM ent_prev_opposition o
               JOIN ent_eleve e ON e.etablissement_id = o.etablissement_id AND e.id = o.eleve_id
              WHERE o.etablissement_id = $1 AND o.campagne_id = $2 AND o.retiree_le IS NULL AND $3
              ORDER BY 3, o.recue_le"
        ))
        .bind(etab)
        .bind(id)
        .bind(tout)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        type LigneEntretien = (
            Uuid,
            Uuid,
            String,
            String,
            NaiveDate,
            Option<NaiveDate>,
            Option<String>,
            Option<bool>,
        );
        let entretiens: Vec<LigneEntretien> = if acces.voit_entretiens() {
            journaliser(&mut tx, etab, "campagne", id, "entretiens_lus", acteur).await?;
            sqlx::query_as(&format!(
                "SELECT t.id, t.eleve_id, {NOM_ELEVE}, t.origine, t.ouvert_le, t.fait_le, t.suite, t.parents_informes
                   FROM ent_prev_entretien t
                   JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = t.eleve_id
                  WHERE t.etablissement_id = $1 AND t.campagne_id = $2
                  ORDER BY t.fait_le IS NOT NULL, t.ouvert_le"
            ))
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        type LigneEnveloppe = (
            Uuid,
            Uuid,
            String,
            String,
            i32,
            String,
            NaiveDate,
            NaiveDate,
            Option<NaiveDate>,
        );
        let enveloppes: Vec<LigneEnveloppe> = sqlx::query_as(
            "SELECT v.id, v.seance_id, c.libelle, v.nature, v.nombre, v.lieu, v.scellee_le, v.detruire_apres,
                    v.detruite_le
               FROM ent_prev_enveloppe v
               JOIN ent_prev_seance s ON s.etablissement_id = v.etablissement_id AND s.id = v.seance_id
               JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
              WHERE v.etablissement_id = $1 AND s.campagne_id = $2
                AND ($3 OR $4 IN (s.enseignant_user_id, s.formee_user_id))
              ORDER BY v.detruire_apres, c.libelle",
        )
        .bind(etab)
        .bind(id)
        .bind(tout)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(CampagneDetailDto {
            campagne,
            peut_gerer: acces.gerer,
            voit_entretiens: acces.voit_entretiens(),
            designes: designes
                .into_iter()
                .map(|(id, user_id, nom, qualite)| DesigneDto {
                    id,
                    user_id,
                    nom,
                    qualite,
                })
                .collect(),
            seances: seances
                .into_iter()
                .map(
                    |(
                        sid,
                        classe_id,
                        classe,
                        prevue_le,
                        enseignant,
                        formee,
                        etat,
                        recueillis,
                        nominatifs,
                        preoccupants,
                        familles_informees,
                    )| {
                        SeanceDto {
                            id: sid,
                            campagne_id: id,
                            classe_id,
                            classe,
                            prevue_le,
                            enseignant,
                            formee,
                            etat,
                            recueillis,
                            nominatifs,
                            preoccupants,
                            familles_informees,
                            opposes: opposes
                                .iter()
                                .filter(|(c, _)| *c == classe_id)
                                .map(|(_, n)| n.clone())
                                .collect(),
                        }
                    },
                )
                .collect(),
            oppositions: oppositions
                .into_iter()
                .map(|(id, eleve_id, eleve, origine, recue_le)| OppositionDto {
                    id,
                    eleve_id,
                    eleve,
                    origine,
                    recue_le,
                })
                .collect(),
            entretiens: entretiens
                .into_iter()
                .map(
                    |(
                        id,
                        eleve_id,
                        eleve,
                        origine,
                        ouvert_le,
                        fait_le,
                        suite,
                        parents_informes,
                    )| EntretienDto {
                        id,
                        eleve_id,
                        eleve,
                        origine,
                        ouvert_le,
                        fait_le,
                        suite,
                        parents_informes,
                    },
                )
                .collect(),
            enveloppes: enveloppes
                .into_iter()
                .map(
                    |(
                        id,
                        seance_id,
                        classe,
                        nature,
                        nombre,
                        lieu,
                        scellee_le,
                        detruire_apres,
                        detruite_le,
                    )| {
                        EnveloppeDto {
                            id,
                            seance_id,
                            classe,
                            nature,
                            nombre,
                            lieu,
                            scellee_le,
                            detruire_apres,
                            detruite_le,
                        }
                    },
                )
                .collect(),
        })
    }

    pub async fn prev_clore_campagne_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        ouverte(&lire_campagne(&mut tx, etab, id).await?)?;
        sqlx::query(
            "UPDATE ent_prev_campagne SET close_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "campagne", id, "close", acteur).await?;
        tx.commit().await.map_err(db)
    }

    // ── Désignations ───────────────────────────────────────────────────────────────────────────────────────

    pub async fn prev_designer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        b: &DesignerBody,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        parmi(
            &b.qualite,
            &["enseignant", "formee", "examinateur"],
            "Qualité inconnue.",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        ouverte(&lire_campagne(&mut tx, etab, campagne).await?)?;
        exiger_personnel(&mut tx, etab, b.user_id).await?;
        sqlx::query(
            "INSERT INTO ent_prev_designe (id, etablissement_id, campagne_id, user_id, qualite, designe_par)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(campagne)
        .bind(b.user_id)
        .bind(&b.qualite)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "campagne", campagne, "designation", acteur).await?;
        tx.commit().await.map_err(db)
    }

    pub async fn prev_retirer_designe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_prev_designe SET retire_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL RETURNING campagne_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let campagne = campagne.ok_or_else(introuvable)?;
        journaliser(
            &mut tx,
            etab,
            "campagne",
            campagne,
            "retrait_designation",
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ── Séances et enveloppes ──────────────────────────────────────────────────────────────────────────────

    /// Prévoir une séance : la direction seule. Pour le questionnaire, les deux membres du binôme doivent être désignés
    /// (un enseignant et une personne formée) avant qu'elle puisse être déclarée faite.
    pub async fn prev_prevoir_seance_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        b: &NouvelleSeanceBody,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        ouverte(&lire_campagne(&mut tx, etab, campagne).await?)?;
        let classe: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND id = $2 AND archivee_le IS NULL",
        )
        .bind(etab)
        .bind(b.classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        classe.ok_or_else(introuvable)?;
        for (user, qualite) in [
            (b.enseignant_user_id, "enseignant"),
            (b.formee_user_id, "formee"),
        ] {
            let Some(user) = user else { continue };
            let ok: Option<i32> = sqlx::query_scalar(
                "SELECT 1 FROM ent_prev_designe WHERE etablissement_id = $1 AND campagne_id = $2 AND user_id = $3
                    AND qualite = $4 AND retire_le IS NULL",
            )
            .bind(etab)
            .bind(campagne)
            .bind(user)
            .bind(qualite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if ok.is_none() {
                return Err(invalide(
                    "Le binôme se choisit parmi les personnes désignées avec cette qualité.",
                ));
            }
        }
        if b.enseignant_user_id.is_some() && b.enseignant_user_id == b.formee_user_id {
            return Err(invalide("Le binôme réunit deux personnes différentes."));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_prev_seance
                             WHERE etablissement_id = $1 AND campagne_id = $2 AND classe_id = $3 AND etat = 'prevue')",
        )
        .bind(etab)
        .bind(campagne)
        .bind(b.classe_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("Une séance est déjà prévue pour cette classe."));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_prev_seance (id, etablissement_id, campagne_id, classe_id, prevue_le,
                                          enseignant_user_id, formee_user_id, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(campagne)
        .bind(b.classe_id)
        .bind(b.prevue_le)
        .bind(b.enseignant_user_id)
        .bind(b.formee_user_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "seance", id, "prevue", acteur).await?;
        tx.commit().await.map_err(db)
    }

    async fn prev_campagne_de_seance(&self, etab: Uuid, seance: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<Uuid> = sqlx::query_scalar(
            "SELECT campagne_id FROM ent_prev_seance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        c.ok_or_else(introuvable)
    }

    /// Une séance se tient par qui voit toute la campagne, ou par le binôme de cette séance ; sinon elle est introuvable.
    async fn prev_exiger_seance(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        seance: Uuid,
    ) -> Result<(), EntDbError> {
        if self
            .prev_acces(etab, acteur, role, campagne)
            .await?
            .voit_entretiens()
        {
            return Ok(());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sienne: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_prev_seance WHERE etablissement_id = $1 AND id = $2
                               AND $3 IN (enseignant_user_id, formee_user_id))",
        )
        .bind(etab)
        .bind(seance)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if sienne {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    /// Déclarer une séance faite (avec ses comptes, sans aucun nom), reportée ou annulée.
    pub async fn prev_seance_etat_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seance: Uuid,
        b: &EtatSeanceBody,
    ) -> Result<(), EntDbError> {
        let campagne = self.prev_campagne_de_seance(etab, seance).await?;
        self.prev_exiger_seance(etab, acteur, role, campagne, seance)
            .await?;
        parmi(
            &b.etat,
            &["faite", "reportee", "annulee", "prevue"],
            "État de séance inconnu.",
        )?;
        let comptes = if b.etat == "faite" {
            match (b.recueillis, b.nominatifs, b.preoccupants) {
                (Some(r), Some(n), Some(p))
                    if (0..=100).contains(&r) && (0..=r).contains(&n) && (0..=r).contains(&p) =>
                {
                    (Some(r), Some(n), Some(p))
                }
                _ => {
                    return Err(invalide(
                        "Indiquez les nombres de copies recueillies, nominatives et préoccupantes.",
                    ))
                }
            }
        } else {
            (None, None, None)
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_campagne(&mut tx, etab, campagne).await?;
        ouverte(&c)?;
        if b.etat == "faite" {
            let (binome, prevue_le, informees): (bool, NaiveDate, bool) = sqlx::query_as(
                "SELECT enseignant_user_id IS NOT NULL AND ($3 = 'harcelement' OR formee_user_id IS NOT NULL), prevue_le,
                        familles_informees_le IS NOT NULL
                   FROM ent_prev_seance WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(seance)
            .bind(&c.nature)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !binome {
                return Err(conflit("Binôme incomplet : la séance se reporte."));
            }
            if prevue_le > aujourdhui(&mut tx, etab).await? {
                return Err(conflit("La séance n'a pas encore eu lieu."));
            }
            if !informees {
                return Err(conflit(
                    "Les familles de cette classe doivent être informées avant la passation.",
                ));
            }
        } else {
            let copies: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_prev_enveloppe WHERE etablissement_id = $1 AND seance_id = $2)",
            )
            .bind(etab)
            .bind(seance)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if copies {
                return Err(conflit(
                    "Une enveloppe est enregistrée pour cette séance : elle a eu lieu.",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_prev_seance SET etat = $3, recueillis = $4, nominatifs = $5, preoccupants = $6,
                    modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance)
        .bind(&b.etat)
        .bind(comptes.0)
        .bind(comptes.1)
        .bind(comptes.2)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "seance", seance, &b.etat, acteur).await?;
        tx.commit().await.map_err(db)
    }

    pub async fn prev_sceller_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &NouvelleEnveloppeBody,
    ) -> Result<(), EntDbError> {
        let campagne = self.prev_campagne_de_seance(etab, b.seance_id).await?;
        self.prev_exiger_seance(etab, acteur, role, campagne, b.seance_id)
            .await?;
        parmi(
            &b.nature,
            &["courante", "violence"],
            "Nature d'enveloppe inconnue.",
        )?;
        if !(1..=100).contains(&b.nombre) {
            return Err(invalide("Nombre de copies : 1 à 100."));
        }
        let lieu = texte(&b.lieu, 200, "Indiquez le meuble ou la pièce fermée à clé.")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_campagne(&mut tx, etab, campagne).await?;
        if b.scellee_le > aujourdhui(&mut tx, etab).await? {
            return Err(invalide("La date de scellement est future."));
        }
        let faite: bool = sqlx::query_scalar(
            "SELECT etat = 'faite' FROM ent_prev_seance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !faite {
            return Err(conflit("Notez d'abord la séance comme faite."));
        }
        let r = reglages(&mut tx, etab).await?;
        let ans = if c.nature == "vss" {
            r.conservation_vss_ans
        } else {
            r.conservation_harcelement_ans
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_prev_enveloppe (id, etablissement_id, seance_id, nature, nombre, lieu, scellee_le,
                                             detruire_apres)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.seance_id)
        .bind(&b.nature)
        .bind(b.nombre)
        .bind(lieu)
        .bind(b.scellee_le)
        .bind(date_destruction(&b.nature, c.annee, b.scellee_le, ans))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "enveloppe", id, "scellee", acteur).await?;
        tx.commit().await.map_err(db)
    }

    /// Attester la destruction d'une enveloppe : la direction seule.
    pub async fn prev_detruire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let apres: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT detruire_apres FROM ent_prev_enveloppe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if apres.is_some_and(|d| jour <= d) {
            return Err(conflit(
                "La durée de conservation de cette enveloppe n'est pas écoulée.",
            ));
        }
        let n = sqlx::query(
            "UPDATE ent_prev_enveloppe SET detruite_le = $3, detruite_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND detruite_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(&mut tx, etab, "enveloppe", id, "detruite", acteur).await?;
        tx.commit().await.map_err(db)
    }

    // ── Oppositions ────────────────────────────────────────────────────────────────────────────────────────

    /// Saisie d'une opposition reçue sur papier.
    pub async fn prev_opposition_papier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        self.prev_acces(etab, acteur, role, campagne).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        ouverte(&lire_campagne(&mut tx, etab, campagne).await?)?;
        exiger_eleve_concerne(&mut tx, etab, campagne, eleve).await?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_prev_opposition (id, etablissement_id, campagne_id, eleve_id, origine, recue_le,
                                              par_user_id)
             VALUES ($1, $2, $3, $4, 'papier', $5, $6) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(campagne)
        .bind(eleve)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "Une opposition sur papier est déjà enregistrée pour cet élève.",
            ));
        }
        journaliser(&mut tx, etab, "opposition", id, "saisie", acteur).await?;
        tx.commit().await.map_err(db)
    }

    /// Retrait, sur écrit du responsable, d'une opposition : la direction seule côté établissement.
    pub async fn prev_retirer_opposition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_prev_opposition SET retiree_le = $3, retiree_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(&mut tx, etab, "opposition", id, "retiree", acteur).await?;
        tx.commit().await.map_err(db)
    }

    // ── Entretiens ─────────────────────────────────────────────────────────────────────────────────────────

    pub async fn prev_ouvrir_entretien_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        b: &NouvelEntretienBody,
    ) -> Result<(), EntDbError> {
        let acces = self.prev_acces(etab, acteur, role, campagne).await?;
        if !acces.voit_entretiens() {
            return Err(interdit());
        }
        parmi(
            &b.origine,
            &["questionnaire", "demande_eleve"],
            "Origine inconnue.",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        lire_campagne(&mut tx, etab, campagne).await?;
        exiger_eleve_concerne(&mut tx, etab, campagne, b.eleve_id).await?;
        let jour = aujourdhui(&mut tx, etab).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_prev_entretien (id, etablissement_id, campagne_id, eleve_id, origine, ouvert_le,
                                             ouvert_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(campagne)
        .bind(b.eleve_id)
        .bind(&b.origine)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "entretien", id, "ouvert", acteur).await?;
        tx.commit().await.map_err(db)
    }

    pub async fn prev_entretien_fait_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: &EntretienFaitBody,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Option<Uuid> = sqlx::query_scalar(
            "SELECT campagne_id FROM ent_prev_entretien WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let campagne = campagne.ok_or_else(introuvable)?;
        if !self
            .prev_acces(etab, acteur, role, campagne)
            .await?
            .voit_entretiens()
        {
            return Err(interdit());
        }
        parmi(
            &b.suite,
            &[
                "aucune",
                "accompagnement",
                "information_preoccupante",
                "signalement_procureur",
            ],
            "Suite inconnue.",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.fait_le > aujourdhui(&mut tx, etab).await? {
            return Err(invalide("La date de l'entretien est future."));
        }
        let n = sqlx::query(
            "UPDATE ent_prev_entretien SET fait_le = $3, fait_par = $4, suite = $5, parents_informes = $6
              WHERE etablissement_id = $1 AND id = $2 AND fait_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(b.fait_le)
        .bind(acteur)
        .bind(&b.suite)
        .bind(b.parents_informes)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("Cet entretien est déjà noté."));
        }
        journaliser(&mut tx, etab, "entretien", id, "fait", acteur).await?;
        tx.commit().await.map_err(db)
    }

    // ── Familles ───────────────────────────────────────────────────────────────────────────────────────────

    /// Écrire aux responsables titulaires de l'autorité parentale des élèves des classes prévues : texte neutre, sans
    /// la date de passation. Rend le nombre de personnes prévenues.
    pub async fn prev_informer_familles_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<usize, EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_campagne(&mut tx, etab, campagne).await?;
        ouverte(&c)?;
        let comptes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT l.user_id FROM ent_prev_seance s
               JOIN ent_affectation a ON a.etablissement_id = s.etablissement_id AND a.classe_id = s.classe_id
               JOIN ent_eleve_lien_communicant l ON l.etablissement_id = a.etablissement_id AND l.eleve_id = a.eleve_id
              WHERE s.etablissement_id = $1 AND s.campagne_id = $2 AND s.etat <> 'annulee' AND l.autorite_parentale
                AND l.user_id IS NOT NULL AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Les séances de la campagne deviennent annoncées, même si aucun responsable n'a de compte (information sur papier).
        let seances = sqlx::query(
            "UPDATE ent_prev_seance SET familles_informees_le = COALESCE(familles_informees_le, ent_aujourdhui_etab($1))
              WHERE etablissement_id = $1 AND campagne_id = $2 AND etat <> 'annulee'",
        )
        .bind(etab)
        .bind(campagne)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if seances == 0 {
            return Err(conflit(
                "Prévoyez d'abord les séances : aucune classe à informer.",
            ));
        }
        let (titre, corps) = if c.nature == "vss" {
            ("Questionnaire annuel à l'école",
             "Un questionnaire sur la sécurité et le respect du corps sera proposé à votre enfant cette année. Il n'est \
              pas obligatoire. Ouvrez l'application pour lire l'information et, si vous le souhaitez, vous y opposer.")
        } else {
            ("Enquête annuelle sur le climat scolaire",
             "La grille annuelle sur le harcèlement sera proposée à votre enfant cette année. Ouvrez l'application \
              pour lire l'information.")
        };
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "prevention.information_familles",
                titre,
                corps,
                eleve_id: None,
                objet_id: campagne,
                cle: format!("prevention.information_familles:{campagne}"),
            },
            &comptes,
        )
        .await?;
        sqlx::query(
            "UPDATE ent_prev_campagne SET familles_informees_le = COALESCE(familles_informees_le,
                    ent_aujourdhui_etab($1)) WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "campagne",
            campagne,
            "familles_informees",
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(comptes.len())
    }

    /// Ce qu'un responsable voit : les campagnes annoncées, pour chacun de ses enfants concernés.
    pub async fn prev_famille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CampagneFamilleDto>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Ligne = (Uuid, String, Uuid, String, NaiveDate, NaiveDate, bool, bool);
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT DISTINCT c.id, c.nature, e.id, e.prenom, c.passation_debut, c.passation_fin,
                    EXISTS (SELECT 1 FROM ent_prev_opposition o WHERE o.etablissement_id = c.etablissement_id
                              AND o.campagne_id = c.id AND o.eleve_id = e.id AND o.retiree_le IS NULL),
                    EXISTS (SELECT 1 FROM ent_prev_opposition o WHERE o.etablissement_id = c.etablissement_id
                              AND o.campagne_id = c.id AND o.eleve_id = e.id AND o.retiree_le IS NULL
                              AND o.par_user_id = $2 AND o.origine = 'en_ligne')
               FROM ent_prev_campagne c
               JOIN ent_prev_seance s ON s.etablissement_id = c.etablissement_id AND s.campagne_id = c.id
                                     AND s.etat <> 'annulee' AND s.familles_informees_le IS NOT NULL
               JOIN ent_affectation a ON a.etablissement_id = s.etablissement_id AND a.classe_id = s.classe_id
                                     AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
               JOIN ent_eleve_lien_communicant l ON l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id
                                                AND l.user_id = $2 AND l.autorite_parentale
              WHERE c.etablissement_id = $1 AND c.close_le IS NULL AND c.familles_informees_le IS NOT NULL
              ORDER BY c.passation_debut, e.prenom",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let en_ligne = reglages(&mut tx, etab).await?.opposition_en_ligne;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(campagne_id, nature, eleve_id, prenom, passation_debut, passation_fin, opposee, mienne)| {
                let vss = nature == "vss";
                let texte = if vss {
                    "Ce questionnaire annuel, prévu par la loi, est proposé en classe sur papier. Votre enfant peut ne \
                     pas répondre et ne pas écrire son nom. Vous pouvez vous y opposer par écrit."
                } else {
                    "La grille annuelle sur le harcèlement est proposée en classe. Répondre et écrire son nom sont \
                     facultatifs."
                };
                CampagneFamilleDto {
                    campagne_id,
                    nature,
                    eleve_id,
                    prenom,
                    passation_debut,
                    passation_fin,
                    opposee,
                    peut_ecrire: vss && en_ligne && (!opposee || mienne),
                    texte: texte.to_string(),
                }
            })
            .collect())
    }

    /// Le responsable écrit son opposition (`opposer`) ou retire la sienne, depuis l'application.
    pub async fn prev_famille_opposition_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
        opposer: bool,
    ) -> Result<(), EntDbError> {
        // La liste du responsable fait foi : campagne annoncée, enfant concerné, autorité parentale, écriture permise.
        let ligne = self
            .prev_famille_for_actor(etab, acteur, role)
            .await?
            .into_iter()
            .find(|l| l.campagne_id == campagne && l.eleve_id == eleve)
            .ok_or_else(introuvable)?;
        if !ligne.peut_ecrire {
            return Err(conflit(
                "L'opposition s'écrit auprès du chef d'établissement.",
            ));
        }
        if opposer == ligne.opposee {
            return Ok(());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui(&mut tx, etab).await?;
        if opposer {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_prev_opposition (id, etablissement_id, campagne_id, eleve_id, origine, recue_le,
                                                  par_user_id)
                 VALUES ($1, $2, $3, $4, 'en_ligne', $5, $6) ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .bind(etab)
            .bind(campagne)
            .bind(eleve)
            .bind(jour)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser(&mut tx, etab, "opposition", id, "en_ligne", acteur).await?;
        } else {
            sqlx::query(
                "UPDATE ent_prev_opposition SET retiree_le = $5, retiree_par = $4
                  WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND par_user_id = $4
                    AND origine = 'en_ligne' AND retiree_le IS NULL",
            )
            .bind(etab)
            .bind(campagne)
            .bind(eleve)
            .bind(acteur)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser(
                &mut tx,
                etab,
                "campagne",
                campagne,
                "opposition_retiree",
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }

    // ── Faits graves ───────────────────────────────────────────────────────────────────────────────────────

    pub async fn prev_faits_graves_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<FaitGraveDto>, EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Ligne = (
            Uuid,
            String,
            NaiveDate,
            String,
            Option<NaiveDate>,
            Option<String>,
        );
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT id, categorie, date_faits, resume, transmis_le, reference FROM ent_prev_fait_grave
              WHERE etablissement_id = $1 ORDER BY transmis_le IS NOT NULL, date_faits DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "faits_graves", etab, "lus", acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, categorie, date_faits, resume, transmis_le, reference)| FaitGraveDto {
                    id,
                    categorie,
                    date_faits,
                    resume,
                    transmis_le,
                    reference,
                },
            )
            .collect())
    }

    pub async fn prev_noter_fait_grave_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &NouveauFaitGraveBody,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        parmi(
            &b.categorie,
            &[
                "violence_physique",
                "violence_sexuelle",
                "harcelement",
                "mise_en_danger",
                "deces_suicide",
                "securite_intrusion",
                "autre",
            ],
            "Catégorie inconnue.",
        )?;
        let resume = texte(
            &b.resume,
            1000,
            "Résumez les faits (1000 caractères au plus).",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.date_faits > aujourdhui(&mut tx, etab).await? {
            return Err(invalide("La date des faits est future."));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_prev_fait_grave (id, etablissement_id, categorie, date_faits, resume, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.categorie)
        .bind(b.date_faits)
        .bind(resume)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(&mut tx, etab, "fait_grave", id, "note", acteur).await?;
        tx.commit().await.map_err(db)
    }

    /// Noter l'envoi fait dans « Faits établissement » (l'ENT n'envoie rien lui-même). La trace ne se modifie plus.
    pub async fn prev_transmettre_fait_grave_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: &TransmissionFaitBody,
    ) -> Result<(), EntDbError> {
        self.prev_exiger_gestion(etab, acteur, role).await?;
        let reference = match b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            Some(r) => Some(texte(r, 100, "Référence : 100 caractères au plus.")?),
            None => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.transmis_le > aujourdhui(&mut tx, etab).await? {
            return Err(invalide("La date de transmission est future."));
        }
        let n = sqlx::query(
            "UPDATE ent_prev_fait_grave SET transmis_le = $3, reference = $4, transmis_par = $5
              WHERE etablissement_id = $1 AND id = $2 AND transmis_le IS NULL AND date_faits <= $3",
        )
        .bind(etab)
        .bind(id)
        .bind(b.transmis_le)
        .bind(reference)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("Transmission déjà notée, ou antérieure aux faits."));
        }
        journaliser(&mut tx, etab, "fait_grave", id, "transmis", acteur).await?;
        tx.commit().await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn une_enveloppe_sans_violence_se_garde_jusqu_a_la_fin_de_l_annee_scolaire() {
        assert_eq!(
            date_destruction("courante", 2026, d(2026, 11, 20), 5),
            d(2027, 8, 31)
        );
    }

    #[test]
    fn une_enveloppe_revelant_une_violence_suit_la_duree_reglee() {
        assert_eq!(
            date_destruction("violence", 2026, d(2026, 11, 20), 5),
            d(2031, 11, 20)
        );
        assert_eq!(
            date_destruction("violence", 2027, d(2028, 2, 29), 3),
            d(2031, 2, 28)
        );
    }
}
