//! Socle 24, lot F14 : l'année de cohabitation avec la comptabilité externe (Charlemagne). ScolIA est le référentiel des
//! payeurs ; l'autre logiciel calcule et numérote. Trois échanges, **sans aucune écriture comptable** : les faits
//! facturables et les payeurs sortent en CSV neutre, les factures PDF reviennent au coffre du **seul** payeur concerné
//! (FAC-222, CF-77), les soldes sont lus à une date (FAC-223).
//!
//! Règle de sûreté : un PDF n'est remis que si le payeur nommé par la comptabilité est un payeur **actuel** de l'élève
//! dans ScolIA. Sinon rien n'est remis et l'écart entre en file.

use std::collections::{BTreeSet, HashMap};

use chrono::{Datelike, Months, NaiveDate};
use ent_auth::Action;
use ent_events::types;
use ent_types::finances::{
    DepotFactureExterneBody, DepotFactureExterneDto, EcartPayeurDto, ExportCohabitationBody,
    ExportCohabitationDto, ImportSoldesBody, ImportSoldesDto, SoldeComptabiliteDto,
};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::comptabilite_fournisseurs::normaliser_nom;
use crate::documents_coffre::cellule_csv;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{db, introuvable, invalide, publier_finance};
use crate::internat_nuit::conflit;
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

/// Montant écrit à la française (`1 234,50`, `-12.5`) en centimes.
pub(crate) fn lire_centimes(saisie: &str) -> Option<i64> {
    let s: String = saisie
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '€' && *c != '\u{a0}' && *c != '\u{202f}')
        .collect();
    let (signe, s) = match s.strip_prefix('-') {
        Some(r) => (-1, r.to_string()),
        None => (1, s),
    };
    let (entier, decimales) = s.split_once([',', '.']).unwrap_or((s.as_str(), ""));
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
    Some(signe * (entier.parse::<i64>().ok()? * 100 + cents))
}

fn lire_date_csv(s: &str) -> Option<NaiveDate> {
    let s = s.trim();
    NaiveDate::parse_from_str(s, "%d/%m/%Y")
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d"))
        .ok()
}

fn cellules(ligne: &str) -> Vec<String> {
    ligne
        .split(';')
        .map(|c| c.trim().trim_matches('"').trim().to_string())
        .collect()
}

struct EleveDesigne {
    numero: String,
    nom: String,
    prenom: String,
    naissance: Option<NaiveDate>,
}

impl EleveDesigne {
    fn libelle(&self) -> String {
        format!("{} {} {}", self.numero, self.nom, self.prenom)
            .trim()
            .to_string()
    }
}

/// Numéro d'élève d'abord (si le nom donné ne le contredit pas), sinon nom, prénom et date de naissance. Jamais un
/// élève « au plus proche ».
async fn trouver_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    d: &EleveDesigne,
) -> Result<Option<Uuid>, EntDbError> {
    let cle = normaliser_nom(&format!("{}{}", d.nom, d.prenom));
    let meme_nom = |nom: &str, prenom: &str| {
        cle.is_empty() || normaliser_nom(&format!("{nom}{prenom}")) == cle
    };
    if !d.numero.trim().is_empty() {
        let lus: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_eleve
              WHERE etablissement_id = $1 AND lower(numero) = lower($2) AND fusionne_dans IS NULL",
        )
        .bind(etab)
        .bind(d.numero.trim())
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        if let [(id, nom, prenom)] = lus.as_slice() {
            if meme_nom(nom, prenom) {
                return Ok(Some(*id));
            }
        }
    }
    let (Some(naissance), false) = (d.naissance, cle.is_empty()) else {
        return Ok(None);
    };
    let lus: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, nom, prenom FROM ent_eleve
          WHERE etablissement_id = $1 AND date_naissance = $2 AND fusionne_dans IS NULL",
    )
    .bind(etab)
    .bind(naissance)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let trouves: Vec<Uuid> = lus
        .into_iter()
        .filter(|(_, n, p)| meme_nom(n, p))
        .map(|l| l.0)
        .collect();
    Ok(match trouves.as_slice() {
        [un] => Some(*un),
        _ => None,
    })
}

