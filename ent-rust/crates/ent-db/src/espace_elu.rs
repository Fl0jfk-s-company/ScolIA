//! Socle 46, lots DEM7 (espace élu et communication) et DEM13 (conservation des données d'élection). Migration 7533.
//! Conception : `46_INSTANCES.md` §5.8, §12, §14, §17.3, §20.7, §20.11 ; R-IVD12 (corrigée, §31), R-IVD13, R-IVD23.
//!
//! - **Annuaire des élus** : nom, instance, collège, classe pour un élève. **Jamais de coordonnée.** Un élève à identité
//!   protégée reste sous mention neutre. Visible des familles, des élèves et des personnels de l'établissement.
//! - **Associations de parents** : tiers sans aucun accès aux données des familles ; la direction les déclare.
//! - **Accord exprès** : seul le parent, depuis son compte, le donne ou le retire ; horodaté, en ajout seul.
//! - **Liste communicable** : les seuls consentants (D111-7 et s.), sans adresse ni courriel pour une personne ou une
//!   famille protégée, sans les personnes « ne pas solliciter » ; chaque export est journalisé.
//! - **Purge** : listes électorales, émargements et réclamations, après la durée **réglée par l'établissement** (aucune
//!   purge sur une valeur par défaut) ; aperçu puis confirmation ; résultats et procès-verbaux conservés.

