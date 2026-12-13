//! Lot RH16b du socle 49 (paie) : le **bulletin de paie en PDF**, à la demande, pour le salarié.
//!
//! Rendu sur le moteur maison `ent-pdf` (D-062), déterministe, sans réseau. Le PDF est produit à chaque demande à partir du
//! bulletin enregistré par RH12b (jamais stocké) ; la lecture est journalisée comme celle du détail.
//!
//! **Limites assumées** : le PDF n'est pas scellé (aucun cachet d'établissement en production à ce jour) et n'est pas
//! déposé au coffre de documents : l'émission du socle 7 exige un cachet et un moteur composés par l'API, qui n'existent pas
//! encore. Le jour où ils existent, la nature `paie.bulletin` pourra reprendre ce même rendu. Le bulletin simplifié rendu ici
//! reprend les rubriques et les totaux du calcul ; il ne remplace pas le bulletin légal tant que les mentions
//! obligatoires de l'employeur (SIRET, convention, congés, cumuls) ne sont pas portées par le calcul (suite de RH12).

use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, Utc};
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Police, Tableau};
use ent_types::paie_rh16::MonBulletinDto;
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

/// `123456` → `1 234,56 €` (espace insécable fine non utilisée : l'encodage WinAnsi n'en a pas).
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    let entier = (a / 100).to_string();
    let mut groupes = String::new();
    for (i, c) in entier.chars().enumerate() {
        if i > 0 && (entier.len() - i).is_multiple_of(3) {
            groupes.push(' ');
        }
        groupes.push(c);
    }
    format!("{signe}{groupes},{:02} EUR", a % 100)
}

/// Taux en millionièmes → `7,30 %` (deux décimales, arrondi au centième).
fn taux(pm: i64) -> String {
    let c = (pm + 50) / 100; // centièmes de pour cent
    format!("{},{:02} %", c / 100, c % 100)
}

fn libelle_nature(n: &str) -> &'static str {
    match n {
        "gain" => "Gain",
        "cotisation" => "Cotisation",
        "reduction" => "Réduction",
        "non_soumis" => "Non soumis",
        "retenue" => "Retenue",
        _ => "Autre",
    }
}

/// Le PDF d'un bulletin. Pur : mêmes données, même fichier.
pub fn rendre_bulletin_pdf(b: &MonBulletinDto, employeur: &str) -> Vec<u8> {
    let r = &b.resume;
    let periode = MOIS
        .get((r.mois as usize).wrapping_sub(1))
        .map(|m| format!("{m} {}", r.annee))
        .unwrap_or_else(|| format!("{:02}/{}", r.mois, r.annee));
    let meta = Meta {
        titre: format!("Bulletin de paie {periode}"),
        auteur: employeur.to_string(),
        creation: None,
    };
    let mut d = Document::new(meta)
        .avec_en_tete(employeur)
        .avec_pied(&format!(
            "Bulletin N° {} - à conserver sans limitation de durée",
            r.numero
        ));
    d.titre(&format!("Bulletin de paie - {periode}"));
    d.texte(
        &format!("N° {}", r.numero),
        Police::Helvetica,
        9.5,
        Align::Gauche,
    );
    d.espace(10.0);

    let mut t = Tableau::new(vec![
        Colonne::new("Rubrique", 3.0, Align::Gauche),
        Colonne::new("Nature", 1.5, Align::Gauche),
        Colonne::new("Base", 1.5, Align::Droite),
        Colonne::new("Taux salarial", 1.2, Align::Droite),
        Colonne::new("Montant salarié", 1.6, Align::Droite),
    ]);
    for l in &b.lignes {
        t.lignes.push(Ligne::new(vec![
            l.rubrique.clone(),
            libelle_nature(&l.nature).to_string(),
            euros(l.base_centimes),
            l.taux_sal_pm.map(taux).unwrap_or_default(),
            euros(l.montant_sal_centimes),
        ]));
    }
    d.tableau(&t);
    d.espace(12.0);

    let mut s = Tableau::new(vec![
        Colonne::new("Totaux", 3.0, Align::Gauche),
        Colonne::new("Montant", 1.6, Align::Droite),
    ]);
    for (lib, v) in [
        ("Salaire brut", r.brut_centimes),
        (
            "Total des cotisations salariales",
            b.total_cotisations_sal_centimes,
        ),
        ("Net social", b.net_social_centimes),
        ("Net imposable", b.net_imposable_centimes),
        ("Net avant impôt sur le revenu", b.net_avant_pas_centimes),
    ] {
        s.lignes.push(Ligne::new(vec![lib.to_string(), euros(v)]));
    }
    s.lignes.push(Ligne::new(vec![
        format!("Prélèvement à la source ({})", taux(b.pas_taux_pm)),
        euros(-b.pas_centimes.abs()),
    ]));
    s.lignes.push(Ligne::new(vec![
        "NET À PAYER".to_string(),
        euros(r.net_a_payer_centimes),
    ]));
    d.tableau(&s);
    d.espace(12.0);
    d.paragraphe(
        "Document généré à la demande à partir du bulletin enregistré. Il ne porte pas de cachet de l'établissement.",
    );
    d.octets()
}

impl PgEnt {
    /// « Mon bulletin » en PDF : même droit et même journal de lecture que le détail (une ligne par ouverture).
    pub async fn rh_mon_bulletin_pdf_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let b = self.rh_mon_bulletin_a(etab, actor, id, maintenant).await?;
        let mut tx = crate::tenant_tx::TenantTx::begin(self.pool(), etab)
            .await
            .map_err(crate::internat_nuit::db)?;
        let nom: Option<String> =
            sqlx::query_scalar("SELECT nom FROM ent_etablissement WHERE id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(crate::internat_nuit::db)?;
        tx.commit().await.map_err(crate::internat_nuit::db)?;
        let nom = nom.unwrap_or_else(|| "Établissement".to_string());
        let fichier = format!("bulletin-{}.pdf", b.resume.numero);
        Ok((fichier, rendre_bulletin_pdf(&b, &nom)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::paie_rh16::{MaLigneBulletinDto, MonBulletinResumeDto};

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
            lignes: vec![MaLigneBulletinDto {
                rubrique: "Salaire de base".into(),
                nature: "gain".into(),
                base_centimes: 200_000,
                taux_sal_pm: None,
                montant_sal_centimes: 200_000,
            }],
        }
    }

    #[test]
    fn montants_et_taux_formates() {
        assert_eq!(euros(123_456), "1 234,56 EUR");
        assert_eq!(euros(5), "0,05 EUR");
        assert_eq!(euros(-100_000), "-1 000,00 EUR");
        assert_eq!(taux(73_000), "7,30 %");
        assert_eq!(taux(50_000), "5,00 %");
    }

    #[test]
    fn le_pdf_est_valide_et_deterministe() {
        let a = rendre_bulletin_pdf(&bulletin(), "École Test");
        assert!(a.starts_with(b"%PDF-"));
        assert!(a.len() > 500);
        assert_eq!(a, rendre_bulletin_pdf(&bulletin(), "École Test"));
        // Un autre bulletin donne un autre fichier.
        let mut autre = bulletin();
        autre.resume.net_a_payer_centimes = 1;
        assert_ne!(a, rendre_bulletin_pdf(&autre, "École Test"));
    }
}
