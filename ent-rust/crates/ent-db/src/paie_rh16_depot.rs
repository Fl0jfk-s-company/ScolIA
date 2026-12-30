//! Lot RH16b du socle 49 (paie) : le **dépôt des bulletins au coffre** des salariés.
//!
//! Un calcul validé (RH12b) donne un bulletin par salarié ; le dépôt émet, pour chacun, un document de la nature
//! `paie.bulletin` du socle 7 (cachet de l'établissement, exemplaire d'agent dans « Mes documents »). Le fait d'origine
//! (`paie`, `bulletin`, id du bulletin) rend l'appel **rejouable** : un bulletin déjà déposé n'est jamais redéposé.
//!
//! Les valeurs du bulletin voyagent au moteur de rendu sous forme de clés et de valeurs texte (`DonneeRendu`) et sont
//! figées, scellées, avec la version du document. Droits : `paie.valider` (contrôlé ici, puis par l'émission).

use crate::documents::{DonneeRendu, PAIE_BULLETIN};
use crate::documents_repo::{DemandeEmission, DestinataireDoc, Moteur, SujetDoc};
use crate::internat_nuit::db;
use crate::paie_rh16::lire_bulletin;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_types::paie_rh16::{
    DepotBulletinsDto, MaLigneBulletinDto, MonBulletinDto, MonBulletinResumeDto,
};
use uuid::Uuid;

const MOIS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

fn d(cle: &str, valeur: impl ToString) -> DonneeRendu {
    DonneeRendu {
        cle: cle.to_string(),
        valeur: valeur.to_string(),
    }
}

/// Les données du bulletin, telles que le moteur de rendu les relit (`ligne.NNN` = rubrique, nature, base, taux, montant,
/// séparés par une tabulation ; une rubrique qui en porte une est refusée en amont).
#[cfg_attr(not(test), allow(dead_code))]
pub fn donnees_bulletin(b: &MonBulletinDto) -> Vec<DonneeRendu> {
    let r = &b.resume;
    let mut v = vec![
        d("numero", &r.numero),
        d("annee", r.annee),
        d("mois", r.mois),
        d("brut", r.brut_centimes),
        d("net_a_payer", r.net_a_payer_centimes),
        d("total_cotisations", b.total_cotisations_sal_centimes),
        d("net_social", b.net_social_centimes),
        d("net_imposable", b.net_imposable_centimes),
        d("pas", b.pas_centimes),
        d("pas_taux_pm", b.pas_taux_pm),
        d("net_avant_pas", b.net_avant_pas_centimes),
    ];
    for (i, l) in b.lignes.iter().enumerate() {
        v.push(d(
            &format!("ligne.{i:03}"),
            format!(
                "{}\t{}\t{}\t{}\t{}",
                l.rubrique.replace('\t', " "),
                l.nature,
                l.base_centimes,
                l.taux_sal_pm.map(|t| t.to_string()).unwrap_or_default(),
                l.montant_sal_centimes
            ),
        ));
    }
    v
}

