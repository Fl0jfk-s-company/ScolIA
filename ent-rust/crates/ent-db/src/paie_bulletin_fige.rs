//! Socle 49 (paie), lot RH16 : le **bulletin complet**, composé puis **figé** à la validation.
//!
//! Mentions de l'article R3243-1 du code du travail (version en vigueur au 1er janvier 2024, lue sur Légifrance) : employeur
//! (nom, adresse, SIRET, code APE), convention collective, salarié (nom, emploi, classification), période et heures, lignes
//! avec bases et taux salariaux et patronaux, brut, retenues, prélèvement à la source (assiette, taux, montant, net avant
//! impôt), montant net social, net payé, date de paiement, congés payés pris, exonérations, coût total pour l'employeur,
//! renvoi à service-public.fr, et la mention de conservation sans limitation de durée.
//!
//! Le PDF est écrit une fois (`ent_paie_bulletin_fige`, ajout seul) et relu tel quel : il n'est jamais regénéré différemment.
//! Limites : la présentation de l'arrêté du 25 février 2016 (regroupements par risque) n'est pas reproduite ; l'activité
//! partielle n'existe pas dans ScolIA ; la date de paiement est le dernier jour du mois.

use crate::documents::DonneeRendu;
use crate::internat_nuit::db;
use crate::paie_rh16_pdf::euros;
use crate::service::EntDbError;
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Police, Tableau};
use sha2::{Digest, Sha256};
use sqlx::Row;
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

/// Ce qui est imprimé, déjà mis en forme.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct BulletinComplet {
    pub numero: String,
    pub periode: String,
    pub employeur: String,
    pub entete: Vec<(String, String)>,
    /// Rubrique, base, taux salarié, montant salarié, taux employeur, montant employeur.
    pub lignes: Vec<[String; 6]>,
    pub totaux: Vec<(String, String)>,
    pub notes: Vec<String>,
}

fn propre(s: &str) -> String {
    s.replace(['\t', '\n', '\r', '\u{1f}', '\u{1e}'], " ")
}

fn d(cle: String, valeur: String) -> DonneeRendu {
    DonneeRendu { cle, valeur }
}

impl BulletinComplet {
    pub(crate) fn donnees(&self) -> Vec<DonneeRendu> {
        let mut v = vec![
            d("complet".into(), "1".into()),
            d("numero".into(), propre(&self.numero)),
            d("periode".into(), propre(&self.periode)),
            d("employeur".into(), propre(&self.employeur)),
        ];
        for (i, (a, b)) in self.entete.iter().enumerate() {
            v.push(d(
                format!("e.{i:03}"),
                format!("{}\t{}", propre(a), propre(b)),
            ));
        }
        for (i, l) in self.lignes.iter().enumerate() {
            v.push(d(
                format!("l.{i:03}"),
                l.iter().map(|c| propre(c)).collect::<Vec<_>>().join("\t"),
            ));
        }
        for (i, (a, b)) in self.totaux.iter().enumerate() {
            v.push(d(
                format!("t.{i:03}"),
                format!("{}\t{}", propre(a), propre(b)),
            ));
        }
        for (i, n) in self.notes.iter().enumerate() {
            v.push(d(format!("n.{i:03}"), propre(n)));
        }
        v
    }

    pub(crate) fn depuis_donnees(donnees: &[DonneeRendu]) -> Option<Self> {
        let get = |k: &str| {
            donnees
                .iter()
                .find(|x| x.cle == k)
                .map(|x| x.valeur.clone())
        };
        get("complet")?;
        let groupe = |p: &str| {
            let mut l: Vec<(&str, &str)> = donnees
                .iter()
                .filter(|x| x.cle.starts_with(p))
                .map(|x| (x.cle.as_str(), x.valeur.as_str()))
                .collect();
            l.sort();
            l.into_iter()
                .map(|(_, v)| v.to_string())
                .collect::<Vec<_>>()
        };
        let paires = |p: &str| -> Option<Vec<(String, String)>> {
            groupe(p)
                .iter()
                .map(|v| {
                    v.split_once('\t')
                        .map(|(a, b)| (a.to_string(), b.to_string()))
                })
                .collect()
        };
        let lignes = groupe("l.")
            .iter()
            .map(|v| {
                let c: Vec<String> = v.split('\t').map(str::to_string).collect();
                <[String; 6]>::try_from(c).ok()
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            numero: get("numero")?,
            periode: get("periode")?,
            employeur: get("employeur")?,
            entete: paires("e.")?,
            lignes,
            totaux: paires("t.")?,
            notes: groupe("n."),
        })
    }

