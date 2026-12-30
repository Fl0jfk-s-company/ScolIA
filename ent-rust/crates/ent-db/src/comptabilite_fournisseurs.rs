//! Socle 48 (comptabilité), lot CG5 : **fournisseurs** (`§12`, migration 2967).
//!
//! Fiche (un tiers « fournisseur » du moteur d'écritures, numéro `F000012`, jamais créé par la lecture d'une facture), contacts,
//! catégories d'achat, vigilance, détection des doublons, blocage. **Coordonnées bancaires** : l'IBAN, le BIC et le titulaire sont
//! scellés (AES-GCM, `ent_cg_fournisseur_banque`), l'empreinte HMAC permet de les comparer sans les ouvrir, seul le masque sort.
//! Un IBAN se **propose** (RIB signé joint), se **contre-appelle** à un numéro déjà connu (celui d'un contact enregistré avant la
//! proposition), se **valide par une autre personne** que le proposant, puis ne sert à payer qu'**après la carence** (R-CG23, R-CG26).
//!
//! Hors de ce lot : la fusion tracée des doublons (elle rattache commandes et factures : elle vient avec CG6) ; la vérification du
//! SIREN auprès de l'INSEE (appel réseau, [NV]) ; l'évaluation légère des fournisseurs.

use crate::champs_chiffres::ChampsSensibles;
use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::paie_rh::{iban_masque, iban_valide};
use ent_auth::Action;
use ent_types::comptabilite_achats::*;
use sqlx::PgConnection;
use uuid::Uuid;

pub(crate) const T_BANQUE: &str = "ent_cg_fournisseur_banque";

