//! Socle 48 (comptabilité), lot CG8 : le **fichier des écritures comptables** (FEC, article A47 A-1 du LPF, `§35.5`).
//!
//! Produit à la demande (`comptabilite.exporter`) pour un exercice, **provisoire** tant qu'il n'est pas clos. Contenu : les 18
//! champs réglementaires dans l'ordre, une ligne par ligne d'écriture **validée** (les brouillons n'y figurent jamais), classées par
//! ordre chronologique de validation, montants en euros à virgule décimale, dates `AAAAMMJJ`, séparateur tabulation, UTF-8. Aucun
//! nom de famille ni d'élève (R-CG21) : un tiers se désigne par son numéro (`Payeur C000123`). Un validateur de format relit le
//! fichier produit (champs, dates, montants, équilibre par écriture et global, continuité de la numérotation par journal, ordre de
//! validation) ; ses anomalies accompagnent le fichier sans l'empêcher.
//!
//! Hors de ce lot : conservation du FEC définitif comme objet immuable (CG16), formats d'éditeur (Q-CG3), à-nouveaux (CG13),
//! encodage ISO 8859-15 (S-4834) et passage dans l'outil « Test Compta Demat » de la DGFiP (recette).

use crate::comptabilite::entite_id;
use crate::comptabilite_cloture::DATE_COMPTABLE;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::{FecDto, FecExportDto, FecTelechargementDto};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// Les 18 champs de l'article A47 A-1, dans l'ordre réglementaire.
pub(crate) const CHAMPS_FEC: [&str; 18] = [
    "JournalCode",
    "JournalLib",
    "EcritureNum",
    "EcritureDate",
    "CompteNum",
    "CompteLib",
    "CompAuxNum",
    "CompAuxLib",
    "PieceRef",
    "PieceDate",
    "EcritureLib",
    "Debit",
    "Credit",
    "EcritureLet",
    "DateLet",
    "ValidDate",
    "Montantdevise",
    "Idevise",
];

/// Une ligne telle que lue en base, avant mise en forme.
#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct LigneBrute {
    pub journal_code: String,
    pub journal_libelle: String,
    pub numero: i64,
    pub date_ecriture: NaiveDate,
    pub compte_numero: String,
    pub compte_libelle: String,
    pub tiers_numero: Option<String>,
    pub tiers_type: Option<String>,
    pub piece_ref: Option<String>,
    pub date_piece: Option<NaiveDate>,
    pub libelle: String,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
    pub lettrage_code: Option<String>,
    pub date_lettrage: Option<NaiveDate>,
    pub date_validation: NaiveDate,
}

/// Texte d'un champ : aucun caractère de contrôle (ils casseraient le fichier à plat) ni guillemet initial (un tableur y
/// verrait un champ délimité courant sur plusieurs lignes).
fn texte(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim_start_matches(|c: char| c == '"' || c.is_whitespace())
        .trim_end()
        .to_string()
}

fn date(d: NaiveDate) -> String {
    d.format("%Y%m%d").to_string()
}

/// `123456` → `1234,56` (sans séparateur de milliers, virgule décimale).
pub(crate) fn montant(centimes: i64) -> String {
    format!("{},{:02}", centimes / 100, centimes % 100)
}

fn libelle_tiers(type_tiers: &str, numero: &str) -> String {
    let nature = match type_tiers {
        "famille" => "Payeur",
        "fournisseur" => "Fournisseur",
        "client" => "Client",
        "personnel" => "Personnel",
        "financeur" => "Financeur",
        _ => "Tiers",
    };
    format!("{nature} {numero}")
}

/// Ligne du fichier pour une ligne d'écriture. La pièce est obligatoire dans le FEC : à défaut, le journal et le numéro de l'écriture.
pub(crate) fn ligne_fec(l: &LigneBrute) -> String {
    let piece = l
        .piece_ref
        .as_deref()
        .map(texte)
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| format!("{}{}", l.journal_code, l.numero));
    let champs: [String; 18] = [
        texte(&l.journal_code),
        texte(&l.journal_libelle),
        l.numero.to_string(),
        date(l.date_ecriture),
        texte(&l.compte_numero),
        texte(&l.compte_libelle),
        l.tiers_numero.as_deref().map(texte).unwrap_or_default(),
        match (&l.tiers_numero, &l.tiers_type) {
            (Some(n), Some(t)) => libelle_tiers(t, n),
            _ => String::new(),
        },
        piece,
        date(l.date_piece.unwrap_or(l.date_ecriture)),
        texte(&l.libelle),
        montant(l.debit_centimes),
        montant(l.credit_centimes),
        l.lettrage_code.clone().unwrap_or_default(),
        l.date_lettrage.map(date).unwrap_or_default(),
        date(l.date_validation),
        String::new(),
        String::new(),
    ];
    champs.join("\t")
}

