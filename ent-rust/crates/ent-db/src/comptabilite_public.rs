//! Socle 48, lot CG12 : ce qu'un établissement public attend d'ScolIA sans qu'ScolIA tienne sa comptabilité (R-CG3) : compteur de
//! commande publique par famille d'achat (R-CG32), export des engagements pour la saisie dans Op@le, attestation de service fait.

use crate::comptabilite::{entite_id, exercice_courant};
use crate::comptabilite_reglementaire::{en_vigueur, Valeur, CATALOGUE};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Seuil en vigueur à la date : la valeur de l'établissement si elle existe, sinon celle de la plateforme (R-CG33).
async fn seuil(
    conn: &mut PgConnection,
    etab: Uuid,
    cle: &str,
    jour: NaiveDate,
) -> Result<i64, EntDbError> {
    let propre: Option<i64> = sqlx::query_scalar(
        "SELECT valeur_centimes FROM ent_cg_parametre WHERE etablissement_id = $1 AND cle = $2 AND valide_du <= $3 \
          ORDER BY valide_du DESC LIMIT 1",
    )
    .bind(etab)
    .bind(cle)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .flatten();
    if let Some(v) = propre {
        return Ok(v);
    }
    let versions: Vec<(NaiveDate, i64)> = CATALOGUE
        .iter()
        .filter(|p| p.cle == cle)
        .flat_map(|p| p.defauts.iter())
        .filter_map(|d| match d.valeur {
            Valeur::Centimes(c) => {
                NaiveDate::from_ymd_opt(d.valide_du.0, d.valide_du.1, d.valide_du.2).map(|j| (j, c))
            }
            _ => None,
        })
        .collect();
    en_vigueur(&versions, jour)
        .0
        .map(|v| v.1)
        .ok_or_else(|| refus("aucun seuil de commande publique à cette date"))
}

async fn actif(conn: &mut PgConnection, etab: Uuid, entite: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE(compteur_commande_publique, regime = 'public_eple') FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn exercice_ouvert(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    exercice_courant(conn, etab, entite, maintenant)
        .await?
        .map(|x| (x.1, x.2))
        .ok_or_else(|| refus("aucun exercice ouvert"))
}

/// Champ CSV entre guillemets, sans formule interprétable par un tableur.
fn champ(v: &str) -> String {
    let prefixe = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefixe}{}\"", v.replace('"', "\"\""))
}

fn montant(c: i64) -> String {
    format!("{},{:02}", c / 100, (c % 100).abs())
}

