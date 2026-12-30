//! Socle 48 (comptabilité), lot CG5 (compléments, migration 8126) : **collision d'IBAN** entre fournisseurs, salariés et familles
//! payeuses (CGA-307 à 309, R-CG47), **déclaration d'intérêts** (CGA-323, R-CG53), **chaîne de suppléance** des valideurs (CGA-304)
//! et **reprise attestée** des IBAN (CGA-310, R-CG48).
//!
//! Les IBAN sont déchiffrés dans le serveur le temps de calculer une empreinte propre à cette comparaison : ni l'IBAN ni la personne
//! ne sortent. Une collision n'interdit rien (un parent artisan est un fournisseur légitime) : elle alerte et se lève à deux.

use crate::champs_chiffres::ChampsSensibles;
use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_fournisseurs::{jour_paris_db, T_BANQUE};
use crate::comptabilite_partage::personnes;
use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite_complements::*;
use sqlx::PgConnection;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn empreinte_collision(iban: &str) -> Result<String, EntDbError> {
    let normalise: String = iban
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .to_uppercase();
    Ok(ent_auth::SecretBox::from_env()?.hmac_hex("cg-collision-iban-v1", normalise.as_bytes())?)
}

/// Empreintes des IBAN de personnes physiques de l'établissement : empreinte → catégories (`salarie`, `payeur`).
pub(crate) async fn empreintes_personnes(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<BTreeMap<String, BTreeSet<&'static str>>, EntDbError> {
    let coffre = ChampsSensibles::depuis_env();
    let mut out: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
    let sources: [(&str, &str, &str, &str); 3] = [
        ("salarie", "ent_rh_salarie", "iban_chiffre",
         "SELECT id, iban_chiffre FROM ent_rh_salarie WHERE etablissement_id = $1 AND iban_chiffre IS NOT NULL"),
        ("payeur", "ent_fac_sepa_mandat", "iban",
         "SELECT id, iban FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND statut <> 'revoke'"),
        ("payeur", "ent_pay_iban_saisi", "iban",
         "SELECT id, iban FROM ent_pay_iban_saisi WHERE etablissement_id = $1 AND preuve_id IS NOT NULL"),
    ];
    for (categorie, table, colonne, requete) in sources {
        let l: Vec<(Uuid, String)> = sqlx::query_as(requete)
            .bind(etab)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        for (id, scelle) in l {
            // Une valeur illisible ne bloque pas le contrôle des autres.
            let Ok(iban) = coffre.ouvrir(table, colonne, id, &scelle) else {
                continue;
            };
            out.entry(empreinte_collision(&iban)?)
                .or_default()
                .insert(categorie);
        }
    }
    Ok(out)
}

