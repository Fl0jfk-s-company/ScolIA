//! Socle 48 (comptabilité), lot CG3a (compléments, migration 8125) : **demande d'achat partagée** d'une discipline (CGA-314) et
//! **import d'un panier ou d'un devis** collé en lignes (CGA-315).
//!
//! Le demandeur coordonne : il ouvre sa demande à des collègues qui peuvent demander (`achats.demander`), chacun ajoute et retire ses
//! propres lignes, lui retire n'importe laquelle et soumet seul. Un contributeur ne valide ni ne refuse la demande (R-CG23). Les
//! lignes d'une personne retirée restent, à son nom (CCG-73).

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::{
    demande_verrouillee, introuvable, resoudre_lignes, LigneResolue,
};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite_achats::LigneDemandeBody;
use ent_types::comptabilite_complements::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// La demande a au moins un contributeur, ou une ligne ajoutée par un autre : ses lignes ne se remplacent plus en bloc.
pub(crate) async fn est_partagee(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cg_demande_contributeur WHERE etablissement_id = $1 AND demande_id = $2 AND retire_le IS NULL) \
             OR EXISTS (SELECT 1 FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2 AND ajoutee_par_user_id IS NOT NULL)",
    )
    .bind(etab)
    .bind(demande)
    .fetch_one(conn)
    .await
    .map_err(db)
}

pub(crate) async fn est_contributeur(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cg_demande_contributeur \
          WHERE etablissement_id = $1 AND demande_id = $2 AND user_id = $3 AND retire_le IS NULL)",
    )
    .bind(etab)
    .bind(demande)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Contributeur, actuel ou retiré, ou auteur d'une ligne.
pub(crate) async fn a_contribue(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2 AND ajoutee_par_user_id = $3) \
             OR EXISTS (SELECT 1 FROM ent_cg_demande_contributeur WHERE etablissement_id = $1 AND demande_id = $2 AND user_id = $3 \
                          AND retire_le IS NULL)",
    )
    .bind(etab)
    .bind(demande)
    .bind(user)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn partage(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    lecteur: Uuid,
) -> Result<PartageDemandeDto, EntDbError> {
    let l: Option<(Uuid, String)> =
        sqlx::query_as("SELECT demandeur_user_id, etat FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(demande)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let (coordinateur, etat) = l.ok_or_else(introuvable)?;
    let contributeurs: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT k.user_id, COALESCE(NULLIF(btrim(u.display_name), ''), u.email) FROM ent_cg_demande_contributeur k \
           JOIN ent_user u ON u.id = k.user_id \
          WHERE k.etablissement_id = $1 AND k.demande_id = $2 AND k.retire_le IS NULL ORDER BY 2, 1",
    )
    .bind(etab)
    .bind(demande)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let lignes: Vec<(Uuid, i16, String, Uuid, String)> = sqlx::query_as(
        "SELECT l.id, l.ordre, l.designation, u.id, COALESCE(NULLIF(btrim(u.display_name), ''), u.email) FROM ent_cg_demande_ligne l \
           JOIN ent_user u ON u.id = COALESCE(l.ajoutee_par_user_id, $3) \
          WHERE l.etablissement_id = $1 AND l.demande_id = $2 ORDER BY l.ordre",
    )
    .bind(etab)
    .bind(demande)
    .bind(coordinateur)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(PartageDemandeDto {
        demande_id: demande,
        coordinateur_user_id: coordinateur,
        contributeurs: contributeurs
            .into_iter()
            .map(|(user_id, nom)| PersonneDto { user_id, nom })
            .collect(),
        lignes: lignes
            .into_iter()
            .map(
                |(ligne_id, ordre, designation, user_id, nom)| AuteurLigneDto {
                    ligne_id,
                    ordre,
                    designation,
                    user_id,
                    nom,
                },
            )
            .collect(),
        ouverte: etat == "brouillon" || etat == "a_completer",
        je_coordonne: coordinateur == lecteur,
    })
}