impl PgEnt {
    async fn cg_lit_commande_publique(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::AchatsCommander)
            .await
            .is_ok()
        {
            return Ok(());
        }
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await
    }

    /// Besoin engagé par famille sur l'exercice ouvert (commandes et pré-engagements). Jamais de blocage.
    pub async fn cg_compteur_commande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteurCommandeDto, EntDbError> {
        self.cg_lit_commande_publique(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if !actif(&mut tx, etab, entite).await? {
            tx.commit().await.map_err(db)?;
            return Ok(CompteurCommandeDto {
                actif: false,
                familles: Vec::new(),
            });
        }
        let jour = crate::comptabilite_fournisseurs::jour_paris_db(&mut tx, maintenant).await?;
        let (du, au) = exercice_ouvert(&mut tx, etab, entite, maintenant).await?;
        let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT COALESCE(k.code, ''), COALESCE(k.libelle, 'Sans famille'), sum(x.ht)::BIGINT, count(DISTINCT x.fournisseur_id) \
               FROM ( \
                    SELECT l.categorie_id, l.total_ht_centimes AS ht, c.fournisseur_id FROM ent_cg_commande_ligne l \
                      JOIN ent_cg_commande c ON c.etablissement_id = l.etablissement_id AND c.id = l.commande_id \
                     WHERE l.etablissement_id = $1 AND c.entite_id = $2 AND c.etat <> 'annulee' \
                       AND (c.cree_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $3 AND $4 \
                    UNION ALL \
                    SELECT l.categorie_id, l.total_ht_centimes, d.fournisseur_id FROM ent_cg_demande_ligne l \
                      JOIN ent_cg_demande d ON d.etablissement_id = l.etablissement_id AND d.id = l.demande_id \
                     WHERE l.etablissement_id = $1 AND d.entite_id = $2 AND d.etat = 'validee' \
                       AND (d.cree_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $3 AND $4 \
               ) x \
               LEFT JOIN ent_cg_categorie_achat k ON k.etablissement_id = $1 AND k.id = x.categorie_id \
              GROUP BY 1, 2 ORDER BY 3 DESC, 2",
        )
        .bind(etab)
        .bind(entite)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let fournitures = seuil(
            &mut tx,
            etab,
            "seuil_commande_publique_fournitures_services_ht",
            jour,
        )
        .await?;
        let travaux = seuil(&mut tx, etab, "seuil_commande_publique_travaux_ht", jour).await?;
        tx.commit().await.map_err(db)?;
        let familles = rows
            .into_iter()
            .map(|(code, famille, total, nb_fournisseurs)| {
                let seuil_ht = if code.contains("TRAVAUX") {
                    travaux
                } else {
                    fournitures
                };
                let etat = if total >= seuil_ht {
                    "depasse"
                } else if total.saturating_mul(5) >= seuil_ht.saturating_mul(4) {
                    "alerte_80"
                } else {
                    "ok"
                };
                FamilleCommandeDto {
                    famille,
                    montant_ht_centimes: total,
                    seuil_ht_centimes: seuil_ht,
                    etat: etat.to_string(),
                    nb_fournisseurs,
                }
            })
            .collect();
        Ok(CompteurCommandeDto {
            actif: true,
            familles,
        })
    }

    /// Case cochée par l'établissement (`comptabilite.parametrer`).
    pub async fn cg_regler_compteur_commande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglerCompteurBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_cg_entite SET compteur_commande_publique = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(entite)
            .bind(b.actif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Engagements de l'exercice ouvert, une ligne par commande et par compte, à saisir dans Op@le (`achats.commander`).
    pub async fn cg_export_engagements_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<ExportEngagementsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsCommander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (du, au) = exercice_ouvert(&mut tx, etab, entite, maintenant).await?;
        let rows: Vec<(String, NaiveDate, String, String, String, i64, i64, String)> = sqlx::query_as(
            "SELECT c.numero, (c.cree_le AT TIME ZONE 'Europe/Paris')::date, f.raison_sociale, c.objet, k.numero, \
                    sum(l.total_ht_centimes)::BIGINT, sum(l.total_tva_centimes)::BIGINT, c.etat \
               FROM ent_cg_commande c \
               JOIN ent_cg_commande_ligne l ON l.etablissement_id = c.etablissement_id AND l.commande_id = c.id \
               JOIN ent_cg_compte k ON k.etablissement_id = l.etablissement_id AND k.id = l.compte_id \
               JOIN ent_cg_fournisseur f ON f.etablissement_id = c.etablissement_id AND f.id = c.fournisseur_id \
              WHERE c.etablissement_id = $1 AND c.entite_id = $2 AND c.etat <> 'annulee' \
                AND (c.cree_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $3 AND $4 \
              GROUP BY c.numero, 2, f.raison_sociale, c.objet, k.numero, c.etat ORDER BY c.numero, k.numero",
        )
        .bind(etab)
        .bind(entite)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut contenu =
            String::from("Commande;Date;Fournisseur;Objet;Compte;HT;TVA;TTC;État\r\n");
        for (numero, date, fournisseur, objet, compte, ht, tva, etat) in &rows {
            contenu.push_str(&format!(
                "{};{};{};{};{};{};{};{};{}\r\n",
                champ(numero),
                date.format("%d/%m/%Y"),
                champ(fournisseur),
                champ(objet),
                champ(compte),
                montant(*ht),
                montant(*tva),
                montant(ht + tva),
                champ(etat),
            ));
        }
        Ok(ExportEngagementsDto {
            nom: format!("engagements-{}.csv", du.format("%Y")),
            contenu,
            nb_lignes: rows.len() as i64,
        })
    }

    /// Attestation de service fait d'une commande réceptionnée : ce qui a été reçu, quand, et les écarts.
    pub async fn cg_attestation_service_fait_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        commande: Uuid,
    ) -> Result<FichierBudgetDto, EntDbError> {
        let d = self.cg_commande_a(etab, actor, role, commande).await?;
        if d.receptions.is_empty() {
            return Err(refus("rien n'a encore été reçu sur cette commande"));
        }
        let c = &d.commande;
        let mut lignes = vec![
            "Attestation de service fait".to_string(),
            format!(
                "Commande {} du {} : {}",
                c.numero,
                c.cree_le.format("%d/%m/%Y"),
                c.objet
            ),
            format!("Fournisseur : {}", c.fournisseur_nom),
        ];
        for r in &d.receptions {
            lignes.push(String::new());
            let nature = if r.nature == "service_fait" {
                "Service fait"
            } else {
                "Livraison"
            };
            let bon = r
                .bon_livraison_reference
                .as_deref()
                .map(|b| format!(", bon {b}"))
                .unwrap_or_default();
            lignes.push(format!(
                "{} {} le {}{bon}",
                nature,
                r.numero,
                r.date_reception.format("%d/%m/%Y")
            ));
            for l in &r.lignes {
                let ecart = match (l.quantite_ecart, l.ecart_nature.as_deref()) {
                    (0, _) => String::new(),
                    (n, nature) => format!(" ; {n} en écart ({})", nature.unwrap_or("non précisé")),
                };
                lignes.push(format!(
                    "  {} : {} conforme(s){ecart}",
                    l.designation, l.quantite_conforme
                ));
            }
        }
        lignes.push(String::new());
        lignes.push("Certifié exact par l'ordonnateur (date et signature) :".to_string());
        let pdf = ent_pdf::rendre_lignes(
            ent_pdf::Meta {
                titre: "Attestation de service fait".into(),
                auteur: "ScolIA".into(),
                creation: None,
            },
            &c.numero,
            &lignes,
        );
        Ok(FichierBudgetDto {
            nom: format!("service-fait-{}.pdf", c.numero),
            contenu_base64: crate::droits_remise::base64_encoder(&pdf),
        })
    }
}
