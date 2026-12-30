//! Socle 4, lot A3a (`04_ADMINISTRATIF.md` §8.5, §8.7, §9.2 ; ADM-20, 23, 24, 26, 77, 78 ; R-A2, R-A4, R-A5) : foyers datés, adresses
//! structurées, résidence de l'élève et foyer du jour.
//!
//! * **L'adresse est portée par le foyer** : un déménagement est une seule écriture qui vaut pour tous les membres et tous les enfants
//!   résidents. `ent_adresse` est immuable ; corriger ou déménager crée une adresse nouvelle.
//! * Une personne n'est membre que d'un foyer à une date (exclusion en base).
//! * La résidence de l'élève (principale, alternée avec son rythme, temporaire…) et ses exceptions alimentent le **foyer du jour**,
//!   calcul pur de `domain_eleve::residence`. Quand on ne sait pas, on répond « plusieurs foyers », jamais un choix arbitraire.
//! * Droits : écriture `personnes.gerer` (agent en conflit d'intérêts refusé, R-A18) ; lecture `responsables.lire`, adresses
//!   `responsables.adresses.lire` (F2). Aucune adresse ni aucun nom dans les journaux ni les événements.
//! * Séparation d'un foyer (ADM-21) : `dossier_separation.rs`.
//! * Hors de ce lot : protection d'une adresse (ADM-25), base d'adresses locale (ADM-27), propositions de
//!   la famille (A7), vacances dans le rythme (R-A3).

use super::contact::attribuer_acteur_tx;
use super::*;
use crate::service::RefusMetier;
use crate::tenant_tx::TenantTx;
use domain_eleve::residence::{
    apercu, foyer_du_jour, periodes_se_chevauchent, verifier_residence, Bascule,
    ExceptionResidence, FoyerDuJour, ModeResidence, Residence, Rythme, StatutException,
};
use ent_types::dossier_foyers::*;

pub const NATURES_FOYER: [&str; 6] = [
    "famille",
    "personne_seule",
    "accueil_ase",
    "internat_tiers",
    "organisme",
    "sans_domicile_stable",
];
pub const FONDEMENTS_RESIDENCE: [&str; 4] = ["declaration", "decision", "accord_parents", "import"];
pub const MOTIFS_TEMPORAIRE: [&str; 3] =
    ["hospitalisation_parent", "hebergement_provisoire", "autre"];
/// Membres d'un foyer au plus.
pub const MEMBRES_MAX: usize = 12;

fn conflit_msg(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}

/// Violation d'exclusion (période déjà prise) ou autre erreur de base.
fn db_excl(e: sqlx::Error, msg: &'static str) -> EntDbError {
    if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01")) {
        return conflit_msg(msg);
    }
    db(e)
}

fn nettoyer(
    v: &Option<String>,
    max: usize,
    _nom: &'static str,
) -> Result<Option<String>, EntDbError> {
    match v.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() <= max => Ok(Some(s.to_string())),
        Some(_) => Err(invalide("un champ de l'adresse est trop long")),
    }
}

struct AdresseNettoyee {
    pays_cog: String,
    numero: Option<String>,
    indice: Option<String>,
    voie: Option<String>,
    c1: Option<String>,
    c2: Option<String>,
    cp: Option<String>,
    cog: Option<String>,
    commune: Option<String>,
    lignes: Option<Vec<String>>,
    normalisee: &'static str,
}

fn adresse_nettoyer(a: &AdresseSaisie) -> Result<AdresseNettoyee, EntDbError> {
    let pays = a
        .pays_cog
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("99100")
        .to_string();
    if pays.len() != 5 || !pays.starts_with("99") || !pays.chars().all(|c| c.is_ascii_digit()) {
        return Err(invalide(
            "pays : code INSEE à cinq chiffres (99100 pour la France)",
        ));
    }
    let cog = nettoyer(&a.commune_cog, 5, "code commune")?;
    if let Some(c) = &cog {
        if c.len() != 5
            || !c
                .chars()
                .all(|x| x.is_ascii_digit() || x == 'A' || x == 'B')
        {
            return Err(invalide("code commune : cinq caractères"));
        }
    }
    let normalisee =
        match a.normalisee.as_deref().map(str::trim) {
            None | Some("") | Some("non") => "non",
            Some("forcee") => "forcee",
            Some(_) => return Err(invalide(
                "normalisation : « non » ou « forcee » (la validation vient de la base d'adresses)",
            )),
        };
    let n = AdresseNettoyee {
        numero: nettoyer(&a.numero, 10, "numéro")?,
        indice: nettoyer(&a.indice_repetition, 10, "indice de répétition")?,
        voie: nettoyer(&a.voie, 120, "voie")?,
        c1: nettoyer(&a.complement_1, 120, "complément")?,
        c2: nettoyer(&a.complement_2, 120, "complément")?,
        cp: nettoyer(&a.code_postal, 12, "code postal")?,
        cog,
        commune: nettoyer(&a.commune_libelle, 80, "commune")?,
        lignes: match &a.lignes_libres {
            None => None,
            Some(v) => {
                let l: Vec<String> = v
                    .iter()
                    .map(|x| x.trim().to_string())
                    .filter(|x| !x.is_empty())
                    .collect();
                if l.is_empty() || l.len() > 6 || l.iter().any(|x| x.chars().count() > 120) {
                    return Err(invalide(
                        "lignes d'adresse : 1 à 6 lignes de 120 caractères au plus",
                    ));
                }
                Some(l)
            }
        },
        pays_cog: pays.clone(),
        normalisee,
    };
    if pays == "99100" {
        if n.voie.is_none() || n.cp.is_none() || n.commune.is_none() || n.lignes.is_some() {
            return Err(invalide("adresse en France : voie, code postal et commune"));
        }
    } else if n.lignes.is_none() {
        return Err(invalide("adresse à l'étranger : lignes libres"));
    }
    Ok(n)
}

