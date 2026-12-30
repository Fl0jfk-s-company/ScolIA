//! Socle 14, AS6 : personnes à qui l'accès est refusé (ACS-215 à 218), accès temporaires des prestataires (209, 210),
//! posture de vigilance (219). La direction (`accueil.securite.valider`) écrit et voit le motif ; l'accueil
//! (`accueil.visiteurs`) ne voit que la consigne. Le rapprochement par nom alerte, il ne refuse jamais tout seul.

use crate::frm_moteur::plier;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::accueil::*;
use uuid::Uuid;

fn court(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

/// Clé de rapprochement : minuscules sans accents, tirets et espaces multiples aplatis.
fn cle_nom(nom: &str, prenom: &str) -> String {
    plier(&format!("{nom} {prenom}").replace(['-', '\''], " "))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

impl PgEnt {
    async fn jour_acces(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<NaiveDate, EntDbError> {
        sqlx::query_scalar("SELECT ($2 AT TIME ZONE ent_internat_fuseau($1))::date")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut **tx)
            .await
            .map_err(db)
    }

    /// Consigne si le visiteur saisi porte le nom d'une personne refusée ; la direction est prévenue (sans nom).
    pub(crate) async fn rapprocher_acces_refuse(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        nom: &str,
        prenom: &str,
        visite: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<String>, EntDbError> {
        let jour = self.jour_acces(tx, etab, maintenant).await?;
        let l: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT nom, prenom, consigne FROM ent_accueil_acces_refuse
              WHERE etablissement_id = $1 AND leve_le IS NULL AND (fin IS NULL OR fin >= $2)",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let vu = cle_nom(nom, prenom);
        let inverse = cle_nom(prenom, nom);
        let Some((_, _, consigne)) = l.into_iter().find(|(n, p, _)| {
            let k = cle_nom(n, p);
            k == vu || k == inverse
        }) else {
            return Ok(None);
        };
        let comptes = self
            .porteurs_du_droit_conn(tx, etab, Action::AccueilSecuriteValider)
            .await?;
        crate::accueil_as10::remettre(
            tx,
            etab,
            &comptes,
            "accueil.danger",
            "Accueil : visiteur à vérifier",
            "Un visiteur porte le nom d'une personne à qui l'accès est refusé. Ouvrez ScolIA.",
            visite,
            &format!("accueil.acces_refuse:{visite}"),
            maintenant,
        )
        .await?;
        Ok(Some(consigne))
    }

    pub async fn acces_refuses_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AccesRefuseDto>, EntDbError> {
        let direction = self
            .fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await
            .is_ok();
        if !direction {
            self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.jour_acces(&mut tx, etab, maintenant).await?;
        type L = (
            Uuid,
            String,
            String,
            String,
            String,
            Option<NaiveDate>,
            DateTime<Utc>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT id, nom, prenom, consigne, motif, fin, pose_le FROM ent_accueil_acces_refuse
              WHERE etablissement_id = $1 AND leve_le IS NULL AND (fin IS NULL OR fin >= $2)
              ORDER BY nom, prenom LIMIT 500",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, nom, prenom, consigne, motif, fin, pose_le)| AccesRefuseDto {
                    id,
                    nom,
                    prenom,
                    consigne,
                    motif: direction.then_some(motif),
                    fin,
                    pose_le,
                },
            )
            .collect())
    }

    pub async fn refuser_acces_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AccesRefuseSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let nom = court(&b.nom, 100, "nom : 1 à 100 caractères")?;
        let prenom = court(&b.prenom, 100, "prénom : 1 à 100 caractères")?;
        let consigne = court(&b.consigne, 300, "consigne : 1 à 300 caractères")?;
        let motif = court(&b.motif, 1000, "motif : 1 à 1000 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.jour_acces(&mut tx, etab, maintenant).await?;
        if b.fin.is_some_and(|f| f < jour) {
            return Err(refus("la date de fin est passée"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_acces_refuse (id, etablissement_id, nom, prenom, consigne, motif, fin, pose_par, pose_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(nom)
        .bind(prenom)
        .bind(consigne)
        .bind(motif)
        .bind(b.fin)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn lever_acces_refuse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &LeveeAccesDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let motif = court(&b.motif, 300, "motif de la levée : 1 à 300 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_acces_refuse SET leve_par = $3, leve_le = $4, leve_motif = $5
              WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("accès refusé introuvable ou déjà levé"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn acces_temporaires_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AccesTemporaireDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.jour_acces(&mut tx, etab, maintenant).await?;
        type L = (Uuid, String, String, NaiveDate, NaiveDate, String);
        let l: Vec<L> = sqlx::query_as(
            "SELECT id, organisme, referent, debut, fin, intervenants FROM ent_accueil_acces_temporaire
              WHERE etablissement_id = $1 AND clos_le IS NULL AND fin >= $2
              ORDER BY debut, organisme LIMIT 200",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, organisme, referent, debut, fin, intervenants)| AccesTemporaireDto {
                    id,
                    organisme,
                    referent,
                    debut,
                    fin,
                    intervenants,
                    en_cours: debut <= jour,
                },
            )
            .collect())
    }

    pub async fn creer_acces_temporaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AccesTemporaireSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let organisme = court(&b.organisme, 120, "organisme : 1 à 120 caractères")?;
        let referent = court(&b.referent, 80, "référent : 1 à 80 caractères")?;
        let intervenants = b
            .intervenants
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if intervenants.is_empty() || intervenants.chars().count() > 2000 {
            return Err(refus(
                "indiquer les intervenants (un par ligne, 2000 caractères au plus)",
            ));
        }
        if b.fin < b.debut || (b.fin - b.debut).num_days() > 366 {
            return Err(refus("période invalide (un an au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.jour_acces(&mut tx, etab, maintenant).await?;
        if b.fin < jour {
            return Err(refus("la période est passée"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_acces_temporaire
               (id, etablissement_id, organisme, referent, debut, fin, intervenants, cree_par, cree_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(organisme)
        .bind(referent)
        .bind(b.debut)
        .bind(b.fin)
        .bind(intervenants)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn clore_acces_temporaire_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_acces_temporaire SET clos_le = $3
              WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(DomainError::NotFound.into());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn posture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<PostureDto, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT niveau, consignes, posee_le FROM ent_accueil_posture
              WHERE etablissement_id = $1 ORDER BY posee_le DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(match l {
            Some((niveau, consignes, le)) => PostureDto {
                niveau,
                consignes,
                posee_le: Some(le),
            },
            None => PostureDto {
                niveau: "vigilance".into(),
                ..Default::default()
            },
        })
    }

    pub async fn regler_posture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PostureDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        if !POSTURES.iter().any(|(c, _)| *c == b.niveau) {
            return Err(refus("niveau inconnu"));
        }
        if b.consignes.chars().count() > 1000 {
            return Err(refus("consignes : 1000 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_accueil_posture (id, etablissement_id, niveau, consignes, posee_par, posee_le)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&b.niveau)
        .bind(b.consignes.trim())
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

impl PgEnt {
    /// Bilan d'une période (ACS-315) : des comptages, sans aucune donnée nominative. Réservé à la direction.
    pub async fn pilotage_accueil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<PilotageLigneDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilSecuriteValider)
            .await?;
        if au < du || (au - du).num_days() > 400 {
            return Err(refus("période invalide (400 jours au plus)"));
        }
        let lignes = [
            ("Visiteurs reçus", "ent_accueil_visite", "arrivee_le", ""),
            (
                "Élèves remis à un tiers",
                "ent_accueil_remise",
                "a",
                " AND issue = 'remis'",
            ),
            (
                "Remises refusées",
                "ent_accueil_remise",
                "a",
                " AND issue = 'refuse'",
            ),
            (
                "Alertes réelles",
                "ent_accueil_alerte",
                "declenchee_le",
                " AND NOT exercice",
            ),
            (
                "Exercices",
                "ent_accueil_alerte",
                "declenchee_le",
                " AND exercice",
            ),
            (
                "Faits de main courante",
                "ent_accueil_mc_entree",
                "survenu_le",
                " AND nature = 'fait'",
            ),
            (
                "Recherches d'élève ouvertes",
                "ent_accueil_recherche",
                "signale_le",
                "",
            ),
        ];
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut out = Vec::with_capacity(lignes.len() + 1);
        for (libelle, table, colonne, filtre) in lignes {
            let nombre: i64 = sqlx::query_scalar(&format!(
                "SELECT count(*) FROM {table} WHERE etablissement_id = $1 \
                   AND ({colonne} AT TIME ZONE ent_internat_fuseau($1))::date BETWEEN $2 AND $3{filtre}"
            ))
            .bind(etab)
            .bind(du)
            .bind(au)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            out.push(PilotageLigneDto {
                libelle: libelle.to_string(),
                nombre,
            });
        }
        let refuses: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_accueil_acces_refuse WHERE etablissement_id = $1 AND leve_le IS NULL",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        out.push(PilotageLigneDto {
            libelle: "Accès refusés en vigueur".to_string(),
            nombre: refuses,
        });
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

impl PgEnt {
    /// « Numéro connu : mère de Léa » (ACS-331). Lecture journalisée ; les élèves protégés ne sont pas nommés.
    pub async fn reconnaitre_appelant_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        numero: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AppelantDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AccueilRemise)
            .await?;
        let numero = crate::dossier_personnes::normaliser_telephone(numero)
            .ok_or_else(|| refus("numéro de téléphone non reconnu"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            String,
            String,
            Option<DateTime<Utc>>,
            Option<Uuid>,
            Option<String>,
            Option<String>,
            Option<String>,
        );
        let lignes: Vec<L> = sqlx::query_as(
            "SELECT p.id, p.nom, COALESCE(p.prenom, ''), c.verifiee_le, l.eleve_id, l.lien, e.prenom, e.nom
               FROM ent_personne_coordonnee c
               JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
               LEFT JOIN ent_eleve_lien l ON l.etablissement_id = c.etablissement_id AND l.personne_id = p.id
                     AND l.suspendu_le IS NULL
               LEFT JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = l.eleve_id
              WHERE c.etablissement_id = $1 AND c.au IS NULL AND c.valeur = $2
                AND c.type IN ('mobile', 'fixe', 'professionnel')
              ORDER BY p.nom, p.prenom, e.prenom LIMIT 50",
        )
        .bind(etab)
        .bind(&numero)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_accueil_lecture (id, etablissement_id, user_id, objet, a) VALUES ($1,$2,$3,'appelant',$4)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let eleves: Vec<Uuid> = lignes.iter().filter_map(|l| l.4).collect();
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, &eleves, "accueil.appelant")
            .await?;
        let mut out: Vec<(Uuid, AppelantDto)> = Vec::new();
        for (pid, nom, prenom, verifie_le, eleve, lien, e_prenom, e_nom) in lignes {
            if !out.iter().any(|(i, _)| *i == pid) {
                out.push((
                    pid,
                    AppelantDto {
                        nom,
                        prenom,
                        liens: Vec::new(),
                        verifie_le,
                    },
                ));
            }
            if let (Some(eleve), Some(lien), Some(ep), Some(en)) = (eleve, lien, e_prenom, e_nom) {
                if !caches.contains(&eleve) {
                    if let Some((_, a)) = out.iter_mut().find(|(i, _)| *i == pid) {
                        a.liens
                            .push(format!("{} de {ep} {en}", libelle_lien(&lien)));
                    }
                }
            }
        }
        Ok(out.into_iter().map(|(_, a)| a).collect())
    }
}

/// Le lien en clair, pour la personne qui décroche.
fn libelle_lien(code: &str) -> &'static str {
    match code {
        "mere" => "Mère",
        "pere" => "Père",
        "tuteur" => "Tuteur ou tutrice",
        _ => "Proche",
    }
}

#[cfg(test)]
mod tests {
    use super::{cle_nom, libelle_lien};

    #[test]
    fn le_lien_se_lit_en_clair() {
        assert_eq!(libelle_lien("mere"), "Mère");
        assert_eq!(libelle_lien("autre"), "Proche");
    }

    #[test]
    fn rapprochement_sans_accents_ni_tirets() {
        assert_eq!(
            cle_nom("Lefèvre", "Jean-Marc"),
            cle_nom("LEFEVRE", "jean marc")
        );
        assert_ne!(cle_nom("Lefevre", "Jean"), cle_nom("Lefevre", "Jeanne"));
    }
}
