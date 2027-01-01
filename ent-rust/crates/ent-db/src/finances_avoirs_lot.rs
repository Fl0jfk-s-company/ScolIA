//! Avoirs préparés en lot (socle 24, F12, `facturation.preparer_avoirs_lot`) : on choisit une catégorie de frais d'une
//! année (et une période), on **vérifie** la liste, puis on crée des avoirs **en brouillon**. Aucune pièce émise n'est
//! modifiée ; rien n'est émis. La confirmation porte l'empreinte de la liste vue : si elle a changé, tout est refusé.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::finances::{
    ApercuAvoirsLotDto, AppliquerAvoirsLotBody, AvoirBody, AvoirLigneBody, CriteresAvoirsLot,
    LigneAvoirLotDto, ResultatAvoirsLotDto, AvoirBrouillonDto, SupprimerAvoirsBrouillonsBody,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::documents_signature::sha256_hex;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{annee_valide, conflit, creer_avoir_tx, db, invalide, verrou_foyer};
use crate::service::{EntDbError, PgEnt};

const PIECES_MAX: usize = 300;

/// Part créditée d'un reste de ligne, au taux en points de base (arrondi inférieur).
fn credit_au_taux(reste: i64, taux_bps: i64) -> i64 {
    (reste as i128 * taux_bps as i128 / 10_000) as i64
}

type Ligne = (
    Uuid,
    Uuid,
    String,
    Uuid,
    Option<String>,
    Option<String>,
    String,
    i64,
    i64,
    bool,
);

async fn selection_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    c: &CriteresAvoirsLot,
) -> Result<(ApercuAvoirsLotDto, Vec<Uuid>), EntDbError> {
    let annee = annee_valide(&c.annee_scolaire)?;
    let categorie = c.categorie.trim();
    if categorie.is_empty() {
        return Err(invalide("choisissez une catégorie de frais"));
    }
    if !(1..=10_000).contains(&c.taux_bps) {
        return Err(invalide("part à créditer entre 0,01 % et 100 %"));
    }
    let (debut, fin): (Option<NaiveDate>, Option<NaiveDate>) = (c.debut, c.fin);
    if debut.zip(fin).is_some_and(|(d, f)| f < d) {
        return Err(invalide("la fin de la période précède son début"));
    }
    // Les lignes visées, avec ce qui reste à créditer sur la ligne, sur la pièce, et si le compte est celui de l'acteur.
    let lues: Vec<Ligne> = sqlx::query_as(
        "WITH credite AS (
            SELECT ligne_origine_id AS id, -sum(quantite::BIGINT * montant_unitaire_centimes)::BIGINT AS montant
              FROM ent_fac_ligne WHERE etablissement_id = $1 AND ligne_origine_id IS NOT NULL GROUP BY 1),
         restes AS (
            SELECT l.id, l.facture_id, l.eleve_id, l.libelle, l.categorie, l.periode_debut, l.periode_fin,
                   (l.quantite::BIGINT * l.montant_unitaire_centimes - COALESCE(c.montant, 0))::BIGINT AS reste
              FROM ent_fac_ligne l LEFT JOIN credite c ON c.id = l.id
             WHERE l.etablissement_id = $1),
         pieces AS (
            SELECT r.facture_id, sum(r.reste)::BIGINT AS reste FROM restes r
              JOIN ent_fac_facture f ON f.etablissement_id = $1 AND f.id = r.facture_id
             WHERE f.annee_scolaire = $2 AND f.type_piece = 'facture' AND f.statut IN ('emise', 'soldee')
             GROUP BY r.facture_id)
         SELECT r.id, f.id, f.numero, f.foyer_id, fo.libelle, NULLIF(concat_ws(' ', e.prenom, e.nom), ''), r.libelle,
                r.reste, p.reste,
                EXISTS (SELECT 1 FROM ent_fin_payeur_compte pc WHERE pc.etablissement_id = $1
                          AND pc.foyer_id = f.foyer_id AND pc.user_id = $6)
           FROM restes r
           JOIN ent_fac_facture f ON f.etablissement_id = $1 AND f.id = r.facture_id
           JOIN pieces p ON p.facture_id = f.id
           LEFT JOIN ent_foyer fo ON fo.etablissement_id = $1 AND fo.id = f.foyer_id
           LEFT JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = r.eleve_id
          WHERE r.categorie = $3 AND r.reste > 0
            AND ($4::date IS NULL OR r.periode_fin >= $4) AND ($5::date IS NULL OR r.periode_debut <= $5)
          ORDER BY fo.libelle, f.numero, r.id",
    )
    .bind(etab)
    .bind(&annee)
    .bind(categorie)
    .bind(debut)
    .bind(fin)
    .bind(actor)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;

    // Par pièce : une pièce dont le crédit dépasserait ce qui reste (réductions, aides) se traite à la main.
    let mut par_piece: BTreeMap<(String, Uuid), Vec<Ligne>> = BTreeMap::new();
    for l in lues {
        par_piece.entry((l.2.clone(), l.1)).or_default().push(l);
    }
    let mut apercu = ApercuAvoirsLotDto::default();
    let mut foyers = Vec::new();
    let mut signature = String::new();
    for ((numero, _), lignes) in par_piece {
        let credit: i64 = lignes.iter().map(|l| credit_au_taux(l.7, c.taux_bps)).sum();
        if credit == 0 {
            continue;
        }
        if lignes[0].9 {
            apercu.ecartees.push(format!("{numero} : votre propre compte"));
            continue;
        }
        if credit > lignes[0].8 {
            apercu.ecartees.push(format!(
                "{numero} : une réduction ou une aide est déduite sur la pièce, à traiter à la main"
            ));
            continue;
        }
        apercu.nb_pieces += 1;
        apercu.total_centimes += credit;
        foyers.push(lignes[0].3);
        for l in lignes {
            let part = credit_au_taux(l.7, c.taux_bps);
            if part == 0 {
                continue;
            }
            signature.push_str(&format!("{}:{part};", l.0));
            apercu.lignes.push(LigneAvoirLotDto {
                ligne_id: l.0,
                facture_id: l.1,
                facture: l.2,
                compte: l.4.unwrap_or_else(|| "Compte sans nom".into()),
                eleve: l.5,
                libelle: l.6,
                reste_centimes: l.7,
                credit_centimes: part,
            });
        }
    }
    if apercu.nb_pieces as usize > PIECES_MAX {
        return Err(invalide("plus de 300 factures concernées : restreindre la période"));
    }
    apercu.empreinte = sha256_hex(signature.as_bytes());
    foyers.sort();
    foyers.dedup();
    Ok((apercu, foyers))
}