/// Reconstitue le bulletin depuis les données (`None` si une valeur manque ou n'est pas un nombre).
pub fn bulletin_depuis_donnees(donnees: &[DonneeRendu]) -> Option<MonBulletinDto> {
    let get = |k: &str| {
        donnees
            .iter()
            .find(|x| x.cle == k)
            .map(|x| x.valeur.as_str())
    };
    let n64 = |k: &str| get(k)?.parse::<i64>().ok();
    let mut lignes: Vec<(&str, &str)> = donnees
        .iter()
        .filter(|x| x.cle.starts_with("ligne."))
        .map(|x| (x.cle.as_str(), x.valeur.as_str()))
        .collect();
    lignes.sort();
    let mut out = Vec::new();
    for (_, v) in lignes {
        let p: Vec<&str> = v.split('\t').collect();
        if p.len() != 5 {
            return None;
        }
        out.push(MaLigneBulletinDto {
            rubrique: p[0].to_string(),
            nature: p[1].to_string(),
            base_centimes: p[2].parse().ok()?,
            taux_sal_pm: if p[3].is_empty() {
                None
            } else {
                Some(p[3].parse().ok()?)
            },
            montant_sal_centimes: p[4].parse().ok()?,
        });
    }
    Some(MonBulletinDto {
        resume: MonBulletinResumeDto {
            id: Uuid::nil(),
            numero: get("numero")?.to_string(),
            annee: i32::try_from(n64("annee")?).ok()?,
            mois: i32::try_from(n64("mois")?).ok()?,
            brut_centimes: n64("brut")?,
            net_a_payer_centimes: n64("net_a_payer")?,
        },
        total_cotisations_sal_centimes: n64("total_cotisations")?,
        net_social_centimes: n64("net_social")?,
        net_imposable_centimes: n64("net_imposable")?,
        pas_centimes: n64("pas")?,
        pas_taux_pm: n64("pas_taux_pm")?,
        net_avant_pas_centimes: n64("net_avant_pas")?,
        lignes: out,
    })
}

impl PgEnt {
    /// Valide un calcul (RH12b) **puis** dépose les bulletins au coffre des salariés (RH16b).
    ///
    /// La validation fait foi : elle est acquise même si le dépôt échoue (cachet indisponible, objet non écrit…). Le dépôt est
    /// alors rendu **en erreur dans le second champ** et se rejoue par `rh_deposer_bulletins_a` sans rien dupliquer.
    pub async fn paie_valider_et_deposer_a(
        &self,
        a: &Acteur<'_>,
        calcul_id: Uuid,
        maintenant: chrono::DateTime<chrono::Utc>,
        moteur: &Moteur<'_>,
    ) -> Result<
        (
            ent_types::paie_rh::CalculPaieDto,
            Result<DepotBulletinsDto, EntDbError>,
        ),
        EntDbError,
    > {
        let calcul = self
            .paie_valider_a(a.etablissement_id, a.user_id, a.role, calcul_id, maintenant)
            .await?;
        let depot = self.rh_deposer_bulletins_a(a, calcul_id, moteur).await;
        Ok((calcul, depot))
    }

