//! Socle 48 (comptabilité), lots CG11 et CG16b (compléments, migrations 8128 et 8129) : **règles de répartition analytique
//! automatique** (appliquées par la base à la validation d'une écriture), **emploi des contributions des familles** (CGA-244) et
//! **dossier de description des procédures et de l'organisation comptable** (CGA-354, R-CG65), versionné et empreint par exercice.

use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite_complements::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::fmt::Write as _;
use uuid::Uuid;

const CATEGORIES: [&str; 7] = [
    "scolarite",
    "restauration",
    "internat",
    "activite",
    "frais",
    "bourse",
    "reduction",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

async fn regles(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<RegleAnalytiqueDto>, EntDbError> {
    let l: Vec<(Uuid, Option<String>, Option<String>, Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT r.id, r.compte_prefixe, r.categorie_article, s.id, s.libelle, a.code, r.actif FROM ent_cg_regle_analytique r \
           JOIN ent_cg_section s ON s.etablissement_id = r.etablissement_id AND s.id = r.section_id \
           JOIN ent_cg_axe a ON a.etablissement_id = s.etablissement_id AND a.id = s.axe_id \
          WHERE r.etablissement_id = $1 ORDER BY a.code, r.compte_prefixe, r.categorie_article, r.cree_le",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| RegleAnalytiqueDto {
            id: r.0,
            compte_prefixe: r.1,
            categorie_article: r.2,
            section_id: r.3,
            section_libelle: r.4,
            axe_code: r.5,
            actif: r.6,
        })
        .collect())
}