/// (fournisseur, numéro, raison sociale, empreinte) de chaque IBAN de fournisseur en cours.
async fn ibans_fournisseurs(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<(Uuid, String, String, String)>, EntDbError> {
    let coffre = ChampsSensibles::depuis_env();
    let l: Vec<(Uuid, String, Uuid, String, String)> = sqlx::query_as(
        "SELECT b.id, b.iban_chiffre, f.id, f.numero, f.raison_sociale FROM ent_cg_fournisseur_banque b \
           JOIN ent_cg_fournisseur f ON f.etablissement_id = b.etablissement_id AND f.id = b.fournisseur_id AND f.etat IN ('actif', 'bloque') \
          WHERE b.etablissement_id = $1 AND b.etat IN ('valide', 'en_attente') ORDER BY f.numero",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for (banque, scelle, fournisseur, numero, nom) in l {
        let Ok(iban) = coffre.ouvrir(T_BANQUE, "iban_chiffre", banque, &scelle) else {
            continue;
        };
        out.push((fournisseur, numero, nom, empreinte_collision(&iban)?));
    }
    Ok(out)
}

async fn collisions(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<(CollisionIbanDto, String)>, EntDbError> {
    let personnes = empreintes_personnes(conn, etab).await?;
    let fournisseurs = ibans_fournisseurs(conn, etab).await?;
    let levees: Vec<(Uuid, String, String, bool)> = sqlx::query_as(
        "SELECT fournisseur_id, iban_empreinte, motif, confirmee_le IS NOT NULL FROM ent_cg_collision_levee WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut vus = BTreeSet::new();
    let mut out = Vec::new();
    for (fournisseur_id, numero, raison_sociale, empreinte) in fournisseurs {
        let Some(categories) = personnes.get(&empreinte) else {
            continue;
        };
        if !vus.insert((fournisseur_id, empreinte.clone())) {
            continue;
        }
        let levee = levees
            .iter()
            .find(|l| l.0 == fournisseur_id && l.1 == empreinte);
        out.push((
            CollisionIbanDto {
                fournisseur_id,
                numero,
                raison_sociale,
                categories: categories.iter().map(|c| (*c).to_string()).collect(),
                etat: match levee {
                    None => "ouverte",
                    Some(l) if l.3 => "levee",
                    Some(_) => "levee_proposee",
                }
                .to_string(),
                motif: levee.map(|l| l.2.clone()),
            },
            empreinte,
        ));
    }
    Ok(out)
}

impl PgEnt {
    /// Appelé à la proposition d'un IBAN fournisseur : s'il est celui d'un salarié ou d'un payeur, la direction est prévenue.
    pub(crate) async fn cg_alerte_collision_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        banque: Uuid,
        iban: &str,
    ) -> Result<bool, EntDbError> {
        if !empreintes_personnes(conn, etab)
            .await?
            .contains_key(&empreinte_collision(iban)?)
        {
            return Ok(false);
        }
        let comptes = self
            .porteurs_du_droit_conn(conn, etab, Action::BudgetVoter)
            .await?;
        let avis = Avis {
            etablissement_id: etab,
            kind: "compta.collision_iban",
            titre: "IBAN d'un fournisseur à vérifier",
            corps: "Un IBAN proposé pour un fournisseur est déjà connu chez une personne. Voir les contrôles des fournisseurs.",
            eleve_id: None,
            objet_id: banque,
            cle: format!("compta:collision:{banque}"),
        };
        notifier_comptes(conn, &avis, &comptes).await?;
        Ok(true)
    }

    async fn cg_lit_controles(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::BudgetVoter,
                Action::ComptabiliteParametrer,
                Action::FournisseursIbanValider,
            ],
        )
        .await
    }

    /// Collisions d'IBAN en cours (direction, trésorier).
    pub async fn cg_collisions_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CollisionIbanDto>, EntDbError> {
        self.cg_lit_controles(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let out = collisions(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out.into_iter().map(|c| c.0).collect())
    }

    /// Lève une collision en deux temps : la première personne propose avec son motif, une autre confirme.
    pub async fn cg_lever_collision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fournisseur: Uuid,
        b: &LeverCollisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<CollisionIbanDto>, EntDbError> {
        self.cg_lit_controles(etab, actor, role).await?;
        let motif = b.motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 300 {
            return Err(refus("motif de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvertes: Vec<String> = collisions(&mut tx, etab)
            .await?
            .into_iter()
            .filter(|c| c.0.fournisseur_id == fournisseur && c.0.etat != "levee")
            .map(|c| c.1)
            .collect();
        if ouvertes.is_empty() {
            return Err(introuvable());
        }
        for empreinte in ouvertes {
            let proposee: Option<Uuid> = sqlx::query_scalar(
                "SELECT proposee_par_user_id FROM ent_cg_collision_levee \
                  WHERE etablissement_id = $1 AND fournisseur_id = $2 AND iban_empreinte = $3 FOR UPDATE",
            )
            .bind(etab)
            .bind(fournisseur)
            .bind(&empreinte)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match proposee {
                None => {
                    sqlx::query(
                        "INSERT INTO ent_cg_collision_levee (id, etablissement_id, fournisseur_id, iban_empreinte, motif, proposee_par_user_id, cree_le) \
                         VALUES ($1, $2, $3, $4, $5, $6, $7)",
                    )
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(fournisseur)
                    .bind(&empreinte)
                    .bind(motif)
                    .bind(actor)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    geste(
                        &mut tx,
                        etab,
                        actor,
                        "collision_levee_proposee",
                        Some(fournisseur),
                        None,
                        maintenant,
                    )
                    .await?;
                }
                Some(p) => {
                    if crate::individu::meme_individu(&mut tx, etab, p, actor).await? {
                        return Err(conflit("la levée se confirme par une autre personne que celle qui l'a proposée"));
                    }
                    sqlx::query(
                        "UPDATE ent_cg_collision_levee SET confirmee_par_user_id = $4, confirmee_le = $5 \
                          WHERE etablissement_id = $1 AND fournisseur_id = $2 AND iban_empreinte = $3",
                    )
                    .bind(etab)
                    .bind(fournisseur)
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
                        "collision_levee_confirmee",
                        Some(fournisseur),
                        None,
                        maintenant,
                    )
                    .await?;
                }
            }
        }
        let out = collisions(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out.into_iter().map(|c| c.0).collect())
    }

    // ───────────────────────── Déclarations d'intérêts ─────────────────────────

    pub async fn cg_interets_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<InteretDto>, EntDbError> {
        self.cg_lit_controles(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let out = interets(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Tient la déclaration (direction, organisme de gestion) : `budget.voter` ou `comptabilite.parametrer`.
    pub async fn cg_declarer_interet_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DeclarerInteretBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<InteretDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::BudgetVoter, Action::ComptabiliteParametrer],
        )
        .await?;
        let nom = b.declarant_nom.trim();
        let nature = b.nature.trim();
        if nom.is_empty()
            || nom.chars().count() > 120
            || nature.is_empty()
            || nature.chars().count() > 300
        {
            return Err(refus(
                "nom (120 au plus) et nature de l'intérêt (300 au plus) obligatoires",
            ));
        }
        if !matches!(b.qualite.as_str(), "administrateur" | "dirigeant" | "autre") {
            return Err(refus("qualité : administrateur, dirigeant ou autre"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if let Some(f) = b.fournisseur_id {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(f)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !existe {
                return Err(refus("fournisseur inconnu"));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_declaration_interet (id, etablissement_id, entite_id, declarant_nom, qualite, fournisseur_id, nature, debut, \
                saisi_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(nom)
        .bind(&b.qualite)
        .bind(b.fournisseur_id)
        .bind(nature)
        .bind(b.debut)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "interet_declare",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = interets(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Clôt une déclaration à une date (CCG-75) : l'historique reste.
    pub async fn cg_clore_interet_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        fin: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<InteretDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::BudgetVoter, Action::ComptabiliteParametrer],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_declaration_interet SET fin = $3 WHERE etablissement_id = $1 AND id = $2 AND fin IS NULL AND debut <= $3",
        )
        .bind(etab)
        .bind(id)
        .bind(fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "déclaration déjà close, ou date de fin antérieure au début",
            ));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "interet_clos",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = interets(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Commandes passées à un fournisseur déclaré pendant la déclaration (liste du commissaire aux comptes).
    pub async fn cg_commandes_signalees_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CommandeSignaleeDto>, EntDbError> {
        self.cg_lit_controles(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, DateTime<Utc>, String, String, String)> = sqlx::query_as(
            "SELECT c.numero, c.cree_le, f.raison_sociale, d.declarant_nom, d.nature FROM ent_cg_commande c \
               JOIN ent_cg_declaration_interet d ON d.etablissement_id = c.etablissement_id AND d.fournisseur_id = c.fournisseur_id \
                    AND (c.cree_le AT TIME ZONE 'Europe/Paris')::date >= d.debut \
                    AND (d.fin IS NULL OR (c.cree_le AT TIME ZONE 'Europe/Paris')::date <= d.fin) \
               JOIN ent_cg_fournisseur f ON f.etablissement_id = c.etablissement_id AND f.id = c.fournisseur_id \
              WHERE c.etablissement_id = $1 AND c.etat <> 'annulee' ORDER BY c.cree_le DESC, c.numero LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| CommandeSignaleeDto {
                commande_numero: r.0,
                cree_le: r.1,
                fournisseur: r.2,
                declarant_nom: r.3,
                nature: r.4,
            })
            .collect())
    }

    // ───────────────────────── Chaîne de suppléance ─────────────────────────

    async fn cg_valideurs_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut ids = self
            .porteurs_du_droit_conn(conn, etab, Action::PaiementsFournisseursValider)
            .await?;
        ids.extend(
            self.porteurs_du_droit_conn(conn, etab, Action::BudgetVoter)
                .await?,
        );
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }

    async fn cg_suppleance_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
    ) -> Result<SuppleanceDto, EntDbError> {
        let possibles = self.cg_valideurs_conn(conn, etab).await?;
        let moins_de_deux = possibles.len() < 2;
        let chaine: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT s.user_id, COALESCE(NULLIF(btrim(u.display_name), ''), u.email) FROM ent_cg_suppleant s \
               JOIN ent_user u ON u.id = s.user_id WHERE s.etablissement_id = $1 AND s.entite_id = $2 ORDER BY s.rang",
        )
        .bind(etab)
        .bind(entite)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(SuppleanceDto {
            chaine: chaine
                .into_iter()
                .map(|(user_id, nom)| PersonneDto { user_id, nom })
                .collect(),
            possibles: personnes(conn, &possibles).await?,
            moins_de_deux,
        })
    }

    pub async fn cg_suppleance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<SuppleanceDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::ComptabiliteParametrer,
                Action::BudgetVoter,
                Action::PaiementsFournisseursPreparer,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let out = self.cg_suppleance_conn(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Remplace la chaîne (`comptabilite.parametrer`) : des personnes qui peuvent valider, chacune une fois.
    pub async fn cg_definir_suppleance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DefinirSuppleanceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SuppleanceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if b.user_ids.len() > 20
            || b.user_ids.iter().collect::<BTreeSet<_>>().len() != b.user_ids.len()
        {
            return Err(refus("20 personnes au plus, chacune une fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let valideurs = self.cg_valideurs_conn(&mut tx, etab).await?;
        if b.user_ids.iter().any(|u| !valideurs.contains(u)) {
            return Err(refus(
                "chaque suppléant doit avoir le droit de valider les paiements",
            ));
        }
        sqlx::query("DELETE FROM ent_cg_suppleant WHERE etablissement_id = $1 AND entite_id = $2")
            .bind(etab)
            .bind(entite)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (i, u) in b.user_ids.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_cg_suppleant (id, etablissement_id, entite_id, rang, user_id, pose_par_user_id, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(entite)
            .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
            .bind(u)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "suppleance_definie",
            None,
            None,
            maintenant,
        )
        .await?;
        let out = self.cg_suppleance_conn(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Lots en attente de validation : après chaque délai (S-4828) sans décision, la personne suivante de la chaîne est prévenue
    /// (CCG-78), une seule fois par lot et par rang. Rend le nombre de sollicitations envoyées à ce passage ou déjà faites.
    pub async fn cg_solliciter_suppleants_systeme(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lots: Vec<(Uuid, DateTime<Utc>, Uuid, Option<Uuid>, i32, Uuid)> = sqlx::query_as(
            "SELECT l.id, l.soumis_le, l.prepare_par_user_id, l.valide_1_par_user_id, COALESCE(r.delai_suppleance_heures, 24), l.entite_id \
               FROM ent_cg_lot_paiement l \
               LEFT JOIN ent_cg_paiement_reglage r ON r.etablissement_id = l.etablissement_id AND r.entite_id = l.entite_id \
              WHERE l.etablissement_id = $1 AND l.etat = 'a_valider' AND l.soumis_le IS NOT NULL",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (lot, soumis, preparateur, valide_1, delai, entite) in lots {
            let chaine: Vec<Uuid> = sqlx::query_scalar(
                "SELECT user_id FROM ent_cg_suppleant WHERE etablissement_id = $1 AND entite_id = $2 ORDER BY rang",
            )
            .bind(etab)
            .bind(entite)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let candidats: Vec<Uuid> = chaine
                .into_iter()
                .filter(|u| *u != preparateur && Some(*u) != valide_1)
                .collect();
            let echeances = (maintenant - soumis).num_hours() / i64::from(delai.max(1));
            let Ok(echeances) = usize::try_from(echeances) else {
                continue;
            };
            if echeances == 0 || candidats.is_empty() {
                continue;
            }
            let rang = echeances.min(candidats.len()) - 1;
            let avis = Avis {
                etablissement_id: etab,
                kind: "compta.lot_suppleance",
                titre: "Lot de paiement en attente",
                corps: "Un lot de paiement attend une validation et le délai est passé : vous êtes sollicité comme suppléant.",
                eleve_id: None,
                objet_id: lot,
                cle: format!("compta:lot:{lot}:suppleant:{rang}"),
            };
            notifier_comptes(&mut tx, &avis, &[candidats[rang]]).await?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    // ───────────────────────── Reprise attestée ─────────────────────────

    /// IBAN en attente dont la fiche n'a jamais eu d'IBAN validé : candidats à la reprise attestée.
    pub async fn cg_ibans_a_attester_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<IbanAAttesterDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetVoter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT b.id, f.numero, f.raison_sociale, b.iban_masque FROM ent_cg_fournisseur_banque b \
               JOIN ent_cg_fournisseur f ON f.etablissement_id = b.etablissement_id AND f.id = b.fournisseur_id AND f.etat = 'actif' \
              WHERE b.etablissement_id = $1 AND b.etat = 'en_attente' AND NOT EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque v \
                    WHERE v.etablissement_id = b.etablissement_id AND v.fournisseur_id = b.fournisseur_id AND v.etat IN ('valide', 'remplace') \
                      AND v.carence_fin IS NOT NULL) \
              ORDER BY f.numero",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| IbanAAttesterDto {
                banque_id: r.0,
                fournisseur_numero: r.1,
                raison_sociale: r.2,
                iban_masque: r.3,
            })
            .collect())
    }

    /// La direction atteste qu'un IBAN a été payé sans incident dans les douze derniers mois par l'outil d'origine : il est validé sans
    /// contre-appel ni carence. Réservé à la première validation d'une fiche, jamais par le proposant.
    pub async fn cg_attester_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        banque: Uuid,
        b: &AttesterIbanBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetVoter)
            .await?;
        let outil = b.outil_origine.trim();
        if outil.is_empty() || outil.chars().count() > 80 {
            return Err(refus("outil d'origine : 1 à 80 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        if b.dernier_paiement_le > jour
            || jour
                .checked_sub_months(Months::new(12))
                .is_some_and(|d| b.dernier_paiement_le < d)
        {
            return Err(refus(
                "le dernier paiement sans incident date de moins de douze mois",
            ));
        }
        let l: Option<(Uuid, String, Uuid)> = sqlx::query_as(
            "SELECT fournisseur_id, etat, propose_par_user_id FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(banque)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (fournisseur, etat, propose_par) = l.ok_or_else(introuvable)?;
        if etat != "en_attente" {
            return Err(conflit("seul un IBAN en attente s'atteste"));
        }
        if crate::individu::meme_individu(&mut tx, etab, propose_par, actor).await? {
            return Err(conflit("l'attestation est signée par une autre personne que celle qui a saisi l'IBAN (R-CG23)"));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 \
                AND etat IN ('valide', 'remplace') AND carence_fin IS NOT NULL)",
        )
        .bind(etab)
        .bind(fournisseur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit(
                "la fiche a déjà eu un IBAN validé : un changement suit le contre-appel (R-CG26)",
            ));
        }
        let attestation = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_iban_attestation (id, etablissement_id, banque_id, dernier_paiement_le, outil_origine, atteste_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(attestation)
        .bind(etab)
        .bind(banque)
        .bind(b.dernier_paiement_le)
        .bind(outil)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_cg_fournisseur_banque SET etat = 'valide', attestation_id = $3, decide_par_user_id = $4, decide_le = $5, carence_fin = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(banque)
        .bind(attestation)
        .bind(actor)
        .bind(maintenant)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "iban_fournisseur_atteste",
            Some(banque),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

async fn interets(conn: &mut PgConnection, etab: Uuid) -> Result<Vec<InteretDto>, EntDbError> {
    let l: Vec<(Uuid, String, String, Option<Uuid>, Option<String>, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT d.id, d.declarant_nom, d.qualite, d.fournisseur_id, f.raison_sociale, d.nature, d.debut, d.fin FROM ent_cg_declaration_interet d \
           LEFT JOIN ent_cg_fournisseur f ON f.etablissement_id = d.etablissement_id AND f.id = d.fournisseur_id \
          WHERE d.etablissement_id = $1 ORDER BY d.declarant_nom, d.debut",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| InteretDto {
            id: r.0,
            declarant_nom: r.1,
            qualite: r.2,
            fournisseur_id: r.3,
            fournisseur: r.4,
            nature: r.5,
            debut: r.6,
            fin: r.7,
        })
        .collect())
}