async fn adresse_inserer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    n: &AdresseNettoyee,
    actor: Uuid,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_adresse (id, etablissement_id, pays_cog, numero, indice_repetition, voie, complement_1, complement_2,
                                  code_postal, commune_cog, commune_libelle, lignes_libres, normalisee, cree_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
    )
    .bind(id)
    .bind(etab)
    .bind(&n.pays_cog)
    .bind(&n.numero)
    .bind(&n.indice)
    .bind(&n.voie)
    .bind(&n.c1)
    .bind(&n.c2)
    .bind(&n.cp)
    .bind(&n.cog)
    .bind(&n.commune)
    .bind(&n.lignes)
    .bind(n.normalisee)
    .bind(actor)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(id)
}

fn usage_valide(u: &Option<String>) -> Result<&'static str, EntDbError> {
    match u.as_deref().map(str::trim) {
        None | Some("") | Some("lieu_de_vie") => Ok("lieu_de_vie"),
        Some("domiciliation") => Ok("domiciliation"),
        Some(_) => Err(invalide("usage : « lieu_de_vie » ou « domiciliation »")),
    }
}

async fn foyer_ouvert_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    verrou: bool,
) -> Result<String, EntDbError> {
    let sql = if verrou {
        "SELECT nature, ferme_le FROM ent_foyer WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    } else {
        "SELECT nature, ferme_le FROM ent_foyer WHERE etablissement_id = $1 AND id = $2"
    };
    let r: Option<(String, Option<NaiveDate>)> = sqlx::query_as(sql)
        .bind(etab)
        .bind(foyer)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
    match r {
        None => Err(EntDbError::Domain(DomainError::NotFound)),
        Some((_, Some(_))) => Err(conflit_msg("ce foyer est fermé")),
        Some((n, None)) => Ok(n),
    }
}

async fn adresse_ecrivable_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<(), EntDbError> {
    // Une adresse protégée attend la direction pour l'un des membres : aucune adresse en clair n'est écrite (R-A39).
    let (v,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_foyer_membre m JOIN ent_adresse_protegee p
                          ON p.etablissement_id = m.etablissement_id AND p.personne_id = m.personne_id
                         WHERE m.etablissement_id = $1 AND m.foyer_id = $2 AND m.au IS NULL)",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if v {
        return Err(EntDbError::Refus(
            RefusMetier::Interdit,
            "adresse protégée : aucune adresse n'est enregistrée ici, voir la direction",
        ));
    }
    Ok(())
}

/// Une adresse de foyer en une ligne, telle qu'elle s'imprime sur un courrier.
pub(crate) fn ligne_courrier(
    champs: [Option<&str>; 7],
    lignes_libres: Option<&[String]>,
) -> String {
    let [numero, indice, voie, c1, c2, code, commune] = champs;
    if let Some(l) = lignes_libres {
        return l.join(", ");
    }
    let rue = [numero, indice, voie]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    let ville = [code, commune]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ");
    [Some(rue.as_str()), c1, c2, Some(ville.as_str())]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Comparaison tolérante à la casse, aux espaces et à la ponctuation.
fn meme_adresse(a: &str, b: &str) -> bool {
    let n = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect::<String>()
    };
    n(a) == n(b)
}

/// L'adresse ouverte d'un foyer pour un usage, en une ligne.
async fn adresse_courante_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<Option<String>, EntDbError> {
    use sqlx::Row;
    let r = sqlx::query(
        "SELECT a.numero, a.indice_repetition, a.voie, a.complement_1, a.complement_2, a.code_postal,
                a.commune_libelle, a.lignes_libres
           FROM ent_foyer_adresse fa JOIN ent_adresse a ON a.etablissement_id = fa.etablissement_id AND a.id = fa.adresse_id
          WHERE fa.etablissement_id = $1 AND fa.foyer_id = $2 AND fa.au IS NULL
          ORDER BY (fa.usage = 'domiciliation') DESC LIMIT 1",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.map(|r| {
        let c: Vec<Option<String>> = (0..7).map(|i| r.get::<Option<String>, _>(i)).collect();
        let libres: Option<Vec<String>> = r.get(7);
        ligne_courrier(std::array::from_fn(|i| c[i].as_deref()), libres.as_deref())
    }))
}