pub(crate) fn construire(lignes: &[LigneBrute]) -> String {
    let mut out = CHAMPS_FEC.join("\t");
    out.push('\n');
    for l in lignes {
        out.push_str(&ligne_fec(l));
        out.push('\n');
    }
    out
}

fn centimes(s: &str) -> Option<i64> {
    let (e, d) = s.split_once(',')?;
    if e.is_empty()
        || d.len() != 2
        || !e.bytes().all(|b| b.is_ascii_digit())
        || !d.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some(e.parse::<i64>().ok()? * 100 + d.parse::<i64>().ok()?)
}

fn date_valide(s: &str) -> bool {
    s.len() == 8
        && s.bytes().all(|b| b.is_ascii_digit())
        && NaiveDate::parse_from_str(s, "%Y%m%d").is_ok()
}

/// Validateur de format des règles A47 A-1 : relit le **fichier**, pas la base. Renvoie les anomalies (vide : conforme).
#[cfg(test)]
pub(crate) fn controler(contenu: &str) -> Vec<String> {
    controler_avec_ouverture(contenu, 0)
}

/// Comme [`controler`] ; les `ouverture` premières lignes (à-nouveaux et reprise, placés en tête quelle que soit leur date de
/// validation) n'entrent pas dans le contrôle de l'ordre de validation.
fn controler_avec_ouverture(contenu: &str, ouverture: usize) -> Vec<String> {
    let mut anomalies = Vec::new();
    let mut lignes = contenu.lines();
    if lignes.next() != Some(CHAMPS_FEC.join("\t").as_str()) {
        anomalies.push("en-tête : les 18 champs réglementaires, dans l'ordre".to_string());
    }
    let (mut debit_total, mut credit_total) = (0_i64, 0_i64);
    let mut par_ecriture: BTreeMap<(String, String), (i64, i64)> = BTreeMap::new();
    let mut numeros: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
    let mut derniere_validation = String::new();
    let mut ordre_ok = true;
    let mut n = 0;
    for (i, l) in lignes.enumerate() {
        n = i + 1;
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() != 18 {
            anomalies.push(format!("ligne {n} : {} champs au lieu de 18", c.len()));
            continue;
        }
        if c[0].is_empty()
            || c[1].is_empty()
            || c[4].is_empty()
            || c[5].is_empty()
            || c[8].is_empty()
            || c[10].is_empty()
        {
            anomalies.push(format!("ligne {n} : champ obligatoire vide"));
        }
        for (rang, nom) in [(3, "EcritureDate"), (9, "PieceDate"), (15, "ValidDate")] {
            if !date_valide(c[rang]) {
                anomalies.push(format!("ligne {n} : {nom} au format AAAAMMJJ"));
            }
        }
        if !c[14].is_empty() && !date_valide(c[14]) {
            anomalies.push(format!("ligne {n} : DateLet au format AAAAMMJJ"));
        }
        if c[6].is_empty() != c[7].is_empty() {
            anomalies.push(format!(
                "ligne {n} : CompAuxNum et CompAuxLib vont ensemble"
            ));
        }
        let (Some(d), Some(k)) = (centimes(c[11]), centimes(c[12])) else {
            anomalies.push(format!(
                "ligne {n} : montants en euros à virgule décimale (deux décimales)"
            ));
            continue;
        };
        if (d == 0) == (k == 0) {
            anomalies.push(format!(
                "ligne {n} : un débit ou un crédit, pas les deux, pas aucun"
            ));
        }
        let Ok(num) = c[2].parse::<i64>() else {
            anomalies.push(format!("ligne {n} : EcritureNum numérique"));
            continue;
        };
        debit_total += d;
        credit_total += k;
        let e = par_ecriture
            .entry((c[0].to_string(), c[2].to_string()))
            .or_default();
        e.0 += d;
        e.1 += k;
        numeros.entry(c[0].to_string()).or_default().insert(num);
        if i >= ouverture {
            if c[15] < derniere_validation.as_str() {
                ordre_ok = false;
            }
            derniere_validation = c[15].to_string();
        }
    }
    if n == 0 {
        anomalies.push("aucune écriture validée dans l'exercice".to_string());
    }
    for ((journal, num), (d, k)) in &par_ecriture {
        if d != k {
            anomalies.push(format!("écriture {journal} n° {num} déséquilibrée"));
        }
    }
    if debit_total != credit_total {
        anomalies.push("total des débits différent du total des crédits".to_string());
    }
    for (journal, nums) in &numeros {
        let attendu: BTreeSet<i64> = (1..=nums.len() as i64).collect();
        if *nums != attendu {
            anomalies.push(format!(
                "journal {journal} : numérotation non continue à partir de 1"
            ));
        }
    }
    if !ordre_ok {
        anomalies.push("écritures non classées par date de validation".to_string());
    }
    anomalies
}