/// Ajoute des lignes à la suite (attribuées à `auteur`, `None` pour le coordinateur) et recalcule les totaux.
async fn ajouter_lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    lignes: &[LigneResolue],
    auteur: Option<Uuid>,
) -> Result<(), EntDbError> {
    let (nb, dernier): (i64, i16) = sqlx::query_as(
        "SELECT count(*), COALESCE(max(ordre), 0)::SMALLINT FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2",
    )
    .bind(etab)
    .bind(demande)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if usize::try_from(nb)
        .unwrap_or(usize::MAX)
        .saturating_add(lignes.len())
        > 100
        || i64::from(dernier) + lignes.len() as i64 > 100
    {
        return Err(refus("100 lignes au plus par demande"));
    }
    let mut ordre = dernier;
    for l in lignes {
        ordre += 1;
        sqlx::query(
            "INSERT INTO ent_cg_demande_ligne (id, etablissement_id, demande_id, ordre, designation, quantite, unite, prix_unitaire_ht_centimes, \
                tva_bp, total_ht_centimes, total_tva_centimes, compte_id, categorie_id, article_id, ajoutee_par_user_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(demande)
        .bind(ordre)
        .bind(&l.designation)
        .bind(l.quantite)
        .bind(&l.unite)
        .bind(l.pu)
        .bind(l.tva_bp)
        .bind(l.ht)
        .bind(l.tva)
        .bind(l.compte)
        .bind(l.categorie)
        .bind(l.article)
        .bind(auteur)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    totaux(conn, etab, demande).await
}

async fn totaux(conn: &mut PgConnection, etab: Uuid, demande: Uuid) -> Result<(), EntDbError> {
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(total_ht_centimes), 0)::BIGINT FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2",
    )
    .bind(etab)
    .bind(demande)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if total > 100_000_000_000 {
        return Err(refus("total de la demande : 1 milliard d'euros au plus"));
    }
    sqlx::query(
        "UPDATE ent_cg_demande SET total_ht_centimes = $3, total_tva_centimes = \
            (SELECT COALESCE(sum(total_tva_centimes), 0)::BIGINT FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2) \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(demande)
    .bind(total)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Montant écrit à la française (« 1 234,50 € ») en centimes. Jamais de flottant.
pub(crate) fn centimes_de(texte: &str) -> Option<i64> {
    let s: String = texte
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€')
        .collect::<String>()
        .replace(',', ".");
    let (entier, decimales) = match s.split_once('.') {
        Some((e, d)) => (e, d),
        None => (s.as_str(), ""),
    };
    if entier.is_empty()
        || entier.len() > 9
        || decimales.len() > 2
        || !entier
            .chars()
            .chain(decimales.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let cents: i64 = format!("{decimales:0<2}").parse().ok()?;
    Some(entier.parse::<i64>().ok()? * 100 + cents)
}

/// Lit le texte collé : lignes comprises et raisons des rejets. La première ligne est ignorée si c'est un en-tête.
pub(crate) fn lire_devis(
    texte: &str,
    tva_defaut: i32,
    ttc: bool,
) -> (Vec<LigneImporteeDto>, Vec<String>) {
    let (mut lignes, mut rejets) = (Vec::new(), Vec::new());
    for (i, brut) in texte.lines().enumerate() {
        if brut.trim().is_empty() {
            continue;
        }
        let sep = if brut.contains('\t') { '\t' } else { ';' };
        let c: Vec<&str> = brut.split(sep).map(str::trim).collect();
        let n = i + 1;
        if c.len() < 3 {
            rejets.push(format!(
                "ligne {n} : désignation, quantité et prix attendus"
            ));
            continue;
        }
        let quantite = c[1]
            .parse::<i32>()
            .ok()
            .filter(|q| (1..=1_000_000).contains(q));
        if quantite.is_none() && i == 0 && !c[1].chars().any(|x| x.is_ascii_digit()) {
            continue; // en-tête
        }
        let Some(quantite) = quantite else {
            rejets.push(format!("ligne {n} : quantité illisible"));
            continue;
        };
        if c[0].is_empty() || c[0].chars().count() > 200 {
            rejets.push(format!("ligne {n} : désignation de 1 à 200 caractères"));
            continue;
        }
        let tva_bp = match c
            .get(3)
            .map(|t| t.trim_end_matches('%').trim())
            .filter(|t| !t.is_empty())
        {
            None => tva_defaut,
            // « 5,5 » % → 550 points de base : même lecture que les montants.
            Some(t) => match centimes_de(t)
                .and_then(|v| i32::try_from(v).ok())
                .filter(|v| (0..=3000).contains(v))
            {
                Some(v) => v,
                None => {
                    rejets.push(format!("ligne {n} : taux de TVA illisible"));
                    continue;
                }
            },
        };
        let Some(prix) = centimes_de(c[2]) else {
            rejets.push(format!("ligne {n} : prix illisible"));
            continue;
        };
        let pu_ht_centimes = if ttc {
            let base = 10_000 + i64::from(tva_bp);
            (prix * 10_000 + base / 2) / base
        } else {
            prix
        };
        lignes.push(LigneImporteeDto {
            designation: c[0].to_string(),
            quantite,
            pu_ht_centimes,
            tva_bp,
        });
    }
    (lignes, rejets)
}

impl PgEnt {
    /// Collègues à qui ouvrir une demande (`achats.demander`) : les personnels qui ont eux-mêmes ce droit.
    pub async fn cg_contributeurs_possibles_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PersonneDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::AchatsDemander)
            .await?
            .into_iter()
            .filter(|u| *u != actor)
            .collect();
        let out = personnes(&mut tx, &ids).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Partage d'une demande : son coordinateur, ses contributeurs, ou qui valide.
    pub async fn cg_partage_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PartageDemandeDto, EntDbError> {
        // Le contrôle de lecture est celui du détail de la demande.
        self.cg_demande_a(etab, actor, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let out = partage(&mut tx, etab, id, actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Ouvre la demande à un collègue (son demandeur, tant qu'elle n'est pas soumise).
    pub async fn cg_ajouter_contributeur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AjouterContributeurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PartageDemandeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("demande soumise : elle ne se partage plus"));
        }
        if b.user_id == actor
            || !self
                .porteurs_du_droit_conn(&mut tx, etab, Action::AchatsDemander)
                .await?
                .contains(&b.user_id)
        {
            return Err(refus(
                "choisir un collègue qui a le droit de demander des achats",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_cg_demande_contributeur (id, etablissement_id, demande_id, user_id, ajoute_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6) \
             ON CONFLICT (etablissement_id, demande_id, user_id) DO UPDATE SET retire_le = NULL",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(b.user_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_partagee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = partage(&mut tx, etab, id, actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Retire un contributeur (le coordinateur) ; ses lignes restent.
    pub async fn cg_retirer_contributeur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        user: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PartageDemandeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, _) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor {
            return Err(EntDbError::Forbidden);
        }
        let n = sqlx::query(
            "UPDATE ent_cg_demande_contributeur SET retire_le = $4 \
              WHERE etablissement_id = $1 AND demande_id = $2 AND user_id = $3 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .bind(maintenant)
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
            "demande_contributeur_retire",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = partage(&mut tx, etab, id, actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Ajoute sa ligne à une demande partagée (contributeur ou coordinateur).
    pub async fn cg_ajouter_ligne_partagee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AjouterLigneDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PartageDemandeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor && !est_contributeur(&mut tx, etab, id, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("demande soumise : ses lignes ne changent plus"));
        }
        let lignes = resoudre_lignes(&mut tx, etab, entite, std::slice::from_ref(&b.ligne)).await?;
        let auteur = (demandeur != actor).then_some(actor);
        ajouter_lignes(&mut tx, etab, id, &lignes, auteur).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_ligne_ajoutee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = partage(&mut tx, etab, id, actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Retire une ligne : la sienne (contributeur), ou n'importe laquelle (coordinateur).
    pub async fn cg_retirer_ligne_partagee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        ligne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PartageDemandeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        let coordonne = demandeur == actor;
        if !coordonne && !est_contributeur(&mut tx, etab, id, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("demande soumise : ses lignes ne changent plus"));
        }
        let n = sqlx::query(
            "DELETE FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2 AND id = $3 \
                AND ($4 OR ajoutee_par_user_id = $5)",
        )
        .bind(etab)
        .bind(id)
        .bind(ligne)
        .bind(coordonne)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        totaux(&mut tx, etab, id).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_ligne_retiree",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let out = partage(&mut tx, etab, id, actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Importe un panier ou un devis collé, à la suite des lignes existantes (demandeur ou contributeur). Tout ou rien : une ligne
    /// non comprise empêche l'import.
    pub async fn cg_importer_lignes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ImporterLignesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ImportLignesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        if b.texte.len() > 40_000 {
            return Err(refus("texte trop long : 100 lignes au plus"));
        }
        let tva = b.tva_bp.unwrap_or(2000);
        if !(0..=3000).contains(&tva) {
            return Err(refus("taux de TVA : de 0 à 30 %"));
        }
        let (lues, rejets) = lire_devis(&b.texte, tva, b.prix_ttc);
        if b.apercu || !rejets.is_empty() {
            return Ok(ImportLignesDto {
                lignes: lues,
                rejets,
                importe: false,
            });
        }
        if lues.is_empty() {
            return Err(refus("aucune ligne à importer"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor && !est_contributeur(&mut tx, etab, id, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("demande soumise : ses lignes ne changent plus"));
        }
        let corps: Vec<LigneDemandeBody> = lues
            .iter()
            .map(|l| LigneDemandeBody {
                designation: Some(l.designation.clone()),
                quantite: l.quantite,
                pu_ht_centimes: Some(l.pu_ht_centimes),
                tva_bp: Some(l.tva_bp),
                compte_numero: b.compte_numero.clone(),
                categorie_code: b.categorie_code.clone(),
                ..Default::default()
            })
            .collect();
        let resolues = resoudre_lignes(&mut tx, etab, entite, &corps).await?;
        let auteur = (demandeur != actor).then_some(actor);
        ajouter_lignes(&mut tx, etab, id, &resolues, auteur).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_lignes_importees",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ImportLignesDto {
            lignes: lues,
            rejets,
            importe: true,
        })
    }
}

/// Noms affichés de comptes, triés.
pub(crate) async fn personnes(
    conn: &mut PgConnection,
    ids: &[Uuid],
) -> Result<Vec<PersonneDto>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT u.id, COALESCE(NULLIF(btrim(u.display_name), ''), u.email) FROM ent_user u WHERE u.id = ANY($1) ORDER BY 2, 1",
    )
    .bind(ids)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(user_id, nom)| PersonneDto { user_id, nom })
        .collect())
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    #[test]
    fn montants_colles_sans_flottant() {
        assert_eq!(centimes_de("1 234,50 €"), Some(123_450));
        assert_eq!(centimes_de("12"), Some(1_200));
        assert_eq!(centimes_de("12.5"), Some(1_250));
        assert_eq!(centimes_de("1,234"), None);
        assert_eq!(centimes_de("abc"), None);
        assert_eq!(centimes_de("-3"), None);
    }

    #[test]
    fn devis_colle_avec_entete_ttc_et_rejets() {
        let (l, r) = lire_devis(
            "Désignation;Qté;Prix\nCahiers;10;1,20\nColle\t3\t2,40\t5,5\nStylos;x;1\n",
            2000,
            true,
        );
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].pu_ht_centimes, l[0].tva_bp), (100, 2000));
        assert_eq!((l[1].pu_ht_centimes, l[1].tva_bp), (227, 550));
        assert_eq!(r, vec!["ligne 4 : quantité illisible".to_string()]);
    }
}
