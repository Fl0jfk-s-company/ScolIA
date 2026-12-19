//! Socle 44, lot M4 (migration 4402) : import de l'inventaire existant (tableur), inventaire par pointage, étiquettes.
//!
//! - **Droits** : gérer (`agenda.lieux.gerer`), comme M1. Rien n'est envoyé (R-M7), rien n'est facturé (R-M8).
//! - L'import est **tout ou rien** : une seule ligne en erreur et rien n'est créé ; la simulation (`appliquer = false`) donne le
//!   même rapport sans rien écrire. Une étiquette déjà présente est signalée et ignorée, jamais écrasée.
//! - Un inventaire est une campagne de pointage ; un seul est ouvert par établissement. La clôture ne change l'état d'aucun bien :
//!   les « non retrouvés » sont listés, et c'est un geste explicite (`materiel_bien_etat`) qui les marque perdus (conception §4.9).
//! - Les pointages sont en ajout seul ; pointer deux fois le même bien est sans effet.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::materiel_m1::{BienSaisie, BienVue, CATEGORIES};
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte, tx};

/// Lignes d'un import au plus (garde-fou de taille).
pub const IMPORT_MAX_LIGNES: usize = 2000;

#[derive(Debug, Clone, Deserialize)]
pub struct ImportSaisie {
    /// Contenu du tableur exporté en CSV (séparateur `;`, `,` ou tabulation, une ligne d'en-tête).
    pub contenu: String,
    /// Faux : simulation, rien n'est écrit.
    #[serde(default)]
    pub appliquer: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ErreurImport {
    /// Numéro de ligne du fichier (l'en-tête est la ligne 1).
    pub ligne: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportRapport {
    pub lignes_lues: usize,
    pub a_creer: usize,
    pub deja_presents: Vec<String>,
    pub erreurs: Vec<ErreurImport>,
    /// Biens réellement créés (0 en simulation ou si une ligne est en erreur).
    pub crees: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct InventaireSaisie {
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct InventaireVue {
    pub id: Uuid,
    pub libelle: String,
    pub statut: String,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    /// Biens à pointer : tout bien non réformé et non perdu à l'ouverture de la liste.
    pub attendus: i64,
    pub pointes: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PointageSaisie {
    pub etiquette: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PointageVue {
    pub etiquette: String,
    pub libelle: String,
    /// Déjà pointé dans cet inventaire (geste sans effet).
    pub deja: bool,
    /// Le bien était déclaré perdu ou réformé : à examiner (retour en service par un geste explicite).
    pub a_examiner: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct EtiquetteVue {
    pub etiquette: String,
    pub libelle: String,
    pub lieu_libelle: Option<String>,
    /// Contenu du code lu au scan (lot M6) : `MAT:<étiquette>`.
    pub code: String,
}

/// Règles pures et analyse du tableur.
pub mod regles {
    use super::*;

    /// Code de catégorie à partir d'un libellé de tableur (casse, accents et pluriel indifférents).
    pub fn categorie_de(t: &str) -> Option<&'static str> {
        let m: String = t
            .trim()
            .to_lowercase()
            .chars()
            .map(|c| match c {
                'é' | 'è' | 'ê' => 'e',
                'à' | 'â' => 'a',
                'ï' | 'î' => 'i',
                'ô' => 'o',
                'ù' | 'û' => 'u',
                c => c,
            })
            .collect();
        let m = m.trim_end_matches('s');
        CATEGORIES.iter().copied().find(|c| *c == m).or(match m {
            "manuel scolaire" | "livre" => Some("manuel"),
            "ordinateur" | "numerique" | "tablette" | "pc" => Some("informatique"),
            "video" | "audio" | "audiovisuel" | "videoprojecteur" => Some("audiovisuel"),
            "cle" | "clef" => Some("cle"),
            "labo" => Some("laboratoire"),
            _ => None,
        })
    }

    fn separateur(entete: &str) -> char {
        [';', '\t', ',']
            .into_iter()
            .max_by_key(|s| entete.matches(*s).count())
            .unwrap_or(';')
    }

    /// Découpe une ligne CSV en respectant les guillemets (`"a;b"`, `""` pour un guillemet).
    fn decouper(l: &str, sep: char) -> Vec<String> {
        let mut cases = Vec::new();
        let mut cur = String::new();
        let mut guillemets = false;
        let mut it = l.chars().peekable();
        while let Some(c) = it.next() {
            match c {
                '"' if guillemets && it.peek() == Some(&'"') => {
                    cur.push('"');
                    it.next();
                }
                '"' => guillemets = !guillemets,
                c if c == sep && !guillemets => {
                    cases.push(std::mem::take(&mut cur).trim().to_string())
                }
                c => cur.push(c),
            }
        }
        cases.push(cur.trim().to_string());
        cases
    }

    fn colonne(entete: &[String], noms: &[&str]) -> Option<usize> {
        entete.iter().position(|e| {
            let e = e.to_lowercase();
            noms.iter().any(|n| e == *n)
        })
    }

    /// Analyse le CSV : biens saisis valides et erreurs par ligne. Ne touche pas à la base.
    pub fn analyser(
        contenu: &str,
    ) -> Result<(Vec<(usize, BienSaisie)>, Vec<ErreurImport>), String> {
        let contenu = contenu.trim_start_matches('\u{feff}');
        let mut lignes = contenu
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.trim().is_empty());
        let (_, entete) = lignes
            .next()
            .ok_or_else(|| "Le fichier est vide.".to_string())?;
        let sep = separateur(entete);
        let cols: Vec<String> = decouper(entete, sep);
        let (Some(c_eti), Some(c_lib)) = (
            colonne(&cols, &["etiquette", "étiquette"]),
            colonne(&cols, &["libelle", "libellé", "designation", "désignation"]),
        ) else {
            return Err("Colonnes obligatoires : étiquette et libellé (ou désignation).".into());
        };
        let c_cat = colonne(&cols, &["categorie", "catégorie"]);
        let c_serie = colonne(
            &cols,
            &[
                "numero de serie",
                "numéro de série",
                "serie",
                "série",
                "n° de série",
            ],
        );
        let c_lieu = colonne(&cols, &["lieu", "lieu de rangement", "salle"]);
        let c_acq = colonne(&cols, &["acquis le", "date d'acquisition", "acquisition"]);
        let mut ok = Vec::new();
        let mut erreurs = Vec::new();
        let mut vues = std::collections::HashSet::new();
        for (i, l) in lignes {
            if ok.len() + erreurs.len() >= IMPORT_MAX_LIGNES {
                erreurs.push(ErreurImport {
                    ligne: i + 1,
                    message: format!("Plus de {IMPORT_MAX_LIGNES} lignes : découpez le fichier."),
                });
                break;
            }
            let c: Vec<String> = decouper(l, sep);
            let get =
                |k: Option<usize>| k.and_then(|k| c.get(k)).cloned().filter(|t| !t.is_empty());
            let etiquette = get(Some(c_eti)).unwrap_or_default();
            let libelle = get(Some(c_lib)).unwrap_or_default();
            if etiquette.is_empty() || etiquette.chars().count() > 60 {
                erreurs.push(ErreurImport {
                    ligne: i + 1,
                    message: "Étiquette absente ou trop longue (60 caractères).".into(),
                });
                continue;
            }
            if libelle.is_empty() || libelle.chars().count() > 200 {
                erreurs.push(ErreurImport {
                    ligne: i + 1,
                    message: "Libellé absent ou trop long (200 caractères).".into(),
                });
                continue;
            }
            let categorie = match get(c_cat) {
                None => "autre",
                Some(t) => match categorie_de(&t) {
                    Some(c) => c,
                    None => {
                        erreurs.push(ErreurImport {
                            ligne: i + 1,
                            message: format!("Catégorie inconnue : « {t} »."),
                        });
                        continue;
                    }
                },
            };
            let acquis_le = match get(c_acq) {
                None => None,
                Some(t) => match NaiveDate::parse_from_str(&t, "%Y-%m-%d")
                    .or_else(|_| NaiveDate::parse_from_str(&t, "%d/%m/%Y"))
                {
                    Ok(d) => Some(d),
                    Err(_) => {
                        erreurs.push(ErreurImport { ligne: i + 1, message: format!("Date d'acquisition illisible : « {t} » (AAAA-MM-JJ ou JJ/MM/AAAA).") });
                        continue;
                    }
                },
            };
            let serie = get(c_serie);
            let lieu = get(c_lieu);
            if serie.as_deref().is_some_and(|s| s.chars().count() > 100)
                || lieu.as_deref().is_some_and(|s| s.chars().count() > 120)
            {
                erreurs.push(ErreurImport {
                    ligne: i + 1,
                    message: "Numéro de série (100) ou lieu (120) trop long.".into(),
                });
                continue;
            }
            if !vues.insert(etiquette.clone()) {
                erreurs.push(ErreurImport {
                    ligne: i + 1,
                    message: format!("Étiquette en double dans le fichier : « {etiquette} »."),
                });
                continue;
            }
            ok.push((
                i + 1,
                BienSaisie {
                    etiquette,
                    categorie: categorie.to_string(),
                    libelle,
                    numero_serie: serie,
                    acquis_le,
                    lieu_libelle: lieu,
                },
            ));
        }
        Ok((ok, erreurs))
    }

    /// Contenu du code d'une étiquette (lu au scan par le lot M6).
    pub fn code_etiquette(etiquette: &str) -> String {
        format!("MAT:{etiquette}")
    }
}

const SELECT_INVENTAIRE: &str = "SELECT i.id, i.libelle, i.statut, i.ouvert_le, i.clos_le,
    (SELECT count(*) FROM ent_materiel_bien b WHERE b.etablissement_id = i.etablissement_id AND b.etat IN ('en_service', 'en_reparation')) AS attendus,
    (SELECT count(*) FROM ent_materiel_pointage p WHERE p.etablissement_id = i.etablissement_id AND p.inventaire_id = i.id) AS pointes
    FROM ent_materiel_inventaire i";

impl PgEnt {
    /// Importe un tableur d'inventaire : simulation ou application (tout ou rien).
    pub async fn materiel_import(
        &self,
        a: &Acteur<'_>,
        s: ImportSaisie,
    ) -> Result<ImportRapport, EntDbError> {
        self.materiel_gerer(a).await?;
        if s.contenu.len() > 2_000_000 {
            return Err(invalide());
        }
        let (valides, erreurs) = regles::analyser(&s.contenu).map_err(|_| invalide())?;
        let lues = valides.len() + erreurs.len();
        let mut t = tx(self, a).await?;
        let etiquettes: Vec<String> = valides.iter().map(|(_, b)| b.etiquette.clone()).collect();
        let presentes: Vec<String> = sqlx::query_scalar("SELECT etiquette FROM ent_materiel_bien WHERE etablissement_id = $1 AND etiquette = ANY($2) ORDER BY etiquette")
            .bind(a.etablissement_id)
            .bind(&etiquettes)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        let nouveaux: Vec<&BienSaisie> = valides
            .iter()
            .map(|(_, b)| b)
            .filter(|b| !presentes.contains(&b.etiquette))
            .collect();
        let mut rapport = ImportRapport {
            lignes_lues: lues,
            a_creer: nouveaux.len(),
            deja_presents: presentes,
            erreurs,
            crees: 0,
        };
        if s.appliquer && rapport.erreurs.is_empty() {
            for b in &nouveaux {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_materiel_bien (id, etablissement_id, etiquette, categorie, libelle, numero_serie, acquis_le, lieu_libelle) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
                    .bind(id)
                    .bind(a.etablissement_id)
                    .bind(&b.etiquette)
                    .bind(&b.categorie)
                    .bind(&b.libelle)
                    .bind(&b.numero_serie)
                    .bind(b.acquis_le)
                    .bind(&b.lieu_libelle)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, detail, par_user_id) VALUES ($1,$2,$3,'importe','import du tableur',$4)")
                    .bind(Uuid::new_v4())
                    .bind(a.etablissement_id)
                    .bind(id)
                    .bind(a.user_id)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                rapport.crees += 1;
            }
        }
        t.commit().await.map_err(db)?;
        Ok(rapport)
    }

    /// Ouvre un inventaire par pointage (un seul à la fois).
    pub async fn materiel_inventaire_ouvrir(
        &self,
        a: &Acteur<'_>,
        s: InventaireSaisie,
    ) -> Result<InventaireVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let libelle = texte(&s.libelle, 120)?;
        let mut t = tx(self, a).await?;
        let ouvert: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_inventaire WHERE etablissement_id = $1 AND statut = 'ouvert')")
            .bind(a.etablissement_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if ouvert {
            return Err(conflit());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_materiel_inventaire (id, etablissement_id, libelle, ouvert_par_user_id) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(&libelle)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let v = inventaire(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Les inventaires, le plus récent d'abord (le premier peut être ouvert).
    pub async fn materiel_inventaires(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<InventaireVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, InventaireVue>(&format!(
            "{SELECT_INVENTAIRE} WHERE i.etablissement_id = $1 ORDER BY i.ouvert_le DESC LIMIT 50"
        ))
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Pointe un bien par son étiquette dans un inventaire ouvert. Sans effet s'il est déjà pointé.
    pub async fn materiel_pointer(
        &self,
        a: &Acteur<'_>,
        inventaire_id: Uuid,
        s: PointageSaisie,
    ) -> Result<PointageVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let etiquette = texte(&s.etiquette, 60)?;
        let mut t = tx(self, a).await?;
        let statut: String = sqlx::query_scalar("SELECT statut FROM ent_materiel_inventaire WHERE etablissement_id = $1 AND id = $2 FOR SHARE")
            .bind(a.etablissement_id)
            .bind(inventaire_id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "ouvert" {
            return Err(conflit());
        }
        let (bien_id, libelle, etat): (Uuid, String, String) = sqlx::query_as("SELECT id, libelle, etat FROM ent_materiel_bien WHERE etablissement_id = $1 AND etiquette = $2")
            .bind(a.etablissement_id)
            .bind(&etiquette)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let nouveau = sqlx::query("INSERT INTO ent_materiel_pointage (id, etablissement_id, inventaire_id, bien_id, pointe_par_user_id) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (inventaire_id, bien_id) DO NOTHING")
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(inventaire_id)
            .bind(bien_id)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected()
            == 1;
        if nouveau {
            sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, detail, par_user_id) VALUES ($1,$2,$3,'pointe',NULL,$4)")
                .bind(Uuid::new_v4())
                .bind(a.etablissement_id)
                .bind(bien_id)
                .bind(a.user_id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        t.commit().await.map_err(db)?;
        Ok(PointageVue {
            etiquette,
            libelle,
            deja: !nouveau,
            a_examiner: matches!(etat.as_str(), "perdu" | "reforme"),
        })
    }

    /// Les biens attendus mais non pointés (« non retrouvés »). Rien n'est modifié : c'est le gestionnaire qui décide.
    pub async fn materiel_inventaire_ecarts(
        &self,
        a: &Acteur<'_>,
        inventaire_id: Uuid,
    ) -> Result<Vec<BienVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_inventaire WHERE etablissement_id = $1 AND id = $2)")
            .bind(a.etablissement_id)
            .bind(inventaire_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let l = sqlx::query_as::<_, BienVue>(
            "SELECT b.id, b.etiquette, b.categorie, b.libelle, b.numero_serie, b.acquis_le, b.lieu_libelle, b.etat, b.version, b.reservable,
                EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = b.etablissement_id AND p.bien_id = b.id AND p.retour_le IS NULL) AS prete
             FROM ent_materiel_bien b
             WHERE b.etablissement_id = $1 AND b.etat IN ('en_service', 'en_reparation')
               AND NOT EXISTS (SELECT 1 FROM ent_materiel_pointage p WHERE p.etablissement_id = b.etablissement_id AND p.inventaire_id = $2 AND p.bien_id = b.id)
             ORDER BY b.etiquette LIMIT 2000",
        )
        .bind(a.etablissement_id)
        .bind(inventaire_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Clôt l'inventaire ouvert. Aucun bien n'est modifié.
    pub async fn materiel_inventaire_clore(
        &self,
        a: &Acteur<'_>,
        inventaire_id: Uuid,
    ) -> Result<InventaireVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let statut: String = sqlx::query_scalar("SELECT statut FROM ent_materiel_inventaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(inventaire_id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "ouvert" {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_materiel_inventaire SET statut = 'clos', clos_par_user_id = $3, clos_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(inventaire_id)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let v = inventaire(&mut t, a, inventaire_id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Données des étiquettes à imprimer : les biens non perdus ni réformés, filtrables par catégorie.
    pub async fn materiel_etiquettes(
        &self,
        a: &Acteur<'_>,
        categorie: Option<&str>,
    ) -> Result<Vec<EtiquetteVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        if categorie.is_some_and(|c| !CATEGORIES.contains(&c)) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, EtiquetteVue>(
            "SELECT etiquette, libelle, lieu_libelle, 'MAT:' || etiquette AS code FROM ent_materiel_bien
             WHERE etablissement_id = $1 AND etat IN ('en_service', 'en_reparation') AND ($2::text IS NULL OR categorie = $2)
             ORDER BY etiquette LIMIT 2000",
        )
        .bind(a.etablissement_id)
        .bind(categorie)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }
}

async fn inventaire(
    c: &mut sqlx::PgConnection,
    a: &Acteur<'_>,
    id: Uuid,
) -> Result<InventaireVue, EntDbError> {
    sqlx::query_as::<_, InventaireVue>(&format!(
        "{SELECT_INVENTAIRE} WHERE i.etablissement_id = $1 AND i.id = $2"
    ))
    .bind(a.etablissement_id)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

#[cfg(test)]
mod tests {
    use super::regles::*;

    #[test]
    fn categories_souples() {
        assert_eq!(categorie_de("Informatique"), Some("informatique"));
        assert_eq!(categorie_de(" Clés "), Some("cle"));
        assert_eq!(categorie_de("Manuels"), Some("manuel"));
        assert_eq!(categorie_de("Laboratoire"), Some("laboratoire"));
        assert_eq!(categorie_de("voiture"), None);
    }

    #[test]
    fn analyse_valide_et_erreurs_par_ligne() {
        let csv = "Étiquette;Catégorie;Libellé;Numéro de série;Lieu;Acquis le\n\
                   TAB-1;Informatique;Tablette;SN1;Salle info;2024-09-01\n\
                   TAB-2;Informatique;Tablette;;;\n\
                   \n\
                   TAB-1;Informatique;Doublon;;;\n\
                   VID-1;Hologramme;Projecteur;;;\n\
                   ;Autre;Sans étiquette;;;\n\
                   LIV-1;Manuels;Maths 4e;;CDI;01/09/2023\n\
                   X-1;Autre;Date;;;pas une date\n";
        let (ok, err) = analyser(csv).unwrap();
        assert_eq!(
            ok.iter()
                .map(|(_, b)| b.etiquette.as_str())
                .collect::<Vec<_>>(),
            ["TAB-1", "TAB-2", "LIV-1"]
        );
        assert_eq!(ok[2].1.categorie, "manuel");
        assert_eq!(
            ok[2].1.acquis_le.map(|d| d.to_string()).as_deref(),
            Some("2023-09-01")
        );
        assert_eq!(
            err.iter().map(|e| e.ligne).collect::<Vec<_>>(),
            [5, 6, 7, 9]
        );
    }

    #[test]
    fn en_tete_obligatoire_et_separateurs() {
        assert!(analyser("").is_err());
        assert!(analyser("nom;prix\nx;1").is_err());
        let (ok, err) = analyser("\u{feff}etiquette,designation\nA1,\"Câble, HDMI\"\n").unwrap();
        assert!(err.is_empty() && ok.len() == 1);
        assert_eq!(ok[0].1.libelle, "Câble, HDMI");
        let (ok, _) = analyser("etiquette\tlibelle\nA1\tPrise\n").unwrap();
        assert_eq!(ok[0].1.libelle, "Prise");
    }

    #[test]
    fn code_d_etiquette() {
        assert_eq!(code_etiquette("TAB-001"), "MAT:TAB-001");
    }
}