impl PgEnt {
    /// La liste à vérifier. N'écrit rien.
    pub async fn apercu_avoirs_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        c: &CriteresAvoirsLot,
    ) -> Result<ApercuAvoirsLotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationAvoirs)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (apercu, _) = selection_tx(&mut tx, etab, actor, c).await?;
        tx.commit().await.map_err(db)?;
        Ok(apercu)
    }

    /// Crée les avoirs en brouillon de la liste vérifiée, tous ou aucun.
    pub async fn appliquer_avoirs_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &AppliquerAvoirsLotBody,
    ) -> Result<ResultatAvoirsLotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationAvoirs)
            .await?;
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 160 {
            return Err(invalide("motif des avoirs obligatoire (160 caractères)"));
        }
        let mut tx = self.fin_tx(etab).await?;
        // Les comptes d'abord, toujours dans le même ordre ; puis la liste est relue sous ces verrous.
        let (_, foyers) = selection_tx(&mut tx, etab, actor, &b.criteres).await?;
        for f in &foyers {
            verrou_foyer(&mut tx, etab, *f).await?;
        }
        let (apercu, _) = selection_tx(&mut tx, etab, actor, &b.criteres).await?;
        if apercu.nb_pieces == 0 || apercu.empreinte != b.empreinte {
            return Err(conflit(
                "la liste a changé depuis la vérification : refaire l'aperçu",
            ));
        }
        let mut par_piece: BTreeMap<Uuid, Vec<AvoirLigneBody>> = BTreeMap::new();
        for l in &apercu.lignes {
            par_piece.entry(l.facture_id).or_default().push(AvoirLigneBody {
                ligne_id: l.ligne_id,
                montant_centimes: l.credit_centimes,
            });
        }
        let nb = par_piece.len() as i64;
        let lot = Uuid::new_v4();
        for (facture, lignes) in par_piece {
            let avoir = AvoirBody {
                motif: motif.to_string(),
                montant_centimes: None,
                lignes,
            };
            creer_avoir_tx(&mut tx, etab, actor, role, facture, &avoir, lot).await?;
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "avoir.lot", "avoir")
                .detail(&format!("{nb} avoir(s) en brouillon, catégorie {}", b.criteres.categorie))
                .montant(apercu.total_centimes),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatAvoirsLotDto {
            nb_avoirs: nb,
            total_centimes: apercu.total_centimes,
        })
    }
}