#[derive(sqlx::FromRow, Clone)]
struct Personne {
    id: Uuid,
    nom: String,
    prenom: String,
    adresse: Option<String>,
    a_un_compte: bool,
}

/// Les personnes qui paient pour l'élève au jour, toutes catégories : par les désignations s'il en a, sinon par ses liens.
async fn personnes_payeuses(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Personne>, EntDbError> {
    sqlx::query_as(
        "WITH designe AS (
             SELECT c.type_debiteur, c.personne_id, c.foyer_id
               FROM ent_fin_designation d
               JOIN ent_fin_compte c ON c.etablissement_id = d.etablissement_id AND c.id = d.compte_id
              WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.statut = 'effective'
                AND d.du <= $3 AND (d.au IS NULL OR d.au >= $3)),
         deja AS (
             SELECT 1 FROM ent_fin_designation
              WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'effective' AND du <= $3),
         ids AS (
             SELECT personne_id AS id FROM designe WHERE type_debiteur = 'personne'
             UNION
             SELECT pc.personne_id FROM ent_fin_payeur_compte pc JOIN designe g
                 ON g.type_debiteur = 'foyer' AND g.foyer_id = pc.foyer_id
              WHERE pc.etablissement_id = $1 AND pc.eleve_id = $2 AND NOT pc.ancien
             UNION
             SELECT personne_id FROM ent_fin_payeur_compte
              WHERE etablissement_id = $1 AND eleve_id = $2 AND NOT ancien AND NOT EXISTS (SELECT 1 FROM deja))
         SELECT p.id, p.nom, coalesce(p.prenom, '') AS prenom, p.adresse, (p.user_id IS NOT NULL) AS a_un_compte
           FROM ent_personne p JOIN ids ON ids.id = p.id
          WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Le payeur nommé parmi les payeurs de l'élève : un seul, sinon le motif du refus.
fn choisir_payeur<'a>(
    payeurs: &'a [Personne],
    nom: &str,
    prenom: &str,
) -> Result<&'a Personne, &'static str> {
    let cle = normaliser_nom(&format!("{nom}{prenom}"));
    let inverse = normaliser_nom(&format!("{prenom}{nom}"));
    let trouves: Vec<&Personne> = payeurs
        .iter()
        .filter(|p| {
            let k = normaliser_nom(&format!("{}{}", p.nom, p.prenom));
            !k.is_empty() && (k == cle || k == inverse)
        })
        .collect();
    match trouves.as_slice() {
        [un] => Ok(un),
        [] => Err("ce n'est pas un payeur actuel de cet élève dans ScolIA"),
        _ => Err("plusieurs payeurs de l'élève portent ce nom : à remettre à la main"),
    }
}

/// Soldes les plus récents des payeurs d'un foyer. `seulement` : un payeur ne voit que le sien.
pub(crate) async fn soldes_externes(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    seulement: Option<Uuid>,
) -> Result<Vec<SoldeComptabiliteDto>, EntDbError> {
    let lus: Vec<(String, NaiveDate, i64)> = sqlx::query_as(
        "SELECT DISTINCT ON (p.id) btrim(coalesce(p.prenom || ' ', '') || p.nom), s.au, s.montant_centimes
           FROM ent_fin_solde_externe s
           JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.personne_id
          WHERE s.etablissement_id = $1
            AND ($3::uuid IS NULL OR p.user_id = $3)
            AND (s.personne_id IN (SELECT personne_id FROM ent_fin_payeur_compte
                                    WHERE etablissement_id = $1 AND foyer_id = $2 AND NOT ancien)
                 OR s.personne_id IN (SELECT personne_id FROM ent_fin_compte
                                       WHERE etablissement_id = $1 AND foyer_id = $2 AND type_debiteur = 'personne'))
          ORDER BY p.id, s.au DESC",
    )
    .bind(etab)
    .bind(foyer)
    .bind(seulement)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lus
        .into_iter()
        .map(|(payeur, au, montant_centimes)| SoldeComptabiliteDto {
            payeur,
            au,
            montant_centimes,
        })
        .collect())
}

