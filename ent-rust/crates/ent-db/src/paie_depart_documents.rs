//! Socle 49 (paie), lot RH19 : **documents de départ** en PDF, à partir du solde de tout compte saisi.
//!
//! * Certificat de travail (code du travail, art. L1234-19 et D1234-6 : dates d'entrée et de sortie, emplois successifs et
//!   périodes), avec le signalement du maintien des garanties de santé et de prévoyance (code de la sécurité sociale,
//!   art. L911-8).
//! * Reçu pour solde de tout compte (art. L1234-20, D1234-7 et D1234-8) : inventaire des sommes du **bulletin validé** du
//!   mois de sortie, double exemplaire, dénonciation possible pendant six mois. Sans bulletin validé : refusé.
//! * L'attestation France Travail est hors périmètre (déclaration sociale nominative).
//!
//! `paie.calculer`, jamais pour soi (le reçu porte le net, donc l'impôt : R-RH58).

use crate::internat_nuit::{conflit, db};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh13a::{est_moi, introuvable};
use crate::paie_rh16_pdf::euros;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Police, Tableau};
use uuid::Uuid;

fn jj(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

struct Depart {
    salarie: Uuid,
    agent: Uuid,
    contrat: Uuid,
    fin: NaiveDate,
    employeur: String,
    siret: String,
    adresse: Option<String>,
    nom: String,
}

async fn lire_depart(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    actor: Uuid,
    solde: Uuid,
) -> Result<Depart, EntDbError> {
    type L = (
        Uuid,
        Uuid,
        Uuid,
        NaiveDate,
        String,
        String,
        Option<String>,
        String,
    );
    let l: Option<L> = sqlx::query_as(
        "SELECT z.salarie_id, s.agent_id, z.contrat_id, z.fin_le, e.raison_sociale, e.siret, \
                COALESCE(e.adresse, (SELECT ep.adresse FROM ent_etablissement_profil ep WHERE ep.etablissement_id = z.etablissement_id)), \
                btrim(coalesce(p.prenom || ' ', '') || p.nom) \
           FROM ent_paie_solde_sortie z \
           JOIN ent_rh_salarie s ON s.etablissement_id = z.etablissement_id AND s.id = z.salarie_id \
           JOIN ent_rh_employeur e ON e.etablissement_id = s.etablissement_id AND e.id = s.employeur_id \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE z.etablissement_id = $1 AND z.id = $2 AND z.annule_le IS NULL",
    )
    .bind(etab)
    .bind(solde)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    let (salarie, agent, contrat, fin, employeur, siret, adresse, nom) =
        l.ok_or_else(introuvable)?;
    if est_moi(tx, etab, actor, salarie).await? {
        return Err(introuvable());
    }
    Ok(Depart {
        salarie,
        agent,
        contrat,
        fin,
        employeur,
        siret,
        adresse,
        nom,
    })
}

fn entete(d: &Depart, titre: &str, le: NaiveDate) -> Document {
    let meta = Meta {
        titre: titre.to_string(),
        auteur: d.employeur.clone(),
        creation: None,
    };
    let mut doc = Document::new(meta).avec_en_tete(&d.employeur);
    doc.titre(titre);
    let adresse = d
        .adresse
        .clone()
        .unwrap_or_else(|| "adresse non renseignée".to_string());
    doc.paragraphe(&format!(
        "Employeur : {}, {adresse} - SIRET {}",
        d.employeur, d.siret
    ));
    doc.paragraphe(&format!("Salarié : {}", d.nom));
    doc.paragraphe(&format!("Établi le {}", jj(le)));
    doc.espace(8.0);
    doc
}

fn signatures(doc: &mut Document, gauche: &str, droite: &str) {
    doc.espace(30.0);
    doc.ligne_droite(gauche, droite, false);
    doc.espace(50.0);
}

impl PgEnt {
    /// Le certificat de travail du salarié dont le solde est établi.
    pub async fn paie_certificat_travail_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        solde: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = lire_depart(&mut tx, etab, actor, solde).await?;
        // Les contrats successifs chez ce même employeur (une fiche de salarié par employeur), jusqu'à la sortie.
        let contrats: Vec<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT du, LEAST(au, fin_le) FROM ent_rh_contrat WHERE etablissement_id = $1 AND salarie_id = $2 \
              AND etat IN ('signe', 'en_cours', 'rompu', 'termine') AND du <= $3 ORDER BY du",
        )
        .bind(etab)
        .bind(d.salarie)
        .bind(d.fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let entree = contrats.first().map(|c| c.0).ok_or_else(introuvable)?;
        let mut doc = entete(&d, "Certificat de travail", maintenant.date_naive());
        doc.paragraphe(&format!(
            "Date d'entrée : {} - date de sortie : {}",
            jj(entree),
            jj(d.fin)
        ));
        let mut t = Tableau::new(vec![
            Colonne::new("Emploi", 3.0, Align::Gauche),
            Colonne::new("Du", 1.2, Align::Gauche),
            Colonne::new("Au", 1.2, Align::Gauche),
        ]);
        for (du, au) in contrats {
            let au = au.map_or(d.fin, |a| a.min(d.fin));
            let emplois: Vec<String> = sqlx::query_scalar(
                "SELECT f.libelle FROM ent_agent_fonction af JOIN ent_fonction f ON f.id = af.fonction_id \
                  WHERE af.etablissement_id = $1 AND af.agent_id = $2 AND af.annule_le IS NULL AND af.du <= $4 \
                    AND (af.au IS NULL OR af.au >= $3) ORDER BY af.du, f.libelle",
            )
            .bind(etab)
            .bind(d.agent)
            .bind(du)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if emplois.is_empty() {
                return Err(conflit(
                    "la nature de l'emploi est obligatoire : saisir la fonction de l'agent sur la période du contrat",
                ));
            }
            t.lignes
                .push(Ligne::new(vec![emplois.join(", "), jj(du), jj(au)]));
        }
        doc.tableau(&t);
        doc.espace(10.0);
        doc.paragraphe(
            "Maintien des garanties : le salarié privé d'emploi et indemnisé par l'assurance chômage conserve à titre gratuit \
             les couvertures de frais de santé et de prévoyance, dans les conditions et pour la durée prévues à l'article \
             L911-8 du code de la sécurité sociale.",
        );
        signatures(&mut doc, "", "Signature et cachet de l'employeur");
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "certificat_travail_edite",
            Some(d.salarie),
            Some(solde),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(doc.octets())
    }

    /// Le reçu pour solde de tout compte, depuis le bulletin validé du mois de sortie.
    pub async fn paie_recu_solde_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        solde: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieCalculer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = lire_depart(&mut tx, etab, actor, solde).await?;
        let b: Option<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT b.id, b.total_cotisations_sal_centimes, b.net_a_payer_centimes \
               FROM ent_paie_bulletin b JOIN ent_paie_calcul k ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND b.contrat_id = $2 AND k.etat = 'valide' AND k.annee = $3 AND k.mois = $4",
        )
        .bind(etab)
        .bind(d.contrat)
        .bind(d.fin.year())
        .bind(d.fin.month() as i32)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (bulletin, cotisations, net) = b.ok_or_else(|| {
            conflit(
                "le bulletin du mois de sortie n'est pas validé : le reçu en reprend les sommes",
            )
        })?;
        let lignes: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT nature, rubrique, montant_sal_centimes FROM ent_paie_bulletin_ligne WHERE etablissement_id = $1 AND bulletin_id = $2 \
              AND nature IN ('gain', 'non_soumis', 'retenue') ORDER BY ordre, rubrique",
        )
        .bind(etab)
        .bind(bulletin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut doc = entete(
            &d,
            "Reçu pour solde de tout compte",
            maintenant.date_naive(),
        );
        doc.paragraphe(&format!(
            "Contrat terminé le {}. Inventaire des sommes versées lors de la rupture du contrat de travail :",
            jj(d.fin)
        ));
        let mut t = Tableau::new(vec![
            Colonne::new("Somme", 3.0, Align::Gauche),
            Colonne::new("Montant", 1.6, Align::Droite),
        ]);
        for (libelle, montant) in inventaire(&lignes, cotisations, net) {
            t.lignes.push(Ligne::new(vec![libelle, euros(montant)]));
        }
        t.lignes
            .push(Ligne::grasse(vec!["NET VERSÉ".to_string(), euros(net)]));
        doc.tableau(&t);
        doc.espace(10.0);
        doc.paragraphe(
            "Le présent reçu est établi en double exemplaire, dont un est remis au salarié.",
        );
        doc.paragraphe(
            "Il peut être dénoncé, par lettre recommandée, dans les six mois qui suivent sa signature ; passé ce délai, il \
             devient libératoire pour l'employeur pour les sommes qui y sont mentionnées (code du travail, art. L1234-20).",
        );
        doc.texte(
            "Fait à ................, le ................",
            Police::Helvetica,
            10.0,
            Align::Gauche,
        );
        signatures(
            &mut doc,
            "Le salarié (pour solde de tout compte)",
            "L'employeur",
        );
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "recu_solde_edite",
            Some(d.salarie),
            Some(solde),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(doc.octets())
    }
}