fn coffre() -> ChampsSensibles {
    ChampsSensibles::depuis_env()
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

pub(crate) fn unique(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

/// Numéro suivant d'un compteur de l'entité (ligne verrouillée par l'`UPDATE` : aucun trou, aucun doublon).
pub(crate) async fn compteur(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    cle: &str,
) -> Result<i64, EntDbError> {
    sqlx::query("INSERT INTO ent_cg_compteur (etablissement_id, entite_id, cle, valeur) VALUES ($1, $2, $3, 0) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(entite)
        .bind(cle)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    sqlx::query_scalar(
        "UPDATE ent_cg_compteur SET valeur = valeur + 1 WHERE etablissement_id = $1 AND entite_id = $2 AND cle = $3 RETURNING valeur",
    )
    .bind(etab)
    .bind(entite)
    .bind(cle)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Forme canonique d'un nom pour la détection des doublons : minuscules, sans accent, lettres et chiffres seulement.
pub(crate) fn normaliser_nom(nom: &str) -> String {
    nom.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// SIREN : neuf chiffres, clé de Luhn.
pub(crate) fn siren_valide(s: &str) -> bool {
    luhn_valide(s, 9)
}

/// SIRET : quatorze chiffres, clé de Luhn (les établissements de La Poste font exception, non pris en charge).
fn siret_valide(s: &str) -> bool {
    luhn_valide(s, 14)
}

fn luhn_valide(s: &str, n: usize) -> bool {
    if s.len() != n || !s.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    let somme: u32 = s
        .chars()
        .rev()
        .enumerate()
        .map(|(i, c)| {
            let mut d = c.to_digit(10).unwrap_or(0);
            if i % 2 == 1 {
                d *= 2;
                if d > 9 {
                    d -= 9;
                }
            }
            d
        })
        .sum();
    somme.is_multiple_of(10)
}

fn chiffres(t: &str) -> String {
    t.chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect()
}

fn texte_opt(
    t: &Option<String>,
    max: usize,
    nom: &'static str,
) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() > max => Err(refus(match nom {
            "adresse" => "adresse : 200 caractères au plus",
            "ville" => "ville : 80 caractères au plus",
            "code postal" => "code postal : 12 caractères au plus",
            _ => "texte trop long",
        })),
        Some(s) => Ok(Some(s.to_string())),
    }
}

fn courriel_valide(c: &str) -> bool {
    c.len() <= 160 && !c.contains(char::is_whitespace) && c.split('@').count() == 2 && {
        let (l, d) = c.split_once('@').unwrap_or(("", ""));
        !l.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.')
    }
}

fn telephone_normalise(t: &str) -> Result<String, EntDbError> {
    let n = chiffres(t);
    let corps = n.strip_prefix('+').unwrap_or(&n);
    if !(6..=15).contains(&corps.len()) || corps.contains('+') {
        return Err(refus("téléphone : 6 à 15 chiffres"));
    }
    Ok(n)
}

/// Réglages des achats d'une entité (créés avec leurs valeurs par défaut au premier usage).
pub(crate) async fn parametres(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
) -> Result<AchatParametreDto, EntDbError> {
    sqlx::query("INSERT INTO ent_cg_achat_parametre (etablissement_id, entite_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(entite)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let r: (i64, i64, i64, i32, i32, i32, i32, i64, bool) = sqlx::query_as(
        "SELECT seuil_devis_centimes, seuil_direction_centimes, tolerance_ecart_centimes, tolerance_ecart_pct_bp, carence_iban_jours, \
                delai_reglement_defaut_jours, horizon_lot_jours, seuil_lot_double_centimes, fusion_deux_personnes \
           FROM ent_cg_achat_parametre WHERE etablissement_id = $1 AND entite_id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(AchatParametreDto {
        seuil_devis_centimes: r.0,
        seuil_direction_centimes: r.1,
        tolerance_ecart_centimes: r.2,
        tolerance_ecart_pct_bp: r.3,
        carence_iban_jours: r.4,
        delai_reglement_defaut_jours: r.5,
        horizon_lot_jours: r.6,
        seuil_lot_double_centimes: r.7,
        fusion_deux_personnes: r.8,
    })
}

/// Catégories livrées : (code, libellé, compte).
const CATEGORIES_LIVREES: &[(&str, &str, &str)] = &[
    ("FOURN_ADMIN", "Fournitures administratives", "606400"),
    (
        "ENTRETIEN",
        "Fournitures d'entretien et petit équipement",
        "606300",
    ),
    ("ENERGIE", "Énergie, eau", "606100"),
    ("MAINTENANCE", "Entretien et réparations", "615000"),
    ("ASSURANCE", "Primes d'assurance", "616000"),
    ("HONORAIRES", "Honoraires", "622600"),
    (
        "TELECOM",
        "Télécommunications et affranchissement",
        "626000",
    ),
    (
        "TRANSPORT",
        "Transports collectifs (sorties et voyages)",
        "624800",
    ),
    ("DENREES", "Achats de marchandises (restauration)", "607000"),
    (
        "INFORMATIQUE",
        "Matériel de bureau et informatique (immobilisation)",
        "218300",
    ),
    ("MOBILIER", "Mobilier (immobilisation)", "218400"),
];

#[derive(sqlx::FromRow)]
struct LigneFournisseur {
    id: Uuid,
    numero: String,
    raison_sociale: String,
    siren: Option<String>,
    siret: Option<String>,
    tva_intracom: Option<String>,
    adresse: Option<String>,
    code_postal: Option<String>,
    ville: Option<String>,
    pays: String,
    courriel: Option<String>,
    telephone: Option<String>,
    delai_reglement_jours: i32,
    fin_de_mois: bool,
    categorie_id: Option<Uuid>,
    categorie_code: Option<String>,
    etat: String,
    bloque_motif: Option<String>,
    fusionne_dans_id: Option<Uuid>,
    iban_valide_masque: Option<String>,
    iban_carence_fin: Option<NaiveDate>,
    iban_en_attente: bool,
}

const COLONNES_FOURNISSEUR: &str = "f.id, f.numero, f.raison_sociale, f.siren, f.siret, f.tva_intracom, f.adresse, f.code_postal, f.ville, \
     f.pays, f.courriel, f.telephone, f.delai_reglement_jours, f.fin_de_mois, f.categorie_id, c.code AS categorie_code, f.etat, f.bloque_motif, \
     f.fusionne_dans_id, \
     (SELECT b.iban_masque FROM ent_cg_fournisseur_banque b WHERE b.etablissement_id = f.etablissement_id AND b.fournisseur_id = f.id AND b.etat = 'valide') AS iban_valide_masque, \
     (SELECT b.carence_fin FROM ent_cg_fournisseur_banque b WHERE b.etablissement_id = f.etablissement_id AND b.fournisseur_id = f.id AND b.etat = 'valide') AS iban_carence_fin, \
     EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque b WHERE b.etablissement_id = f.etablissement_id AND b.fournisseur_id = f.id AND b.etat = 'en_attente') AS iban_en_attente";

const SOURCE_FOURNISSEUR: &str =
    "FROM ent_cg_fournisseur f LEFT JOIN ent_cg_categorie_achat c ON c.etablissement_id = f.etablissement_id AND c.id = f.categorie_id";

fn vers_fournisseur(r: LigneFournisseur) -> FournisseurDto {
    FournisseurDto {
        id: r.id,
        numero: r.numero,
        raison_sociale: r.raison_sociale,
        siren: r.siren,
        siret: r.siret,
        tva_intracom: r.tva_intracom,
        adresse: r.adresse,
        code_postal: r.code_postal,
        ville: r.ville,
        pays: r.pays,
        courriel: r.courriel,
        telephone: r.telephone,
        delai_reglement_jours: r.delai_reglement_jours,
        fin_de_mois: r.fin_de_mois,
        categorie_id: r.categorie_id,
        categorie_code: r.categorie_code,
        etat: r.etat,
        bloque_motif: r.bloque_motif,
        fusionne_dans_id: r.fusionne_dans_id,
        iban_valide_masque: r.iban_valide_masque,
        iban_carence_fin: r.iban_carence_fin,
        iban_en_attente: r.iban_en_attente,
    }
}

pub(crate) async fn fournisseur_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<FournisseurDto, EntDbError> {
    let r: Option<LigneFournisseur> =
        sqlx::query_as(&format!("SELECT {COLONNES_FOURNISSEUR} {SOURCE_FOURNISSEUR} WHERE f.etablissement_id = $1 AND f.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    r.map(vers_fournisseur).ok_or_else(introuvable)
}

type LigneBanque = (
    Uuid,
    String,
    String,
    Option<String>,
    Uuid,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<Uuid>,
    Option<String>,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<NaiveDate>,
);

const COLONNES_BANQUE: &str =
    "id, iban_masque, etat, rib_reference, propose_par_user_id, propose_le, contre_appel_le, contre_appel_par_user_id, \
     contre_appel_note, decide_par_user_id, decide_le, motif_decision, carence_fin";

fn vers_banque(r: LigneBanque) -> BanqueFournisseurDto {
    BanqueFournisseurDto {
        id: r.0,
        iban_masque: r.1,
        etat: r.2,
        rib_reference: r.3,
        propose_par_user_id: r.4,
        propose_le: r.5,
        contre_appel_le: r.6,
        contre_appel_par_user_id: r.7,
        contre_appel_note: r.8,
        decide_par_user_id: r.9,
        decide_le: r.10,
        motif_decision: r.11,
        carence_fin: r.12,
    }
}

async fn banque_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<BanqueFournisseurDto, EntDbError> {
    let r: Option<LigneBanque> =
        sqlx::query_as(&format!("SELECT {COLONNES_BANQUE} FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    r.map(vers_banque).ok_or_else(introuvable)
}

/// Doublons probables d'un fournisseur parmi les fournisseurs vivants : même SIREN, même nom normalisé, même IBAN (empreinte).
async fn doublons_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<DoublonFournisseurDto>, EntDbError> {
    let l: Vec<(Uuid, String, String, String)> = sqlx::query_as(
        "SELECT g.id, g.numero, g.raison_sociale, x.critere FROM ( \
            SELECT g.id, 'siren' AS critere FROM ent_cg_fournisseur f JOIN ent_cg_fournisseur g ON g.etablissement_id = f.etablissement_id \
                AND g.id <> f.id AND g.siren = f.siren WHERE f.etablissement_id = $1 AND f.id = $2 \
            UNION ALL \
            SELECT g.id, 'nom' FROM ent_cg_fournisseur f JOIN ent_cg_fournisseur g ON g.etablissement_id = f.etablissement_id \
                AND g.id <> f.id AND g.nom_normalise = f.nom_normalise WHERE f.etablissement_id = $1 AND f.id = $2 \
            UNION ALL \
            SELECT g.fournisseur_id, 'iban' FROM ent_cg_fournisseur_banque b JOIN ent_cg_fournisseur_banque g \
                ON g.etablissement_id = b.etablissement_id AND g.fournisseur_id <> b.fournisseur_id AND g.iban_empreinte = b.iban_empreinte \
                AND g.etat IN ('valide', 'en_attente') WHERE b.etablissement_id = $1 AND b.fournisseur_id = $2 AND b.etat IN ('valide', 'en_attente') \
         ) x JOIN ent_cg_fournisseur g ON g.etablissement_id = $1 AND g.id = x.id AND g.etat IN ('actif', 'bloque') \
         ORDER BY g.numero, x.critere",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(fournisseur_id, numero, raison_sociale, critere)| DoublonFournisseurDto {
                fournisseur_id,
                numero,
                raison_sociale,
                critere,
            },
        )
        .collect())
}

async fn contacts_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<ContactFournisseurDto>, EntDbError> {
    let l: Vec<(Uuid, String, Option<String>, Option<String>, Option<String>, bool, bool, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, nom, fonction, courriel, telephone, principal, actif, cree_le FROM ent_cg_fournisseur_contact \
          WHERE etablissement_id = $1 AND fournisseur_id = $2 ORDER BY principal DESC, nom, cree_le",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| ContactFournisseurDto {
            id: r.0,
            nom: r.1,
            fonction: r.2,
            courriel: r.3,
            telephone: r.4,
            principal: r.5,
            actif: r.6,
            cree_le: r.7,
        })
        .collect())
}

async fn vigilances_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
    jusqu_au: Option<NaiveDate>,
    aujourd_hui: NaiveDate,
) -> Result<Vec<VigilanceDto>, EntDbError> {
    // Seule la dernière attestation de chaque type compte.
    let l: Vec<(Uuid, Uuid, String, String, NaiveDate, NaiveDate, Option<String>)> = sqlx::query_as(
        "SELECT v.id, v.fournisseur_id, f.numero, v.type, v.emise_le, v.echeance, v.reference \
           FROM ent_cg_fournisseur_vigilance v JOIN ent_cg_fournisseur f ON f.etablissement_id = v.etablissement_id AND f.id = v.fournisseur_id \
          WHERE v.etablissement_id = $1 AND ($2::uuid IS NULL OR v.fournisseur_id = $2) AND f.etat IN ('actif', 'bloque') \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_fournisseur_vigilance w WHERE w.etablissement_id = v.etablissement_id \
                              AND w.fournisseur_id = v.fournisseur_id AND w.type = v.type AND (w.echeance > v.echeance \
                              OR (w.echeance = v.echeance AND w.cree_le > v.cree_le))) \
            AND ($3::date IS NULL OR v.echeance <= $3) \
          ORDER BY v.echeance, f.numero, v.type",
    )
    .bind(etab)
    .bind(id)
    .bind(jusqu_au)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| VigilanceDto {
            id: r.0,
            fournisseur_id: r.1,
            fournisseur_numero: r.2,
            type_attestation: r.3,
            emise_le: r.4,
            echeance: r.5,
            reference: r.6,
            expiree: r.5 < aujourd_hui,
        })
        .collect())
}