fn mois_demande(mois: Option<&str>) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let debut = mois
        .and_then(|m| NaiveDate::parse_from_str(&format!("{}-01", m.trim()), "%Y-%m-%d").ok())
        .ok_or_else(|| invalide("choisissez le mois (AAAA-MM)"))?;
    let fin = debut
        .checked_add_months(Months::new(1))
        .and_then(|d| d.pred_opt())
        .ok_or_else(|| invalide("mois hors limites"))?;
    Ok((debut, fin))
}

fn ligne_csv(cellules: &[&str]) -> String {
    cellules
        .iter()
        .map(|c| cellule_csv(c))
        .collect::<Vec<_>>()
        .join(";")
}

type EleveExporte = (Uuid, Option<String>, String, String, Option<String>);

impl PgEnt {
    /// Exporte les faits facturables d'un mois (FAC-220) ou les payeurs (FAC-221), et dit ce qui a changé depuis le
    /// dernier export du même genre.
    pub async fn exporter_cohabitation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ExportCohabitationBody,
    ) -> Result<ExportCohabitationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReprise)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let jour = crate::finances_periodes::jour_etab_tx(&mut tx, etab).await?;
        let (entete, mut lignes, periode, nom_fichier) = match b.type_export.as_str() {
            "faits" => {
                let (debut, fin) = mois_demande(b.mois.as_deref())?;
                (
                    "type;numero;nom;prenom;classe;du;au;detail",
                    self.faits_du_mois(&mut tx, etab, debut, fin).await?,
                    Some(debut),
                    format!(
                        "faits_facturables_{}-{:02}.csv",
                        debut.year(),
                        debut.month()
                    ),
                )
            }
            "payeurs" => (
                "numero;nom;prenom;classe;categorie;payeur;part_pourcent;adresse",
                self.lignes_payeurs(&mut tx, etab, jour).await?,
                None,
                format!("payeurs_{jour}.csv"),
            ),
            _ => return Err(invalide("type d'export inconnu (faits ou payeurs)")),
        };
        lignes.sort();
        lignes.dedup();
        let precedent: Option<(String,)> = sqlx::query_as(
            "SELECT contenu FROM ent_fin_export_cohabitation
              WHERE etablissement_id = $1 AND type = $2 AND periode IS NOT DISTINCT FROM $3
              ORDER BY genere_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(&b.type_export)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (ajouts, retraits) = match &precedent {
            None => (Vec::new(), Vec::new()),
            Some((avant,)) => {
                let avant: BTreeSet<&str> = avant.lines().skip(1).collect();
                let apres: BTreeSet<&str> = lignes.iter().map(String::as_str).collect();
                (
                    apres.difference(&avant).map(|s| s.to_string()).collect(),
                    avant.difference(&apres).map(|s| s.to_string()).collect(),
                )
            }
        };
        let contenu = std::iter::once(entete)
            .chain(lignes.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        sqlx::query(
            "INSERT INTO ent_fin_export_cohabitation (id, etablissement_id, type, periode, contenu, lignes, genere_le, genere_par)
             VALUES ($1, $2, $3, $4, $5, $6, clock_timestamp(), $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&b.type_export)
        .bind(periode)
        .bind(&contenu)
        .bind(lignes.len() as i32)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "cohabitation.exporter",
                "export",
            )
            .detail(&format!("{} : {} lignes", b.type_export, lignes.len())),
        )
        .await?;
        publier_finance(
            &mut tx,
            etab,
            types::FACTURATION_EXPORT_COHABITATION,
            ent_events::AggregateKind::Facture,
            etab,
            None,
            serde_json::json!({ "type": b.type_export, "lignes": lignes.len() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportCohabitationDto {
            nom_fichier,
            contenu_csv: format!("\u{feff}{contenu}\n"),
            lignes: lignes.len() as i64,
            ajouts,
            retraits,
            premier_export: precedent.is_none(),
        })
    }

    /// Arrivées, départs, changements de régime, internes et absences justifiées longues du mois. Le motif d'une
    /// absence ne sort jamais.
    async fn faits_du_mois(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Vec<String>, EntDbError> {
        let eleves: Vec<(Uuid, Option<String>, String, String, Option<String>, Option<String>, Option<NaiveDate>, Option<NaiveDate>, String)> =
            sqlx::query_as(
                "SELECT id, numero, nom, prenom, classe, regime, date_entree, date_sortie, status FROM ent_eleve
                  WHERE etablissement_id = $1 AND fusionne_dans IS NULL",
            )
            .bind(etab)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        let regimes: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, valeur, date_debut FROM ent_eleve_periode
              WHERE etablissement_id = $1 AND kind = 'regime' AND date_debut BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let absences: Vec<(Uuid, Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT id, eleve_id, debut, fin FROM ent_absence
              WHERE etablissement_id = $1 AND statut = 'justifiee' AND debut <= $3 AND fin >= $2",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let seuil: i16 = sqlx::query_scalar(
            "SELECT COALESCE((SELECT seuil_absence_jours FROM ent_fin_parametres WHERE etablissement_id = $1), 15::smallint)",
        )
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;

        let par_id: HashMap<Uuid, _> = eleves.iter().map(|e| (e.0, e)).collect();
        let mut out = Vec::new();
        let mut ajouter =
            |genre: &str, id: Uuid, du: Option<NaiveDate>, au: Option<NaiveDate>, detail: &str| {
                let Some(e) = par_id.get(&id) else { return };
                let f = |d: Option<NaiveDate>| {
                    d.map(|d| d.format("%d/%m/%Y").to_string())
                        .unwrap_or_default()
                };
                out.push(ligne_csv(&[
                    genre,
                    e.1.as_deref().unwrap_or(""),
                    &e.2,
                    &e.3,
                    e.4.as_deref().unwrap_or(""),
                    &f(du),
                    &f(au),
                    detail,
                ]));
            };
        for e in &eleves {
            if e.6.is_some_and(|d| d >= debut && d <= fin) {
                ajouter("arrivee", e.0, e.6, None, e.5.as_deref().unwrap_or(""));
            }
            if e.7.is_some_and(|d| d >= debut && d <= fin) {
                ajouter("depart", e.0, e.7, None, "");
            }
            if e.8 == "actif"
                && e.5
                    .as_deref()
                    .is_some_and(|r| r.to_lowercase().contains("intern"))
            {
                ajouter("internat", e.0, None, None, e.5.as_deref().unwrap_or(""));
            }
        }
        for (id, valeur, du) in &regimes {
            ajouter("regime", *id, Some(*du), None, valeur);
        }
        let mut vues = BTreeSet::new();
        for (id, eleve, du, au) in absences {
            let (du, au, premiere) =
                crate::finances::suite_d_absences(conn, etab, eleve, (id, du, au)).await?;
            if (au - du).num_days() + 1 >= i64::from(seuil) && vues.insert(premiere) {
                ajouter("absence_longue", eleve, Some(du), Some(au), "");
            }
        }
        Ok(out)
    }

    /// Une ligne par élève actif, catégorie et payeur ; « AUCUN PAYEUR » se voit au lieu de disparaître.
    async fn lignes_payeurs(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<String>, EntDbError> {
        let eleves: Vec<EleveExporte> = sqlx::query_as(
            "SELECT id, numero, nom, prenom, classe FROM ent_eleve
              WHERE etablissement_id = $1 AND status = 'actif' AND fusionne_dans IS NULL",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id, numero, nom, prenom, classe) in eleves {
            let mut categories: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT categorie FROM ent_fin_designation
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'effective'
                    AND du <= $3 AND (au IS NULL OR au >= $3)",
            )
            .bind(etab)
            .bind(id)
            .bind(jour)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            if categories.is_empty() {
                categories.push("toutes".into());
            }
            let personnes = personnes_payeuses(conn, etab, id, jour).await?;
            for categorie in categories {
                let lus =
                    crate::facturation_payeurs::payeurs_a(conn, etab, id, &categorie, jour, true)
                        .await?;
                let mut ecrire = |payeur: &str, part: &str, adresse: &str| {
                    out.push(ligne_csv(&[
                        numero.as_deref().unwrap_or(""),
                        &nom,
                        &prenom,
                        classe.as_deref().unwrap_or(""),
                        &categorie,
                        payeur,
                        part,
                        adresse,
                    ]));
                };
                if lus.parts.is_empty() {
                    ecrire("AUCUN PAYEUR", "", "");
                }
                for part in lus.parts {
                    let (type_debiteur, personne): (String, Option<Uuid>) = sqlx::query_as(
                        "SELECT type_debiteur, personne_id FROM ent_fin_compte WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(etab)
                    .bind(part.compte_id)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
                    let gens: Vec<&Personne> = match type_debiteur.as_str() {
                        "personne" => personnes
                            .iter()
                            .filter(|p| Some(p.id) == personne)
                            .collect(),
                        "foyer" => {
                            let du_foyer: Vec<Uuid> = sqlx::query_scalar(
                                "SELECT personne_id FROM ent_fin_payeur_compte
                                  WHERE etablissement_id = $1 AND eleve_id = $2 AND foyer_id = $3 AND NOT ancien",
                            )
                            .bind(etab)
                            .bind(id)
                            .bind(part.foyer_id)
                            .fetch_all(&mut *conn)
                            .await
                            .map_err(db)?;
                            personnes
                                .iter()
                                .filter(|p| du_foyer.contains(&p.id))
                                .collect()
                        }
                        _ => Vec::new(),
                    };
                    let qui = if gens.is_empty() {
                        part.libelle.clone()
                    } else {
                        let mut noms: Vec<String> = gens
                            .iter()
                            .map(|p| format!("{} {}", p.nom, p.prenom))
                            .collect();
                        noms.sort();
                        noms.join(", ")
                    };
                    let adresses: BTreeSet<&str> =
                        gens.iter().filter_map(|p| p.adresse.as_deref()).collect();
                    let pourcent = format!("{}", part.part_bps as f64 / 100.0).replace('.', ",");
                    ecrire(
                        &qui,
                        &pourcent,
                        &adresses.into_iter().collect::<Vec<_>>().join(" / "),
                    );
                }
            }
        }
        Ok(out)
    }

    /// Range une facture PDF de la comptabilité au coffre du payeur nommé, s'il est bien payeur de l'élève (FAC-222).
    pub async fn deposer_facture_externe_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DepotFactureExterneBody,
        contenu: Vec<u8>,
    ) -> Result<DepotFactureExterneDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReprise)
            .await?;
        let valide = self
            .politique_fichiers()
            .valider(
                ent_object::upload::UsageFichier::Document,
                &b.nom_fichier,
                Some("application/pdf"),
                &contenu,
            )
            .map_err(EntDbError::Fichier)?;
        if valide.mime != "application/pdf" {
            return Err(invalide("la facture est un fichier PDF"));
        }
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 200 {
            return Err(invalide(
                "le titre de la facture est obligatoire (200 caractères au plus)",
            ));
        }
        if normaliser_nom(&b.payeur_nom).is_empty() {
            return Err(invalide("le nom du payeur visé est obligatoire"));
        }
        let designe = EleveDesigne {
            numero: b.eleve_numero.trim().into(),
            nom: b.eleve_nom.trim().into(),
            prenom: b.eleve_prenom.trim().into(),
            naissance: b.eleve_naissance,
        };
        let payeur_fourni = format!("{} {}", b.payeur_nom.trim(), b.payeur_prenom.trim())
            .trim()
            .to_string();
        let empreinte = format!("{:x}", Sha256::digest(&contenu));
        let mut tx = self.fin_tx(etab).await?;
        let jour = crate::finances_periodes::jour_etab_tx(&mut tx, etab).await?;
        let eleve = trouver_eleve(&mut tx, etab, &designe).await?;
        let payeurs = match eleve {
            Some(e) => personnes_payeuses(&mut tx, etab, e, jour).await?,
            None => Vec::new(),
        };
        let choix = match eleve {
            None => Err("élève introuvable (numéro, ou nom, prénom et date de naissance)"),
            Some(e) => {
                choisir_payeur(&payeurs, &b.payeur_nom, &b.payeur_prenom).map(|p| (e, p.clone()))
            }
        };
        let (eleve, payeur) = match choix {
            Ok(c) => c,
            Err(motif) => {
                self.noter_ecart(
                    &mut tx,
                    etab,
                    actor,
                    role,
                    eleve,
                    &b.nom_fichier,
                    &designe.libelle(),
                    &payeur_fourni,
                    motif,
                    &empreinte,
                    jour,
                )
                .await?;
                tx.commit().await.map_err(db)?;
                return Ok(DepotFactureExterneDto {
                    issue: "ecart".into(),
                    message: motif.into(),
                    a_un_compte: false,
                });
            }
        };
        // Deux envois du même fichier au même payeur ne font pas deux factures.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "fin-depot-externe:{etab}:{}:{empreinte}",
                payeur.id
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_depot_externe
                             WHERE etablissement_id = $1 AND personne_id = $2 AND empreinte = $3)",
        )
        .bind(etab)
        .bind(payeur.id)
        .bind(&empreinte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !deja {
            let entite = crate::documents_repo::assurer_entite_etablissement(&mut tx, etab).await?;
            let document = Uuid::new_v4();
            let version = Uuid::new_v4();
            let exemplaire = Uuid::new_v4();
            let cle = ent_object::ObjectStore::key_for(etab, "facture_externe", document, "pdf");
            sqlx::query(
                "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, personne_id, \
                        origine, sensibilite, domaine, titre, titre_neutre, etat, verification_publique, version_courante, \
                        categorie_conservation, cree_par) \
                 VALUES ($1, $2, 'financier.facture_externe', $3, 'personne', $4, $4, 'importe', 'C2', 'financier', \
                        $5, 'Facture', 'emis', 'aucune', 1, 'financier', $6)",
            )
            .bind(document)
            .bind(etab)
            .bind(entite)
            .bind(payeur.id)
            .bind(libelle)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let info = self.objet_put(&cle, &contenu).await?;
            crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf"))
                .await?;
            sqlx::query(
                "INSERT INTO ent_doc_version (id, etablissement_id, document_id, numero_version, cle_objet, empreinte_sha256, \
                        nb_pages, type_version, emise_par) \
                 VALUES ($1, $2, $3, 1, $4, $5, 1, 'importee', $6)",
            )
            .bind(version)
            .bind(etab)
            .bind(document)
            .bind(&cle)
            .bind(&info.sha256)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_doc_exemplaire (id, etablissement_id, version_id, rang, destinataire_personne_id, cle_objet, \
                        empreinte_sha256) VALUES ($1, $2, $3, 1, $4, $5, $6)",
            )
            .bind(exemplaire)
            .bind(etab)
            .bind(version)
            .bind(payeur.id)
            .bind(&cle)
            .bind(&info.sha256)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_doc_mise_a_disposition (id, etablissement_id, document_id, exemplaire_id, personne_id, canal, cree_par)
                 VALUES ($1, $2, $3, $4, $5, 'coffre', $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(document)
            .bind(exemplaire)
            .bind(payeur.id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_fin_depot_externe (id, etablissement_id, eleve_id, personne_id, document_id, empreinte, depose_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(payeur.id)
            .bind(document)
            .bind(&empreinte)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    "cohabitation.deposer",
                    "document",
                )
                .eleve(eleve)
                .detail("facture externe rangée au coffre du payeur"),
            )
            .await?;
            publier_finance(
                &mut tx,
                etab,
                types::FACTURATION_DEPOT_EXTERNE,
                ent_events::AggregateKind::Facture,
                document,
                Some(eleve),
                serde_json::json!({ "document_id": document }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        // Un écart sur ce même fichier est levé par le dépôt au bon payeur.
        sqlx::query(
            "UPDATE ent_fin_ecart_payeur SET resolu_le = now(), resolu_par = $3, resolution = 'facture remise au payeur'
              WHERE etablissement_id = $1 AND empreinte = $2 AND resolu_le IS NULL",
        )
        .bind(etab)
        .bind(&empreinte)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(DepotFactureExterneDto {
            issue: if deja { "deja_depose" } else { "depose" }.into(),
            message: if payeur.a_un_compte {
                String::new()
            } else {
                "sans compte : à envoyer par courrier".into()
            },
            a_un_compte: payeur.a_un_compte,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn noter_ecart(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        fichier: &str,
        eleve_fourni: &str,
        payeur_fourni: &str,
        motif: &str,
        empreinte: &str,
        jour: NaiveDate,
    ) -> Result<(), EntDbError> {
        let coupe = |s: &str, n: usize| s.chars().take(n).collect::<String>();
        sqlx::query(
            "INSERT INTO ent_fin_ecart_payeur (id, etablissement_id, eleve_id, fichier_nom, eleve_fourni, payeur_fourni, motif, empreinte, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
             ON CONFLICT (etablissement_id, empreinte, payeur_fourni) WHERE resolu_le IS NULL DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(coupe(fichier, 200))
        .bind(coupe(eleve_fourni, 200))
        .bind(coupe(payeur_fourni, 200))
        .bind(motif)
        .bind(empreinte)
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        journaliser_tx(
            conn,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "cohabitation.ecart",
                "ecart",
            )
            .detail(motif),
        )
        .await?;
        let comptes = self
            .porteurs_du_droit_conn(conn, etab, Action::FacturationReprise)
            .await?;
        if !comptes.is_empty() {
            let avis = crate::notif_modules::Avis {
                etablissement_id: etab,
                kind: "fin.ecart_payeur",
                titre: "Factures non remises : payeur à vérifier",
                corps:
                    "Des factures de la comptabilité attendent : voyez Facturation, Cohabitation.",
                eleve_id: None,
                objet_id: etab,
                cle: format!("fin.ecart_payeur:{etab}:{jour}"),
            };
            crate::notif_modules::notifier_comptes(conn, &avis, &comptes).await?;
        }
        Ok(())
    }

    pub async fn ecarts_payeur_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<EcartPayeurDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReprise)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lus: Vec<(Uuid, String, String, String, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT id, fichier_nom, eleve_fourni, payeur_fourni, motif, cree_le FROM ent_fin_ecart_payeur
              WHERE etablissement_id = $1 AND resolu_le IS NULL ORDER BY cree_le, id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus
            .into_iter()
            .map(
                |(id, fichier_nom, eleve, payeur_fourni, motif, cree_le)| EcartPayeurDto {
                    id,
                    fichier_nom,
                    eleve,
                    payeur_fourni,
                    motif,
                    cree_le,
                },
            )
            .collect())
    }

    /// Lève un écart traité à la main (payeur corrigé ailleurs, courrier envoyé…) avec la raison.
    pub async fn lever_ecart_payeur_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        resolution: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReprise)
            .await?;
        let resolution = resolution.trim();
        if resolution.chars().count() < 3 || resolution.chars().count() > 300 {
            return Err(invalide(
                "dites comment l'écart a été traité (3 à 300 caractères)",
            ));
        }
        let mut tx = self.fin_tx(etab).await?;
        let r = sqlx::query(
            "UPDATE ent_fin_ecart_payeur SET resolu_le = now(), resolu_par = $3, resolution = $4
              WHERE etablissement_id = $1 AND id = $2 AND resolu_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(resolution)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            let (existe,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_fin_ecart_payeur WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            return Err(if existe {
                conflit("cet écart est déjà levé")
            } else {
                introuvable()
            });
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "cohabitation.lever_ecart",
                "ecart",
            )
            .detail(resolution),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Soldes lus à une date (FAC-223) : aucune écriture comptable ; un second import à la même date remplace.
    pub async fn importer_soldes_externes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ImportSoldesBody,
    ) -> Result<ImportSoldesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationReprise)
            .await?;
        let lignes: Vec<&str> = b
            .contenu_csv
            .trim_start_matches('\u{feff}')
            .lines()
            .collect();
        if lignes.len() > 20_000 {
            return Err(invalide("fichier trop long (20 000 lignes au plus)"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let jour = crate::finances_periodes::jour_etab_tx(&mut tx, etab).await?;
        if b.au > jour {
            return Err(invalide("la date du solde ne peut pas être dans le futur"));
        }
        let mut importes = 0;
        let mut refus = Vec::new();
        for (i, ligne) in lignes.iter().enumerate() {
            let c = cellules(ligne);
            if ligne.trim().is_empty() || (i == 0 && c[0].eq_ignore_ascii_case("numero")) {
                continue;
            }
            let n = i + 1;
            let [numero, nom, prenom, naissance, payeur_nom, payeur_prenom, solde] = c.as_slice()
            else {
                refus.push(format!("ligne {n} : sept colonnes attendues"));
                continue;
            };
            let Some(montant) = lire_centimes(solde) else {
                refus.push(format!("ligne {n} : solde illisible"));
                continue;
            };
            let designe = EleveDesigne {
                numero: numero.clone(),
                nom: nom.clone(),
                prenom: prenom.clone(),
                naissance: lire_date_csv(naissance),
            };
            let Some(eleve) = trouver_eleve(&mut tx, etab, &designe).await? else {
                refus.push(format!("ligne {n} : élève introuvable"));
                continue;
            };
            let payeurs = personnes_payeuses(&mut tx, etab, eleve, jour).await?;
            match choisir_payeur(&payeurs, payeur_nom, payeur_prenom) {
                Err(m) => refus.push(format!("ligne {n} : {m}")),
                Ok(p) => {
                    sqlx::query(
                        "INSERT INTO ent_fin_solde_externe (etablissement_id, personne_id, au, montant_centimes, importe_par)
                         VALUES ($1, $2, $3, $4, $5)
                         ON CONFLICT (etablissement_id, personne_id, au)
                         DO UPDATE SET montant_centimes = EXCLUDED.montant_centimes, importe_le = now(), importe_par = EXCLUDED.importe_par",
                    )
                    .bind(etab)
                    .bind(p.id)
                    .bind(b.au)
                    .bind(montant)
                    .bind(actor)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    importes += 1;
                }
            }
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "cohabitation.soldes",
                "solde",
            )
            .detail(&format!(
                "{importes} soldes au {}, {} lignes refusées",
                b.au,
                refus.len()
            )),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ImportSoldesDto { importes, refus })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_lus() {
        assert_eq!(lire_centimes("1 234,50 €"), Some(123_450));
        assert_eq!(lire_centimes("-12.5"), Some(-1_250));
        assert_eq!(lire_centimes("40"), Some(4_000));
        for faux in ["", "1,234", "1.2.3", "douze", "--3"] {
            assert_eq!(lire_centimes(faux), None, "{faux}");
        }
    }
}
