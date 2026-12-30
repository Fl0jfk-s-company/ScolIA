//! Socle 9, lots X4 et X4 bis : référentiels globaux (communes et pays du code officiel géographique,
//! base adresse nationale). Les fichiers officiels sont **téléchargés par l'opérateur** puis chargés ici :
//! aucune adresse de famille n'est jamais envoyée à un service extérieur (Q-X18).

use chrono::NaiveDate;
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::*;

/// Lignes d'un même envoi à la base.
const LOT: usize = 2000;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Commune {
    pub code: String,
    pub libelle: String,
    pub departement: String,
    /// Commune disparue (fusion) : utile pour un lieu de naissance, pas pour une adresse actuelle.
    pub disparue_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Pays {
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Adresse {
    pub numero: String,
    pub voie: String,
    pub code_postal: String,
    pub commune: String,
    pub code_insee: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionReferentiel {
    pub referentiel: String,
    pub version: String,
    pub source: String,
    pub lignes: i32,
}

fn refus(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Découpe un fichier texte délimité (guillemets doublés acceptés). Le séparateur est celui de l'en-tête
/// (`;` de la base adresse, `,` des fichiers de l'INSEE).
pub fn lire_csv(texte: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let texte = texte.trim_start_matches('\u{feff}');
    let entete = texte.lines().next().unwrap_or_default();
    let sep = if entete.matches(';').count() > entete.matches(',').count() {
        ';'
    } else {
        ','
    };
    let mut lignes: Vec<Vec<String>> = Vec::new();
    let (mut champ, mut ligne, mut guillemets) = (String::new(), Vec::new(), false);
    let mut car = texte.chars().peekable();
    while let Some(c) = car.next() {
        match c {
            '"' if guillemets && car.peek() == Some(&'"') => {
                champ.push('"');
                car.next();
            }
            '"' if guillemets => guillemets = false,
            '"' if champ.is_empty() => guillemets = true,
            '\r' if !guillemets => {}
            '\n' if !guillemets => {
                ligne.push(std::mem::take(&mut champ));
                lignes.push(std::mem::take(&mut ligne));
            }
            c if c == sep && !guillemets => ligne.push(std::mem::take(&mut champ)),
            c => champ.push(c),
        }
    }
    if !champ.is_empty() || !ligne.is_empty() {
        ligne.push(champ);
        lignes.push(ligne);
    }
    if lignes.is_empty() {
        return (vec![], vec![]);
    }
    let entete = lignes
        .remove(0)
        .into_iter()
        .map(|c| c.to_uppercase())
        .collect();
    lignes.retain(|l| l.iter().any(|c| !c.is_empty()));
    (entete, lignes)
}

fn colonne(entete: &[String], noms: &[&str]) -> Option<usize> {
    noms.iter().find_map(|n| entete.iter().position(|e| e == n))
}

fn champ(ligne: &[String], i: Option<usize>) -> String {
    i.and_then(|i| ligne.get(i))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn departement_de(code: &str) -> String {
    // Outre-mer : trois chiffres (971…), sinon les deux premiers (2A, 2B compris).
    if code.starts_with("97") || code.starts_with("98") {
        code.chars().take(3).collect()
    } else {
        code.chars().take(2).collect()
    }
}

/// Fichier des communes de l'INSEE : `v_commune_AAAA.csv` (communes en cours, `TYPECOM = COM`) ou
/// `v_commune_depuis_1943.csv` (avec `DATE_DEBUT` et `DATE_FIN`).
pub fn lire_communes(texte: &str) -> Result<Vec<(Commune, NaiveDate)>, EntDbError> {
    let (e, lignes) = lire_csv(texte);
    let (code, libelle) = (colonne(&e, &["COM"]), colonne(&e, &["LIBELLE", "NCCENR"]));
    if code.is_none() || libelle.is_none() {
        return Err(refus(
            "ce n'est pas un fichier des communes de l'INSEE (colonnes COM et LIBELLE attendues)",
        ));
    }
    let typecom = colonne(&e, &["TYPECOM"]);
    let (debut, fin) = (colonne(&e, &["DATE_DEBUT"]), colonne(&e, &["DATE_FIN"]));
    let date = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    let depart = NaiveDate::from_ymd_opt(1943, 1, 1).expect("date fixe");
    Ok(lignes
        .iter()
        // Les communes déléguées, associées et arrondissements répètent le code d'une commune.
        .filter(|l| typecom.is_none() || champ(l, typecom) == "COM")
        .map(|l| {
            let c = champ(l, code);
            (
                Commune {
                    departement: departement_de(&c),
                    code: c,
                    libelle: champ(l, libelle),
                    disparue_le: date(&champ(l, fin)),
                },
                date(&champ(l, debut)).unwrap_or(depart),
            )
        })
        .filter(|(c, _)| c.code.len() == 5 && !c.libelle.is_empty())
        .collect())
}

/// Fichier des pays de l'INSEE : `v_pays_territoire_AAAA.csv` ou `v_pays_AAAA.csv`.
pub fn lire_pays(texte: &str) -> Result<Vec<Pays>, EntDbError> {
    let (e, lignes) = lire_csv(texte);
    let (code, libelle) = (colonne(&e, &["COG"]), colonne(&e, &["LIBCOG", "LIBELLE"]));
    if code.is_none() || libelle.is_none() {
        return Err(refus(
            "ce n'est pas un fichier des pays de l'INSEE (colonnes COG et LIBCOG attendues)",
        ));
    }
    Ok(lignes
        .iter()
        .map(|l| Pays {
            code: champ(l, code),
            libelle: champ(l, libelle),
        })
        .filter(|p| p.code.len() == 5 && !p.libelle.is_empty())
        .collect())
}

/// Export départemental de la base adresse nationale (`adresses-XX.csv`, décompressé).
pub fn lire_adresses(texte: &str) -> Result<Vec<Adresse>, EntDbError> {
    let (e, lignes) = lire_csv(texte);
    let c = |n: &str| colonne(&e, &[n]);
    let (numero, rep, voie, cp, insee, commune) = (
        c("NUMERO"),
        c("REP"),
        c("NOM_VOIE"),
        c("CODE_POSTAL"),
        c("CODE_INSEE"),
        c("NOM_COMMUNE"),
    );
    if voie.is_none() || cp.is_none() || insee.is_none() || commune.is_none() {
        return Err(refus(
            "ce n'est pas un export de la base adresse (nom_voie, code_postal, code_insee, nom_commune attendus)",
        ));
    }
    Ok(lignes
        .iter()
        .map(|l| {
            let n = champ(l, numero);
            let r = champ(l, rep);
            // 99999 : numéro fictif d'un lieu-dit dans la base adresse.
            let n = if n == "99999" { String::new() } else { n };
            Adresse {
                numero: format!("{n}{}{r}", if r.is_empty() { "" } else { " " }),
                voie: champ(l, voie),
                code_postal: champ(l, cp),
                commune: champ(l, commune),
                code_insee: champ(l, insee),
            }
        })
        .filter(|a| !a.voie.is_empty() && a.code_postal.len() == 5 && a.code_insee.len() == 5)
        .collect())
}

/// Saisie de recherche : au moins `min` caractères utiles, sans joker.
fn motif_prefixe(q: &str, min: usize) -> Option<String> {
    let q: String = q
        .chars()
        .filter(|c| !matches!(c, '%' | '_' | '\\'))
        .collect();
    let q = q.trim();
    (q.chars().count() >= min).then(|| q.chars().take(80).collect())
}

impl PgEnt {
    async fn noter_version(
        t: &mut sqlx::PgConnection,
        referentiel: &str,
        version: &str,
        source: &str,
        fichier: &str,
        lignes: usize,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ref_version (id, referentiel, version, source, empreinte, lignes)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(referentiel)
        .bind(version.trim())
        .bind(source.trim())
        .bind(
            Sha256::digest(fichier.as_bytes())
                .iter()
                .map(|o| format!("{o:02x}"))
                .collect::<String>(),
        )
        .bind(i32::try_from(lignes).unwrap_or(i32::MAX))
        .execute(t)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Plateforme : ajoute ou corrige les communes du fichier. Aucune commune n'est retirée (une commune
    /// disparue reste un lieu de naissance).
    pub async fn referentiel_communes_charger(
        &self,
        fichier: &str,
        version: &str,
        source: &str,
    ) -> Result<usize, EntDbError> {
        let communes = lire_communes(fichier)?;
        if communes.is_empty() {
            return Err(refus("aucune commune dans ce fichier"));
        }
        let mut t = self.pool().begin().await.map_err(db)?;
        for lot in communes.chunks(LOT) {
            let code: Vec<&str> = lot.iter().map(|(c, _)| c.code.as_str()).collect();
            let lib: Vec<&str> = lot.iter().map(|(c, _)| c.libelle.as_str()).collect();
            let dep: Vec<&str> = lot.iter().map(|(c, _)| c.departement.as_str()).collect();
            let du: Vec<NaiveDate> = lot.iter().map(|(_, d)| *d).collect();
            let au: Vec<Option<NaiveDate>> = lot.iter().map(|(c, _)| c.disparue_le).collect();
            sqlx::query(
                "INSERT INTO ref_cog_commune (code, libelle, libelle_norm, departement, du, au)
                 SELECT DISTINCT ON (c, l, d) c, l, lower(ent_unaccent(l)), p, d, f
                   FROM unnest($1::text[], $2::text[], $3::text[], $4::date[], $5::date[]) AS x(c, l, p, d, f)
                 ON CONFLICT (code, libelle, du) DO UPDATE SET au = EXCLUDED.au, departement = EXCLUDED.departement",
            )
            .bind(&code)
            .bind(&lib)
            .bind(&dep)
            .bind(&du)
            .bind(&au)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        }
        Self::noter_version(
            &mut t,
            "cog_communes",
            version,
            source,
            fichier,
            communes.len(),
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(communes.len())
    }

    pub async fn referentiel_pays_charger(
        &self,
        fichier: &str,
        version: &str,
        source: &str,
    ) -> Result<usize, EntDbError> {
        let pays = lire_pays(fichier)?;
        if pays.is_empty() {
            return Err(refus("aucun pays dans ce fichier"));
        }
        let mut t = self.pool().begin().await.map_err(db)?;
        let code: Vec<&str> = pays.iter().map(|p| p.code.as_str()).collect();
        let lib: Vec<&str> = pays.iter().map(|p| p.libelle.as_str()).collect();
        sqlx::query(
            "INSERT INTO ref_cog_pays (code, libelle, libelle_norm)
             SELECT DISTINCT ON (c) c, l, lower(ent_unaccent(l)) FROM unnest($1::text[], $2::text[]) AS x(c, l)
             ON CONFLICT (code) DO UPDATE SET libelle = EXCLUDED.libelle, libelle_norm = EXCLUDED.libelle_norm",
        )
        .bind(&code)
        .bind(&lib)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        Self::noter_version(&mut t, "cog_pays", version, source, fichier, pays.len()).await?;
        t.commit().await.map_err(db)?;
        Ok(pays.len())
    }

    /// Un fichier par département : ses adresses remplacent les précédentes des mêmes communes.
    pub async fn referentiel_adresses_charger(
        &self,
        fichier: &str,
        version: &str,
        source: &str,
    ) -> Result<usize, EntDbError> {
        let adresses = lire_adresses(fichier)?;
        if adresses.is_empty() {
            return Err(refus("aucune adresse dans ce fichier"));
        }
        let mut t = self.pool().begin().await.map_err(db)?;
        let insee: Vec<&str> = adresses
            .iter()
            .map(|a| a.code_insee.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        sqlx::query("DELETE FROM ref_adresse_ban WHERE code_insee = ANY($1)")
            .bind(&insee)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        for lot in adresses.chunks(LOT) {
            let v = |f: fn(&Adresse) -> &str| lot.iter().map(f).collect::<Vec<&str>>();
            sqlx::query(
                "INSERT INTO ref_adresse_ban (code_insee, code_postal, commune, numero, voie, voie_norm)
                 SELECT i, p, c, n, v, lower(ent_unaccent(v || ' ' || c))
                   FROM unnest($1::text[], $2::text[], $3::text[], $4::text[], $5::text[]) AS x(i, p, c, n, v)
                 ON CONFLICT DO NOTHING",
            )
            .bind(v(|a| &a.code_insee))
            .bind(v(|a| &a.code_postal))
            .bind(v(|a| &a.commune))
            .bind(v(|a| &a.numero))
            .bind(v(|a| &a.voie))
            .execute(&mut *t)
            .await
            .map_err(db)?;
        }
        Self::noter_version(&mut t, "ban", version, source, fichier, adresses.len()).await?;
        t.commit().await.map_err(db)?;
        Ok(adresses.len())
    }

    /// Communes dont le nom commence par `q` ; les communes en cours passent devant les disparues.
    pub async fn referentiel_communes(&self, q: &str) -> Result<Vec<Commune>, EntDbError> {
        let Some(q) = motif_prefixe(q, 2) else {
            return Ok(vec![]);
        };
        let r: Vec<(String, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT code, libelle, departement, au FROM ref_cog_commune
              WHERE libelle_norm LIKE lower(ent_unaccent($1)) || '%'
              ORDER BY au IS NOT NULL, libelle_norm, code LIMIT 20",
        )
        .bind(q)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        Ok(r.into_iter()
            .map(|(code, libelle, departement, disparue_le)| Commune {
                code,
                libelle,
                departement,
                disparue_le,
            })
            .collect())
    }

    pub async fn referentiel_pays(&self, q: &str) -> Result<Vec<Pays>, EntDbError> {
        let Some(q) = motif_prefixe(q, 2) else {
            return Ok(vec![]);
        };
        let r: Vec<(String, String)> = sqlx::query_as(
            "SELECT code, libelle FROM ref_cog_pays
              WHERE libelle_norm LIKE lower(ent_unaccent($1)) || '%' ORDER BY libelle_norm LIMIT 20",
        )
        .bind(q)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        Ok(r.into_iter()
            .map(|(code, libelle)| Pays { code, libelle })
            .collect())
    }

    /// Adresses : `q` = « 12 rue des lilas » ou « rue des lilas » ; `code_postal` facultatif.
    pub async fn referentiel_adresses(
        &self,
        q: &str,
        code_postal: Option<&str>,
    ) -> Result<Vec<Adresse>, EntDbError> {
        let Some(q) = motif_prefixe(q, 3) else {
            return Ok(vec![]);
        };
        // Un numéro en tête (« 12 », « 12bis », « 12 bis ») cible les numéros de la voie.
        let (numero, voie) = match q.split_once(' ') {
            Some((n, reste)) if n.chars().next().is_some_and(|c| c.is_ascii_digit()) => {
                let reste = reste.trim_start();
                match reste.split_once(' ') {
                    Some((s, r))
                        if ["bis", "ter", "quater"].contains(&s.to_lowercase().as_str()) =>
                    {
                        (format!("{n} {s}"), r.to_string())
                    }
                    _ => (n.to_string(), reste.to_string()),
                }
            }
            _ => (String::new(), q.clone()),
        };
        if voie.chars().count() < 3 {
            return Ok(vec![]);
        }
        let cp = code_postal
            .map(str::trim)
            .filter(|c| c.len() == 5 && c.bytes().all(|b| b.is_ascii_digit()));
        let r: Vec<(String, String, String, String, String)> = sqlx::query_as(
            "SELECT numero, voie, code_postal, commune, code_insee FROM ref_adresse_ban
              WHERE ($1::text IS NULL OR code_postal = $1)
                AND voie_norm LIKE lower(ent_unaccent($2)) || '%'
                AND ($3 = '' OR lower(numero) = lower($3))
              ORDER BY voie_norm, length(numero), numero LIMIT 10",
        )
        .bind(cp)
        .bind(voie)
        .bind(numero)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        Ok(r.into_iter()
            .map(|(numero, voie, code_postal, commune, code_insee)| Adresse {
                numero,
                voie,
                code_postal,
                commune,
                code_insee,
            })
            .collect())
    }

    /// Dernière version chargée de chaque référentiel (écran d'information).
    pub async fn referentiel_versions(&self) -> Result<Vec<VersionReferentiel>, EntDbError> {
        let r: Vec<(String, String, String, i32)> = sqlx::query_as(
            "SELECT DISTINCT ON (referentiel) referentiel, version, source, lignes
               FROM ref_version ORDER BY referentiel, charge_le DESC",
        )
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        Ok(r.into_iter()
            .map(
                |(referentiel, version, source, lignes)| VersionReferentiel {
                    referentiel,
                    version,
                    source,
                    lignes,
                },
            )
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_avec_guillemets_et_point_virgule() {
        let (e, l) = lire_csv("\u{feff}a;b\n\"x;\"\"y\"\"\";2\r\n\n3;4");
        assert_eq!(e, vec!["A", "B"]);
        assert_eq!(l, vec![vec!["x;\"y\"", "2"], vec!["3", "4"]]);
    }

    #[test]
    fn communes_de_l_insee() {
        let f = "TYPECOM,COM,REG,DEP,LIBELLE\nCOM,69123,84,69,Lyon\nARM,69381,84,69,Lyon 1er\nCOM,97105,01,971,Basse-Terre\n";
        let c = lire_communes(f).unwrap();
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].0.departement, "971");
        assert!(lire_communes("x,y\n1,2\n").is_err());
    }

    #[test]
    fn adresses_de_la_base_nationale() {
        let f = "id;numero;rep;nom_voie;code_postal;code_insee;nom_commune\n1;12;bis;Rue des Lilas;69001;69381;Lyon\n2;99999;;Lieu-dit Le Bas;69001;69381;Lyon\n";
        let a = lire_adresses(f).unwrap();
        assert_eq!(a[0].numero, "12 bis");
        assert_eq!(a[1].numero, "");
    }
}
