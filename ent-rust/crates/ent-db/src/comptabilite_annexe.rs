//! Socle 48 (comptabilité), lot **CG13b** : **affectation du résultat** votée par l'assemblée générale, **annexe** (ANC 2018-06)
//! calculée des écritures validées, contributions volontaires en nature et **paquet de publication** (migration 8141).
//!
//! L'annexe ne stocke que ses textes libres : les tableaux se recalculent des écritures, immuables après la clôture. Les textes
//! d'un exercice reprennent ceux du précédent tant qu'ils ne sont pas enregistrés.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::introuvable;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Seuil annuel de subventions publiques au-delà duquel une association nomme un commissaire aux comptes et publie ses comptes
/// (C. com. L612-4 et D612-5).
const SEUIL_PUBLICATION_CENTIMES: i64 = 15_300_000;
const RUBRIQUES: [&str; 5] = [
    "regles_methodes",
    "faits_marquants",
    "engagements_hors_bilan",
    "effectif",
    "remunerations",
];

async fn exercice(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<(NaiveDate, NaiveDate, String), EntDbError> {
    sqlx::query_as("SELECT du, au, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3")
        .bind(etab)
        .bind(entite)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Résultat des écritures validées : produits moins charges.
async fn resultat_de(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(l.credit_centimes - l.debit_centimes), 0)::BIGINT FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND c.classe IN (6, 7)",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Soldes d'un compte : à l'ouverture (journal des à-nouveaux) et mouvements de l'exercice.
struct Mouvement {
    numero: String,
    libelle: String,
    ouverture_debit: i64,
    debit: i64,
    credit: i64,
}

impl Mouvement {
    /// Ligne d'annexe dans le sens naturel du compte (`au_debit` : immobilisations, contributions).
    fn variation(&self, au_debit: bool) -> VariationCompteDto {
        let (ouverture, augmentations, diminutions) = if au_debit {
            (self.ouverture_debit, self.debit, self.credit)
        } else {
            (-self.ouverture_debit, self.credit, self.debit)
        };
        VariationCompteDto {
            compte_numero: self.numero.clone(),
            compte_libelle: self.libelle.clone(),
            ouverture_centimes: ouverture,
            augmentations_centimes: augmentations,
            diminutions_centimes: diminutions,
            cloture_centimes: ouverture + augmentations - diminutions,
        }
    }
}

async fn mouvements(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
) -> Result<Vec<Mouvement>, EntDbError> {
    let r: Vec<(String, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT c.numero, c.libelle, \
                COALESCE(sum(l.debit_centimes - l.credit_centimes) FILTER (WHERE j.type = 'a_nouveaux'), 0)::BIGINT, \
                COALESCE(sum(l.debit_centimes) FILTER (WHERE j.type <> 'a_nouveaux'), 0)::BIGINT, \
                COALESCE(sum(l.credit_centimes) FILTER (WHERE j.type <> 'a_nouveaux'), 0)::BIGINT \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND c.classe IN (1, 2, 7, 8) \
          GROUP BY c.numero, c.libelle ORDER BY c.numero",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(r.into_iter()
        .map(
            |(numero, libelle, ouverture_debit, debit, credit)| Mouvement {
                numero,
                libelle,
                ouverture_debit,
                debit,
                credit,
            },
        )
        .collect())
}

/// Créances et dettes de bilan (classes 4 et emprunts 16), par compte, à un an au plus ou au-delà de la clôture.
async fn echeances(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
    au: NaiveDate,
) -> Result<Vec<EcheanceTiersDto>, EntDbError> {
    let limite = au.checked_add_months(chrono::Months::new(12)).unwrap_or(au);
    let r: Vec<(String, String, Option<Uuid>, bool, i64)> = sqlx::query_as(
        "SELECT c.numero, c.libelle, l.tiers_id, COALESCE(l.echeance > $3, FALSE), sum(l.debit_centimes - l.credit_centimes)::BIGINT \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND (c.classe = 4 OR c.numero LIKE '16%') \
          GROUP BY c.numero, c.libelle, l.tiers_id, 4 ORDER BY c.numero",
    )
    .bind(etab)
    .bind(exercice)
    .bind(limite)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    // Le sens se juge tiers par tiers : un tiers créditeur ne réduit pas les créances des autres.
    let mut t: BTreeMap<(String, String, &'static str), (i64, i64)> = BTreeMap::new();
    for (numero, libelle, _, au_dela, solde) in r {
        if solde == 0 {
            continue;
        }
        let sens = if solde > 0 { "creance" } else { "dette" };
        let m = t.entry((numero, libelle, sens)).or_default();
        if au_dela {
            m.1 += solde.abs();
        } else {
            m.0 += solde.abs();
        }
    }
    Ok(t.into_iter()
        .map(
            |((compte_numero, compte_libelle, sens), (a, b))| EcheanceTiersDto {
                compte_numero,
                compte_libelle,
                sens: sens.into(),
                a_un_an_centimes: a,
                au_dela_centimes: b,
            },
        )
        .collect())
}

async fn affectation_de(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
) -> Result<Option<AffectationDto>, EntDbError> {
    // Une affectation dont l'écriture a été contrepassée ne compte plus : on peut la refaire.
    let r: Option<(String, NaiveDate, String, Uuid, String)> = sqlx::query_as(
        "SELECT a.organe, a.date_deliberation, a.reference, a.ecriture_id, e.etat FROM ent_cg_affectation a \
           JOIN ent_cg_ecriture e ON e.etablissement_id = a.etablissement_id AND e.id = a.ecriture_id \
          WHERE a.etablissement_id = $1 AND a.exercice_id = $2 \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = $1 AND x.contrepasse_ecriture_id = a.ecriture_id) \
          ORDER BY a.saisi_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.map(
        |(organe, date_deliberation, reference, ecriture_id, etat)| AffectationDto {
            organe,
            date_deliberation,
            reference,
            ecriture_id,
            etat,
        },
    ))
}

async fn textes(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
    du: NaiveDate,
) -> Result<Vec<TexteAnnexeDto>, EntDbError> {
    let r: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT DISTINCT ON (t.rubrique) t.rubrique, t.texte, t.exercice_id <> $2 FROM ent_cg_annexe_texte t \
           JOIN ent_cg_exercice x ON x.etablissement_id = t.etablissement_id AND x.id = t.exercice_id \
          WHERE t.etablissement_id = $1 AND (t.exercice_id = $2 OR x.au < $3) \
          ORDER BY t.rubrique, x.au DESC",
    )
    .bind(etab)
    .bind(exercice)
    .bind(du)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(RUBRIQUES
        .iter()
        .map(|rubrique| {
            let t = r.iter().find(|x| x.0 == *rubrique);
            TexteAnnexeDto {
                rubrique: (*rubrique).into(),
                texte: t.map(|x| x.1.clone()).unwrap_or_default(),
                repris: t.is_some_and(|x| x.2),
            }
        })
        .collect())
}

async fn annexe(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<AnnexeDto, EntDbError> {
    let entite = entite_id(conn, etab).await?;
    let (du, au, _) = exercice(conn, etab, entite, id).await?;
    let m = mouvements(conn, etab, id).await?;
    let tableau = |prefixes: &[&str], au_debit: bool| -> Vec<VariationCompteDto> {
        m.iter()
            .filter(|c| prefixes.iter().any(|p| c.numero.starts_with(p)))
            .map(|c| c.variation(au_debit))
            .collect()
    };
    let subventions_centimes: i64 = m
        .iter()
        .filter(|c| c.numero.starts_with("74"))
        .map(|c| c.credit - c.debit)
        .sum();
    Ok(AnnexeDto {
        exercice_id: id,
        resultat_centimes: resultat_de(conn, etab, id).await?,
        immobilisations: tableau(&["20", "21", "23", "26", "27"], true),
        amortissements: tableau(&["28", "29"], false),
        fonds_propres: tableau(&["10", "11", "12", "13", "14"], false),
        provisions: tableau(&["15"], false),
        fonds_dedies: tableau(&["19"], false),
        echeances: echeances(conn, etab, id, au).await?,
        // Emplois (86) au débit, ressources (87) au crédit.
        contributions_volontaires: [tableau(&["86"], true), tableau(&["87"], false)].concat(),
        textes: textes(conn, etab, id, du).await?,
        affectation: affectation_de(conn, etab, id).await?,
        subventions_centimes,
        publication_obligatoire: subventions_centimes >= SEUIL_PUBLICATION_CENTIMES,
    })
}

/// (compte au débit, compte au crédit, libellés) d'une contribution volontaire (ANC 2018-06, comptes 86 et 87).
fn comptes_cvn(
    nature: &str,
) -> Result<((&'static str, &'static str), (&'static str, &'static str)), EntDbError> {
    Ok(match nature {
        "don_en_nature" => (
            ("860000", "Secours en nature"),
            ("870000", "Dons en nature"),
        ),
        "mise_a_disposition" => (
            ("861000", "Mises à disposition gratuite de biens"),
            ("871000", "Prestations en nature"),
        ),
        "prestation" => (
            ("862000", "Prestations en nature reçues"),
            ("871000", "Prestations en nature"),
        ),
        "benevolat" => (("864000", "Personnel bénévole"), ("875000", "Bénévolat")),
        _ => return Err(refus("nature de contribution inconnue")),
    })
}

fn euros(c: i64) -> String {
    format!(
        "{}{},{:02}",
        if c < 0 { "-" } else { "" },
        c.unsigned_abs() / 100,
        c.unsigned_abs() % 100
    )
}

/// Texte des comptes annuels à déposer : bilan et compte de résultat figés, annexe.
fn rediger(
    raison: &str,
    du: NaiveDate,
    au: NaiveDate,
    etats: &[(String, String, i64, Option<i64>)],
    a: &AnnexeDto,
) -> String {
    let jour = |d: NaiveDate| d.format("%d/%m/%Y").to_string();
    let mut s = format!(
        "{raison}\nComptes annuels de l'exercice du {} au {}\n",
        jour(du),
        jour(au)
    );
    for (type_, titre) in [
        ("bilan_actif", "Bilan, actif"),
        ("bilan_passif", "Bilan, passif"),
        ("resultat", "Compte de résultat"),
    ] {
        s.push_str(&format!("\n{titre}\nPoste;Exercice;Exercice précédent\n"));
        for (_, libelle, montant, n1) in etats.iter().filter(|e| e.0 == type_) {
            s.push_str(&format!(
                "{libelle};{};{}\n",
                euros(*montant),
                n1.map(euros).unwrap_or_default()
            ));
        }
    }
    s.push_str("\nAnnexe\n");
    let titres = [
        "Règles et méthodes comptables",
        "Faits marquants",
        "Engagements hors bilan",
        "Effectif",
        "Rémunération des dirigeants",
    ];
    for (t, titre) in a.textes.iter().zip(titres) {
        if !t.texte.is_empty() {
            s.push_str(&format!("\n{titre}\n{}\n", t.texte));
        }
    }
    for (titre, lignes) in [
        ("Immobilisations", &a.immobilisations),
        ("Amortissements et dépréciations", &a.amortissements),
        ("Variation des fonds propres", &a.fonds_propres),
        ("Provisions", &a.provisions),
        ("Fonds dédiés", &a.fonds_dedies),
        (
            "Contributions volontaires en nature",
            &a.contributions_volontaires,
        ),
    ] {
        if lignes.is_empty() {
            continue;
        }
        s.push_str(&format!(
            "\n{titre}\nCompte;Ouverture;Augmentations;Diminutions;Clôture\n"
        ));
        for l in lignes {
            s.push_str(&format!(
                "{} {};{};{};{};{}\n",
                l.compte_numero,
                l.compte_libelle,
                euros(l.ouverture_centimes),
                euros(l.augmentations_centimes),
                euros(l.diminutions_centimes),
                euros(l.cloture_centimes)
            ));
        }
    }
    s.push_str("\nCréances et dettes par échéance\nCompte;Sens;À un an au plus;À plus d'un an\n");
    for e in &a.echeances {
        let sens = if e.sens == "creance" {
            "créance"
        } else {
            "dette"
        };
        s.push_str(&format!(
            "{} {};{sens};{};{}\n",
            e.compte_numero,
            e.compte_libelle,
            euros(e.a_un_an_centimes),
            euros(e.au_dela_centimes)
        ));
    }
    if let Some(f) = &a.affectation {
        s.push_str(&format!(
            "\nRésultat affecté par {} le {} ({}).\n",
            f.organe,
            jour(f.date_deliberation),
            f.reference
        ));
    }
    s
}

impl PgEnt {
    pub async fn cg_annexe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<AnnexeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = annexe(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Enregistre un texte de l'annexe (`comptabilite.saisir`), tant que les comptes annuels ne sont pas figés.
    pub async fn cg_ecrire_annexe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &TexteAnnexeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AnnexeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let texte = b.texte.trim();
        if !RUBRIQUES.contains(&b.rubrique.as_str())
            || texte.is_empty()
            || texte.chars().count() > 8000
        {
            return Err(refus(
                "rubrique inconnue ou texte hors limites (1 à 8000 caractères)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        exercice(&mut tx, etab, entite, id).await?;
        let fige: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_etat_annuel WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'fige')")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if fige {
            return Err(conflit("comptes annuels figés : l'annexe ne change plus"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_annexe_texte (etablissement_id, exercice_id, rubrique, texte, modifie_par_user_id, modifie_le) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, exercice_id, rubrique) DO UPDATE SET texte = EXCLUDED.texte, modifie_par_user_id = EXCLUDED.modifie_par_user_id, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(etab)
        .bind(id)
        .bind(&b.rubrique)
        .bind(texte)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "annexe_texte",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let a = annexe(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Affecte le résultat d'un exercice **clos** selon la délibération (`comptabilite.parametrer`, CGA-347) : écriture en brouillard
    /// sur l'exercice de la date de délibération, à valider par la voie normale.
    pub async fn cg_affecter_resultat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AffecterResultatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AnnexeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let (organe, reference) = (b.organe.trim(), b.reference.trim());
        if organe.is_empty()
            || organe.chars().count() > 120
            || reference.is_empty()
            || reference.chars().count() > 160
        {
            return Err(refus("organe et référence du procès-verbal obligatoires"));
        }
        if b.lignes.is_empty()
            || b.lignes.len() > 20
            || b.lignes
                .iter()
                .any(|l| l.montant_centimes <= 0 || l.montant_centimes > 100_000_000_000)
        {
            return Err(refus("de 1 à 20 lignes d'affectation, montants positifs"));
        }
        if b.lignes
            .iter()
            .any(|l| !(l.compte_numero.starts_with("10") || l.compte_numero.starts_with("11")))
        {
            return Err(refus(
                "le résultat s'affecte en fonds propres (10) ou en report à nouveau (11)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('cg_affectation:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (_, au, etat) = exercice(&mut tx, etab, entite, id).await?;
        if etat != "clos" {
            return Err(conflit(
                "le résultat s'affecte après la clôture de l'exercice",
            ));
        }
        if b.date_deliberation <= au {
            return Err(refus(
                "la délibération est postérieure à la clôture de l'exercice",
            ));
        }
        if affectation_de(&mut tx, etab, id).await?.is_some() {
            return Err(conflit(
                "résultat déjà affecté : contrepasser l'écriture pour refaire l'affectation",
            ));
        }
        let resultat = resultat_de(&mut tx, etab, id).await?;
        let total: i64 = b.lignes.iter().map(|l| l.montant_centimes).sum();
        if resultat == 0 || total != resultat.abs() {
            return Err(refus(
                "le total affecté doit être égal au résultat de l'exercice",
            ));
        }
        // Excédent : on solde le 120 au débit ; déficit : le 129 au crédit.
        let (compte_resultat, excedent) = if resultat > 0 {
            ("120000", true)
        } else {
            ("129000", false)
        };
        let ligne = |compte: &str, montant: i64, au_debit: bool| LigneOdBody {
            compte_numero: compte.to_string(),
            section_activite_id: None,
            tiers_id: None,
            libelle: None,
            debit_centimes: if au_debit { montant } else { 0 },
            credit_centimes: if au_debit { 0 } else { montant },
            echeance: None,
        };
        let mut lignes = vec![ligne(compte_resultat, total, excedent)];
        lignes.extend(
            b.lignes
                .iter()
                .map(|l| ligne(l.compte_numero.trim(), l.montant_centimes, !excedent)),
        );
        let ecriture = self
            .cg_saisir_od_tx(
                &mut tx,
                etab,
                actor,
                &SaisirOdBody {
                    journal_code: Some("OD".into()),
                    date_ecriture: b.date_deliberation,
                    date_piece: Some(b.date_deliberation),
                    piece_ref: Some(reference.to_string()),
                    libelle: format!("Affectation du résultat ({organe})"),
                    lignes,
                },
                maintenant,
            )
            .await?;
        sqlx::query(
            "INSERT INTO ent_cg_affectation (id, etablissement_id, exercice_id, organe, date_deliberation, reference, resultat_centimes, ecriture_id, saisi_par_user_id, saisi_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(organe)
        .bind(b.date_deliberation)
        .bind(reference)
        .bind(resultat)
        .bind(ecriture.id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "resultat_affecte",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let a = annexe(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Recense une contribution volontaire en nature (`comptabilite.saisir`, CGA-346) : comptes de classe 8 créés au besoin,
    /// écriture en brouillard sans effet sur le résultat.
    pub async fn cg_recenser_contribution_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ContributionVolontaireBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EcritureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let (debit, credit) = comptes_cvn(&b.nature)?;
        if b.montant_centimes <= 0 || b.montant_centimes > 100_000_000_000 {
            return Err(refus("montant positif à indiquer"));
        }
        if b.libelle.trim().is_empty() || b.piece_ref.trim().is_empty() {
            return Err(refus("libellé et pièce justificative obligatoires"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        for (numero, libelle) in [debit, credit] {
            sqlx::query(
                "INSERT INTO ent_cg_compte (id, etablissement_id, entite_id, numero, libelle, classe, cree_le) VALUES ($1,$2,$3,$4,$5,8,$6) \
                 ON CONFLICT (etablissement_id, entite_id, numero) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(entite)
            .bind(numero)
            .bind(libelle)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let ligne = |compte: &str, au_debit: bool| LigneOdBody {
            compte_numero: compte.to_string(),
            section_activite_id: None,
            tiers_id: None,
            libelle: None,
            debit_centimes: if au_debit { b.montant_centimes } else { 0 },
            credit_centimes: if au_debit { 0 } else { b.montant_centimes },
            echeance: None,
        };
        let e = self
            .cg_saisir_od_tx(
                &mut tx,
                etab,
                actor,
                &SaisirOdBody {
                    journal_code: Some("OD".into()),
                    date_ecriture: b.date,
                    date_piece: None,
                    piece_ref: Some(b.piece_ref.trim().to_string()),
                    libelle: b.libelle.trim().chars().take(160).collect(),
                    lignes: vec![ligne(debit.0, true), ligne(credit.0, false)],
                },
                maintenant,
            )
            .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "cvn_recensee",
            Some(e.id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Paquet de publication (`comptabilite.exporter`, CGA-349) : les comptes annuels **figés** et l'annexe, à joindre au rapport
    /// du commissaire aux comptes. ScolIA ne dépose rien.
    pub async fn cg_paquet_publication_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PaquetPublicationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (du, au, _) = exercice(&mut tx, etab, entite, id).await?;
        let etats: Vec<(String, String, i64, Option<i64>)> = sqlx::query_as(
            "SELECT l.etat_type, l.libelle, l.montant_centimes, l.montant_n1_centimes FROM ent_cg_etat_annuel_ligne l \
               JOIN ent_cg_etat_annuel a ON a.etablissement_id = l.etablissement_id AND a.id = l.etat_id AND a.etat = 'fige' \
              WHERE l.etablissement_id = $1 AND a.exercice_id = $2 ORDER BY l.ordre",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if etats.is_empty() {
            return Err(conflit(
                "figer les comptes annuels avant de préparer leur publication",
            ));
        }
        let raison: String = sqlx::query_scalar(
            "SELECT raison_sociale FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(entite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let a = annexe(&mut tx, etab, id).await?;
        let contenu = rediger(&raison, du, au, &etats, &a);
        tx.commit().await.map_err(db)?;
        Ok(PaquetPublicationDto {
            nom: format!("comptes-annuels-{}.csv", au.format("%Y-%m-%d")),
            contenu,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variation_dans_le_sens_du_compte() {
        let m = Mouvement {
            numero: "101000".into(),
            libelle: "Fonds".into(),
            ouverture_debit: -500,
            debit: 100,
            credit: 300,
        };
        let v = m.variation(false);
        assert_eq!(
            (
                v.ouverture_centimes,
                v.augmentations_centimes,
                v.diminutions_centimes,
                v.cloture_centimes
            ),
            (500, 300, 100, 700)
        );
        assert_eq!(euros(-105), "-1,05");
    }
}