use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::assiduite_as9b::cellule_csv;
use crate::elections_ca::CATEGORIES;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct EluAnnuaire {
    pub instance_libelle: String,
    pub college_libelle: Option<String>,
    pub qualite: String,
    pub nom: String,
    pub classe: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RepresentantAsso {
    pub id: Uuid,
    pub nom: String,
    pub qualite: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssociationPublique {
    pub id: Uuid,
    pub nom: String,
    pub presentation: Option<String>,
    pub contact_public: Option<String>,
    pub representants: Vec<RepresentantAsso>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AnnuaireElus {
    pub elus: Vec<EluAnnuaire>,
    pub associations: Vec<AssociationPublique>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccordAsso {
    pub association_id: Uuid,
    pub nom: String,
    pub accorde: bool,
    pub depuis: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesAccords {
    /// Faux si le compte n'est pas celui d'un parent titulaire de l'autorité parentale.
    pub concerne: bool,
    pub accords: Vec<AccordAsso>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssociationGeree {
    pub association: AssociationPublique,
    pub consentants: u32,
    pub dernier_export: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreerAssociation {
    pub nom: String,
    pub presentation: Option<String>,
    pub contact_public: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AjouterRepresentant {
    pub personne_id: Uuid,
    pub qualite: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportAssociation {
    pub nom_fichier: String,
    pub nombre: u32,
    pub csv: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DureeConservation {
    pub categorie: String,
    /// `None` : non réglée, aucune purge possible pour cette catégorie.
    pub duree_mois: Option<i16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElectionAPurger {
    pub election_id: Uuid,
    pub libelle: String,
    pub categorie: String,
    pub date_scrutin: NaiveDate,
    pub purgeable_le: NaiveDate,
    pub electeurs: u32,
    pub emargements: u32,
    pub reclamations: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct PurgeElection {
    pub election_id: Uuid,
    pub libelle: String,
    pub le: DateTime<Utc>,
    pub electeurs: u32,
    pub emargements: u32,
    pub reclamations: u32,
    pub duree_mois: i16,
    pub visa_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConservationElections {
    pub durees: Vec<DureeConservation>,
    /// Ce que la purge effacerait aujourd'hui (échéance atteinte).
    pub apercu: Vec<ElectionAPurger>,
    pub purges: Vec<PurgeElection>,
}

impl PgEnt {
    async fn elu_exiger_gestion(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::InstancesGerer)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Personnel, élève, ou responsable d'un élève de l'établissement.
    async fn elu_exiger_membre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::InstancesLire)
            .await?
        {
            return Ok(());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)
                 OR EXISTS (SELECT 1 FROM ent_personne p JOIN ent_eleve_lien_actif l
                              ON l.etablissement_id = p.etablissement_id AND l.personne_id = p.id
                             WHERE p.etablissement_id = $1 AND p.user_id = $2)",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// IVD-112 : annuaire des élus et des associations de parents.
    pub async fn annuaire_elus_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<AnnuaireElus, EntDbError> {
        self.elu_exiger_membre(etab, acteur, role).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let elus = sqlx::query(
            "SELECT i.libelle AS instance_libelle, col.libelle AS college_libelle, s.qualite,
                    CASE WHEN p.eleve_id IS NOT NULL AND ent_eleve_confidentiel($1, p.eleve_id) THEN 'Élu (identité non diffusée)'
                         ELSE btrim(COALESCE(p.prenom, '') || ' ' || p.nom) END AS nom,
                    CASE WHEN p.eleve_id IS NULL OR ent_eleve_confidentiel($1, p.eleve_id) THEN NULL
                         ELSE (SELECT c.libelle FROM ent_affectation a JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                                WHERE a.etablissement_id = $1 AND a.eleve_id = p.eleve_id AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2)
                                ORDER BY a.date_debut DESC LIMIT 1) END AS classe
               FROM ent_mandat m
               JOIN ent_instance i ON i.etablissement_id = m.etablissement_id AND i.id = m.instance_id AND i.etat = 'active'
               JOIN ent_instance_siege s ON s.etablissement_id = m.etablissement_id AND s.id = m.siege_id
               JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id
               LEFT JOIN ref_instance_college col ON col.type_id = i.type_id AND col.code = s.college_code
              WHERE m.etablissement_id = $1 AND m.fondement = 'election' AND m.du <= $2
                AND (COALESCE(m.clos_le, m.au_prevu) IS NULL OR $2 < COALESCE(m.clos_le, m.au_prevu))
              ORDER BY lower(i.libelle), col.ordre NULLS LAST, s.qualite DESC, lower(p.nom), lower(COALESCE(p.prenom, ''))",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| EluAnnuaire {
            instance_libelle: r.get("instance_libelle"),
            college_libelle: r.get("college_libelle"),
            qualite: r.get("qualite"),
            nom: r.get("nom"),
            classe: r.get("classe"),
        })
        .collect();
        let associations = associations_actives(&mut tx, etab).await?;
        Ok(AnnuaireElus { elus, associations })
    }

    /// L'état de mes accords, association par association.
    pub async fn mes_accords_associations(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<MesAccords, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(personne) = parent_du_compte(&mut tx, etab, acteur).await? else {
            return Ok(MesAccords {
                concerne: false,
                accords: Vec::new(),
            });
        };
        let accords = sqlx::query(
            "SELECT a.id, a.nom, d.accorde, d.cree_le FROM ent_asso_parents a
               LEFT JOIN LATERAL (SELECT c.accorde, c.cree_le FROM ent_asso_consentement c
                     WHERE c.etablissement_id = a.etablissement_id AND c.association_id = a.id AND c.personne_id = $2
                     ORDER BY c.cree_le DESC, c.id LIMIT 1) d ON true
              WHERE a.etablissement_id = $1 AND a.retiree_le IS NULL ORDER BY lower(a.nom)",
        )
        .bind(etab)
        .bind(personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| AccordAsso {
            association_id: r.get("id"),
            nom: r.get("nom"),
            accorde: r.get::<Option<bool>, _>("accorde").unwrap_or(false),
            depuis: r.get("cree_le"),
        })
        .collect();
        Ok(MesAccords {
            concerne: true,
            accords,
        })
    }

    /// IVD-284 : le parent donne ou retire son accord exprès, pour lui seul.
    pub async fn accord_association_poser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        association_id: Uuid,
        accorde: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let personne = parent_du_compte(&mut tx, etab, acteur)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        association_active(&mut tx, etab, association_id).await?;
        sqlx::query("INSERT INTO ent_asso_consentement (id, etablissement_id, association_id, personne_id, accorde, donne_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(association_id)
            .bind(personne)
            .bind(accorde)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// IVD-213 : déclarer une association.
    pub async fn association_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: CreerAssociation,
    ) -> Result<Uuid, EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        if !texte_ligne(&cmd.nom, 1, 120) {
            return Err(refus(
                RefusMetier::Invalide,
                "nom : 1 à 120 caractères, sur une ligne",
            ));
        }
        let presentation = cmd
            .presentation
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if presentation.is_some_and(|t| t.chars().count() > 1000) {
            return Err(refus(
                RefusMetier::Invalide,
                "présentation : 1 000 caractères au plus",
            ));
        }
        let contact = cmd
            .contact_public
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty());
        if contact.is_some_and(|t| !texte_ligne(t, 1, 200)) {
            return Err(refus(
                RefusMetier::Invalide,
                "contact de l'association : 200 caractères au plus, sur une ligne",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_asso_parents (id, etablissement_id, nom, presentation, contact_public, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(cmd.nom.trim())
            .bind(presentation)
            .bind(contact)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus(RefusMetier::Conflit, "une association porte déjà ce nom"),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn association_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_asso_parents SET retiree_le = now(), retiree_par = $3 WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les représentants sont désignés par l'association et enregistrés par la direction (R-IVD43).
    pub async fn representant_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        association_id: Uuid,
        cmd: AjouterRepresentant,
    ) -> Result<(), EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        if !texte_ligne(&cmd.qualite, 1, 80) {
            return Err(refus(
                RefusMetier::Invalide,
                "qualité : 1 à 80 caractères, sur une ligne",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        association_active(&mut tx, etab, association_id).await?;
        let n = sqlx::query(
            "INSERT INTO ent_asso_representant (id, etablissement_id, association_id, personne_id, qualite, cree_par)
             SELECT $1, $2, $3, p.id, $5, $6 FROM ent_personne p
              WHERE p.etablissement_id = $2 AND p.id = $4 AND p.eleve_id IS NULL AND p.fusionnee_dans IS NULL",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(association_id)
        .bind(cmd.personne_id)
        .bind(cmd.qualite.trim())
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus(RefusMetier::Conflit, "cette personne représente déjà l'association"),
            _ => db(e),
        })?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn representant_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_asso_representant SET fin_le = now(), fin_par = $3 WHERE etablissement_id = $1 AND id = $2 AND fin_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn associations_gestion_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AssociationGeree>, EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut out = Vec::new();
        for association in associations_actives(&mut tx, etab).await? {
            let consentants = communicables(&mut tx, etab, association.id, jour)
                .await?
                .len() as u32;
            let (dernier_export,): (Option<DateTime<Utc>>,) = sqlx::query_as("SELECT max(cree_le) FROM ent_asso_export WHERE etablissement_id = $1 AND association_id = $2")
                .bind(etab)
                .bind(association.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            out.push(AssociationGeree {
                association,
                consentants,
                dernier_export,
            });
        }
        Ok(out)
    }

    /// R-IVD12 : la liste des seuls consentants, journalisée dans la même transaction.
    pub async fn association_exporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        association_id: Uuid,
    ) -> Result<ExportAssociation, EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        association_active(&mut tx, etab, association_id).await?;
        let lignes = communicables(&mut tx, etab, association_id, jour).await?;
        let mut csv = String::from("Nom;Prénom;Adresse postale;Courriel\n");
        for l in &lignes {
            csv.push_str(
                &[&l.nom, &l.prenom, &l.adresse, &l.courriel]
                    .map(|c| cellule_csv(c))
                    .join(";"),
            );
            csv.push('\n');
        }
        let empreinte = Sha256::digest(csv.as_bytes())
            .iter()
            .map(|o| format!("{o:02x}"))
            .collect::<String>();
        sqlx::query("INSERT INTO ent_asso_export (id, etablissement_id, association_id, exporte_par, nombre, empreinte) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(association_id)
            .bind(acteur)
            .bind(lignes.len() as i32)
            .bind(&empreinte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ExportAssociation {
            nom_fichier: format!("parents-consentants-{jour}.csv"),
            nombre: lignes.len() as u32,
            csv,
        })
    }

    pub async fn conservation_elections_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ConservationElections, EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reglees: Vec<(String, i16)> = sqlx::query_as("SELECT categorie, duree_mois FROM ent_election_conservation WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let durees = CATEGORIES
            .iter()
            .map(|c| DureeConservation {
                categorie: (*c).to_string(),
                duree_mois: reglees.iter().find(|(k, _)| k == c).map(|(_, d)| *d),
            })
            .collect();
        let apercu = echues(&mut tx, etab, jour, None)
            .await?
            .into_iter()
            .map(|(e, _)| e)
            .collect();
        let purges = purges_faites(&mut tx, etab, None).await?;
        Ok(ConservationElections {
            durees,
            apercu,
            purges,
        })
    }

    pub async fn conservation_duree_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie: &str,
        duree_mois: i16,
    ) -> Result<(), EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        if !CATEGORIES.contains(&categorie) {
            return Err(refus(
                RefusMetier::Invalide,
                "catégorie d'élection inconnue",
            ));
        }
        if !(3..=120).contains(&duree_mois) {
            return Err(refus(RefusMetier::Invalide, "durée : de 3 à 120 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_election_conservation (etablissement_id, categorie, duree_mois, modifie_par) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, categorie) DO UPDATE SET duree_mois = EXCLUDED.duree_mois, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(categorie)
        .bind(duree_mois)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// IVD-258 : purge confirmée d'une élection échue. La trace est posée **avant** les suppressions, même transaction.
    pub async fn election_purger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        election_id: Uuid,
        confirmation: bool,
        visa_ref: Option<String>,
    ) -> Result<PurgeElection, EntDbError> {
        self.elu_exiger_gestion(etab, acteur, role).await?;
        if !confirmation {
            return Err(refus(
                RefusMetier::Invalide,
                "la purge est définitive : confirmation obligatoire",
            ));
        }
        let visa = visa_ref.as_deref().map(str::trim).filter(|v| !v.is_empty());
        if visa.is_some_and(|v| !texte_ligne(v, 1, 120)) {
            return Err(refus(
                RefusMetier::Invalide,
                "référence du visa : 120 caractères au plus, sur une ligne",
            ));
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "SELECT id FROM ent_election WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(election_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (cible, duree) = echues(&mut tx, etab, jour, Some(election_id))
            .await?
            .pop()
            .ok_or_else(|| refus(RefusMetier::Conflit, "rien à purger : durée non réglée ou non échue, recours ouvert, ou purge déjà faite"))?;
        sqlx::query(
            "INSERT INTO ent_election_purge (id, etablissement_id, election_id, purge_par, electeurs, emargements, reclamations, duree_mois, visa_ref)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(election_id)
        .bind(acteur)
        .bind(cible.electeurs as i32)
        .bind(cible.emargements as i32)
        .bind(cible.reclamations as i32)
        .bind(duree)
        .bind(visa)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("SELECT set_config('ent.purge_election', $1, true)")
            .bind(election_id.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for requete in [
            "DELETE FROM ent_election_emargement WHERE etablissement_id = $1 AND election_id = $2",
            "DELETE FROM ent_election_reclamation WHERE etablissement_id = $1 AND election_id = $2",
            "DELETE FROM ent_election_electeur WHERE etablissement_id = $1 AND election_id = $2",
        ] {
            sqlx::query(requete)
                .bind(etab)
                .bind(election_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let trace = purges_faites(&mut tx, etab, Some(election_id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(trace)
    }
}

async fn parent_du_compte(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    let r: Option<(Uuid,)> = sqlx::query_as(
        "SELECT p.id FROM ent_personne p
          WHERE p.etablissement_id = $1 AND p.user_id = $2 AND p.eleve_id IS NULL AND p.fusionnee_dans IS NULL
            AND EXISTS (SELECT 1 FROM ent_eleve_lien_actif l WHERE l.etablissement_id = $1 AND l.personne_id = p.id AND l.autorite_parentale)",
    )
    .bind(etab)
    .bind(acteur)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.map(|(i,)| i))
}

async fn association_active(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("SELECT id FROM ent_asso_parents WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL")
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .map(|_| ())
        .ok_or_else(introuvable)
}

/// Ordre alphabétique pour toutes : aucune association n'est mise en avant (R-IVD23).
async fn associations_actives(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<AssociationPublique>, EntDbError> {
    let reps = sqlx::query(
        "SELECT r.id, r.association_id, r.qualite, btrim(COALESCE(p.prenom, '') || ' ' || p.nom) AS nom FROM ent_asso_representant r
           JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = r.personne_id
          WHERE r.etablissement_id = $1 AND r.fin_le IS NULL ORDER BY lower(p.nom)",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let assos = sqlx::query("SELECT id, nom, presentation, contact_public FROM ent_asso_parents WHERE etablissement_id = $1 AND retiree_le IS NULL ORDER BY lower(nom)")
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    Ok(assos
        .into_iter()
        .map(|a| {
            let id: Uuid = a.get("id");
            AssociationPublique {
                id,
                nom: a.get("nom"),
                presentation: a.get("presentation"),
                contact_public: a.get("contact_public"),
                representants: reps
                    .iter()
                    .filter(|r| r.get::<Uuid, _>("association_id") == id)
                    .map(|r| RepresentantAsso {
                        id: r.get("id"),
                        nom: r.get("nom"),
                        qualite: r.get("qualite"),
                    })
                    .collect(),
            }
        })
        .collect())
}

struct Communicable {
    nom: String,
    prenom: String,
    adresse: String,
    courriel: String,
}

/// Dernier choix = accord, parent titulaire de l'autorité parentale d'un élève présent, hors « ne pas solliciter ».
async fn communicables(
    conn: &mut PgConnection,
    etab: Uuid,
    association: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Communicable>, EntDbError> {
    Ok(sqlx::query(
        "SELECT p.nom, COALESCE(p.prenom, '') AS prenom,
                CASE WHEN x.protege THEN '' ELSE COALESCE(p.adresse, '') END AS adresse,
                CASE WHEN x.protege THEN '' ELSE COALESCE(p.email, '') END AS courriel
           FROM ent_personne p
           JOIN LATERAL (SELECT c.accorde FROM ent_asso_consentement c
                 WHERE c.etablissement_id = p.etablissement_id AND c.association_id = $2 AND c.personne_id = p.id
                 ORDER BY c.cree_le DESC, c.id LIMIT 1) d ON d.accorde
           CROSS JOIN LATERAL (SELECT
                 EXISTS (SELECT 1 FROM ent_adresse_protegee ap WHERE ap.etablissement_id = p.etablissement_id AND ap.personne_id = p.id)
              OR EXISTS (SELECT 1 FROM ent_eleve_lien l WHERE l.etablissement_id = p.etablissement_id AND l.personne_id = p.id
                            AND ent_eleve_confidentiel($1, l.eleve_id)) AS protege) x
          WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL
            AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve r WHERE r.etablissement_id = p.etablissement_id AND r.personne_id = p.id AND r.ne_pas_solliciter)
            AND EXISTS (SELECT 1 FROM ent_eleve_lien_actif l
                          JOIN ent_affectation a ON a.etablissement_id = l.etablissement_id AND a.eleve_id = l.eleve_id AND a.classe_id IS NOT NULL
                               AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                         WHERE l.etablissement_id = p.etablissement_id AND l.personne_id = p.id AND l.autorite_parentale)
          ORDER BY lower(p.nom), lower(COALESCE(p.prenom, ''))",
    )
    .bind(etab)
    .bind(association)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|r| Communicable { nom: r.get("nom"), prenom: r.get("prenom"), adresse: r.get("adresse"), courriel: r.get("courriel") })
    .collect())
}

/// Élections proclamées ou annulées, durée réglée et échue, recours clos, pas encore purgées.
async fn echues(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    seule: Option<Uuid>,
) -> Result<Vec<(ElectionAPurger, i16)>, EntDbError> {
    let rows = sqlx::query(
        "SELECT e.id, e.libelle, e.categorie, e.date_scrutin, c.duree_mois,
                (SELECT count(*) FROM ent_election_electeur x WHERE x.etablissement_id = e.etablissement_id AND x.election_id = e.id) AS electeurs,
                (SELECT count(*) FROM ent_election_emargement x WHERE x.etablissement_id = e.etablissement_id AND x.election_id = e.id) AS emargements,
                (SELECT count(*) FROM ent_election_reclamation x WHERE x.etablissement_id = e.etablissement_id AND x.election_id = e.id) AS reclamations
           FROM ent_election e
           JOIN ent_election_conservation c ON c.etablissement_id = e.etablissement_id AND c.categorie = e.categorie
          WHERE e.etablissement_id = $1 AND ($3::uuid IS NULL OR e.id = $3)
            AND (e.etat = 'annulee' OR (e.etat = 'proclamee' AND e.recours_jusqu_au < $2))
            AND NOT EXISTS (SELECT 1 FROM ent_election_recours r WHERE r.etablissement_id = e.etablissement_id AND r.election_id = e.id AND r.decision IS NULL)
            AND NOT EXISTS (SELECT 1 FROM ent_election_purge g WHERE g.etablissement_id = e.etablissement_id AND g.election_id = e.id)
          ORDER BY e.date_scrutin",
    )
    .bind(etab)
    .bind(jour)
    .bind(seule)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter_map(|r| {
            let date_scrutin: NaiveDate = r.get("date_scrutin");
            let duree: i16 = r.get("duree_mois");
            let purgeable_le =
                date_scrutin.checked_add_months(Months::new(u32::try_from(duree).ok()?))?;
            let electeurs = r.get::<i64, _>("electeurs") as u32;
            let emargements = r.get::<i64, _>("emargements") as u32;
            let reclamations = r.get::<i64, _>("reclamations") as u32;
            (purgeable_le <= jour && electeurs + emargements + reclamations > 0).then(|| {
                (
                    ElectionAPurger {
                        election_id: r.get("id"),
                        libelle: r.get("libelle"),
                        categorie: r.get("categorie"),
                        date_scrutin,
                        purgeable_le,
                        electeurs,
                        emargements,
                        reclamations,
                    },
                    duree,
                )
            })
        })
        .collect())
}

async fn purges_faites(
    conn: &mut PgConnection,
    etab: Uuid,
    seule: Option<Uuid>,
) -> Result<Vec<PurgeElection>, EntDbError> {
    Ok(sqlx::query(
        "SELECT g.election_id, e.libelle, g.cree_le, g.electeurs, g.emargements, g.reclamations, g.duree_mois, g.visa_ref
           FROM ent_election_purge g JOIN ent_election e ON e.etablissement_id = g.etablissement_id AND e.id = g.election_id
          WHERE g.etablissement_id = $1 AND ($2::uuid IS NULL OR g.election_id = $2) ORDER BY g.cree_le DESC",
    )
    .bind(etab)
    .bind(seule)
    .fetch_all(conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|r| PurgeElection {
        election_id: r.get("election_id"),
        libelle: r.get("libelle"),
        le: r.get("cree_le"),
        electeurs: r.get::<i32, _>("electeurs") as u32,
        emargements: r.get::<i32, _>("emargements") as u32,
        reclamations: r.get::<i32, _>("reclamations") as u32,
        duree_mois: r.get("duree_mois"),
        visa_ref: r.get("visa_ref"),
    })
    .collect())
}