/// Jour civil à Paris d'un instant : calculé en base (règle 33 : le fuseau est celui de l'établissement).
pub(crate) async fn jour_paris_db(
    conn: &mut PgConnection,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE 'Europe/Paris')::date")
        .bind(instant)
        .fetch_one(conn)
        .await
        .map_err(db)
}

impl PgEnt {
    /// Exige l'un des droits (l'établissement entier).
    pub(crate) async fn cg_exiger_un(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        droits: &[Action],
    ) -> Result<(), EntDbError> {
        for a in droits {
            if self.a_action_etablissement(etab, actor, role, *a).await? {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    pub(crate) async fn lire_fournisseurs(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::FournisseursGerer,
                Action::FournisseursIbanValider,
                Action::ComptabiliteLire,
                Action::ComptabiliteParametrer,
            ],
        )
        .await
    }

    // ───────────────────────── Réglages et catégories ─────────────────────────

    /// Réglages des achats (lecture : comptabilité ou fournisseurs).
    pub async fn cg_achat_parametre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<AchatParametreDto, EntDbError> {
        self.lire_fournisseurs(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let p = parametres(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Modifie les réglages (`comptabilite.parametrer`) : seuils, tolérances, carence d'un IBAN, horizon des lots, fusion à deux personnes.
    pub async fn cg_achat_parametre_modifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ModifierAchatParametreBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AchatParametreDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let positifs = [
            b.seuil_devis_centimes,
            b.seuil_direction_centimes,
            b.seuil_lot_double_centimes,
        ];
        if positifs
            .iter()
            .flatten()
            .any(|v| *v <= 0 || *v > 100_000_000_000)
        {
            return Err(refus("seuil : de 1 centime à 1 milliard d'euros"));
        }
        if b.tolerance_ecart_centimes
            .is_some_and(|v| !(0..=100_000_000).contains(&v))
            || b.tolerance_ecart_pct_bp
                .is_some_and(|v| !(0..=5000).contains(&v))
            || b.carence_iban_jours.is_some_and(|v| !(0..=60).contains(&v))
            || b.delai_reglement_defaut_jours
                .is_some_and(|v| !(0..=120).contains(&v))
            || b.horizon_lot_jours.is_some_and(|v| !(0..=90).contains(&v))
        {
            return Err(refus("réglage hors des bornes admises"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        parametres(&mut tx, etab, entite).await?;
        sqlx::query(
            "UPDATE ent_cg_achat_parametre SET \
                seuil_devis_centimes = COALESCE($3, seuil_devis_centimes), seuil_direction_centimes = COALESCE($4, seuil_direction_centimes), \
                tolerance_ecart_centimes = COALESCE($5, tolerance_ecart_centimes), tolerance_ecart_pct_bp = COALESCE($6, tolerance_ecart_pct_bp), \
                carence_iban_jours = COALESCE($7, carence_iban_jours), delai_reglement_defaut_jours = COALESCE($8, delai_reglement_defaut_jours), \
                horizon_lot_jours = COALESCE($9, horizon_lot_jours), seuil_lot_double_centimes = COALESCE($10, seuil_lot_double_centimes), \
                fusion_deux_personnes = COALESCE($13, fusion_deux_personnes), maj_par_user_id = $11, maj_le = $12 \
              WHERE etablissement_id = $1 AND entite_id = $2",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.seuil_devis_centimes)
        .bind(b.seuil_direction_centimes)
        .bind(b.tolerance_ecart_centimes)
        .bind(b.tolerance_ecart_pct_bp)
        .bind(b.carence_iban_jours)
        .bind(b.delai_reglement_defaut_jours)
        .bind(b.horizon_lot_jours)
        .bind(b.seuil_lot_double_centimes)
        .bind(actor)
        .bind(maintenant)
        .bind(b.fusion_deux_personnes)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "achat_parametre_modifie",
            None,
            None,
            maintenant,
        )
        .await?;
        let p = parametres(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Catégories d'achat de l'entité.
    /// Lecture : fournisseurs ou comptabilité, et aussi qui demande, valide ou commande (une demande d'achat se range dans une catégorie).
    pub async fn cg_categories_achat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CategorieAchatDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::FournisseursGerer,
                Action::FournisseursIbanValider,
                Action::ComptabiliteLire,
                Action::ComptabiliteParametrer,
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::AchatsCommander,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l = categories(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Crée une catégorie d'achat (`fournisseurs.gerer`) : son compte est un compte actif de charge (6) ou d'immobilisation (2).
    pub async fn cg_creer_categorie_achat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerCategorieAchatBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CategorieAchatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let code = b.code.trim();
        if code.len() < 2
            || code.len() > 20
            || !code
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(refus("code : 2 à 20 majuscules, chiffres ou _"));
        }
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(refus("libellé : 1 à 120 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let c = creer_categorie(
            &mut tx,
            etab,
            entite,
            actor,
            code,
            libelle,
            b.compte_numero.trim(),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Installe les catégories livrées (idempotent : celles qui existent déjà, ou dont le compte manque au plan, sont laissées).
    pub async fn cg_initialiser_categories_achat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<CategorieAchatDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        for (code, libelle, compte) in CATEGORIES_LIVREES {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_cg_categorie_achat WHERE etablissement_id = $1 AND entite_id = $2 AND code = $3)",
            )
            .bind(etab)
            .bind(entite)
            .bind(code)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let compte_ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif)",
            )
            .bind(etab)
            .bind(entite)
            .bind(compte)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe && compte_ok {
                creer_categorie(
                    &mut tx, etab, entite, actor, code, libelle, compte, maintenant,
                )
                .await?;
            }
        }
        let l = categories(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Désactive une catégorie (`fournisseurs.gerer`) : elle ne se propose plus, les fournisseurs et factures qui la portent la gardent.
    pub async fn cg_desactiver_categorie_achat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_cg_categorie_achat SET actif = false WHERE etablissement_id = $1 AND id = $2 AND actif")
            .bind(etab)
            .bind(id)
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
            "categorie_achat_desactivee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────────────────── Fiches ─────────────────────────

    /// Crée un fournisseur (`fournisseurs.gerer`) et son tiers. Un doublon probable (même SIREN, même nom) est refusé tant que la
    /// personne n'a pas confirmé (`ignorer_doublon`) : la fusion est un autre geste.
    pub async fn cg_creer_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerFournisseurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FournisseurDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let nom = b.raison_sociale.trim();
        if nom.is_empty() || nom.chars().count() > 160 {
            return Err(refus("raison sociale : 1 à 160 caractères"));
        }
        let siren = b
            .siren
            .as_deref()
            .map(|s| s.split_whitespace().collect::<String>())
            .filter(|s| !s.is_empty());
        let siret = b
            .siret
            .as_deref()
            .map(|s| s.split_whitespace().collect::<String>())
            .filter(|s| !s.is_empty());
        if siren.as_deref().is_some_and(|s| !siren_valide(s)) {
            return Err(refus("SIREN : neuf chiffres, clé de contrôle fausse"));
        }
        if siret.as_deref().is_some_and(|s| !siret_valide(s)) {
            return Err(refus("SIRET : quatorze chiffres, clé de contrôle fausse"));
        }
        if let (Some(a), Some(s)) = (&siren, &siret) {
            if !s.starts_with(a.as_str()) {
                return Err(refus("le SIRET commence par le SIREN"));
            }
        }
        let siren = siren.or_else(|| siret.as_ref().map(|s| s[..9].to_string()));
        let tva = b
            .tva_intracom
            .as_deref()
            .map(|s| s.split_whitespace().collect::<String>().to_uppercase())
            .filter(|s| !s.is_empty());
        if tva.as_deref().is_some_and(|t| {
            t.len() < 4
                || t.len() > 14
                || !t.chars().all(|c| c.is_ascii_alphanumeric())
                || !t[..2].chars().all(|c| c.is_ascii_uppercase())
        }) {
            return Err(refus(
                "numéro de TVA intracommunautaire : deux lettres de pays puis 2 à 12 caractères",
            ));
        }
        let pays = b
            .pays
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("FR")
            .to_uppercase();
        if pays.len() != 2 || !pays.chars().all(|c| c.is_ascii_uppercase()) {
            return Err(refus("pays : code à deux lettres"));
        }
        let courriel = b
            .courriel
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if courriel.is_some_and(|c| !courriel_valide(c)) {
            return Err(refus("courriel invalide"));
        }
        let telephone = b
            .telephone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(telephone_normalise)
            .transpose()?;
        let adresse = texte_opt(&b.adresse, 200, "adresse")?;
        let cp = texte_opt(&b.code_postal, 12, "code postal")?;
        let ville = texte_opt(&b.ville, 80, "ville")?;
        if b.delai_reglement_jours
            .is_some_and(|d| !(0..=120).contains(&d))
        {
            return Err(refus("délai de règlement : de 0 à 120 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let normalise = normaliser_nom(nom);
        if normalise.is_empty() {
            return Err(refus("raison sociale : au moins une lettre ou un chiffre"));
        }
        if !b.ignorer_doublon {
            let doublon: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND entite_id = $2 AND etat IN ('actif', 'bloque') \
                                AND (nom_normalise = $3 OR ($4::text IS NOT NULL AND siren = $4)))",
            )
            .bind(etab)
            .bind(entite)
            .bind(&normalise)
            .bind(&siren)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if doublon {
                return Err(conflit(
                    "doublon probable : un fournisseur de même nom ou de même SIREN existe (confirmer pour créer quand même)",
                ));
            }
        }
        let categorie: Option<Uuid> = match b
            .categorie_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(code) => Some(categorie_par_code(&mut tx, etab, entite, code).await?),
        };
        let params = parametres(&mut tx, etab, entite).await?;
        let delai = b
            .delai_reglement_jours
            .unwrap_or(params.delai_reglement_defaut_jours);
        // Tiers « fournisseur » du moteur d'écritures (compte collectif 401000).
        let collectif: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = '401000' AND actif AND nature = 'tiers_collectif'",
        )
        .bind(etab)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let collectif = collectif
            .ok_or_else(|| conflit("compte collectif 401000 absent ou inactif du plan"))?;
        let n = compteur(&mut tx, etab, entite, "tiers:F").await?;
        let numero = format!("F{n:06}");
        let tiers = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_tiers (id, etablissement_id, entite_id, numero, type, compte_collectif_id, cree_le) \
             VALUES ($1, $2, $3, $4, 'fournisseur', $5, $6)",
        )
        .bind(tiers)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(collectif)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_fournisseur (id, etablissement_id, entite_id, tiers_id, numero, raison_sociale, nom_normalise, siren, siret, \
                tva_intracom, adresse, code_postal, ville, pays, courriel, telephone, delai_reglement_jours, fin_de_mois, categorie_id, \
                cree_par_user_id, cree_le, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21, $21)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(tiers)
        .bind(&numero)
        .bind(nom)
        .bind(&normalise)
        .bind(&siren)
        .bind(&siret)
        .bind(&tva)
        .bind(&adresse)
        .bind(&cp)
        .bind(&ville)
        .bind(&pays)
        .bind(courriel)
        .bind(&telephone)
        .bind(delai)
        .bind(b.fin_de_mois)
        .bind(categorie)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_cree",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Modifie la fiche (`fournisseurs.gerer`) ; jamais les coordonnées bancaires (elles ont leur circuit).
    pub async fn cg_modifier_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ModifierFournisseurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FournisseurDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let actuel: Option<(String, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, Option<String>, i32, bool, Option<Uuid>, String)> =
            sqlx::query_as(
                "SELECT raison_sociale, siren, siret, tva_intracom, adresse, code_postal, ville, courriel, telephone, delai_reglement_jours, \
                        fin_de_mois, categorie_id, etat FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
            )
            .bind(etab)
            .bind(id)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let a = actuel.ok_or_else(introuvable)?;
        if a.12 == "fusionne" || a.12 == "archive" {
            return Err(conflit(
                "fournisseur archivé ou fusionné : la fiche ne change plus",
            ));
        }
        let efface = |v: &Option<String>, courant: &Option<String>| -> Option<String> {
            match v {
                None => courant.clone(),
                Some(s) if s.trim().is_empty() => None,
                Some(s) => Some(s.trim().to_string()),
            }
        };
        let nom = match b.raison_sociale.as_deref().map(str::trim) {
            None => a.0.clone(),
            Some(s) if s.is_empty() || s.chars().count() > 160 => {
                return Err(refus("raison sociale : 1 à 160 caractères"))
            }
            Some(s) => s.to_string(),
        };
        let siren = efface(&b.siren, &a.1).map(|s| s.split_whitespace().collect::<String>());
        let siret = efface(&b.siret, &a.2).map(|s| s.split_whitespace().collect::<String>());
        if siren.as_deref().is_some_and(|s| !siren_valide(s)) {
            return Err(refus("SIREN : neuf chiffres, clé de contrôle fausse"));
        }
        if siret.as_deref().is_some_and(|s| !siret_valide(s)) {
            return Err(refus("SIRET : quatorze chiffres, clé de contrôle fausse"));
        }
        if let (Some(x), Some(y)) = (&siren, &siret) {
            if !y.starts_with(x.as_str()) {
                return Err(refus("le SIRET commence par le SIREN"));
            }
        }
        let tva = efface(&b.tva_intracom, &a.3)
            .map(|s| s.split_whitespace().collect::<String>().to_uppercase());
        if tva.as_deref().is_some_and(|t| {
            t.len() < 4
                || t.len() > 14
                || !t.chars().all(|c| c.is_ascii_alphanumeric())
                || !t[..2].chars().all(|c| c.is_ascii_uppercase())
        }) {
            return Err(refus(
                "numéro de TVA intracommunautaire : deux lettres de pays puis 2 à 12 caractères",
            ));
        }
        let adresse = efface(&b.adresse, &a.4);
        let cp = efface(&b.code_postal, &a.5);
        let ville = efface(&b.ville, &a.6);
        if adresse.as_deref().is_some_and(|s| s.chars().count() > 200)
            || cp.as_deref().is_some_and(|s| s.chars().count() > 12)
            || ville.as_deref().is_some_and(|s| s.chars().count() > 80)
        {
            return Err(refus("adresse, code postal ou ville trop long"));
        }
        let courriel = efface(&b.courriel, &a.7);
        if courriel.as_deref().is_some_and(|c| !courriel_valide(c)) {
            return Err(refus("courriel invalide"));
        }
        let telephone = efface(&b.telephone, &a.8)
            .map(|t| telephone_normalise(&t))
            .transpose()?;
        let delai = b.delai_reglement_jours.unwrap_or(a.9);
        if !(0..=120).contains(&delai) {
            return Err(refus("délai de règlement : de 0 à 120 jours"));
        }
        let categorie = match b.categorie_code.as_deref().map(str::trim) {
            None => a.11,
            Some("") => None,
            Some(code) => Some(categorie_par_code(&mut tx, etab, entite, code).await?),
        };
        sqlx::query(
            "UPDATE ent_cg_fournisseur SET raison_sociale = $3, nom_normalise = $4, siren = $5, siret = $6, tva_intracom = $7, adresse = $8, \
                code_postal = $9, ville = $10, courriel = $11, telephone = $12, delai_reglement_jours = $13, fin_de_mois = $14, \
                categorie_id = $15, maj_le = $16 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&nom)
        .bind(normaliser_nom(&nom))
        .bind(&siren)
        .bind(&siret)
        .bind(&tva)
        .bind(&adresse)
        .bind(&cp)
        .bind(&ville)
        .bind(&courriel)
        .bind(&telephone)
        .bind(delai)
        .bind(b.fin_de_mois.unwrap_or(a.10))
        .bind(categorie)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_modifie",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Fournisseurs actifs, nom et référence seulement, pour choisir un fournisseur (contrat, commande) : ouvert à qui commande ou
    /// demande des achats, sans coordonnées, banque ni montants.
    pub async fn cg_fournisseurs_choix_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<FournisseurChoixDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsCommander,
                Action::AchatsDemander,
                Action::FournisseursGerer,
                Action::FournisseursIbanValider,
                Action::ComptabiliteLire,
                Action::ComptabiliteParametrer,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, numero, raison_sociale FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND etat = 'actif' ORDER BY numero LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, numero, raison_sociale)| FournisseurChoixDto {
                id,
                numero,
                raison_sociale,
            })
            .collect())
    }

    /// Fournisseurs (filtre par état et recherche sur le nom, le numéro ou le SIREN).
    pub async fn cg_fournisseurs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreFournisseurs,
    ) -> Result<Vec<FournisseurDto>, EntDbError> {
        self.lire_fournisseurs(etab, actor, role).await?;
        if f.etat
            .as_deref()
            .is_some_and(|e| !["actif", "bloque", "archive", "fusionne"].contains(&e))
        {
            return Err(refus("état inconnu"));
        }
        let q =
            f.q.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("%{}%", s.to_lowercase().replace(['%', '_'], "")));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneFournisseur> = sqlx::query_as(&format!(
            "SELECT {COLONNES_FOURNISSEUR} {SOURCE_FOURNISSEUR} WHERE f.etablissement_id = $1 AND ($2::text IS NULL OR f.etat = $2) \
               AND ($3::text IS NULL OR f.nom_normalise LIKE $3 OR lower(f.numero) LIKE $3 OR f.siren LIKE $3) \
             ORDER BY f.numero LIMIT 500"
        ))
        .bind(etab)
        .bind(&f.etat)
        .bind(q)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vers_fournisseur).collect())
    }

    /// Fiche complète d'un fournisseur.
    pub async fn cg_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<FournisseurDetailDto, EntDbError> {
        self.lire_fournisseurs(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = detail(&mut tx, etab, id, Utc::now()).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Bloque un fournisseur (`fournisseurs.gerer`) : plus de nouvelle commande, paiements retenus (motif obligatoire).
    pub async fn cg_bloquer_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FournisseurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(refus("motif : 1 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_fournisseur SET etat = 'bloque', bloque_motif = $3, bloque_par_user_id = $4, bloque_le = $5, maj_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'actif'",
        )
        .bind(etab)
        .bind(id)
        .bind(motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("fournisseur inconnu ou non actif"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_bloque",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = fournisseur_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Lève le blocage (`fournisseurs.gerer`), par une autre personne que celle qui l'a posé (R-CG23).
    pub async fn cg_debloquer_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FournisseurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let par: Option<Option<Uuid>> = sqlx::query_scalar(
            "SELECT bloque_par_user_id FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2 AND etat = 'bloque' FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let par = par.ok_or_else(|| conflit("fournisseur inconnu ou non bloqué"))?;
        if crate::individu::meme_individu_opt(&mut tx, etab, par, actor).await? {
            return Err(conflit(
                "le blocage se lève par une autre personne que celle qui l'a posé",
            ));
        }
        sqlx::query(
            "UPDATE ent_cg_fournisseur SET etat = 'actif', bloque_motif = NULL, bloque_par_user_id = NULL, bloque_le = NULL, maj_le = $3 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_debloque",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = fournisseur_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Archive un fournisseur sans mouvement en cours (`fournisseurs.gerer`).
    pub async fn cg_archiver_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FournisseurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_cg_fournisseur SET etat = 'archive', maj_le = $3 WHERE etablissement_id = $1 AND id = $2 AND etat IN ('actif', 'bloque')")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(conflit("fournisseur inconnu, archivé ou fusionné"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_archive",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = fournisseur_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Fournisseurs qui se ressemblent (même SIREN, même nom ou même IBAN), un couple par ligne, pour décider d'une fusion.
    pub async fn cg_fournisseurs_doublons_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<(DoublonFournisseurDto, DoublonFournisseurDto)>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, Uuid, String, String, String)> = sqlx::query_as(
            "SELECT a.id, a.numero, a.raison_sociale, b.id, b.numero, b.raison_sociale, x.critere FROM ( \
                SELECT f.id AS a, g.id AS b, 'siren' AS critere FROM ent_cg_fournisseur f JOIN ent_cg_fournisseur g \
                    ON g.etablissement_id = f.etablissement_id AND g.id > f.id AND g.siren = f.siren WHERE f.etablissement_id = $1 \
                UNION SELECT f.id, g.id, 'nom' FROM ent_cg_fournisseur f JOIN ent_cg_fournisseur g \
                    ON g.etablissement_id = f.etablissement_id AND g.id > f.id AND g.nom_normalise = f.nom_normalise WHERE f.etablissement_id = $1 \
                UNION SELECT LEAST(p.fournisseur_id, q.fournisseur_id), GREATEST(p.fournisseur_id, q.fournisseur_id), 'iban' \
                    FROM ent_cg_fournisseur_banque p JOIN ent_cg_fournisseur_banque q ON q.etablissement_id = p.etablissement_id \
                    AND q.fournisseur_id > p.fournisseur_id AND q.iban_empreinte = p.iban_empreinte AND q.etat IN ('valide', 'en_attente') \
                    WHERE p.etablissement_id = $1 AND p.etat IN ('valide', 'en_attente') \
             ) x JOIN ent_cg_fournisseur a ON a.etablissement_id = $1 AND a.id = x.a AND a.etat IN ('actif', 'bloque') \
               JOIN ent_cg_fournisseur b ON b.etablissement_id = $1 AND b.id = x.b AND b.etat IN ('actif', 'bloque') \
             ORDER BY a.numero, b.numero, x.critere",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| {
                (
                    DoublonFournisseurDto {
                        fournisseur_id: r.0,
                        numero: r.1,
                        raison_sociale: r.2,
                        critere: r.6.clone(),
                    },
                    DoublonFournisseurDto {
                        fournisseur_id: r.3,
                        numero: r.4,
                        raison_sociale: r.5,
                        critere: r.6,
                    },
                )
            })
            .collect())
    }

    // ───────────────────────── Contacts ─────────────────────────

    /// Ajoute un contact (`fournisseurs.gerer`). Son téléphone sert de numéro « déjà connu » aux contre-appels des IBAN proposés après lui.
    pub async fn cg_ajouter_contact_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fournisseur: Uuid,
        b: &AjouterContactBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ContactFournisseurDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let nom = b.nom.trim();
        if nom.is_empty() || nom.chars().count() > 120 {
            return Err(refus("nom du contact : 1 à 120 caractères"));
        }
        let fonction = b
            .fonction
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if fonction.is_some_and(|s| s.chars().count() > 80) {
            return Err(refus("fonction : 80 caractères au plus"));
        }
        let courriel = b
            .courriel
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if courriel.is_some_and(|c| !courriel_valide(c)) {
            return Err(refus("courriel invalide"));
        }
        let telephone = b
            .telephone
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(telephone_normalise)
            .transpose()?;
        if courriel.is_none() && telephone.is_none() {
            return Err(refus("un contact a un courriel ou un téléphone"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(fournisseur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("archive" | "fusionne") => return Err(conflit("fournisseur archivé ou fusionné")),
            Some(_) => {}
        }
        let nb: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_fournisseur_contact WHERE etablissement_id = $1 AND fournisseur_id = $2 AND actif",
        )
        .bind(etab)
        .bind(fournisseur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if nb >= 30 {
            return Err(conflit("30 contacts actifs au plus par fournisseur"));
        }
        if b.principal {
            sqlx::query("UPDATE ent_cg_fournisseur_contact SET principal = false WHERE etablissement_id = $1 AND fournisseur_id = $2")
                .bind(etab)
                .bind(fournisseur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query(
            "INSERT INTO ent_cg_fournisseur_contact (id, etablissement_id, fournisseur_id, nom, fonction, courriel, telephone, principal, \
                cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(fournisseur)
        .bind(nom)
        .bind(fonction)
        .bind(courriel)
        .bind(&telephone)
        .bind(b.principal)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "fournisseur_contact_ajoute",
            Some(fournisseur),
            None,
            maintenant,
        )
        .await?;
        let l = contacts_de(&mut tx, etab, fournisseur).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Retire un contact de la liste (désactivation : il reste une preuve des contre-appels passés).
    pub async fn cg_retirer_contact_fournisseur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fournisseur: Uuid,
        contact: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ContactFournisseurDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_fournisseur_contact SET actif = false, principal = false WHERE etablissement_id = $1 AND fournisseur_id = $2 AND id = $3 AND actif",
        )
        .bind(etab)
        .bind(fournisseur)
        .bind(contact)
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
            "fournisseur_contact_retire",
            Some(fournisseur),
            None,
            maintenant,
        )
        .await?;
        let l = contacts_de(&mut tx, etab, fournisseur).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    // ───────────────────────── Vigilance ─────────────────────────

    /// Saisit une attestation (`fournisseurs.gerer`) ; la dernière de chaque type fait foi.
    pub async fn cg_saisir_vigilance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fournisseur: Uuid,
        b: &SaisirVigilanceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<VigilanceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        if !["urssaf", "fiscale", "kbis", "assurance", "autre"]
            .contains(&b.type_attestation.as_str())
        {
            return Err(refus("type d'attestation inconnu"));
        }
        if b.echeance < b.emise_le {
            return Err(refus("l'échéance ne précède pas l'émission"));
        }
        let reference = b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if reference.is_some_and(|s| s.chars().count() > 160) {
            return Err(refus("référence : 160 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2 AND etat IN ('actif', 'bloque') FOR SHARE)",
        )
        .bind(etab)
        .bind(fournisseur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        sqlx::query(
            "INSERT INTO ent_cg_fournisseur_vigilance (id, etablissement_id, fournisseur_id, type, emise_le, echeance, reference, saisi_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(fournisseur)
        .bind(&b.type_attestation)
        .bind(b.emise_le)
        .bind(b.echeance)
        .bind(reference)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "vigilance_fournisseur_saisie",
            Some(fournisseur),
            None,
            maintenant,
        )
        .await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let l = vigilances_de(&mut tx, etab, Some(fournisseur), None, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Attestations échues ou qui échoient dans `dans_jours` jours (tâche de la comptabilité), tous fournisseurs.
    pub async fn cg_vigilances_a_echoir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dans_jours: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<VigilanceDto>, EntDbError> {
        self.lire_fournisseurs(etab, actor, role).await?;
        if !(0..=365).contains(&dans_jours) {
            return Err(refus("horizon : de 0 à 365 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let l = vigilances_de(
            &mut tx,
            etab,
            None,
            Some(jour + chrono::Duration::days(dans_jours)),
            jour,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    // ───────────────────────── Coordonnées bancaires (R-CG26) ─────────────────────────

    /// Propose un IBAN (`fournisseurs.gerer`). Il est scellé ; l'ancienne proposition en attente est remplacée ; l'IBAN encore valide
    /// reste celui des paiements jusqu'à la décision. Alerte si l'IBAN est déjà connu chez un autre fournisseur.
    pub async fn cg_proposer_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        fournisseur: Uuid,
        b: &ProposerIbanBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PropositionIbanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let iban = iban_valide(&b.iban).map_err(refus)?;
        let titulaire = b.titulaire.trim();
        if titulaire.is_empty() || titulaire.chars().count() > 140 {
            return Err(refus("titulaire du compte : 1 à 140 caractères"));
        }
        let bic = b
            .bic
            .as_deref()
            .map(|s| s.split_whitespace().collect::<String>().to_uppercase())
            .filter(|s| !s.is_empty());
        if bic.as_deref().is_some_and(|s| {
            !(s.len() == 8 || s.len() == 11) || !s.chars().all(|c| c.is_ascii_alphanumeric())
        }) {
            return Err(refus("BIC : 8 ou 11 caractères"));
        }
        let rib = b
            .rib_reference
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if rib.is_some_and(|s| s.chars().count() > 160) {
            return Err(refus("référence du RIB : 160 caractères au plus"));
        }
        let empreinte =
            ent_auth::SecretBox::from_env()?.hmac_hex("fournisseur-iban-v1", iban.as_bytes())?;
        let id = Uuid::new_v4();
        let c = coffre();
        let iban_s = c
            .sceller(T_BANQUE, "iban_chiffre", id, &iban)
            .map_err(EntDbError::Domain)?;
        let bic_s = bic
            .as_deref()
            .map(|v| c.sceller(T_BANQUE, "bic_chiffre", id, v))
            .transpose()
            .map_err(EntDbError::Domain)?;
        let titulaire_s = c
            .sceller(T_BANQUE, "titulaire_chiffre", id, titulaire)
            .map_err(EntDbError::Domain)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> =
            sqlx::query_scalar("SELECT etat FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(fournisseur)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        match etat.as_deref() {
            None => return Err(introuvable()),
            Some("archive" | "fusionne") => return Err(conflit("fournisseur archivé ou fusionné")),
            Some(_) => {}
        }
        let meme: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND iban_empreinte = $3 \
                            AND etat = 'valide')",
        )
        .bind(etab)
        .bind(fournisseur)
        .bind(&empreinte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if meme {
            return Err(conflit("cet IBAN est déjà l'IBAN validé de ce fournisseur"));
        }
        sqlx::query(
            "UPDATE ent_cg_fournisseur_banque SET etat = 'remplace', decide_le = $3 WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'en_attente'",
        )
        .bind(etab)
        .bind(fournisseur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cg_fournisseur_banque (id, etablissement_id, fournisseur_id, iban_chiffre, bic_chiffre, titulaire_chiffre, iban_masque, \
                iban_empreinte, rib_reference, propose_par_user_id, propose_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(fournisseur)
        .bind(&iban_s)
        .bind(&bic_s)
        .bind(&titulaire_s)
        .bind(iban_masque(&iban))
        .bind(&empreinte)
        .bind(rib)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut alertes = Vec::new();
        let ailleurs: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT b.fournisseur_id) FROM ent_cg_fournisseur_banque b JOIN ent_cg_fournisseur f \
                ON f.etablissement_id = b.etablissement_id AND f.id = b.fournisseur_id AND f.etat IN ('actif', 'bloque') \
              WHERE b.etablissement_id = $1 AND b.fournisseur_id <> $2 AND b.iban_empreinte = $3 AND b.etat IN ('valide', 'en_attente')",
        )
        .bind(etab)
        .bind(fournisseur)
        .bind(&empreinte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ailleurs > 0 {
            alertes.push("iban_deja_connu_chez_un_autre_fournisseur".to_string());
        }
        let valide: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'valide')",
        )
        .bind(etab)
        .bind(fournisseur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if valide {
            alertes.push("changement_d_iban_paiements_suspendus_jusqu_a_la_decision".to_string());
        }
        if self
            .cg_alerte_collision_conn(&mut tx, etab, id, &iban)
            .await?
        {
            alertes.push("iban_connu_chez_un_salarie_ou_un_payeur".to_string());
        }
        geste(
            &mut tx,
            etab,
            actor,
            "iban_fournisseur_propose",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = banque_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(PropositionIbanDto {
            banque: dto,
            alertes,
        })
    }

    /// Consigne le contre-appel (`fournisseurs.gerer`) : le numéro appelé est celui d'un contact **enregistré avant** la proposition
    /// (jamais le numéro du courrier qui annonce le changement) ; qui, quand et quel numéro sont consignés.
    pub async fn cg_contre_appel_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        banque: Uuid,
        b: &ContreAppelBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BanqueFournisseurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursGerer)
            .await?;
        let numero = telephone_normalise(&b.numero)?;
        let note = b.note.trim();
        if note.is_empty() || note.chars().count() > 300 {
            return Err(refus("compte rendu du contre-appel : 1 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT fournisseur_id, propose_le, etat FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(banque)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (fournisseur, propose_le, etat) = l.ok_or_else(introuvable)?;
        if etat != "en_attente" {
            return Err(conflit("seul un IBAN en attente se contre-appelle"));
        }
        let connu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_fournisseur_contact WHERE etablissement_id = $1 AND fournisseur_id = $2 AND telephone = $3 \
                            AND actif AND cree_le < $4)",
        )
        .bind(etab)
        .bind(fournisseur)
        .bind(&numero)
        .bind(propose_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !connu {
            return Err(conflit("le contre-appel se fait à un numéro déjà connu : celui d'un contact enregistré avant la proposition"));
        }
        sqlx::query(
            "UPDATE ent_cg_fournisseur_banque SET contre_appel_numero = $3, contre_appel_le = $4, contre_appel_par_user_id = $5, contre_appel_note = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(banque)
        .bind(&numero)
        .bind(maintenant)
        .bind(actor)
        .bind(note)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "iban_fournisseur_contre_appel",
            Some(banque),
            None,
            maintenant,
        )
        .await?;
        let dto = banque_dto(&mut tx, etab, banque).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Valide l'IBAN (`fournisseurs.iban.valider`) : une AUTRE personne que le proposant, contre-appel consigné. Il remplace l'IBAN
    /// précédent et ne sert à payer qu'à la fin de la carence.
    pub async fn cg_valider_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        banque: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<BanqueFournisseurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursIbanValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l: Option<(Uuid, String, Uuid, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT fournisseur_id, etat, propose_par_user_id, contre_appel_le FROM ent_cg_fournisseur_banque \
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(banque)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (fournisseur, etat, propose_par, contre_appel) = l.ok_or_else(introuvable)?;
        if etat != "en_attente" {
            return Err(conflit("seul un IBAN en attente se valide"));
        }
        if crate::individu::meme_individu(&mut tx, etab, propose_par, actor).await? {
            return Err(conflit(
                "l'IBAN se valide par une autre personne que celle qui l'a proposé (R-CG23)",
            ));
        }
        if contre_appel.is_none() {
            return Err(conflit(
                "contre-appel à consigner avant la validation (R-CG26)",
            ));
        }
        let p = parametres(&mut tx, etab, entite).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        sqlx::query(
            "UPDATE ent_cg_fournisseur_banque SET etat = 'remplace', decide_le = COALESCE(decide_le, $3) \
              WHERE etablissement_id = $1 AND fournisseur_id = $2 AND etat = 'valide'",
        )
        .bind(etab)
        .bind(fournisseur)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_cg_fournisseur_banque SET etat = 'valide', decide_par_user_id = $3, decide_le = $4, carence_fin = $5 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(banque)
        .bind(actor)
        .bind(maintenant)
        .bind(jour + chrono::Duration::days(i64::from(p.carence_iban_jours)))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "iban_fournisseur_valide",
            Some(banque),
            None,
            maintenant,
        )
        .await?;
        let dto = banque_dto(&mut tx, etab, banque).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Refuse l'IBAN proposé (`fournisseurs.iban.valider`) avec un motif ; l'IBAN validé, s'il existe, reste celui des paiements.
    pub async fn cg_refuser_iban_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        banque: Uuid,
        b: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BanqueFournisseurDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FournisseursIbanValider)
            .await?;
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(refus("motif : 1 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_fournisseur_banque SET etat = 'refuse', decide_par_user_id = $3, decide_le = $4, motif_decision = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_attente'",
        )
        .bind(etab)
        .bind(banque)
        .bind(actor)
        .bind(maintenant)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("seul un IBAN en attente se refuse"));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "iban_fournisseur_refuse",
            Some(banque),
            None,
            maintenant,
        )
        .await?;
        let dto = banque_dto(&mut tx, etab, banque).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}

/// Coordonnées payables d'un fournisseur à un jour donné : fournisseur actif, IBAN validé, carence écoulée. Sert au fichier de virement
/// (clair, jamais journalisé ici) ; l'appelant journalise l'usage.
#[allow(dead_code)] // consommé par le fichier de virement (CG7a)
pub(crate) struct IbanPayable {
    pub banque_id: Uuid,
    pub iban: String,
    pub bic: Option<String>,
    pub titulaire: String,
    pub empreinte: String,
    pub propose_par: Uuid,
    pub decide_par: Uuid,
}

#[allow(dead_code)] // consommé par le fichier de virement (CG7a)
pub(crate) async fn iban_payable(
    conn: &mut PgConnection,
    etab: Uuid,
    fournisseur: Uuid,
    jour: NaiveDate,
) -> Result<Option<IbanPayable>, EntDbError> {
    let l: Option<(Uuid, String, Option<String>, String, String, Uuid, Uuid)> = sqlx::query_as(
        "SELECT b.id, b.iban_chiffre, b.bic_chiffre, b.titulaire_chiffre, b.iban_empreinte, b.propose_par_user_id, b.decide_par_user_id \
           FROM ent_cg_fournisseur_banque b JOIN ent_cg_fournisseur f ON f.etablissement_id = b.etablissement_id AND f.id = b.fournisseur_id \
          WHERE b.etablissement_id = $1 AND b.fournisseur_id = $2 AND b.etat = 'valide' AND f.etat = 'actif' AND b.carence_fin <= $3",
    )
    .bind(etab)
    .bind(fournisseur)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let Some((id, iban_s, bic_s, titulaire_s, empreinte, propose_par, decide_par)) = l else {
        return Ok(None);
    };
    let c = coffre();
    Ok(Some(IbanPayable {
        banque_id: id,
        iban: c
            .ouvrir(T_BANQUE, "iban_chiffre", id, &iban_s)
            .map_err(EntDbError::Domain)?,
        bic: bic_s
            .map(|s| c.ouvrir(T_BANQUE, "bic_chiffre", id, &s))
            .transpose()
            .map_err(EntDbError::Domain)?,
        titulaire: c
            .ouvrir(T_BANQUE, "titulaire_chiffre", id, &titulaire_s)
            .map_err(EntDbError::Domain)?,
        empreinte,
        propose_par,
        decide_par,
    }))
}

async fn detail(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<FournisseurDetailDto, EntDbError> {
    let fournisseur = fournisseur_dto(conn, etab, id).await?;
    let contacts = contacts_de(conn, etab, id).await?;
    let banques: Vec<LigneBanque> = sqlx::query_as(&format!(
        "SELECT {COLONNES_BANQUE} FROM ent_cg_fournisseur_banque WHERE etablissement_id = $1 AND fournisseur_id = $2 ORDER BY propose_le DESC, id"
    ))
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let jour = jour_paris_db(conn, maintenant).await?;
    let vigilances = vigilances_de(conn, etab, Some(id), None, jour).await?;
    let doublons = doublons_de(conn, etab, id).await?;
    Ok(FournisseurDetailDto {
        fournisseur,
        contacts,
        banques: banques.into_iter().map(vers_banque).collect(),
        vigilances,
        doublons,
    })
}

async fn categories(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
) -> Result<Vec<CategorieAchatDto>, EntDbError> {
    let l: Vec<(Uuid, String, String, String, bool)> = sqlx::query_as(
        "SELECT k.id, k.code, k.libelle, c.numero, k.actif FROM ent_cg_categorie_achat k \
           JOIN ent_cg_compte c ON c.etablissement_id = k.etablissement_id AND c.id = k.compte_id \
          WHERE k.etablissement_id = $1 AND k.entite_id = $2 ORDER BY k.code",
    )
    .bind(etab)
    .bind(entite)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| CategorieAchatDto {
            id: r.0,
            code: r.1,
            libelle: r.2,
            immobilisation: r.3.starts_with('2'),
            compte_numero: r.3,
            actif: r.4,
        })
        .collect())
}

#[allow(clippy::too_many_arguments)]
async fn creer_categorie(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    actor: Uuid,
    code: &str,
    libelle: &str,
    compte_numero: &str,
    maintenant: DateTime<Utc>,
) -> Result<CategorieAchatDto, EntDbError> {
    let compte: Option<(Uuid, i16)> =
        sqlx::query_as("SELECT id, classe FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif")
            .bind(etab)
            .bind(entite)
            .bind(compte_numero)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let (compte, classe) = compte.ok_or_else(|| refus("compte inconnu ou inactif"))?;
    if classe != 6 && classe != 2 {
        return Err(refus(
            "une catégorie d'achat pointe un compte de charge (6) ou d'immobilisation (2)",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_categorie_achat (id, etablissement_id, entite_id, code, libelle, compte_id, cree_par_user_id, cree_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(code)
    .bind(libelle)
    .bind(compte)
    .bind(actor)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(|e| if unique(&e) { conflit("ce code de catégorie existe déjà") } else { db(e) })?;
    geste(
        conn,
        etab,
        actor,
        "categorie_achat_creee",
        Some(id),
        None,
        maintenant,
    )
    .await?;
    Ok(CategorieAchatDto {
        id,
        code: code.into(),
        libelle: libelle.into(),
        compte_numero: compte_numero.into(),
        immobilisation: classe == 2,
        actif: true,
    })
}

pub(crate) async fn categorie_par_code(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    code: &str,
) -> Result<Uuid, EntDbError> {
    let id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM ent_cg_categorie_achat WHERE etablissement_id = $1 AND entite_id = $2 AND code = $3 AND actif")
            .bind(etab)
            .bind(entite)
            .bind(code)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    id.ok_or_else(|| refus("catégorie d'achat inconnue ou désactivée"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siren_et_siret_luhn() {
        assert!(siren_valide("732829320"));
        assert!(!siren_valide("732829321"));
        assert!(!siren_valide("12345678"));
        assert!(siret_valide("73282932000074"));
        assert!(!siret_valide("73282932000075"));
    }

    #[test]
    fn noms_normalises() {
        assert_eq!(
            normaliser_nom("Papeterie  Éco-Plus S.A.R.L."),
            "papeterieecoplussarl"
        );
        assert_eq!(
            normaliser_nom("PAPETERIE ÉCO PLUS SARL"),
            normaliser_nom("papeterie eco plus sarl")
        );
    }

    #[test]
    fn telephone_normalise_refuse_le_vide_et_le_trop_court() {
        assert_eq!(telephone_normalise("02 35 12 34 56").unwrap(), "0235123456");
        assert_eq!(
            telephone_normalise("+33 2 35 12 34 56").unwrap(),
            "+33235123456"
        );
        assert!(telephone_normalise("12").is_err());
    }
}