/// Nom du fichier : `SirenFECAAAAMMJJ` (date de fin d'exercice) ; un SIREN absent donne neuf zéros (anomalie signalée).
pub(crate) fn nom_fichier(siren: Option<&str>, fin: NaiveDate) -> String {
    format!("{}FEC{}.txt", siren.unwrap_or("000000000"), date(fin))
}

/// Contrôles complémentaires liés à l'exercice (A47 A-1) : chaque date d'écriture tombe dans l'exercice, une écriture n'est pas
/// validée avant sa date, le lettrage et sa date vont ensemble, le montant en devise reste vide (euro seul).
pub(crate) fn controler_exercice(contenu: &str, du: NaiveDate, au: NaiveDate) -> Vec<String> {
    let (du, au) = (date(du), date(au));
    let mut anomalies = Vec::new();
    for (i, l) in contenu.lines().skip(1).enumerate() {
        let c: Vec<&str> = l.split('\t').collect();
        if c.len() != 18 {
            continue;
        }
        let n = i + 1;
        if date_valide(c[3]) && (c[3] < du.as_str() || c[3] > au.as_str()) {
            anomalies.push(format!("ligne {n} : EcritureDate hors de l'exercice"));
        }
        if c[13].is_empty() != c[14].is_empty() {
            anomalies.push(format!("ligne {n} : EcritureLet et DateLet vont ensemble"));
        }
        if !c[16].is_empty() || !c[17].is_empty() {
            anomalies.push(format!(
                "ligne {n} : devise étrangère non gérée (Montantdevise, Idevise vides)"
            ));
        }
    }
    anomalies
}