    /// Le texte conservé à côté du PDF (clé, U+001F, valeur, U+001E).
    fn contenu(&self) -> String {
        self.donnees()
            .iter()
            .map(|x| format!("{}\u{1f}{}\u{1e}", x.cle, x.valeur))
            .collect()
    }

    pub(crate) fn donnees_du_contenu(contenu: &str) -> Vec<DonneeRendu> {
        contenu
            .split('\u{1e}')
            .filter_map(|l| l.split_once('\u{1f}'))
            .map(|(k, v)| d(k.to_string(), v.to_string()))
            .collect()
    }

    /// Pur : mêmes données, même fichier.
    pub(crate) fn rendre(&self) -> Vec<u8> {
        let meta = Meta {
            titre: format!("Bulletin de paie {}", self.periode),
            auteur: self.employeur.clone(),
            creation: None,
        };
        let mut doc = Document::new(meta)
            .avec_en_tete(&self.employeur)
            .avec_pied(&format!(
                "Bulletin N° {} - à conserver sans limitation de durée",
                self.numero
            ));
        doc.titre(&format!("Bulletin de paie - {}", self.periode));
        for (a, b) in &self.entete {
            doc.texte(&format!("{a} : {b}"), Police::Helvetica, 9.0, Align::Gauche);
        }
        doc.espace(8.0);
        let mut t = Tableau::new(vec![
            Colonne::new("Rubrique", 3.2, Align::Gauche),
            Colonne::new("Base", 1.4, Align::Droite),
            Colonne::new("Taux salarié", 1.0, Align::Droite),
            Colonne::new("Part salarié", 1.4, Align::Droite),
            Colonne::new("Taux employeur", 1.0, Align::Droite),
            Colonne::new("Part employeur", 1.4, Align::Droite),
        ]);
        for l in &self.lignes {
            t.lignes.push(Ligne::new(l.to_vec()));
        }
        doc.tableau(&t);
        doc.espace(8.0);
        let mut s = Tableau::new(vec![
            Colonne::new("Totaux", 3.0, Align::Gauche),
            Colonne::new("Montant", 1.6, Align::Droite),
        ]);
        for (a, b) in &self.totaux {
            s.lignes.push(Ligne::new(vec![a.clone(), b.clone()]));
        }
        doc.tableau(&s);
        doc.espace(8.0);
        for n in &self.notes {
            doc.paragraphe(n);
        }
        doc.octets()
    }
}

fn taux(pm: Option<i64>) -> String {
    pm.map(|pm| {
        let c = (pm + 50) / 100;
        format!("{},{:02} %", c / 100, c % 100)
    })
    .unwrap_or_default()
}

fn heures(centiemes: i64) -> String {
    format!("{},{:02} h", centiemes / 100, (centiemes % 100).abs())
}