/// Inventaire du reçu : chaque somme une seule fois, avec son signe, de sorte que la colonne s'additionne au net versé.
/// `lignes` : (nature, rubrique, montant) des lignes `gain`, `non_soumis` et `retenue` du bulletin.
fn inventaire(lignes: &[(String, String, i64)], cotisations: i64, net: i64) -> Vec<(String, i64)> {
    let libelle = |r: &str| {
        ent_paie::catalogue::libelle(r)
            .map(str::to_string)
            .unwrap_or_else(|| {
                format!(
                    "Prime {}",
                    r.trim_start_matches(ent_paie::catalogue::PRIME_PREFIXE)
                )
            })
    };
    let de = |n: &'static str| lignes.iter().filter(move |l| l.0 == n && l.2 != 0);
    let mut v: Vec<(String, i64)> = de("gain").map(|l| (libelle(&l.1), l.2)).collect();
    if cotisations != 0 {
        v.push((
            "Cotisations et contributions salariales".into(),
            -cotisations,
        ));
    }
    v.extend(de("non_soumis").map(|l| (libelle(&l.1), l.2)));
    v.extend(de("retenue").map(|l| (libelle(&l.1), -l.2)));
    let reste = net - v.iter().map(|l| l.1).sum::<i64>();
    if reste != 0 {
        v.push(("Ajustements (détail au bulletin)".into(), reste));
    }
    v
}

#[cfg(test)]
mod tests_inventaire {
    use super::*;

    #[test]
    fn la_colonne_s_additionne_au_net_et_l_impot_n_y_est_qu_une_fois() {
        let l = |n: &str, r: &str, m| (n.to_string(), r.to_string(), m);
        let lignes = vec![
            l("gain", "prime_a", 200_000),
            l("non_soumis", "prime_b", 5_000),
            l("retenue", ent_paie::catalogue::PAS, 10_000),
            l("retenue", ent_paie::catalogue::ACOMPTE, 0),
        ];
        let v = inventaire(&lignes, 45_000, 150_000);
        assert_eq!(v.iter().map(|x| x.1).sum::<i64>(), 150_000);
        assert_eq!(v.len(), 4);
        assert_eq!(v.iter().filter(|x| x.1 == -10_000).count(), 1);
    }
}
