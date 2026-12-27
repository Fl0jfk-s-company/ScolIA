//! Socle 9, lot X2b : mémoire de la source et différence à trois voies pour le tableur des élèves. On compare ce que le
//! fichier disait la dernière fois (empreinte), ce que ScolIA contient et ce que le fichier dit maintenant. Rien n'est
//! jamais modifié sur la fiche : les écarts sont montrés, la correction se fait sur la fiche ou dans le tableur.

use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use ent_echanges::differences::{classer, Action as Suite, Classe, Entrant, Val};
use ent_echanges::memoire_source::{empreinte_champ, ChampSource, Normalisation, VERSION_CLE, VERSION_NORMALISATION};
use ent_types::echanges_ecrans::EcartImportDto;
use serde_json::Value;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};

const CHAMPS: [(&str, Normalisation); 4] = [
    ("nom", Normalisation::Nom),
    ("prenom", Normalisation::Nom),
    ("date_naissance", Normalisation::Identifiant),
    ("sexe", Normalisation::Identifiant),
];

/// Une différence entre le fichier et la fiche, pour un champ.
struct Difference {
    eleve_id: Uuid,
    eleve: String,
    champ: &'static str,
    classe: Classe,
    suite: Suite,
    fichier: String,
    scolia: String,
    empreinte: String,
}

/// Les dates du tableur arrivent en `AAAA-MM-JJ` ou `JJ/MM/AAAA` : une seule forme avant de comparer.
fn forme(champ: &str, v: &str) -> String {
    let v = v.trim();
    if champ != "date_naissance" {
        return v.to_string();
    }
    NaiveDate::parse_from_str(v, "%d/%m/%Y")
        .map(|d| d.to_string())
        .unwrap_or_else(|_| v.to_string())
}

async fn differences_tx(conn: &mut PgConnection, etab: Uuid, lot_id: Uuid) -> Result<Vec<Difference>, EntDbError> {
    // Un lot d'un autre établissement n'existe pas ici.
    let connu: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_import_lot WHERE etablissement_id = $1 AND id = $2)")
        .bind(etab)
        .bind(lot_id)
        .fetch_one(&mut *conn)
        .await?;
    if !connu {
        return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
    }
    let secret = ent_auth::SecretBox::from_env()?;
    let hmac = |p: &str, d: &[u8]| secret.hmac_hex(p, d).map_err(|e| e.to_string());
    let lignes: Vec<(Value, Uuid, String, String, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
        "SELECT ent_import_ligne_donnees(l), e.id, e.nom, e.prenom, e.date_naissance, e.sexe FROM ent_import_ligne l \
           JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id \
          WHERE l.etablissement_id = $1 AND l.lot_id = $2 AND l.statut IN ('existant', 'creee') \
            AND NOT ent_eleve_confidentiel($1, e.id) ORDER BY l.numero",
    )
    .bind(etab)
    .bind(lot_id)
    .fetch_all(&mut *conn)
    .await?;
    let ids: Vec<Uuid> = lignes.iter().map(|l| l.1).collect();
    let memoire: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT eleve_id, champ, empreinte::text FROM ent_ech_memoire WHERE etablissement_id = $1 AND eleve_id = ANY($2) \
            AND version_normalisation = $3 AND version_cle = $4",
    )
    .bind(etab)
    .bind(&ids)
    .bind(VERSION_NORMALISATION)
    .bind(VERSION_CLE)
    .fetch_all(&mut *conn)
    .await?;
    let mut sortie = Vec::new();
    for (donnees, eleve_id, nom, prenom, naissance, sexe) in lignes {
        for (champ, regle) in CHAMPS {
            let fichier = forme(champ, donnees.get(champ).and_then(Value::as_str).unwrap_or_default());
            // Un champ absent du tableur n'est pas un champ vidé par la source.
            if fichier.is_empty() {
                continue;
            }
            let scolia = match champ {
                "nom" => nom.clone(),
                "prenom" => prenom.clone(),
                "date_naissance" => naissance.map(|d| d.to_string()).unwrap_or_default(),
                _ => sexe.clone().unwrap_or_default(),
            };
            let source = ChampSource { etablissement_id: etab, famille: "scolia_eleves", type_entite: "eleve", entite_id: eleve_id, champ };
            let empreinte = |v: &str| empreinte_champ(&hmac, &source, regle, v).map_err(|_| EntDbError::SaisieInvalide("secret serveur indisponible"));
            let e = empreinte(&fichier)?;
            let l = if scolia.is_empty() { Val::Vide } else { Val::Valeur(empreinte(&scolia)?) };
            let b = memoire.iter().find(|m| m.0 == eleve_id && m.1 == champ).map(|m| Val::Valeur(m.2.clone()));
            let (classe, suite) = classer(b.as_ref(), &l, &Entrant::Champ(Val::Valeur(e.clone())));
            sortie.push(Difference {
                eleve_id,
                eleve: format!("{nom} {prenom}"),
                champ,
                classe,
                suite,
                fichier,
                scolia,
                empreinte: e,
            });
        }
    }
    Ok(sortie)
}