fn jj(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

async fn composer(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    bulletin: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<BulletinComplet, EntDbError> {
    let r = sqlx::query(
        "SELECT b.*, k.annee, k.mois, k.valide_le, s.matricule, s.agent_id, p.nom AS p_nom, p.prenom AS p_prenom, \
                c.type_contrat, c.du AS contrat_du, c.anciennete_du, \
                e.raison_sociale, e.siret, e.idcc, e.adresse AS e_adresse, e.code_ape, \
                (SELECT ep.adresse FROM ent_etablissement_profil ep WHERE ep.etablissement_id = b.etablissement_id) AS etab_adresse, \
                (SELECT f.libelle FROM ent_agent_fonction af JOIN ent_fonction f ON f.id = af.fonction_id \
                  WHERE af.etablissement_id = b.etablissement_id AND af.agent_id = s.agent_id AND af.annule_le IS NULL \
                    AND af.du < make_date(k.annee, abs(k.mois), 1) + interval '1 month' \
                    AND (af.au IS NULL OR af.au >= make_date(k.annee, abs(k.mois), 1)) \
                  ORDER BY af.principale DESC, af.du DESC LIMIT 1) AS emploi \
           FROM ent_paie_bulletin b \
           JOIN ent_paie_calcul k ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
           JOIN ent_rh_salarie s ON s.etablissement_id = b.etablissement_id AND s.id = b.salarie_id \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
           JOIN ent_rh_contrat c ON c.etablissement_id = b.etablissement_id AND c.id = b.contrat_id \
           JOIN ent_rh_employeur e ON e.etablissement_id = k.etablissement_id AND e.id = k.employeur_id \
          WHERE b.etablissement_id = $1 AND b.id = $2",
    )
    .bind(etab)
    .bind(bulletin)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    let s = |c: &str| -> Result<String, EntDbError> { r.try_get::<String, _>(c).map_err(db) };
    let o = |c: &str| -> Result<Option<String>, EntDbError> {
        r.try_get::<Option<String>, _>(c).map_err(db)
    };
    let g = |c: &str| -> Result<i64, EntDbError> { r.try_get::<i64, _>(c).map_err(db) };
    let annee: i32 = r.try_get("annee").map_err(db)?;
    let mois: i32 = r.try_get("mois").map_err(db)?;
    let debut = NaiveDate::from_ymd_opt(annee, mois.unsigned_abs(), 1).unwrap_or_default();
    let fin = debut
        .checked_add_months(Months::new(1))
        .and_then(|d| d.pred_opt())
        .unwrap_or(debut);
    let periode = format!(
        "{} {annee}",
        MOIS.get((mois as usize).wrapping_sub(1))
            .copied()
            .unwrap_or("?")
    );
    let salarie: Uuid = r.try_get("salarie_id").map_err(db)?;
    let agent: Uuid = r.try_get("agent_id").map_err(db)?;
    let employeur = s("raison_sociale")?;
    let non = || "non renseigné".to_string();

    let lignes: Vec<(String, i64, Option<i64>, i64, Option<i64>, i64, String)> = sqlx::query_as(
        "SELECT rubrique, base_centimes, taux_sal_pm, montant_sal_centimes, taux_pat_pm, montant_pat_centimes, nature \
           FROM ent_paie_bulletin_ligne WHERE etablissement_id = $1 AND bulletin_id = $2 ORDER BY ordre, rubrique",
    )
    .bind(etab)
    .bind(bulletin)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let exonerations: i64 = lignes
        .iter()
        .filter(|l| l.6 == "reduction")
        .map(|l| l.3.abs() + l.5.abs())
        .sum();

    let conges: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT (debut AT TIME ZONE 'Europe/Paris')::date, ((fin AT TIME ZONE 'Europe/Paris') - interval '1 second')::date \
           FROM ent_absp_absence a WHERE a.etablissement_id = $1 AND a.agent_id = $2 \
            AND (a.traitement = 'conge_paye' OR EXISTS (SELECT 1 FROM ent_absp_nature n WHERE n.id = a.nature_id AND n.code = 'conge_paye')) \
            AND a.etat IN ('validee', 'prise_en_compte', 'traitee', 'close', 'passee') \
            AND (debut AT TIME ZONE 'Europe/Paris')::date <= $4 AND (fin AT TIME ZONE 'Europe/Paris') > $3 ORDER BY debut",
    )
    .bind(etab)
    .bind(agent)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;

    let (cumul_brut, cumul_imposable, cumul_social): (i64, i64, i64) = sqlx::query_as(
        "SELECT COALESCE(sum(b.brut_centimes), 0)::BIGINT, COALESCE(sum(b.net_imposable_centimes), 0)::BIGINT, \
                COALESCE(sum(b.net_social_centimes), 0)::BIGINT \
           FROM ent_paie_bulletin b JOIN ent_paie_calcul k ON k.etablissement_id = b.etablissement_id AND k.id = b.calcul_id \
          WHERE b.etablissement_id = $1 AND b.salarie_id = $2 AND k.annee = $3 AND k.mois <= $4 \
            AND (b.id = $5 OR (k.etat = 'valide' AND k.mois < $4))",
    )
    .bind(etab)
    .bind(salarie)
    .bind(annee)
    .bind(mois)
    .bind(bulletin)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;

    let adresse = o("e_adresse")?.or(o("etab_adresse")?).unwrap_or_else(non);
    let convention = match o("idcc")? {
        Some(i) => format!("Enseignement privé non lucratif (IDCC {i})"),
        None => "aucune ; code du travail, art. L3141-1 et suivants (congés payés) et L1234-1 et suivants (préavis)".into(),
    };
    let contrat_du: NaiveDate = r.try_get("contrat_du").map_err(db)?;
    let anciennete: NaiveDate = r.try_get("anciennete_du").map_err(db)?;
    let prenom = o("p_prenom")?.unwrap_or_default();
    let entete = vec![
        ("Employeur".to_string(), employeur.clone()),
        ("Adresse de l'employeur".to_string(), adresse),
        ("SIRET".to_string(), s("siret")?),
        ("Code APE".to_string(), o("code_ape")?.unwrap_or_else(non)),
        ("Convention collective".to_string(), convention),
        (
            "Salarié".to_string(),
            format!("{prenom} {}", s("p_nom")?).trim().to_string(),
        ),
        ("Matricule".to_string(), s("matricule")?),
        ("Emploi".to_string(), o("emploi")?.unwrap_or_else(non)),
        (
            "Classification".to_string(),
            o("classification")?.unwrap_or_else(non),
        ),
        (
            "Contrat".to_string(),
            format!(
                "{} depuis le {} (ancienneté depuis le {})",
                s("type_contrat")?,
                jj(contrat_du),
                jj(anciennete)
            ),
        ),
        (
            "Période de paie".to_string(),
            format!("du {} au {}", jj(debut), jj(fin)),
        ),
        (
            "Heures rémunérées".to_string(),
            heures(g("heures_remunerees_centiemes")?),
        ),
        ("Date de paiement".to_string(), jj(fin)),
    ];
    let lignes = lignes
        .iter()
        .map(|(rubrique, base, ts, ms, tp, mp, _)| {
            let libelle = ent_paie::catalogue::libelle(rubrique)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!(
                        "Prime {}",
                        rubrique.trim_start_matches(ent_paie::catalogue::PRIME_PREFIXE)
                    )
                });
            [
                libelle,
                euros(*base),
                taux(*ts),
                euros(*ms),
                taux(*tp),
                euros(*mp),
            ]
        })
        .collect();
    let pas = g("pas_centimes")?;
    let totaux: Vec<(String, String)> = [
        ("Salaire brut", euros(g("brut_centimes")?)),
        (
            "Total des cotisations salariales",
            euros(g("total_cotisations_sal_centimes")?),
        ),
        (
            "Total des cotisations patronales",
            euros(g("total_cotisations_pat_centimes")?),
        ),
        (
            "Exonérations et exemptions de cotisations",
            euros(exonerations),
        ),
        ("Montant net social", euros(g("net_social_centimes")?)),
        ("Net imposable", euros(g("net_imposable_centimes")?)),
        (
            "Net à payer avant impôt sur le revenu",
            euros(g("net_avant_pas_centimes")?),
        ),
        (
            "Prélèvement à la source : assiette",
            euros(g("pas_base_centimes")?),
        ),
        (
            "Prélèvement à la source : taux",
            taux(Some(g("pas_taux_pm")?)),
        ),
        ("Prélèvement à la source : montant", euros(pas)),
        ("NET À PAYER", euros(g("net_a_payer_centimes")?)),
        (
            "Coût total pour l'employeur",
            euros(g("cout_employeur_centimes")?),
        ),
        ("Cumul annuel brut", euros(cumul_brut)),
        ("Cumul annuel net imposable", euros(cumul_imposable)),
        ("Cumul annuel net social", euros(cumul_social)),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_string(), b))
    .collect();
    let mut notes = Vec::new();
    if !conges.is_empty() {
        let dates: Vec<String> = conges
            .iter()
            .map(|(a, b)| format!("du {} au {}", jj(*a), jj(*b)))
            .collect();
        notes.push(format!(
            "Congés payés pris : {} (rémunération maintenue, comprise dans le salaire brut).",
            dates.join(", ")
        ));
    }
    // Bulletin conservé après coup : on le dit, les mentions d'identité sont celles du jour de composition.
    let valide_le: Option<DateTime<Utc>> = r.try_get("valide_le").map_err(db)?;
    if let Some(v) = valide_le.filter(|v| v.date_naive() < maintenant.date_naive()) {
        notes.push(format!(
            "Exemplaire composé le {} à partir du bulletin validé le {}.",
            jj(maintenant.date_naive()),
            jj(v.date_naive())
        ));
    }
    notes.push("Pour la définition des termes de ce bulletin : www.service-public.fr, rubrique « bulletin de paie ».".into());
    notes.push("Conservez ce bulletin sans limitation de durée.".into());
    Ok(BulletinComplet {
        numero: s("numero")?,
        periode,
        employeur,
        entete,
        lignes,
        totaux,
        notes,
    })
}