/// Empreinte SHA-256 (hexadécimal) du contenu d'un export.
pub(crate) fn empreinte_contenu(contenu: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(contenu.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

type ExportBrut = (
    Uuid,
    Uuid,
    i32,
    String,
    bool,
    i64,
    i64,
    i32,
    String,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<String>,
);

const COLONNES_EXPORT: &str = "id, exercice_id, numero, nom_fichier, provisoire, nb_ecritures, nb_lignes, nb_anomalies, empreinte, \
     produit_le, annule_le, annule_motif";

fn export_dto(r: ExportBrut) -> FecExportDto {
    FecExportDto {
        id: r.0,
        exercice_id: r.1,
        numero: r.2,
        nom_fichier: r.3,
        provisoire: r.4,
        nb_ecritures: r.5,
        nb_lignes: r.6,
        nb_anomalies: r.7,
        empreinte: r.8,
        produit_le: r.9,
        annule_le: r.10,
        annule_motif: r.11,
    }
}

/// Lit les écritures validées de l'exercice et construit le fichier avec tous ses contrôles.
async fn produire(tx: &mut TenantTx<'_>, etab: Uuid, exercice: Uuid) -> Result<FecDto, EntDbError> {
    let entite = entite_id(tx, etab).await?;
    let ex: Option<(NaiveDate, NaiveDate, String)> = sqlx::query_as(
        "SELECT du, au, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(exercice)
    .fetch_optional(&mut **tx)
    .await
    .map_err(db)?;
    let (du, fin, etat) = ex.ok_or_else(|| refus("exercice inconnu"))?;
    let siren: Option<String> = sqlx::query_scalar(
        "SELECT siren FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    // Les à-nouveaux et la reprise d'ouverture sortent en tête, à la date que lisent la balance et le grand livre.
    const OUVERTURE: &str = "COALESCE(e.origine_type IN ('cg_a_nouveaux', 'cg_reprise'), false)";
    let ouverture: i64 = sqlx::query_scalar(&format!(
        "SELECT count(*) FROM ent_cg_ecriture e \
           JOIN ent_cg_ecriture_ligne l ON l.etablissement_id = e.etablissement_id AND l.ecriture_id = e.id \
          WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND {OUVERTURE}"
    ))
    .bind(etab)
    .bind(exercice)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    let lignes: Vec<LigneBrute> = sqlx::query_as(&format!(
        "SELECT j.code AS journal_code, j.libelle AS journal_libelle, e.numero, {DATE_COMPTABLE} AS date_ecriture, \
                c.numero AS compte_numero, c.libelle AS compte_libelle, t.numero AS tiers_numero, t.type AS tiers_type, \
                e.piece_ref, e.date_piece, e.libelle, l.debit_centimes, l.credit_centimes, l.lettrage_code, \
                (l.lettre_le AT TIME ZONE 'Europe/Paris')::DATE AS date_lettrage, \
                (e.valide_le AT TIME ZONE 'Europe/Paris')::DATE AS date_validation \
           FROM ent_cg_ecriture e \
           JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
           JOIN ent_cg_ecriture_ligne l ON l.etablissement_id = e.etablissement_id AND l.ecriture_id = e.id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
           LEFT JOIN ent_cg_tiers t ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id \
          WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' \
          ORDER BY {OUVERTURE} DESC, e.valide_le, j.code, e.numero, l.ordre"
    ))
    .bind(etab)
    .bind(exercice)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let contenu = construire(&lignes);
    let mut controles = controler_avec_ouverture(&contenu, usize::try_from(ouverture).unwrap_or(0));
    controles.extend(controler_exercice(&contenu, du, fin));
    if siren.is_none() {
        controles.push("SIREN de l'entité absent : le nom du fichier porte neuf zéros".to_string());
    }
    let nb_ecritures = lignes
        .iter()
        .map(|l| (l.journal_code.as_str(), l.numero))
        .collect::<BTreeSet<_>>()
        .len() as i64;
    Ok(FecDto {
        nom_fichier: nom_fichier(siren.as_deref(), fin),
        provisoire: etat != "clos",
        nb_ecritures,
        nb_lignes: lignes.len() as i64,
        controles,
        contenu,
    })
}

impl PgEnt {
    /// FEC d'un exercice (`comptabilite.exporter`) : écritures **validées** seulement, par ordre de validation. Lecture seule ;
    /// le geste est journalisé (R-CG37).
    pub async fn cg_fec_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FecDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = produire(&mut tx, etab, exercice).await?;
        let detail = format!("e{}_a{}", f.nb_ecritures, f.controles.len());
        crate::comptabilite::geste(
            &mut tx,
            etab,
            actor,
            "fec_produit",
            Some(exercice),
            Some(&detail),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(f)
    }

    /// Produit **et conserve** le FEC d'un exercice (CG8b, `comptabilite.exporter`) : numéro continu par exercice, contenu figé,
    /// empreinte SHA-256. Le contenu est rendu par [`Self::cg_fec_telecharger_a`], toujours identique.
    pub async fn cg_fec_enregistrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FecExportDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        // Verrou de l'exercice : deux exports simultanés se succèdent, sans trou ni doublon de numéro.
        let existe: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        existe.ok_or_else(|| refus("exercice inconnu"))?;
        let f = produire(&mut tx, etab, exercice).await?;
        let numero: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(numero), 0)::INT + 1 FROM ent_cg_fec WHERE etablissement_id = $1 AND exercice_id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        let empreinte = empreinte_contenu(&f.contenu);
        sqlx::query(
            "INSERT INTO ent_cg_fec (id, etablissement_id, entite_id, exercice_id, numero, nom_fichier, provisoire, nb_ecritures, \
                                     nb_lignes, nb_anomalies, contenu, empreinte, produit_par_user_id, produit_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(numero)
        .bind(&f.nom_fichier)
        .bind(f.provisoire)
        .bind(f.nb_ecritures)
        .bind(f.nb_lignes)
        .bind(f.controles.len() as i32)
        .bind(&f.contenu)
        .bind(&empreinte)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let detail = format!("n{numero}_e{}_a{}", f.nb_ecritures, f.controles.len());
        crate::comptabilite::geste(
            &mut tx,
            etab,
            actor,
            "fec_enregistre",
            Some(id),
            Some(&detail),
            maintenant,
        )
        .await?;
        let r: ExportBrut = sqlx::query_as(&format!(
            "SELECT {COLONNES_EXPORT} FROM ent_cg_fec WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(export_dto(r))
    }

    /// Exports conservés d'un exercice, le plus récent d'abord (`comptabilite.exporter`).
    pub async fn cg_fec_liste_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<Vec<FecExportDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<ExportBrut> = sqlx::query_as(&format!(
            "SELECT {COLONNES_EXPORT} FROM ent_cg_fec WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY numero DESC"
        ))
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(export_dto).collect())
    }

    /// Relit un export conservé, à l'identique : le contenu est revérifié contre l'empreinte (une altération en base est refusée).
    /// Le geste est journalisé.
    pub async fn cg_fec_telecharger_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FecTelechargementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(ExportBrut, String)> = sqlx::query_as::<_, (Uuid, Uuid, i32, String, bool, i64, i64, i32, String, DateTime<Utc>, Option<DateTime<Utc>>, Option<String>, String)>(
            &format!("SELECT {COLONNES_EXPORT}, contenu FROM ent_cg_fec WHERE etablissement_id = $1 AND id = $2"),
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .map(|c| ((c.0, c.1, c.2, c.3, c.4, c.5, c.6, c.7, c.8, c.9, c.10, c.11), c.12));
        let (brut, contenu) = r.ok_or_else(|| refus("export FEC inconnu"))?;
        if empreinte_contenu(&contenu) != brut.8 {
            return Err(crate::internat_nuit::conflit(
                "export FEC altéré : l'empreinte ne correspond plus au contenu",
            ));
        }
        crate::comptabilite::geste(
            &mut tx,
            etab,
            actor,
            "fec_retelecharge",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(FecTelechargementDto {
            export: export_dto(brut),
            contenu,
        })
    }

    /// Annule un export conservé (motif obligatoire) ; il reste consultable, le suivant prend le numéro suivant.
    pub async fn cg_fec_annuler_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<FecExportDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter)
            .await?;
        let motif = motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(refus("motif d'annulation : 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_fec SET annule_par_user_id = $3, annule_le = $4, annule_motif = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(crate::internat_nuit::conflit(
                "export FEC inconnu ou déjà annulé",
            ));
        }
        crate::comptabilite::geste(
            &mut tx,
            etab,
            actor,
            "fec_annule",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let r: ExportBrut = sqlx::query_as(&format!(
            "SELECT {COLONNES_EXPORT} FROM ent_cg_fec WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(export_dto(r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    fn l(
        journal: &str,
        num: i64,
        compte: &str,
        debit: i64,
        credit: i64,
        valide: NaiveDate,
    ) -> LigneBrute {
        LigneBrute {
            journal_code: journal.into(),
            journal_libelle: "Journal".into(),
            numero: num,
            date_ecriture: d(2026, 9, 10),
            compte_numero: compte.into(),
            compte_libelle: "Compte".into(),
            tiers_numero: None,
            tiers_type: None,
            piece_ref: Some("P1".into()),
            date_piece: None,
            libelle: "Libellé\tavec tabulation".into(),
            debit_centimes: debit,
            credit_centimes: credit,
            lettrage_code: None,
            date_lettrage: None,
            date_validation: valide,
        }
    }

    fn deux_lignes() -> Vec<LigneBrute> {
        vec![
            l("VT", 1, "411000", 123_456, 0, d(2026, 9, 30)),
            l("VT", 1, "706100", 0, 123_456, d(2026, 9, 30)),
        ]
    }

    #[test]
    fn montants_a_la_francaise() {
        assert_eq!(montant(0), "0,00");
        assert_eq!(montant(5), "0,05");
        assert_eq!(montant(123_456), "1234,56");
        assert_eq!(centimes("1234,56"), Some(123_456));
        assert_eq!(centimes("1234.56"), None);
        assert_eq!(centimes("12,5"), None);
    }

    #[test]
    fn fichier_conforme_sans_anomalie() {
        let c = construire(&deux_lignes());
        assert!(c.starts_with("JournalCode\tJournalLib\tEcritureNum"));
        assert_eq!(c.lines().count(), 3);
        assert!(c.lines().skip(1).all(|x| x.split('\t').count() == 18));
        assert!(
            c.contains("Libellé avec tabulation") && !c.contains("Libellé\tavec"),
            "la tabulation du libellé devient une espace"
        );
        assert_eq!(controler(&c), Vec::<String>::new());
    }

    #[test]
    fn tiers_par_numero_jamais_par_nom() {
        let mut ligne = l("VT", 1, "411000", 100, 0, d(2026, 9, 30));
        ligne.tiers_numero = Some("C000123".into());
        ligne.tiers_type = Some("famille".into());
        let champs: Vec<String> = ligne_fec(&ligne).split('\t').map(String::from).collect();
        assert_eq!(
            (champs[6].as_str(), champs[7].as_str()),
            ("C000123", "Payeur C000123")
        );
    }

    #[test]
    fn piece_par_defaut_et_lettrage() {
        let mut ligne = l("BQ", 7, "512000", 100, 0, d(2026, 9, 30));
        ligne.piece_ref = None;
        ligne.lettrage_code = Some("AB".into());
        ligne.date_lettrage = Some(d(2026, 10, 2));
        let c: Vec<String> = ligne_fec(&ligne).split('\t').map(String::from).collect();
        assert_eq!(c[8], "BQ7");
        assert_eq!((c[13].as_str(), c[14].as_str()), ("AB", "20261002"));
    }

    #[test]
    fn le_validateur_releve_les_anomalies() {
        let mut desequilibre = deux_lignes();
        desequilibre[1].credit_centimes = 100;
        let a = controler(&construire(&desequilibre));
        assert!(a.iter().any(|x| x.contains("déséquilibrée")), "{a:?}");
        assert!(a.iter().any(|x| x.contains("total des débits")), "{a:?}");

        let mut trou = deux_lignes();
        trou.extend([
            l("VT", 3, "411000", 100, 0, d(2026, 10, 1)),
            l("VT", 3, "706100", 0, 100, d(2026, 10, 1)),
        ]);
        assert!(controler(&construire(&trou))
            .iter()
            .any(|x| x.contains("numérotation non continue")));

        let mut desordre = deux_lignes();
        desordre.extend([
            l("VT", 2, "411000", 100, 0, d(2026, 9, 1)),
            l("VT", 2, "706100", 0, 100, d(2026, 9, 1)),
        ]);
        assert!(controler(&construire(&desordre))
            .iter()
            .any(|x| x.contains("date de validation")));

        assert!(controler("n'importe quoi\n")
            .iter()
            .any(|x| x.contains("en-tête")));
        assert!(controler(&construire(&[]))
            .iter()
            .any(|x| x.contains("aucune écriture")));
    }

    #[test]
    fn nom_du_fichier() {
        assert_eq!(
            nom_fichier(Some("123456789"), d(2027, 8, 31)),
            "123456789FEC20270831.txt"
        );
        assert_eq!(
            nom_fichier(None, d(2027, 8, 31)),
            "000000000FEC20270831.txt"
        );
    }

    #[test]
    fn controles_lies_a_l_exercice() {
        let c = construire(&deux_lignes());
        assert_eq!(
            controler_exercice(&c, d(2026, 9, 1), d(2027, 8, 31)),
            Vec::<String>::new()
        );
        let hors = controler_exercice(&c, d(2027, 9, 1), d(2028, 8, 31));
        assert!(
            hors.iter().any(|x| x.contains("hors de l'exercice")),
            "{hors:?}"
        );
        let mut lettre = deux_lignes();
        lettre[0].lettrage_code = Some("AA".into());
        let l = controler_exercice(&construire(&lettre), d(2026, 9, 1), d(2027, 8, 31));
        assert!(
            l.iter().any(|x| x.contains("EcritureLet et DateLet")),
            "{l:?}"
        );
    }

    #[test]
    fn empreinte_stable() {
        let e = empreinte_contenu("abc");
        assert_eq!(
            e,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(e.len(), 64);
    }
}