async fn memoriser_tx(conn: &mut PgConnection, etab: Uuid, d: &Difference) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_ech_memoire (etablissement_id, eleve_id, champ, empreinte, version_normalisation, version_cle) \
         VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, eleve_id, champ) DO UPDATE \
         SET empreinte = excluded.empreinte, version_normalisation = excluded.version_normalisation, \
             version_cle = excluded.version_cle, recu_le = now()",
    )
    .bind(etab)
    .bind(d.eleve_id)
    .bind(d.champ)
    .bind(&d.empreinte)
    .bind(VERSION_NORMALISATION)
    .bind(VERSION_CLE)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// À l'application d'un lot : mémorise ce sur quoi le fichier et la fiche sont d'accord. Les écarts restent à décider.
pub(crate) async fn memoriser_lot_tx(conn: &mut PgConnection, etab: Uuid, lot_id: Uuid) -> Result<(), EntDbError> {
    for d in differences_tx(conn, etab, lot_id).await? {
        if d.suite == Suite::Memoriser || d.fichier == d.scolia {
            memoriser_tx(conn, etab, &d).await?;
        }
    }
    Ok(())
}

fn a_montrer(classe: Classe) -> Option<&'static str> {
    match classe {
        Classe::EcartInitial => Some("ecart_initial"),
        Classe::SourceModifiee => Some("source_modifiee"),
        Classe::CorrectionLocaleMaintenue => Some("correction_locale"),
        Classe::Conflit => Some("conflit"),
        Classe::Nouveau => Some("nouveau"),
        _ => None,
    }
}

impl PgEnt {
    /// Les écarts entre un fichier déposé et les fiches existantes (`imports.appliquer`).
    pub async fn imports_ecarts_a(&self, etab: Uuid, actor: Uuid, role: &str, lot_id: Uuid) -> Result<Vec<EcartImportDto>, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        Ok(differences_tx(&mut tx, etab, lot_id)
            .await?
            .into_iter()
            .filter(|d| d.fichier.to_lowercase() != d.scolia.to_lowercase())
            .filter_map(|d| {
                Some(EcartImportDto {
                    eleve_id: d.eleve_id,
                    eleve: d.eleve,
                    champ: d.champ.to_string(),
                    classe: a_montrer(d.classe)?.to_string(),
                    valeur_fichier: d.fichier,
                    valeur_scolia: d.scolia,
                })
            })
            .collect())
    }

    /// « Vu, ne plus signaler » : la mémoire prend ce que dit le fichier, les fiches ne changent pas. Un prochain fichier
    /// qui répète la même valeur n'est plus un écart à arbitrer.
    pub async fn imports_ecarts_noter_a(&self, etab: Uuid, actor: Uuid, role: &str, lot_id: Uuid) -> Result<i64, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let mut n = 0;
        for d in differences_tx(&mut tx, etab, lot_id).await? {
            if a_montrer(d.classe).is_some() {
                memoriser_tx(&mut tx, etab, &d).await?;
                n += 1;
            }
        }
        tx.commit().await?;
        Ok(n)
    }
}
