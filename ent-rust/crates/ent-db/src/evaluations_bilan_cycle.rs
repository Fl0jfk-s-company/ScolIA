//! Socle 22, lot C4 : le bilan de fin de cycle comme acte (avis de l'équipe, appuis, visa, prise de connaissance,
//! réouverture avec historique). La saisie et l'arrêt sont dans `evaluations_conseil.rs`. Aucun niveau n'est jamais
//! proposé ni pré-rempli (R-C9).

use chrono::NaiveDate;
use domain_eleve::evaluation::{composante_connue, COMPOSANTES_SOCLE};
use ent_auth::{Action, Role};
use ent_types::evaluations::*;
use sqlx::Row;
use uuid::Uuid;

use crate::personnels::{conflit, db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Dernière année d'un cycle : CE2 (cycle 2), 6e (cycle 3), 3e (cycle 4). Autre niveau : pas de bilan.
pub fn cycle_de_fin(niveau: &str) -> Option<i16> {
    match niveau.trim().to_uppercase().as_str() {
        "CE2" => Some(2),
        "6E" | "6EME" | "6ÈME" => Some(3),
        "3E" | "3EME" | "3ÈME" => Some(4),
        _ => None,
    }
}

/// Code national de la composante côté référentiel (`ref_cmp_composante`).
fn composante_referentiel(code: &str) -> &'static str {
    match code {
        "fra" => "CPD_FRA",
        "lve" => "CPD_ETR",
        "msi" => "CPD_SCI",
        "arc" => "CPD_ART",
        "d2" => "MET_APP",
        "d3" => "FRM_CIT",
        "d4" => "SYS_NAT",
        _ => "REP_MND",
    }
}

fn direction(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Direction | Role::Admin))
}

impl PgEnt {
    async fn c4_niveau_classe(
        &self,
        etab: Uuid,
        classe: Uuid,
    ) -> Result<Option<String>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n: Option<Option<String>> = sqlx::query_scalar(
            "SELECT coalesce(n.code, c.niveau) FROM ent_classe c
               LEFT JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(classe)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        n.ok_or_else(introuvable)
    }