impl PgEnt {
    pub async fn cg_regles_analytiques_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RegleAnalytiqueDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let out = regles(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Ajoute une règle (`comptabilite.parametrer`) : un début de numéro de compte de charge ou de produit, ou une nature d'article
    /// de facturation, vers une section. Elle vaut pour les écritures validées ensuite.
    pub async fn cg_creer_regle_analytique_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerRegleAnalytiqueBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RegleAnalytiqueDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let prefixe = b
            .compte_prefixe
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let categorie = b
            .categorie_article
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if prefixe.is_some() == categorie.is_some() {
            return Err(refus("indiquer soit un compte, soit une nature d'article"));
        }
        if prefixe.is_some_and(|p| {
            p.len() > 12
                || !(p.starts_with('6') || p.starts_with('7'))
                || !p.chars().all(|c| c.is_ascii_digit())
        }) {
            return Err(refus(
                "compte : le début d'un numéro de charge (6) ou de produit (7)",
            ));
        }
        if categorie.is_some_and(|c| !CATEGORIES.contains(&c)) {
            return Err(refus("nature d'article inconnue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let section: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_section WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 AND actif)",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.section_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !section {
            return Err(refus("section inconnue ou désactivée"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_regle_analytique (id, etablissement_id, entite_id, compte_prefixe, categorie_article, section_id, \
                cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(prefixe)
        .bind(categorie)
        .bind(b.section_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "regle_analytique_creee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = regles(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn cg_desactiver_regle_analytique_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RegleAnalytiqueDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_cg_regle_analytique SET actif = false WHERE etablissement_id = $1 AND id = $2 AND actif")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        geste(
            &mut tx,
            etab,
            actor,
            "regle_analytique_desactivee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = regles(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Produits validés de l'exercice par nature d'article, charges par activité. Un compte commun à plusieurs natures est « partagé ».
    pub async fn cg_emploi_contributions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<EmploiContributionsDto, EntDbError> {
        let realise = self
            .cg_realise_a(etab, actor, role, exercice, "activite")
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let produits: Vec<(String, i64)> = sqlx::query_as(
            "WITH nature AS (SELECT compte_produit, CASE WHEN count(DISTINCT categorie) = 1 THEN min(categorie) ELSE 'partage' END AS categorie \
                               FROM ent_fin_article WHERE etablissement_id = $1 GROUP BY compte_produit) \
             SELECT n.categorie, COALESCE(sum(l.credit_centimes - l.debit_centimes), 0)::BIGINT \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' AND e.exercice_id = $2 \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id AND c.classe = 7 \
               JOIN nature n ON n.compte_produit = c.numero \
              WHERE l.etablissement_id = $1 GROUP BY n.categorie ORDER BY n.categorie",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut charges: Vec<MontantCategorieDto> = realise
            .sections
            .into_iter()
            .filter(|s| s.charges_centimes != 0)
            .map(|s| MontantCategorieDto {
                categorie: s.section_libelle,
                montant_centimes: s.charges_centimes,
            })
            .collect();
        if realise.charges_non_reparties_centimes != 0 {
            charges.push(MontantCategorieDto {
                categorie: "Non réparties".into(),
                montant_centimes: realise.charges_non_reparties_centimes,
            });
        }
        let produits: Vec<MontantCategorieDto> = produits
            .into_iter()
            .map(|(categorie, montant_centimes)| MontantCategorieDto {
                categorie,
                montant_centimes,
            })
            .collect();
        Ok(EmploiContributionsDto {
            exercice_id: exercice,
            total_produits_centimes: produits.iter().map(|p| p.montant_centimes).sum(),
            total_charges_centimes: charges.iter().map(|p| p.montant_centimes).sum(),
            produits,
            charges,
        })
    }

    // ───────────────────────── Dossier des procédures ─────────────────────────

    pub async fn cg_dossiers_procedures_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DossierProceduresDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, i32, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, exercice_id, version, empreinte, cree_le FROM ent_cg_dossier_procedures WHERE etablissement_id = $1 \
              ORDER BY cree_le DESC, version DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| DossierProceduresDto {
                id: r.0,
                exercice_id: r.1,
                version: r.2,
                empreinte: r.3,
                cree_le: r.4,
            })
            .collect())
    }

    pub async fn cg_dossier_procedures_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DossierProceduresContenuDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, i32, String, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT exercice_id, version, empreinte, cree_le, contenu FROM ent_cg_dossier_procedures WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (exercice_id, version, empreinte, cree_le, contenu) = l.ok_or_else(introuvable)?;
        Ok(DossierProceduresContenuDto {
            dossier: DossierProceduresDto {
                id,
                exercice_id,
                version,
                empreinte,
                cree_le,
            },
            contenu,
        })
    }

    /// Génère une nouvelle version du dossier d'un exercice (`comptabilite.valider`) à partir des réglages en vigueur. Un contenu
    /// identique à la dernière version n'en crée pas d'autre.
    pub async fn cg_generer_dossier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<DossierProceduresDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_dossier:' || $1::TEXT, 0))")
            .bind(exercice)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let contenu = self
            .cg_texte_dossier(&mut tx, etab, entite, exercice)
            .await?;
        let empreinte: String = Sha256::digest(contenu.as_bytes())
            .iter()
            .map(|o| format!("{o:02x}"))
            .collect();
        let derniere: Option<(i32, String)> = sqlx::query_as(
            "SELECT version, empreinte FROM ent_cg_dossier_procedures WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if derniere.as_ref().is_some_and(|d| d.1 == empreinte) {
            return Err(conflit(
                "le dossier n'a pas changé depuis la dernière version",
            ));
        }
        let version = derniere.map_or(1, |d| d.0 + 1);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_dossier_procedures (id, etablissement_id, exercice_id, version, contenu, empreinte, genere_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(exercice)
        .bind(version)
        .bind(&contenu)
        .bind(&empreinte)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "dossier_procedures_genere",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DossierProceduresDto {
            id,
            exercice_id: exercice,
            version,
            empreinte,
            cree_le: maintenant,
        })
    }

    /// Texte du dossier : ne contient que des réglages et des fonctions, aucune écriture ni donnée d'élève ou de famille.
    async fn cg_texte_dossier(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
        exercice: Uuid,
    ) -> Result<String, EntDbError> {
        let ex: Option<(NaiveDate, NaiveDate)> =
            sqlx::query_as("SELECT du, au FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3")
                .bind(etab)
                .bind(entite)
                .bind(exercice)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
        let (du, au) = ex.ok_or_else(introuvable)?;
        let (raison, siren, regime, tva): (String, Option<String>, String, String) =
            sqlx::query_as("SELECT raison_sociale, siren, regime, tva_regime FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(entite)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        let mut t = String::new();
        let _ = writeln!(
            t,
            "# Description des procédures et de l'organisation comptable\n"
        );
        let _ = writeln!(
            t,
            "Entité : {raison} (SIREN {}), régime {regime}, TVA {tva}.\nExercice du {} au {}.\n",
            siren.as_deref().unwrap_or("non renseigné"),
            du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        );
        let _ = writeln!(t, "Références : PCG art. 1011-2 à 1011-4, 1031-3, 1031-4 ; C. com. R123-172 ; LPF A47 A-1.\n");

        let _ = writeln!(t, "## Plan de comptes\n");
        let comptes: Vec<(String, String, bool)> = sqlx::query_as(
            "SELECT numero, libelle, actif FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 ORDER BY numero",
        )
        .bind(etab)
        .bind(entite)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (numero, libelle, actif) in comptes {
            let _ = writeln!(
                t,
                "- {numero} {libelle}{}",
                if actif { "" } else { " (inactif)" }
            );
        }

        let _ = writeln!(t, "\n## Journaux\n");
        let journaux: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT code, libelle, type FROM ent_cg_journal WHERE etablissement_id = $1 AND entite_id = $2 ORDER BY code",
        )
        .bind(etab)
        .bind(entite)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (code, libelle, type_journal) in journaux {
            let _ = writeln!(t, "- {code} {libelle} ({type_journal})");
        }

        let _ = writeln!(t, "\n## Schémas d'écriture en vigueur pendant l'exercice\n");
        let schemas: Vec<(String, String, i32, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT type_fait, libelle, version, du, au FROM ent_cg_schema WHERE etablissement_id = $1 AND entite_id = $2 \
                AND du <= $4 AND (au IS NULL OR au >= $3) ORDER BY type_fait, version",
        )
        .bind(etab)
        .bind(entite)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (type_fait, libelle, version, s_du, s_au) in schemas {
            let fin = s_au.map_or_else(
                || "sans fin".to_string(),
                |d| d.format("%d/%m/%Y").to_string(),
            );
            let _ = writeln!(
                t,
                "- {type_fait}, version {version} : {libelle} (du {} au {fin})",
                s_du.format("%d/%m/%Y")
            );
        }

        let p = crate::comptabilite_fournisseurs::parametres(conn, etab, entite).await?;
        let r = crate::comptabilite_avis_revue::reglage(conn, etab, entite).await?;
        let _ = writeln!(t, "\n## Circuits de validation\n");
        let euros = |c: i64| format!("{},{:02} €", c / 100, c % 100);
        let _ = writeln!(t, "- Demande d'achat : responsable, puis direction au-delà de {} ou du disponible ; personne ne valide sa demande.", euros(p.seuil_direction_centimes));
        let _ = writeln!(
            t,
            "- Deux devis au-delà de {}.",
            euros(p.seuil_devis_centimes)
        );
        let _ = writeln!(t, "- IBAN fournisseur : proposé par l'un, contre-appel à un numéro connu, validé par un autre ; carence de {} jours.", p.carence_iban_jours);
        let _ = writeln!(
            t,
            "- Lot de paiement : préparé par l'un, validé par un autre ; {}.",
            if r.structure_reduite {
                "structure réduite : validation simple et revue mensuelle signée".to_string()
            } else {
                format!(
                    "seconde validation de la direction au-delà de {}",
                    euros(p.seuil_lot_double_centimes)
                )
            }
        );

        let _ = writeln!(
            t,
            "\n## Droits (nombre de personnes à la date de génération)\n"
        );
        for action in [
            Action::ComptabiliteLire,
            Action::ComptabiliteSaisir,
            Action::ComptabiliteValider,
            Action::ComptabiliteParametrer,
            Action::BudgetVoter,
            Action::FournisseursGerer,
            Action::FournisseursIbanValider,
            Action::PaiementsFournisseursPreparer,
            Action::PaiementsFournisseursValider,
        ] {
            let n = self.porteurs_du_droit_conn(conn, etab, action).await?.len();
            let _ = writeln!(t, "- {} (`{}`) : {n}", action.libelle(), action.code());
        }

        t.push_str(
            "\n## Numérotation, inaltérabilité, scellement\n\n\
             - Une écriture naît en brouillard ; à la validation elle reçoit un numéro continu par journal et exercice et sa date de \
             validation ; elle ne se modifie ni ne se supprime : la correction passe par une contrepassation.\n\
             - Les écritures validées sont chaînées par empreinte SHA-256 et les têtes de chaîne scellées (sceaux internes) ; l'outil \
             autonome `ent-verif` recalcule la chaîne hors de ScolIA.\n\
             - Le journal des actes comptables est en ajout seul.\n\n\
             ## Fichier des écritures comptables\n\n\
             - 18 champs de l'article A47 A-1 du LPF, un fichier par exercice, à-nouveaux compris, sans nom d'élève ni de famille.\n\n\
             ## Clôture et archivage\n\n\
             - Les périodes se closent après contrôles ; un exercice clos ne se rouvre pas.\n\
             - Conservation dix ans des livres, pièces et de ce dossier ; archive comptable lisible sans ScolIA.\n",
        );
        Ok(t)
    }
}