/// Reporte la nouvelle adresse sur la fiche des membres choisis (celle que lisent les courriers et
/// les factures). Une adresse protégée ne passe jamais par ici (le déménagement est alors refusé).
async fn reporter_sur_les_fiches_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
    ancienne: Option<&str>,
    choisies: Option<&[Uuid]>,
) -> Result<i64, EntDbError> {
    let Some(nouvelle) = adresse_courante_tx(&mut *conn, etab, foyer).await? else {
        return Ok(0);
    };
    let membres: Vec<(Uuid, Option<String>)> = sqlx::query_as(
        "SELECT p.id, p.adresse FROM ent_foyer_membre m
           JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id AND p.fusionnee_dans IS NULL
          WHERE m.etablissement_id = $1 AND m.foyer_id = $2 AND m.au IS NULL
            AND NOT EXISTS (SELECT 1 FROM ent_adresse_protegee a
                             WHERE a.etablissement_id = p.etablissement_id AND a.personne_id = p.id)",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    attribuer_acteur_tx(&mut *conn, actor, "personnel", "changement_declare").await?;
    let mut n = 0;
    for (id, actuelle) in membres {
        let suit = match choisies {
            Some(l) => l.contains(&id),
            None => actuelle.as_deref().is_none_or(|a| {
                a.trim().is_empty() || ancienne.is_some_and(|x| meme_adresse(a, x))
            }),
        };
        if !suit {
            continue;
        }
        sqlx::query(
            "UPDATE ent_personne SET adresse = $3, updated_at = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&nouvelle)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        n += 1;
    }
    Ok(n)
}

async fn tracer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    action: &str,
    libelle: &str,
    type_evt: &str,
    agregat: AggregateKind,
    agregat_id: Uuid,
    eleve_id: Option<Uuid>,
    payload: Value,
) -> Result<(), EntDbError> {
    journal_tx(
        conn,
        etab,
        eleve_id,
        action,
        libelle,
        payload.clone(),
        false,
        actor,
    )
    .await?;
    publier_tx(
        conn, etab, type_evt, agregat, agregat_id, eleve_id, payload, actor,
    )
    .await
}

/// Ouvre une adresse pour un foyer à la date d'effet et ferme la précédente : (nature de l'écriture, commune changée).
async fn adresse_poser_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
    usage: &str,
    n: &AdresseNettoyee,
    effet: NaiveDate,
) -> Result<(&'static str, bool), EntDbError> {
    let courante: Option<(Uuid, NaiveDate, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT fa.id, fa.du, a.commune_cog, a.commune_libelle FROM ent_foyer_adresse fa
           JOIN ent_adresse a ON a.etablissement_id = fa.etablissement_id AND a.id = fa.adresse_id
          WHERE fa.etablissement_id = $1 AND fa.foyer_id = $2 AND fa.usage = $3 AND fa.au IS NULL",
    )
    .bind(etab)
    .bind(foyer)
    .bind(usage)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let aid = adresse_inserer_tx(&mut *conn, etab, n, actor).await?;
    let mut commune_changee = false;
    let nature = if let Some((fa_id, du, cog, lib)) = courante {
        if effet <= du {
            return Err(invalide(
                "la date d'effet doit suivre le début de l'adresse actuelle",
            ));
        }
        sqlx::query("UPDATE ent_foyer_adresse SET au = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(fa_id)
            .bind(effet.pred_opt().unwrap_or(effet))
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        commune_changee = if cog.is_some() || n.cog.is_some() {
            cog != n.cog
        } else {
            lib != n.commune
        };
        "demenagement"
    } else {
        "creation"
    };
    sqlx::query(
        "INSERT INTO ent_foyer_adresse (id, etablissement_id, foyer_id, adresse_id, usage, du, nature, cree_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(foyer)
    .bind(aid)
    .bind(usage)
    .bind(effet)
    .bind(nature)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(|e| db_excl(e, "une adresse est déjà enregistrée pour cette période"))?;
    Ok((nature, commune_changee))
}

// ── Lecture d'un foyer ──────────────────────────────────────────────────────────────────────────────────────────

type LigneAdresse = (
    String,
    NaiveDate,
    String,
    Uuid,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<Vec<String>>,
    String,
);

async fn foyer_dto_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    adresses_visibles: bool,
) -> Result<FoyerDto, EntDbError> {
    let f: Option<(Option<String>, String, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT libelle, nature, ferme_le FROM ent_foyer WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (libelle, nature, ferme_le) = f.ok_or(EntDbError::Domain(DomainError::NotFound))?;
    let du_foyer = adresse_courante_tx(&mut *conn, etab, foyer).await?;
    let membres: Vec<(Uuid, String, Option<String>, NaiveDate, Option<String>)> = sqlx::query_as(
        "SELECT p.id, p.nom, p.prenom, m.du, p.adresse FROM ent_foyer_membre m
           JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.id = m.personne_id AND p.fusionnee_dans IS NULL
          WHERE m.etablissement_id = $1 AND m.foyer_id = $2 AND m.au IS NULL ORDER BY m.du, p.nom, p.id",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let adresses = if adresses_visibles {
        let l: Vec<LigneAdresse> = sqlx::query_as(
            "SELECT fa.usage, fa.du, fa.nature, a.id, a.pays_cog, a.numero, a.indice_repetition, a.voie, a.complement_1, a.complement_2,
                    a.code_postal, a.commune_cog, a.commune_libelle, a.lignes_libres, a.normalisee
               FROM ent_foyer_adresse fa JOIN ent_adresse a ON a.etablissement_id = fa.etablissement_id AND a.id = fa.adresse_id
              WHERE fa.etablissement_id = $1 AND fa.foyer_id = $2 AND fa.du <= ent_aujourdhui_etab($1)
                AND (fa.au IS NULL OR fa.au >= ent_aujourdhui_etab($1)) ORDER BY fa.usage",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        l.into_iter()
            .map(|r| AdresseFoyerDto {
                usage: r.0,
                du: r.1,
                nature: r.2,
                adresse: AdresseDto {
                    id: r.3,
                    pays_cog: r.4,
                    numero: r.5,
                    indice_repetition: r.6,
                    voie: r.7,
                    complement_1: r.8,
                    complement_2: r.9,
                    code_postal: r.10,
                    commune_cog: r.11,
                    commune_libelle: r.12,
                    lignes_libres: r.13,
                    normalisee: r.14,
                },
            })
            .collect()
    } else {
        vec![]
    };
    Ok(FoyerDto {
        id: foyer,
        libelle,
        nature,
        ferme_le,
        membres: membres
            .into_iter()
            .map(|(personne_id, nom, prenom, du, adresse)| MembreFoyerDto {
                personne_id,
                nom,
                prenom,
                du,
                // Rien n'est comparé pour qui ne voit pas les adresses.
                adresse_differente: adresses_visibles
                    && adresse
                        .filter(|a| !a.trim().is_empty())
                        .is_some_and(|a| du_foyer.as_deref().is_none_or(|f| !meme_adresse(&a, f))),
            })
            .collect(),
        adresses,
        adresses_masquees: !adresses_visibles,
    })
}

// ── Résidences : lecture et conversions ─────────────────────────────────────────────────────────────────────────

type LigneResidence = (
    Uuid,
    Uuid,
    String,
    Option<String>,
    Option<i16>,
    Option<i16>,
    Option<NaiveDate>,
    Option<String>,
    Option<Vec<i16>>,
    Option<String>,
    NaiveDate,
    Option<NaiveDate>,
    String,
);

const COLS_RESIDENCE: &str = "id, foyer_id, mode, rythme_type, rythme_cycle, rythme_rang, rythme_ref, rythme_bascule, rythme_jours,
     motif_temporaire, du, au, fondement";

fn rythme_depuis_ligne(
    t: &Option<String>,
    cycle: Option<i16>,
    rang: Option<i16>,
    ref_date: Option<NaiveDate>,
    bascule: &Option<String>,
    jours: &Option<Vec<i16>>,
) -> Option<Rythme> {
    match t.as_deref()? {
        "semaines" => Some(Rythme::Semaines {
            cycle: u8::try_from(cycle?).ok()?,
            rang: u8::try_from(rang?).ok()?,
            ref_date: ref_date?,
            bascule: Bascule::depuis_code(bascule.as_deref()?)?,
        }),
        "jours" => Some(Rythme::Jours {
            cycle_jours: u16::try_from(cycle?).ok()?,
            jours: jours
                .as_ref()?
                .iter()
                .filter_map(|j| u16::try_from(*j).ok())
                .collect(),
            ref_date: ref_date?,
        }),
        "libre" => Some(Rythme::Libre),
        _ => None,
    }
}

fn residence_domaine(r: &LigneResidence) -> Option<Residence> {
    Some(Residence {
        foyer_id: r.1,
        mode: ModeResidence::depuis_code(&r.2)?,
        rythme: rythme_depuis_ligne(&r.3, r.4, r.5, r.6, &r.7, &r.8),
        du: r.10,
        au: r.11,
    })
}

fn rythme_dto(r: &Rythme) -> RythmeBody {
    match r {
        Rythme::Semaines {
            cycle,
            rang,
            ref_date,
            bascule,
        } => RythmeBody {
            type_: "semaines".into(),
            cycle: Some(u16::from(*cycle)),
            rang: Some(*rang),
            ref_date: Some(*ref_date),
            bascule: Some(bascule.code().into()),
            jours: None,
        },
        Rythme::Jours {
            cycle_jours,
            jours,
            ref_date,
        } => RythmeBody {
            type_: "jours".into(),
            cycle: Some(*cycle_jours),
            rang: None,
            ref_date: Some(*ref_date),
            bascule: None,
            jours: Some(jours.clone()),
        },
        Rythme::Libre => RythmeBody {
            type_: "libre".into(),
            cycle: None,
            rang: None,
            ref_date: None,
            bascule: None,
            jours: None,
        },
    }
}

fn residence_dto(r: &LigneResidence) -> ResidenceDto {
    ResidenceDto {
        id: r.0,
        foyer_id: r.1,
        mode: r.2.clone(),
        rythme: rythme_depuis_ligne(&r.3, r.4, r.5, r.6, &r.7, &r.8)
            .as_ref()
            .map(rythme_dto),
        du: r.10,
        au: r.11,
        fondement: r.12.clone(),
        motif_temporaire: r.9.clone(),
    }
}

fn rythme_depuis_body(b: &RythmeBody) -> Result<Rythme, EntDbError> {
    match b.type_.as_str() {
        "semaines" => Ok(Rythme::Semaines {
            cycle: u8::try_from(b.cycle.ok_or_else(|| invalide("rythme : cycle manquant"))?)
                .map_err(|_| invalide("rythme : cycle trop grand"))?,
            rang: b.rang.ok_or_else(|| invalide("rythme : rang manquant"))?,
            ref_date: b
                .ref_date
                .ok_or_else(|| invalide("rythme : date de référence manquante"))?,
            bascule: Bascule::depuis_code(b.bascule.as_deref().unwrap_or(""))
                .ok_or_else(|| invalide("rythme : bascule « lundi » ou « vendredi_soir »"))?,
        }),
        "jours" => {
            if b.rang.is_some() || b.bascule.is_some() {
                return Err(invalide("rythme par jours : ni rang ni bascule"));
            }
            Ok(Rythme::Jours {
                cycle_jours: b.cycle.ok_or_else(|| invalide("rythme : cycle manquant"))?,
                jours: b
                    .jours
                    .clone()
                    .ok_or_else(|| invalide("rythme : jours de garde manquants"))?,
                ref_date: b
                    .ref_date
                    .ok_or_else(|| invalide("rythme : date de référence manquante"))?,
            })
        }
        "libre" => Ok(Rythme::Libre),
        _ => Err(invalide("rythme : « semaines », « jours » ou « libre »")),
    }
}

fn foyer_du_jour_dto(f: &FoyerDuJour) -> FoyerDuJourDto {
    match f {
        FoyerDuJour::Un(x) => FoyerDuJourDto {
            resultat: "un".into(),
            foyers: vec![*x],
        },
        FoyerDuJour::Plusieurs(v) => FoyerDuJourDto {
            resultat: "plusieurs".into(),
            foyers: v.clone(),
        },
        FoyerDuJour::Aucun => FoyerDuJourDto {
            resultat: "aucun".into(),
            foyers: vec![],
        },
    }
}

async fn residences_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<LigneResidence>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_RESIDENCE} FROM ent_eleve_residence WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY du, id"
    ))
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