    /// Dépose au coffre de chaque salarié son bulletin du calcul `calcul_id` (validé). Rejouable.
    pub async fn rh_deposer_bulletins_a(
        &self,
        a: &Acteur<'_>,
        calcul_id: Uuid,
        moteur: &Moteur<'_>,
    ) -> Result<DepotBulletinsDto, EntDbError> {
        if !self
            .a_action_etablissement(a.etablissement_id, a.user_id, a.role, Action::PaieValider)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_paie_calcul WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(calcul_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(crate::ref_commun::introuvable()),
            Some("valide") => {}
            Some(_) => {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "seuls les bulletins d'un calcul validé sont déposés",
                ))
            }
        }
        let l: Vec<(Uuid, Uuid, String, bool)> = sqlx::query_as(
            "SELECT b.id, s.agent_id, \
                    btrim(coalesce(p.prenom || ' ', '') || p.nom), \
                    EXISTS (SELECT 1 FROM ent_doc_document dd \
                             WHERE dd.etablissement_id = b.etablissement_id AND dd.source_brique = 'paie' \
                               AND dd.source_type = 'bulletin' AND dd.source_id = b.id) \
               FROM ent_paie_bulletin b \
               JOIN ent_rh_salarie s ON s.etablissement_id = b.etablissement_id AND s.id = b.salarie_id \
               JOIN ent_agent ag ON ag.etablissement_id = s.etablissement_id AND ag.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id \
              WHERE b.etablissement_id = $1 AND b.calcul_id = $2 ORDER BY b.numero",
        )
        .bind(a.etablissement_id)
        .bind(calcul_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut out = DepotBulletinsDto {
            deposes: 0,
            deja_deposes: 0,
        };
        for (bulletin_id, agent_id, nom, deja) in l {
            if deja {
                out.deja_deposes += 1;
                continue;
            }
            let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
                .await
                .map_err(db)?;
            let b = lire_bulletin(&mut tx, a.etablissement_id, None, bulletin_id).await?;
            let (_, donnees) = crate::paie_bulletin_fige::figer(
                &mut tx,
                a.etablissement_id,
                bulletin_id,
                chrono::Utc::now(),
            )
            .await?;
            let opposition: bool = sqlx::query_scalar(
                "SELECT s.opposition_bulletin_electronique FROM ent_paie_bulletin b JOIN ent_rh_salarie s \
                   ON s.etablissement_id = b.etablissement_id AND s.id = b.salarie_id \
                  WHERE b.etablissement_id = $1 AND b.id = $2",
            )
            .bind(a.etablissement_id)
            .bind(bulletin_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            let periode = MOIS
                .get((b.resume.mois as usize).wrapping_sub(1))
                .map(|m| format!("{m} {}", b.resume.annee))
                .unwrap_or_else(|| format!("{:02}/{}", b.resume.mois, b.resume.annee));
            self.emettre_document_for_actor(
                a,
                DemandeEmission {
                    nature_code: PAIE_BULLETIN.code.to_string(),
                    sujet: SujetDoc::Agent(agent_id),
                    titre: format!("Bulletin de paie - {periode}"),
                    annee_scolaire_id: None,
                    donnees,
                    destinataires: vec![DestinataireDoc {
                        personne_id: None,
                        agent_id: Some(agent_id),
                        nom: Some(nom),
                        adresse: None,
                        // Opposition au bulletin électronique (L3243-2) : pas de mise à disposition, l'employeur remet le papier.
                        au_coffre: !opposition,
                    }],
                    source: Some(("paie".into(), "bulletin".into(), bulletin_id)),
                    au_nom_de_agent_id: None,
                    langue: "fr".into(),
                },
                moteur,
            )
            .await?;
            out.deposes += 1;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bulletin() -> MonBulletinDto {
        MonBulletinDto {
            resume: MonBulletinResumeDto {
                id: Uuid::nil(),
                numero: "202612-M0001".into(),
                annee: 2026,
                mois: 12,
                brut_centimes: 200_000,
                net_a_payer_centimes: 152_000,
            },
            total_cotisations_sal_centimes: 40_000,
            net_social_centimes: 160_000,
            net_imposable_centimes: 158_000,
            pas_centimes: 8_000,
            pas_taux_pm: 50_000,
            net_avant_pas_centimes: 160_000,
            lignes: vec![
                MaLigneBulletinDto {
                    rubrique: "Salaire de base".into(),
                    nature: "gain".into(),
                    base_centimes: 200_000,
                    taux_sal_pm: None,
                    montant_sal_centimes: 200_000,
                },
                MaLigneBulletinDto {
                    rubrique: "Vieillesse".into(),
                    nature: "cotisation".into(),
                    base_centimes: 200_000,
                    taux_sal_pm: Some(69_000),
                    montant_sal_centimes: 13_800,
                },
            ],
        }
    }

    #[test]
    fn les_donnees_font_l_aller_retour() {
        let b = bulletin();
        let r = bulletin_depuis_donnees(&donnees_bulletin(&b)).unwrap();
        // L'identifiant n'est pas porté par le document (il est la source du fait d'origine).
        assert_eq!(
            MonBulletinDto {
                resume: MonBulletinResumeDto {
                    id: b.resume.id,
                    ..r.resume.clone()
                },
                ..r
            },
            b
        );
    }

    #[test]
    fn des_donnees_incompletes_ou_abimees_ne_donnent_pas_de_bulletin() {
        let mut v = donnees_bulletin(&bulletin());
        v.retain(|x| x.cle != "net_a_payer");
        assert!(bulletin_depuis_donnees(&v).is_none());
        let mut v = donnees_bulletin(&bulletin());
        v.iter_mut().find(|x| x.cle == "ligne.000").unwrap().valeur = "a\tb".into();
        assert!(bulletin_depuis_donnees(&v).is_none());
    }
}