impl PgEnt {
    /// Les avoirs en brouillon saisis à la main ou en lot, avec le lot (clic) dont ils viennent.
    pub async fn avoirs_brouillons_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AvoirBrouillonDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationAvoirs)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<(Uuid, Uuid, String, Option<String>, Option<String>, String, i64)> = sqlx::query_as(
            "SELECT f.id, split_part(l.source_cle, ':', 2)::uuid, f.libelle, o.numero, fo.libelle,
                    to_char(f.created_at AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY HH24:MI'),
                    -sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT
               FROM ent_fac_facture f
               JOIN ent_fac_ligne l ON l.etablissement_id = f.etablissement_id AND l.facture_id = f.id
               LEFT JOIN ent_fac_facture o ON o.etablissement_id = f.etablissement_id AND o.id = f.facture_origine_id
               LEFT JOIN ent_foyer fo ON fo.etablissement_id = f.etablissement_id AND fo.id = f.foyer_id
              WHERE f.etablissement_id = $1 AND f.type_piece = 'avoir' AND f.statut = 'brouillon'
                AND l.source_cle LIKE 'avoir:%'
              GROUP BY f.id, 2, f.libelle, o.numero, fo.libelle, f.created_at
              ORDER BY f.created_at DESC, 2, fo.libelle, o.numero",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(piece_id, lot, libelle, facture, compte, cree_le, montant_centimes)| AvoirBrouillonDto {
                piece_id,
                lot,
                libelle,
                facture: facture.unwrap_or_default(),
                compte: compte.unwrap_or_else(|| "Compte sans nom".into()),
                cree_le,
                montant_centimes,
            })
            .collect())
    }

    /// Supprime des avoirs **en brouillon**, tous ou aucun. Un avoir émis n'est jamais supprimé. Le reste à créditer
    /// des factures se recalcule de lui-même, les lignes retirées n'étant plus comptées.
    pub async fn supprimer_avoirs_brouillons_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SupprimerAvoirsBrouillonsBody,
    ) -> Result<ResultatAvoirsLotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationAvoirs)
            .await?;
        let mut pieces = b.pieces.clone();
        pieces.sort_unstable();
        pieces.dedup();
        if pieces.is_empty() || pieces.len() > PIECES_MAX {
            return Err(invalide("entre 1 et 300 avoirs à supprimer"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let mut foyers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT foyer_id FROM ent_fac_facture WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&pieces)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        foyers.sort_unstable();
        foyers.dedup();
        for f in &foyers {
            crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, *f).await?;
            verrou_foyer(&mut tx, etab, *f).await?;
        }
        // Relu sous verrou : une émission passée entre-temps fait tout refuser.
        let (brouillons,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM (SELECT f.id FROM ent_fac_facture f
              WHERE f.etablissement_id = $1 AND f.id = ANY($2) AND f.type_piece = 'avoir' AND f.statut = 'brouillon'
                AND EXISTS (SELECT 1 FROM ent_fac_ligne l WHERE l.etablissement_id = $1 AND l.facture_id = f.id
                              AND l.source_cle LIKE 'avoir:%') FOR UPDATE) x",
        )
        .bind(etab)
        .bind(&pieces)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if brouillons != pieces.len() as i64 {
            return Err(conflit(
                "un avoir de la liste est déjà émis ou supprimé : rien n'a été retiré, actualisez la liste",
            ));
        }
        let retirees: Vec<(Uuid, i64)> = sqlx::query_as(
            "DELETE FROM ent_fac_ligne WHERE etablissement_id = $1 AND facture_id = ANY($2) AND source_cle LIKE 'avoir:%'
             RETURNING facture_id, -(quantite::BIGINT * montant_unitaire_centimes)::BIGINT",
        )
        .bind(etab)
        .bind(&pieces)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let total: i64 = retirees.iter().map(|r| r.1).sum();
        crate::finances_auto::solder_brouillons(&mut tx, etab, &pieces).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "avoir.brouillon.supprimer", "avoir")
                .detail(&format!(
                    "{} avoir(s) en brouillon supprimé(s) : {}",
                    pieces.len(),
                    pieces.iter().map(|p| p.simple().to_string()[..8].to_string()).collect::<Vec<_>>().join(", ")
                ))
                .montant(total),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatAvoirsLotDto {
            nb_avoirs: pieces.len() as i64,
            total_centimes: total,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::credit_au_taux;

    #[test]
    fn credit_arrondi_a_l_inferieur() {
        assert_eq!(credit_au_taux(1_000, 10_000), 1_000);
        assert_eq!(credit_au_taux(999, 5_000), 499);
        assert_eq!(credit_au_taux(1, 100), 0);
    }
}