    /// PP de la classe ou direction : suit la classe entière. Sinon, seuls les élèves qu'il évalue.
    async fn c4_suit_la_classe(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .a_action_etablissement(etab, actor, role, Action::BulletinsPublier)
            .await?
            || self.eva_est_pp(etab, actor, classe).await?)
    }

    /// Classes en fin de cycle que la personne peut suivre (elle y évalue au moins un élève, en est PP, ou dirige).
    pub async fn c4_classes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        Self::exiger_staff(role)?;
        let annee = self.eva_annee_courante(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT c.id, c.libelle, coalesce(n.code, c.niveau) FROM ent_classe c
               LEFT JOIN ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.archivee_le IS NULL ORDER BY c.libelle",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut out = Vec::new();
        for (id, libelle, niveau) in l {
            if niveau.as_deref().and_then(cycle_de_fin).is_none() {
                continue;
            }
            if self.c4_suit_la_classe(etab, actor, role, id).await?
                || self.c4_evalue_un_eleve(etab, actor, role, id).await?
            {
                out.push((id, libelle));
            }
        }
        Ok(out)
    }

    async fn c4_eleves_de(
        &self,
        etab: Uuid,
        classe: Uuid,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT e.id, e.nom || ' ' || e.prenom FROM ent_affectation a
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND a.classe_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
              ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(classe)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    async fn c4_evalue_un_eleve(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<bool, EntDbError> {
        for (eleve, _) in self.c4_eleves_de(etab, classe).await? {
            if self
                .autoriser_eleve(etab, actor, role, Action::CompetencesEvaluer, eleve)
                .await?
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Tableau de la classe : où en est chaque bilan.
    pub async fn c4_classe_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<BilanClasseDto, EntDbError> {
        Self::exiger_staff(role)?;
        let cycle = self
            .c4_niveau_classe(etab, classe)
            .await?
            .as_deref()
            .and_then(cycle_de_fin);
        let peut_viser = direction(role)
            && self
                .a_action_etablissement(etab, actor, role, Action::BulletinsPublier)
                .await?;
        let Some(c) = cycle else {
            return Ok(BilanClasseDto {
                cycle: None,
                peut_viser,
                lignes: Vec::new(),
            });
        };
        let tout = self.c4_suit_la_classe(etab, actor, role, classe).await?;
        let mut eleves = Vec::new();
        for (id, nom) in self.c4_eleves_de(etab, classe).await? {
            if tout
                || self
                    .autoriser_eleve(etab, actor, role, Action::CompetencesEvaluer, id)
                    .await?
            {
                eleves.push((id, nom));
            }
        }
        if !tout && eleves.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        self.retirer_eleves_caches(etab, actor, role, &mut eleves, |e| e.0)
            .await?;
        let annee = self.eva_annee_courante(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT b.eleve_id, b.id, b.statut,
                    (SELECT count(*) FROM ent_bilan_cycle_composante x WHERE x.etablissement_id = b.etablissement_id AND x.bilan_id = b.id) AS renseignees,
                    (SELECT count(*) FROM ent_bilan_cycle_avis x WHERE x.etablissement_id = b.etablissement_id AND x.bilan_id = b.id) AS avis,
                    (SELECT count(*) FROM ent_bilan_cycle_connaissance x WHERE x.etablissement_id = b.etablissement_id AND x.bilan_id = b.id
                        AND x.version_no = b.version_no) AS connaissances
               FROM ent_bilan_cycle b WHERE b.etablissement_id = $1 AND b.annee_id = $2 AND b.cycle = $3 AND b.eleve_id = ANY($4)",
        )
        .bind(etab)
        .bind(annee)
        .bind(c)
        .bind(eleves.iter().map(|e| e.0).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let lignes = eleves
            .into_iter()
            .map(|(eleve_id, nom)| {
                let r = l.iter().find(|r| r.get::<Uuid, _>("eleve_id") == eleve_id);
                BilanLigneDto {
                    eleve_id,
                    nom,
                    bilan_id: r.map(|r| r.get("id")),
                    statut: r.map_or_else(|| "aucun".to_string(), |r| r.get("statut")),
                    renseignees: r.map_or(0, |r| r.get("renseignees")),
                    avis: r.map_or(0, |r| r.get("avis")),
                    connaissances: r.map_or(0, |r| r.get("connaissances")),
                }
            })
            .collect();
        Ok(BilanClasseDto {
            cycle,
            peut_viser,
            lignes,
        })
    }

    async fn c4_cycle_eleve(&self, etab: Uuid, eleve: Uuid) -> Result<(Uuid, i16), EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let classe = self
            .eva_classe_eleve(etab, eleve, jour, jour)
            .await?
            .ok_or_else(introuvable)?;
        let cycle = self
            .c4_niveau_classe(etab, classe)
            .await?
            .as_deref()
            .and_then(cycle_de_fin)
            .ok_or_else(|| invalide("cet élève n'est pas dans la dernière année d'un cycle"))?;
        Ok((classe, cycle))
    }

    /// Le dossier d'un élève : bilan, avis de l'équipe, derniers positionnements par composante.
    pub async fn c4_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<BilanDossierDto, EntDbError> {
        Self::exiger_staff(role)?;
        let (classe, cycle) = self.c4_cycle_eleve(etab, eleve).await?;
        let evalue = self
            .autoriser_eleve(etab, actor, role, Action::CompetencesEvaluer, eleve)
            .await?;
        let suit = self.c4_suit_la_classe(etab, actor, role, classe).await?;
        if !evalue && !suit {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, actor, role, eleve).await?;
        let annee = self.eva_annee_courante(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom: String = sqlx::query_scalar(
            "SELECT nom || ' ' || prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_bilan_cycle WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND cycle = $4",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .bind(cycle)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (avis, connaissances) = match id {
            Some(id) => {
                let avis: Vec<(String, String, Option<i16>, String, bool)> = sqlx::query_as(
                    "SELECT a.composante, coalesce(u.display_name, 'Membre de l''équipe'), a.niveau_suggere, a.texte, a.auteur_user_id = $3
                       FROM ent_bilan_cycle_avis a LEFT JOIN ent_user u ON u.id = a.auteur_user_id
                      WHERE a.etablissement_id = $1 AND a.bilan_id = $2 ORDER BY a.composante, a.maj_le",
                )
                .bind(etab)
                .bind(id)
                .bind(actor)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let pc: Vec<String> = sqlx::query_scalar(
                    "SELECT coalesce(c.signataire, u.display_name, 'Responsable') || CASE WHEN c.mode = 'papier' THEN ' (papier)' ELSE '' END
                       FROM ent_bilan_cycle_connaissance c LEFT JOIN ent_user u ON u.id = c.user_id
                       JOIN ent_bilan_cycle b ON b.id = c.bilan_id AND b.version_no = c.version_no
                      WHERE c.etablissement_id = $1 AND c.bilan_id = $2 ORDER BY c.le",
                )
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                (avis, pc)
            }
            None => (Vec::new(), Vec::new()),
        };
        // Appuis : les derniers positionnements de l'année rattachés à une composante du socle.
        let appuis: Vec<(String, String, String, NaiveDate)> = sqlx::query_as(
            "SELECT code, libelle_officiel, libelle, date_positionnement FROM (
                SELECT r.code, e.libelle_officiel, n.libelle, p.date_positionnement,
                       row_number() OVER (PARTITION BY r.code ORDER BY p.date_positionnement DESC, p.cree_le DESC) AS rang
                  FROM cmp_positionnement p
                  JOIN cmp_element e ON e.etablissement_id = p.etablissement_id AND e.id = p.element_id
                  JOIN ref_cmp_composante r ON r.id = e.composante_id
                  JOIN ref_cmp_echelle_niveau n ON n.id = p.niveau_id
                  JOIN ent_annee_scolaire y ON y.etablissement_id = p.etablissement_id AND y.id = $3
                       AND p.date_positionnement BETWEEN y.date_debut AND y.date_fin
                 WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.annule_le IS NULL) t
             WHERE rang <= 4 ORDER BY code, date_positionnement DESC",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let bilan = match id {
            Some(id) => Some(self.eva_bilan(etab, id).await?),
            None => None,
        };
        let statut = bilan
            .as_ref()
            .map(|b| b.statut.clone())
            .unwrap_or_else(|| "brouillon".into());
        Ok(BilanDossierDto {
            eleve_id: eleve,
            eleve: nom,
            cycle,
            bilan,
            composantes: COMPOSANTES_SOCLE
                .iter()
                .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
                .collect(),
            avis: avis
                .into_iter()
                .map(
                    |(composante, auteur, niveau_suggere, texte, de_moi)| BilanAvisDto {
                        composante,
                        auteur,
                        niveau_suggere,
                        texte,
                        de_moi,
                    },
                )
                .collect(),
            appuis: appuis
                .into_iter()
                .map(|(code, element, niveau, le)| BilanAppuiDto {
                    composante: composante_referentiel(&code).into(),
                    element,
                    niveau,
                    le,
                })
                .collect(),
            connaissances,
            peut_saisir: evalue && statut == "brouillon",
            peut_arreter: suit && statut == "brouillon",
            peut_viser: direction(role)
                && self
                    .a_action_etablissement(etab, actor, role, Action::BulletinsPublier)
                    .await?,
        })
    }

    /// Avis d'un membre de l'équipe sur une composante (interne, jamais publié). Texte et niveau vides : avis retiré.
    pub async fn c4_avis_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        b: &AvisBilanBody,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .autoriser_eleve(etab, actor, role, Action::CompetencesEvaluer, eleve)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, actor, role, eleve).await?;
        if !composante_connue(&b.composante)
            || b.niveau_suggere.is_some_and(|n| !(1..=4).contains(&n))
            || b.texte.chars().count() > 300
        {
            return Err(invalide(
                "avis invalide : composante du socle, niveau de 1 à 4, 300 caractères au plus",
            ));
        }
        let (_, cycle) = self.c4_cycle_eleve(etab, eleve).await?;
        let annee = self.eva_annee_courante(etab).await?;
        let texte = b.texte.trim();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_bilan_cycle (id, etablissement_id, eleve_id, annee_id, cycle, saisi_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, eleve_id, annee_id, cycle) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .bind(cycle)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (id, statut): (Uuid, String) = sqlx::query_as(
            "SELECT id, statut FROM ent_bilan_cycle WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND cycle = $4 FOR UPDATE",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .bind(cycle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if statut != "brouillon" {
            return Err(conflit("le bilan est déjà arrêté : les avis sont clos"));
        }
        if texte.is_empty() && b.niveau_suggere.is_none() {
            sqlx::query("DELETE FROM ent_bilan_cycle_avis WHERE etablissement_id = $1 AND bilan_id = $2 AND composante = $3 AND auteur_user_id = $4")
                .bind(etab)
                .bind(id)
                .bind(&b.composante)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query(
                "INSERT INTO ent_bilan_cycle_avis (etablissement_id, bilan_id, composante, auteur_user_id, niveau_suggere, texte)
                 VALUES ($1,$2,$3,$4,$5,$6)
                 ON CONFLICT (bilan_id, composante, auteur_user_id) DO UPDATE SET niveau_suggere = EXCLUDED.niveau_suggere,
                    texte = EXCLUDED.texte, maj_le = now()",
            )
            .bind(etab)
            .bind(id)
            .bind(&b.composante)
            .bind(actor)
            .bind(b.niveau_suggere)
            .bind(texte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Dernière période de notes d'une année : sa publication ouvre le bilan aux familles.
    async fn c4_derniere_periode(
        &self,
        etab: Uuid,
        annee: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = sqlx::query_scalar(
            "SELECT p.id FROM ent_note_periode p
               JOIN ent_annee_scolaire a ON a.etablissement_id = p.etablissement_id AND a.id = $2
              WHERE p.etablissement_id = $1 AND p.date_fin BETWEEN a.date_debut AND a.date_fin
              ORDER BY p.date_fin DESC, p.date_debut DESC, p.id LIMIT 1",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    async fn c4_exiger_chef(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        if direction(role)
            && self
                .a_action_etablissement(etab, actor, role, Action::BulletinsPublier)
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Visa du chef d'établissement : seul un bilan arrêté se vise ; il est ensuite figé.
    pub async fn c4_viser_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<BilanCycleDto, EntDbError> {
        self.c4_exiger_chef(etab, actor, role).await?;
        let b = self.eva_bilan(etab, id).await?;
        if b.statut == "vise" {
            return Ok(b);
        }
        if b.statut != "valide" {
            return Err(conflit("seul un bilan arrêté peut être visé"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE ent_bilan_cycle SET statut = 'vise', vise_par_user_id = $3, vise_le = now(), updated_at = now()
                      WHERE etablissement_id = $1 AND id = $2 AND statut = 'valide'")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.eva_bilan(etab, id).await
    }

    /// Réouverture motivée (arrêté ou visé) : l'état précédent est conservé, la version change.
    pub async fn c4_rouvrir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<BilanCycleDto, EntDbError> {
        self.c4_exiger_chef(etab, actor, role).await?;
        let motif = motif.trim();
        if !(3..=500).contains(&motif.chars().count()) {
            return Err(invalide("un motif est nécessaire (3 à 500 caractères)"));
        }
        let b = self.eva_bilan(etab, id).await?;
        if b.statut == "brouillon" {
            return Err(conflit("ce bilan n'est pas arrêté"));
        }
        let contenu = serde_json::to_string(&b).map_err(|_| invalide("bilan illisible"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_bilan_cycle_version (etablissement_id, bilan_id, version_no, statut, contenu, motif, rouvert_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (bilan_id, version_no) DO NOTHING",
        )
        .bind(etab)
        .bind(id)
        .bind(b.version)
        .bind(&b.statut)
        .bind(contenu)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 1 {
            sqlx::query(
                "UPDATE ent_bilan_cycle SET statut = 'brouillon', version_no = version_no + 1, valide_par_user_id = NULL,
                        valide_le = NULL, vise_par_user_id = NULL, vise_le = NULL, updated_at = now()
                  WHERE etablissement_id = $1 AND id = $2 AND version_no = $3",
            )
            .bind(etab)
            .bind(id)
            .bind(b.version)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.eva_bilan(etab, id).await
    }

    /// Prise de connaissance d'un responsable, en ligne : sur un bilan qu'il voit (arrêté et publié).
    pub async fn c4_connaissance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let vus = self
            .bilans_cycle_eleve_for_actor(etab, actor, role, eleve)
            .await?;
        let b = vus.iter().find(|b| b.id == id).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_bilan_cycle_connaissance (id, etablissement_id, bilan_id, version_no, user_id, mode)
             VALUES ($1,$2,$3,$4,$5,'en_ligne') ON CONFLICT (etablissement_id, bilan_id, version_no, user_id) WHERE user_id IS NOT NULL DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(b.version)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Retour papier d'une famille sans compte, saisi par la direction ou le secrétariat des bulletins.
    pub async fn c4_connaissance_papier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        signataire: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if !self
            .a_action_etablissement(etab, actor, role, Action::BulletinsPublier)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let signataire = signataire.trim();
        if signataire.is_empty() || signataire.chars().count() > 120 {
            return Err(invalide("indiquez qui a signé (120 caractères au plus)"));
        }
        let b = self.eva_bilan(etab, id).await?;
        if b.statut == "brouillon" {
            return Err(conflit("ce bilan n'est pas encore arrêté"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_bilan_cycle_connaissance (id, etablissement_id, bilan_id, version_no, signataire, mode, saisi_par)
             SELECT $1,$2,$3,$4,$5,'papier',$6 WHERE NOT EXISTS (SELECT 1 FROM ent_bilan_cycle_connaissance
                 WHERE etablissement_id = $2 AND bilan_id = $3 AND version_no = $4 AND signataire = $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(b.version)
        .bind(signataire)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Relance les responsables des élèves dont le bilan visé **et visible d'eux** n'a aucune prise de connaissance (un
    /// avis neutre, une fois par jour et par bilan). Rend le nombre d'avis préparés.
    pub async fn c4_relancer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<usize, EntDbError> {
        self.c4_exiger_chef(etab, actor, role).await?;
        let tableau = self.c4_classe_for_actor(etab, actor, role, classe).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let derniere = self
            .c4_derniere_periode(etab, self.eva_annee_courante(etab).await?)
            .await?;
        let mut a_relancer: Vec<(Uuid, Uuid)> = Vec::new();
        for l in tableau
            .lignes
            .iter()
            .filter(|l| l.statut == "vise" && l.connaissances == 0)
        {
            let Some(bilan) = l.bilan_id else { continue };
            // Même condition que la lecture par la famille : le bulletin de la dernière période est publié.
            let publiees = self.periodes_publiees_famille(etab, l.eleve_id).await?;
            if derniere.is_some_and(|p| publiees.contains(&p)) {
                a_relancer.push((l.eleve_id, bilan));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut n = 0;
        for (eleve, bilan) in a_relancer {
            // Un événement par jour : une relance réapparaît même si la précédente a été lue.
            let evenement = {
                use sha2::{Digest, Sha256};
                let h = Sha256::digest(format!("bilan_cycle:{bilan}:{jour}").as_bytes());
                Uuid::from_slice(&h[..16]).expect("16 octets")
            };
            for r in crate::campagnes::responsables_de(&mut tx, etab, &[eleve]).await? {
                crate::notifications::notifier_personne(
                    &mut tx,
                    crate::notifications::EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: r.user_id,
                        kind: "bilan_cycle",
                        titre: "Un bilan attend votre lecture",
                        corps: "Un bilan de fin de cycle de votre enfant attend votre prise de connaissance.",
                        eleve_id: Some(eleve),
                        notification_id: None,
                        source_type: "systeme",
                        source_id: bilan,
                        cle_dedup: format!("bilan_cycle:{bilan}:{}:{jour}", r.user_id),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["push"],
                    },
                    evenement,
                    chrono::Utc::now(),
                )
                .await?;
                n += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_fixture_mobile_a_la_forme_du_serveur() {
        let p = format!(
            "{}/../../contrat/mobile/bilans_cycle/liste.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let lu: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).expect(&p)).unwrap();
        let l: Vec<BilanCycleDto> = serde_json::from_value(lu["corps"].clone()).unwrap();
        assert_eq!(serde_json::to_value(l).unwrap(), lu["corps"]);
    }

    #[test]
    fn seuls_les_niveaux_de_fin_de_cycle() {
        assert_eq!(
            (
                cycle_de_fin("CE2"),
                cycle_de_fin("6e"),
                cycle_de_fin("3EME")
            ),
            (Some(2), Some(3), Some(4))
        );
        assert_eq!(
            (
                cycle_de_fin("5E"),
                cycle_de_fin("CM2"),
                cycle_de_fin("2NDE")
            ),
            (None, None, None)
        );
    }
}