type LigneException = (Uuid, Uuid, NaiveDate, NaiveDate, String);

async fn exceptions_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<LigneException>, EntDbError> {
    sqlx::query_as(
        "SELECT id, foyer_id, du, au, statut FROM ent_eleve_residence_exception
          WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY du, id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn exceptions_domaine(l: &[LigneException]) -> Vec<ExceptionResidence> {
    l.iter()
        .filter_map(|e| {
            Some(ExceptionResidence {
                foyer_id: e.1,
                du: e.2,
                au: e.3,
                statut: StatutException::depuis_code(&e.4)?,
            })
        })
        .collect()
}

/// Foyer de l'élève à une date (port pour les autres socles : appel de la famille, remise, destinataires du jour).
pub async fn foyer_du_jour_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    date: NaiveDate,
) -> Result<FoyerDuJour, EntDbError> {
    let r = residences_tx(&mut *conn, etab, eleve).await?;
    let e = exceptions_tx(&mut *conn, etab, eleve).await?;
    let rd: Vec<Residence> = r.iter().filter_map(residence_domaine).collect();
    Ok(foyer_du_jour(&rd, &exceptions_domaine(&e), date))
}

impl PgEnt {
    // ── Foyers ─────────────────────────────────────────────────────────────────────────────────────────────────

    /// Crée un foyer, avec ses premiers membres et son adresse (ADM-20).
    pub async fn foyer_creer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerFoyerBody,
    ) -> Result<FoyerDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let nature = match b.nature.as_deref().map(str::trim) {
            None | Some("") => "famille",
            Some(n) => NATURES_FOYER
                .iter()
                .copied()
                .find(|x| *x == n)
                .ok_or_else(|| invalide("nature de foyer inconnue"))?,
        };
        let libelle = nettoyer(&b.libelle, 120, "libellé")?;
        let mut membres = b.membres.clone();
        membres.sort();
        membres.dedup();
        if membres.len() > MEMBRES_MAX {
            return Err(invalide("12 membres au plus dans un foyer"));
        }
        let adresse = b.adresse.as_ref().map(adresse_nettoyer).transpose()?;
        for p in &membres {
            self.exiger_pas_de_conflit_personne(etab, actor, role, *p)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let du = match b.du {
            Some(d) => d,
            None => super::ports::aujourdhui_tx(&mut tx, etab).await?,
        };
        let foyer = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_foyer (id, etablissement_id, libelle, nature) VALUES ($1,$2,$3,$4)",
        )
        .bind(foyer)
        .bind(etab)
        .bind(&libelle)
        .bind(nature)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for p in &membres {
            let (existe,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND id = $2 AND fusionnee_dans IS NULL)",
            )
            .bind(etab)
            .bind(p)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(EntDbError::Domain(DomainError::NotFound));
            }
            sqlx::query("INSERT INTO ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(foyer)
                .bind(p)
                .bind(du)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(|e| db_excl(e, "une personne est déjà membre d'un autre foyer à cette date"))?;
        }
        if let Some(n) = &adresse {
            adresse_ecrivable_tx(&mut tx, etab, foyer).await?;
            let aid = adresse_inserer_tx(&mut tx, etab, n, actor).await?;
            sqlx::query(
                "INSERT INTO ent_foyer_adresse (id, etablissement_id, foyer_id, adresse_id, usage, du, nature, cree_par)
                 VALUES ($1,$2,$3,$4,'lieu_de_vie',$5,'creation',$6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(foyer)
            .bind(aid)
            .bind(du)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "foyer_cree",
            "Foyer créé",
            types::FOYER_CREE,
            AggregateKind::Foyer,
            foyer,
            None,
            json!({ "foyer_id": foyer, "nature": nature, "membres": membres.len(), "avec_adresse": adresse.is_some() }),
        )
        .await?;
        let dto = foyer_dto_tx(&mut tx, etab, foyer, true).await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Lit un foyer : membres (`responsables.lire`), adresses ouvertes seulement avec F2 et hors conflit d'intérêts.
    pub async fn foyer_lire_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<FoyerDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::ResponsablesLire)
            .await?;
        let mut visibles = self
            .a_action_etablissement(etab, actor, role, Action::ResponsablesAdressesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if visibles {
            let ids: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT personne_id FROM ent_foyer_membre WHERE etablissement_id = $1 AND foyer_id = $2 AND au IS NULL",
            )
            .bind(etab)
            .bind(foyer)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let ids: Vec<Uuid> = ids.into_iter().map(|x| x.0).collect();
            if !self
                .personnes_en_conflit(etab, actor, role, &ids)
                .await?
                .is_empty()
            {
                visibles = false;
            }
        }
        let dto = foyer_dto_tx(&mut tx, etab, foyer, visibles).await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Ajoute une personne à un foyer (ADM-20, ADM-22).
    pub async fn foyer_membre_ajouter_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        b: &AjouterMembreBody,
    ) -> Result<FoyerDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit_personne(etab, actor, role, b.personne_id)
            .await?;
        self.exiger_pas_de_conflit_foyer(etab, actor, role, foyer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, foyer, true).await?;
        // Une adresse protégée en attente pour la personne ajoutée ne doit pas devenir lisible via l'adresse du foyer.
        let (protegee,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_adresse_protegee WHERE etablissement_id = $1 AND personne_id = $2)",
        )
        .bind(etab)
        .bind(b.personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if protegee {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "adresse protégée : voir la direction avant de rattacher cette personne à un foyer",
            ));
        }
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_foyer_membre WHERE etablissement_id = $1 AND foyer_id = $2 AND au IS NULL",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n as usize >= MEMBRES_MAX {
            return Err(conflit_msg("12 membres au plus dans un foyer"));
        }
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_personne WHERE etablissement_id = $1 AND id = $2 AND fusionnee_dans IS NULL)",
        )
        .bind(etab)
        .bind(b.personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let du = match b.du {
            Some(d) => d,
            None => super::ports::aujourdhui_tx(&mut tx, etab).await?,
        };
        sqlx::query("INSERT INTO ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(foyer)
            .bind(b.personne_id)
            .bind(du)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(|e| db_excl(e, "cette personne est déjà membre d'un foyer à cette date : la retirer d'abord"))?;
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "foyer_membres_modifies",
            "Membre ajouté à un foyer",
            types::FOYER_MEMBRES_MODIFIES,
            AggregateKind::Foyer,
            foyer,
            None,
            json!({ "foyer_id": foyer, "personne_id": b.personne_id, "geste": "ajout" }),
        )
        .await?;
        let dto = foyer_dto_tx(&mut tx, etab, foyer, false).await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Retire une personne d'un foyer : l'appartenance est close, jamais effacée.
    pub async fn foyer_membre_retirer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        personne: Uuid,
        b: &RetirerMembreBody,
    ) -> Result<FoyerDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        self.exiger_pas_de_conflit_personne(etab, actor, role, personne)
            .await?;
        self.exiger_pas_de_conflit_foyer(etab, actor, role, foyer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, foyer, true).await?;
        let au = b.au;
        let m: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT id, du FROM ent_foyer_membre WHERE etablissement_id = $1 AND foyer_id = $2 AND personne_id = $3 AND au IS NULL",
        )
        .bind(etab)
        .bind(foyer)
        .bind(personne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (mid, du) = m.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        // Par défaut : hier, ou le jour d'entrée si la personne est entrée aujourd'hui.
        let au = match au {
            Some(a) => a,
            None => super::ports::aujourdhui_tx(&mut tx, etab)
                .await?
                .pred_opt()
                .unwrap_or(du),
        };
        if au < du {
            if b.au.is_some() {
                return Err(invalide("la fin précède l'entrée dans le foyer"));
            }
            // Entrée du jour retirée le jour même : erreur de saisie, l'appartenance n'a jamais pris effet (le geste est journalisé).
            if du < super::ports::aujourdhui_tx(&mut tx, etab).await? {
                return Err(invalide("la fin précède l'entrée dans le foyer"));
            }
            sqlx::query("DELETE FROM ent_foyer_membre WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(mid)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query(
                "UPDATE ent_foyer_membre SET au = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(mid)
            .bind(au)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "foyer_membres_modifies",
            "Membre retiré d'un foyer",
            types::FOYER_MEMBRES_MODIFIES,
            AggregateKind::Foyer,
            foyer,
            None,
            json!({ "foyer_id": foyer, "personne_id": personne, "geste": "retrait" }),
        )
        .await?;
        let dto = foyer_dto_tx(&mut tx, etab, foyer, false).await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Déménage un foyer (ADM-23, ADM-77) : une seule écriture pour tous les membres et tous les enfants résidents.
    pub async fn foyer_demenager_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        b: &AdresseFoyerBody,
    ) -> Result<EffetAdresseDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let usage = usage_valide(&b.usage)?;
        let n = adresse_nettoyer(&b.adresse)?;
        self.exiger_pas_de_conflit_foyer(etab, actor, role, foyer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, foyer, true).await?;
        adresse_ecrivable_tx(&mut tx, etab, foyer).await?;
        let effet = match b.date_effet {
            Some(d) => d,
            None => super::ports::aujourdhui_tx(&mut tx, etab).await?,
        };
        let ancienne = adresse_courante_tx(&mut tx, etab, foyer).await?;
        let (nature, commune_changee) =
            adresse_poser_tx(&mut tx, etab, actor, foyer, usage, &n, effet).await?;
        let mut effets = effet_tx(&mut tx, etab, foyer, commune_changee).await?;
        // Une date d'effet à venir ne change pas encore les courriers d'aujourd'hui.
        if effet <= super::ports::aujourdhui_tx(&mut tx, etab).await? {
            effets.fiches_mises_a_jour = reporter_sur_les_fiches_tx(
                &mut tx,
                etab,
                actor,
                foyer,
                ancienne.as_deref(),
                b.personnes.as_deref(),
            )
            .await?;
        }
        // Événement : commune avant/après seulement dans l'indicateur « changée » ; jamais l'adresse.
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "foyer_adresse_changee",
            "Adresse d'un foyer changée",
            types::FOYER_ADRESSE_CHANGEE,
            AggregateKind::Foyer,
            foyer,
            None,
            json!({ "foyer_id": foyer, "usage": usage, "nature": nature, "commune_changee": commune_changee,
                    "membres": effets.membres, "eleves_residents": effets.eleves_residents }),
        )
        .await?;
        commit(tx).await?;
        Ok(effets)
    }

    /// Corrige l'adresse actuelle d'un foyer sans déménagement (ADM-24) : la ligne est remplacée, aucune période nouvelle.
    pub async fn foyer_adresse_corriger_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        b: &AdresseFoyerBody,
    ) -> Result<EffetAdresseDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let usage = usage_valide(&b.usage)?;
        let n = adresse_nettoyer(&b.adresse)?;
        self.exiger_pas_de_conflit_foyer(etab, actor, role, foyer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, foyer, true).await?;
        adresse_ecrivable_tx(&mut tx, etab, foyer).await?;
        let courante: Option<(Uuid, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT fa.id, a.commune_cog, a.commune_libelle FROM ent_foyer_adresse fa
               JOIN ent_adresse a ON a.etablissement_id = fa.etablissement_id AND a.id = fa.adresse_id
              WHERE fa.etablissement_id = $1 AND fa.foyer_id = $2 AND fa.usage = $3 AND fa.au IS NULL FOR UPDATE OF fa",
        )
        .bind(etab)
        .bind(foyer)
        .bind(usage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (fa_id, cog, lib) = courante
            .ok_or_else(|| conflit_msg("aucune adresse à corriger : utiliser le déménagement"))?;
        let aid = adresse_inserer_tx(&mut tx, etab, &n, actor).await?;
        sqlx::query("UPDATE ent_foyer_adresse SET adresse_id = $3, nature = 'correction' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(fa_id)
            .bind(aid)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let commune_changee = if cog.is_some() || n.cog.is_some() {
            cog != n.cog
        } else {
            lib != n.commune
        };
        let effets = effet_tx(&mut tx, etab, foyer, commune_changee).await?;
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "foyer_adresse_corrigee",
            "Adresse d'un foyer corrigée",
            types::FOYER_ADRESSE_CORRIGEE,
            AggregateKind::Foyer,
            foyer,
            None,
            json!({ "foyer_id": foyer, "usage": usage }),
        )
        .await?;
        commit(tx).await?;
        Ok(effets)
    }

    /// Écriture sur un foyer : refusée si l'agent est en conflit d'intérêts avec l'un de ses membres (R-A18).
    async fn exiger_pas_de_conflit_foyer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<(), EntDbError> {
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT personne_id FROM ent_foyer_membre WHERE etablissement_id = $1 AND foyer_id = $2 AND au IS NULL",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        for (p,) in ids {
            self.exiger_pas_de_conflit_personne(etab, actor, role, p)
                .await?;
        }
        Ok(())
    }

    // ── Résidence de l'élève ───────────────────────────────────────────────────────────────────────────────────

    /// Définit une résidence de l'élève (ADM-26) : principale, alternée avec son rythme, temporaire, accueil…
    pub async fn residence_definir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        b: &ResidenceBody,
    ) -> Result<ResidenceDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let _ = self.dossier_exiger_eleve(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit_foyer(etab, actor, role, b.foyer_id)
            .await?;
        let mode = ModeResidence::depuis_code(b.mode.trim())
            .ok_or_else(|| invalide("mode de résidence inconnu"))?;
        if !FONDEMENTS_RESIDENCE.contains(&b.fondement.trim()) {
            return Err(invalide("fondement inconnu"));
        }
        let motif = match b
            .motif_temporaire
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(m) if MOTIFS_TEMPORAIRE.contains(&m) => Some(m.to_string()),
            Some(_) => return Err(invalide("motif de résidence temporaire inconnu")),
        };
        if (mode == ModeResidence::Temporaire) != motif.is_some() {
            return Err(invalide(
                "le motif ne se donne que pour une résidence temporaire, et il y est obligatoire",
            ));
        }
        let rythme = b.rythme.as_ref().map(rythme_depuis_body).transpose()?;
        let r = Residence {
            foyer_id: b.foyer_id,
            mode,
            rythme,
            du: b.du,
            au: b.au,
        };
        verifier_residence(&r).map_err(invalide)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Les écritures de résidence d'un même élève se succèdent.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_eleve_residence:' || $1::TEXT, 0))",
        )
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, b.foyer_id, false).await?;
        let id = residence_inserer_tx(
            &mut tx,
            etab,
            actor,
            eleve,
            &r,
            b.fondement.trim(),
            motif.as_deref(),
        )
        .await?;
        let lignes = residences_tx(&mut tx, etab, eleve).await?;
        let ligne = lignes
            .iter()
            .find(|l| l.0 == id)
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let dto = residence_dto(ligne);
        commit(tx).await?;
        Ok(dto)
    }

    /// Ferme une résidence à une date (la ligne reste, datée).
    pub async fn residence_fermer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        residence: Uuid,
        b: &FermerResidenceBody,
    ) -> Result<ResidenceDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let _ = self.dossier_exiger_eleve(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_eleve_residence:' || $1::TEXT, 0))",
        )
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let lignes = residences_tx(&mut tx, etab, eleve).await?;
        let l = lignes
            .iter()
            .find(|l| l.0 == residence)
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if l.11.is_some() {
            return Err(conflit_msg("cette résidence est déjà fermée"));
        }
        if b.au < l.10 {
            return Err(invalide("la fin précède le début de la résidence"));
        }
        sqlx::query(
            "UPDATE ent_eleve_residence SET au = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(residence)
        .bind(b.au)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "eleve_residence_changee",
            "Résidence d'un élève fermée",
            types::ELEVE_RESIDENCE_CHANGEE,
            AggregateKind::Eleve,
            eleve,
            Some(eleve),
            json!({ "eleve_id": eleve, "residence_id": residence, "geste": "fermee" }),
        )
        .await?;
        let lignes = residences_tx(&mut tx, etab, eleve).await?;
        let dto = residence_dto(
            lignes
                .iter()
                .find(|x| x.0 == residence)
                .ok_or(EntDbError::Domain(DomainError::NotFound))?,
        );
        commit(tx).await?;
        Ok(dto)
    }

    /// Déclare un échange ponctuel de garde (ADM-78, R-A2) : le foyer du jour est remplacé pour la période.
    pub async fn exception_residence_declarer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        b: &ExceptionResidenceBody,
    ) -> Result<ExceptionResidenceDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let _ = self.dossier_exiger_eleve(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        if b.au < b.du {
            return Err(invalide("la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let max = crate::structure_etab::structure::entier(
            &mut tx,
            etab,
            "dossier.echange_garde_jours_max",
        )
        .await?;
        if (b.au - b.du).num_days() + 1 > max {
            return Err(invalide(
                "cet échange ponctuel est trop long : au-delà de la durée permise, définir une résidence",
            ));
        }
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_eleve_residence:' || $1::TEXT, 0))",
        )
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        foyer_ouvert_tx(&mut tx, etab, b.foyer_id, false).await?;
        let (connu,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_residence WHERE etablissement_id = $1 AND eleve_id = $2 AND foyer_id = $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(b.foyer_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !connu {
            return Err(conflit_msg("ce foyer n'est pas l'une des résidences connues de l'élève : définir d'abord sa résidence"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_eleve_residence_exception (id, etablissement_id, eleve_id, foyer_id, du, au, declare_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(b.foyer_id)
        .bind(b.du)
        .bind(b.au)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| db_excl(e, "un échange est déjà déclaré sur cette période"))?;
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "eleve_residence_exception",
            "Échange ponctuel de garde déclaré",
            types::ELEVE_RESIDENCE_EXCEPTION,
            AggregateKind::Eleve,
            eleve,
            Some(eleve),
            json!({ "eleve_id": eleve, "exception_id": id, "geste": "declaree" }),
        )
        .await?;
        commit(tx).await?;
        Ok(ExceptionResidenceDto {
            id,
            foyer_id: b.foyer_id,
            du: b.du,
            au: b.au,
            statut: "active".into(),
        })
    }

    /// Conteste (`contestee` : les envois du jour vont aux deux foyers) ou annule (`annulee`) un échange.
    pub async fn exception_residence_changer_statut_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        exception: Uuid,
        contester: bool,
    ) -> Result<ExceptionResidenceDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::PersonnesGerer)
            .await?;
        let _ = self.dossier_exiger_eleve(etab, actor, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<LigneException> = sqlx::query_as(
            "SELECT id, foyer_id, du, au, statut FROM ent_eleve_residence_exception
              WHERE etablissement_id = $1 AND eleve_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(eleve)
        .bind(exception)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let l = l.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let neuf = match (l.4.as_str(), contester) {
            ("annulee", _) => return Err(conflit_msg("cet échange est annulé")),
            ("active", true) => "contestee",
            ("contestee", true) => return Err(conflit_msg("cet échange est déjà contesté")),
            (_, false) => "annulee",
            _ => return Err(conflit_msg("état de l'échange incompatible")),
        };
        sqlx::query(
            "UPDATE ent_eleve_residence_exception
                SET statut = $3, contestee_le = CASE WHEN $3 = 'contestee' THEN now() ELSE NULL END,
                    annulee_le = CASE WHEN $3 = 'annulee' THEN now() ELSE annulee_le END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exception)
        .bind(neuf)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tracer_tx(
            &mut tx,
            etab,
            actor,
            "eleve_residence_exception",
            "Échange ponctuel de garde modifié",
            types::ELEVE_RESIDENCE_EXCEPTION,
            AggregateKind::Eleve,
            eleve,
            Some(eleve),
            json!({ "eleve_id": eleve, "exception_id": exception, "geste": neuf }),
        )
        .await?;
        commit(tx).await?;
        Ok(ExceptionResidenceDto {
            id: l.0,
            foyer_id: l.1,
            du: l.2,
            au: l.3,
            statut: neuf.into(),
        })
    }

    /// Résidence d'un élève : lignes, exceptions, foyer d'aujourd'hui, aperçu des quatre prochaines semaines (`responsables.lire`).
    pub async fn residence_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<ResidenceEleveDto, EntDbError> {
        self.dossier_exiger_action(etab, actor, role, Action::ResponsablesLire)
            .await?;
        let _ = self.dossier_exiger_eleve(etab, actor, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = residences_tx(&mut tx, etab, eleve).await?;
        let exc = exceptions_tx(&mut tx, etab, eleve).await?;
        let aujourdhui = super::ports::aujourdhui_tx(&mut tx, etab).await?;
        commit(tx).await?;
        let rd: Vec<Residence> = lignes.iter().filter_map(residence_domaine).collect();
        let ed = exceptions_domaine(&exc);
        Ok(ResidenceEleveDto {
            residences: lignes.iter().map(residence_dto).collect(),
            exceptions: exc
                .iter()
                .map(|e| ExceptionResidenceDto {
                    id: e.0,
                    foyer_id: e.1,
                    du: e.2,
                    au: e.3,
                    statut: e.4.clone(),
                })
                .collect(),
            aujourdhui: foyer_du_jour_dto(&foyer_du_jour(&rd, &ed, aujourdhui)),
            apercu: apercu(&rd, &ed, aujourdhui, 28)
                .iter()
                .map(|(jour, f)| JourApercuDto {
                    jour: *jour,
                    foyer: foyer_du_jour_dto(f),
                })
                .collect(),
            sans_residence: lignes.is_empty(),
        })
    }
}

/// Contrôle les chevauchements, enregistre une résidence déjà vérifiée et la trace. L'appelant tient le verrou de l'élève.
async fn residence_inserer_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    eleve: Uuid,
    r: &Residence,
    fondement: &str,
    motif: Option<&str>,
) -> Result<Uuid, EntDbError> {
    let existantes = residences_tx(&mut *conn, etab, eleve).await?;
    for e in existantes.iter().filter_map(residence_domaine) {
        if !periodes_se_chevauchent(e.du, e.au, r.du, r.au) {
            continue;
        }
        let fixe = |m: ModeResidence| {
            matches!(
                m,
                ModeResidence::Principale | ModeResidence::Accueil | ModeResidence::InternatTiers
            )
        };
        let refus = match (fixe(e.mode), fixe(r.mode), e.mode, r.mode) {
            (true, true, _, _) => Some("une seule résidence principale (ou d'accueil) à une date"),
            (true, _, _, ModeResidence::Alternee) | (_, true, ModeResidence::Alternee, _) => {
                Some("une résidence alternée ne se cumule pas avec une résidence principale : fermer l'une des deux")
            }
            (_, _, ModeResidence::Alternee, ModeResidence::Alternee) if e.foyer_id == r.foyer_id => {
                Some("ce foyer a déjà une résidence alternée sur cette période")
            }
            (_, _, ModeResidence::Temporaire, ModeResidence::Temporaire) => Some("une seule résidence temporaire à une date"),
            _ => None,
        };
        if let Some(m) = refus {
            return Err(conflit_msg(m));
        }
    }
    let id = Uuid::new_v4();
    let (rt, rc, rr, rref, rb, rj) = match &r.rythme {
        None => (None, None, None, None, None, None),
        Some(Rythme::Semaines {
            cycle,
            rang,
            ref_date,
            bascule,
        }) => (
            Some("semaines"),
            Some(i16::from(*cycle)),
            Some(i16::from(*rang)),
            Some(*ref_date),
            Some(bascule.code()),
            None,
        ),
        Some(Rythme::Jours {
            cycle_jours,
            jours,
            ref_date,
        }) => (
            Some("jours"),
            Some(*cycle_jours as i16),
            None,
            Some(*ref_date),
            None,
            Some(jours.iter().map(|j| *j as i16).collect::<Vec<i16>>()),
        ),
        Some(Rythme::Libre) => (Some("libre"), None, None, None, None, None),
    };
    sqlx::query(
        "INSERT INTO ent_eleve_residence (id, etablissement_id, eleve_id, foyer_id, mode, rythme_type, rythme_cycle, rythme_rang,
                                          rythme_ref, rythme_bascule, rythme_jours, motif_temporaire, du, au, fondement, cree_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)",
    )
    .bind(id)
    .bind(etab)
    .bind(eleve)
    .bind(r.foyer_id)
    .bind(r.mode.code())
    .bind(rt)
    .bind(rc)
    .bind(rr)
    .bind(rref)
    .bind(rb)
    .bind(rj)
    .bind(motif)
    .bind(r.du)
    .bind(r.au)
    .bind(fondement)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(|e| db_excl(e, "une seule résidence principale à une date"))?;
    tracer_tx(
        &mut *conn,
        etab,
        actor,
        "eleve_residence_changee",
        "Résidence d'un élève définie",
        types::ELEVE_RESIDENCE_CHANGEE,
        AggregateKind::Eleve,
        eleve,
        Some(eleve),
        json!({ "eleve_id": eleve, "residence_id": id, "foyer_id": r.foyer_id, "mode": r.mode.code(), "geste": "definie" }),
    )
    .await?;
    Ok(id)
}

async fn effet_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    commune_changee: bool,
) -> Result<EffetAdresseDto, EntDbError> {
    let (membres,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_foyer_membre WHERE etablissement_id = $1 AND foyer_id = $2 AND au IS NULL",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let (eleves,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT eleve_id) FROM ent_eleve_residence WHERE etablissement_id = $1 AND foyer_id = $2 AND du <= ent_aujourdhui_etab($1) AND (au IS NULL OR au >= ent_aujourdhui_etab($1))",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(EffetAdresseDto {
        foyer_id: foyer,
        membres,
        eleves_residents: eleves,
        commune_changee,
        fiches_mises_a_jour: 0,
    })
}

// ADM-21 : assistant de séparation (réutilise les écritures de ce module).
#[path = "dossier_separation.rs"]
mod separation;