/// Le PDF conservé et ses données ; composé et écrit s'il n'existe pas encore (bulletin validé avant le gel).
pub(crate) async fn figer(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    bulletin: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(Vec<u8>, Vec<DonneeRendu>), EntDbError> {
    const LIRE: &str = "SELECT pdf, contenu FROM ent_paie_bulletin_fige WHERE etablissement_id = $1 AND bulletin_id = $2";
    let deja: Option<(Vec<u8>, String)> = sqlx::query_as(LIRE)
        .bind(etab)
        .bind(bulletin)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
    if let Some((pdf, contenu)) = deja {
        return Ok((pdf, BulletinComplet::donnees_du_contenu(&contenu)));
    }
    let b = composer(tx, etab, bulletin, maintenant).await?;
    let pdf = b.rendre();
    let empreinte: String = Sha256::digest(&pdf)
        .iter()
        .map(|o| format!("{o:02x}"))
        .collect();
    sqlx::query(
        "INSERT INTO ent_paie_bulletin_fige (bulletin_id, etablissement_id, pdf, contenu, empreinte_sha256, fige_le) \
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (bulletin_id) DO NOTHING",
    )
    .bind(bulletin)
    .bind(etab)
    .bind(&pdf)
    .bind(b.contenu())
    .bind(empreinte)
    .bind(maintenant)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    let (pdf, contenu): (Vec<u8>, String) = sqlx::query_as(LIRE)
        .bind(etab)
        .bind(bulletin)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
    Ok((pdf, BulletinComplet::donnees_du_contenu(&contenu)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b() -> BulletinComplet {
        BulletinComplet {
            numero: "202612-M1".into(),
            periode: "décembre 2026".into(),
            employeur: "OGEC Test".into(),
            entete: vec![("SIRET".into(), "12345678900012".into())],
            lignes: vec![[
                "Salaire".into(),
                "1".into(),
                "".into(),
                "1".into(),
                "".into(),
                "0".into(),
            ]],
            totaux: vec![("NET À PAYER".into(), "1,00 EUR".into())],
            notes: vec!["Conservez ce bulletin.".into()],
        }
    }

    #[test]
    fn aller_retour_par_les_donnees_et_le_texte_conserve() {
        let x = b();
        assert_eq!(
            BulletinComplet::depuis_donnees(&x.donnees()),
            Some(x.clone())
        );
        let relu = BulletinComplet::donnees_du_contenu(&x.contenu());
        assert_eq!(BulletinComplet::depuis_donnees(&relu), Some(x.clone()));
        assert!(x.rendre().starts_with(b"%PDF-"));
        assert_eq!(x.rendre(), x.rendre());
    }
}
