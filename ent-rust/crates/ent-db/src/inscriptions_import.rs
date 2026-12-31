//! I11 (INS-51) : la liste des élèves affectés par l'administration crée des **dossiers** « affectes » à compléter,
//! jamais des élèves. L'aperçu et l'application lisent la même chose ; le contrôle des doublons se fait dans la
//! transaction qui écrit, sous un verrou de la campagne (deux imports simultanés ne créent pas deux dossiers).
//! Les formats nationaux (Affelnet, SIECLE) attendent leurs spécifications : ici, un tableur au format documenté.
//! Si la personne le demande, la famille reçoit un message : son adresse devient celle du dossier (elle le voit après
//! le code de vérification de la préinscription), qui passe à « à compléter ».

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::inscriptions::ResponsableFormulaireDto;
use ent_types::inscriptions_import::{
    ImportAffectesBody, ImportAffectesDto, LigneImportAffectesDto, COLONNES_AFFECTES,
};
use uuid::Uuid;

use crate::imports::{decouper_ligne, lire_date};
use crate::inscriptions::{commit, db, invalide, suivi_tx};
use crate::inscriptions_reactions::base_publique;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const LIGNES_MAX: usize = 2000;
const TAILLE_MAX: usize = 500 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Affecte {
    pub ligne: u32,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub sexe: Option<String>,
    pub ine: Option<String>,
    pub niveau: Option<String>,
    pub responsable: Option<(String, Option<String>, Option<String>, Option<String>)>,
    pub rejet: Option<&'static str>,
}

fn cle(nom: &str, prenom: &str, naissance: Option<NaiveDate>) -> String {
    format!(
        "{}|{}|{}",
        domain_eleve::cle_nom_doublon(nom),
        domain_eleve::cle_nom_doublon(prenom),
        naissance.map(|d| d.to_string()).unwrap_or_default()
    )
}

/// Lecture du fichier sans la base : une ligne illisible porte son motif, le fichier entier n'est refusé que si son
/// en-tête ne se comprend pas.
pub(crate) fn lire_affectes(contenu: &str) -> Result<Vec<Affecte>, EntDbError> {
    if contenu.len() > TAILLE_MAX {
        return Err(invalide("fichier trop volumineux (500 Ko au plus)"));
    }
    let mut lignes = contenu
        .trim_start_matches('\u{feff}')
        .lines()
        .enumerate()
        .filter(|(_, l)| !l.chars().all(|c| c == ';' || c.is_whitespace()));
    let Some((_, entete)) = lignes.next() else {
        return Err(invalide("fichier vide"));
    };
    let entete: Vec<String> = decouper_ligne(entete)
        .into_iter()
        .map(|c| c.to_lowercase())
        .collect();
    let connues: Vec<&str> = COLONNES_AFFECTES.split(';').collect();
    if entete
        .iter()
        .any(|c| !c.is_empty() && !connues.contains(&c.as_str()))
    {
        return Err(invalide(
            "colonne inconnue dans l'en-tête (colonnes séparées par des points-virgules)",
        ));
    }
    if ["nom", "prenom", "date_naissance"]
        .iter()
        .any(|c| !entete.iter().any(|e| e == c))
    {
        return Err(invalide(
            "en-tête incomplet : nom, prenom et date_naissance sont obligatoires",
        ));
    }
    let mut vus: HashSet<String> = HashSet::new();
    let mut r = Vec::new();
    for (i, l) in lignes {
        if r.len() >= LIGNES_MAX {
            return Err(invalide("trop de lignes (2000 au plus)"));
        }
        let valeurs = decouper_ligne(l);
        let v = |nom: &str| {
            entete
                .iter()
                .position(|c| c == nom)
                .and_then(|i| valeurs.get(i))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let nom = v("nom").unwrap_or_default();
        let prenom = v("prenom").unwrap_or_default();
        let naissance = v("date_naissance").and_then(|d| lire_date(&d));
        let sexe = v("sexe").map(|s| s.to_uppercase());
        let ine = v("ine").map(|s| s.to_uppercase());
        let responsable = v("resp1_nom").map(|n| {
            (
                n,
                v("resp1_prenom"),
                v("resp1_email").map(|e| e.to_lowercase()),
                v("resp1_telephone"),
            )
        });
        let mut rejet = if nom.is_empty() || prenom.is_empty() {
            Some("nom ou prénom absent")
        } else if nom.chars().count() > 100 || prenom.chars().count() > 100 {
            Some("nom ou prénom trop long")
        } else if naissance.is_none() {
            Some("date de naissance absente ou illisible (JJ/MM/AAAA)")
        } else if sexe.as_deref().is_some_and(|s| s != "F" && s != "M") {
            Some("sexe : F ou M")
        } else if ine
            .as_deref()
            .is_some_and(|i| i.len() != 11 || !i.chars().all(|c| c.is_ascii_alphanumeric()))
        {
            Some("INE : 11 lettres ou chiffres")
        } else if responsable
            .as_ref()
            .and_then(|r| r.2.as_deref())
            .is_some_and(|e| !e.contains('@') || e.len() > 254)
        {
            Some("adresse e-mail du responsable illisible")
        } else {
            None
        };
        if rejet.is_none() {
            let par_identite = cle(&nom, &prenom, naissance);
            let doublon =
                vus.contains(&par_identite) || ine.as_ref().is_some_and(|i| vus.contains(i));
            if doublon {
                rejet = Some("ligne en double dans le fichier");
            } else {
                vus.insert(par_identite);
                if let Some(i) = &ine {
                    vus.insert(i.clone());
                }
            }
        }
        r.push(Affecte {
            ligne: u32::try_from(i + 1).unwrap_or(u32::MAX),
            nom,
            prenom,
            date_naissance: naissance,
            sexe,
            ine,
            niveau: v("niveau").map(|n| n.to_uppercase()),
            responsable,
            rejet,
        });
    }
    Ok(r)
}

impl PgEnt {
    pub async fn importer_affectes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        b: &ImportAffectesBody,
    ) -> Result<ImportAffectesDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.ins_exiger(etab, actor, role, Action::ImportsAppliquer)
            .await?;
        let lus = lire_affectes(&b.contenu)?;
        let coffre = crate::champs_chiffres::ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1))")
            .bind(format!("import_affectes:{campagne}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let c: Option<(String, String)> = sqlx::query_as(
            "SELECT nature, statut FROM ent_inscription_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nature, statut) = c.ok_or_else(crate::inscriptions::introuvable)?;
        if nature != "affectes" {
            return Err(invalide(
                "cette campagne n'est pas une campagne d'élèves affectés",
            ));
        }
        if matches!(statut.as_str(), "fermee" | "archivee") {
            return Err(invalide("cette campagne est fermée"));
        }
        let niveaux: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT upper(niveau_code) FROM ent_inscription_offre
              WHERE etablissement_id = $1 AND campagne_id = $2 AND archivee_le IS NULL",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let existants: Vec<(String, String, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT eleve_nom, eleve_prenom, eleve_date_naissance, eleve_ine FROM ent_inscription_dossier
              WHERE etablissement_id = $1 AND campagne_id = $2 AND etat <> 'annule'",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let deja: HashSet<String> = existants
            .iter()
            .flat_map(|(n, p, d, i)| [Some(cle(n, p, *d)), i.as_ref().map(|i| i.to_uppercase())])
            .flatten()
            .collect();

        let mut lignes = Vec::with_capacity(lus.len());
        let mut crees = 0_u32;
        // Une démarche et un seul message par adresse : les frères et sœurs d'un même fichier se retrouvent ensemble.
        let mut familles: HashMap<String, Uuid> = HashMap::new();
        let etablissement = if b.appliquer && b.prevenir {
            crate::inscriptions_accords::nom_etablissement_tx(&mut tx, etab).await?
        } else {
            String::new()
        };
        for a in lus {
            let (sort, motif) = if let Some(m) = a.rejet {
                ("rejet", Some(m.to_string()))
            } else if deja.contains(&cle(&a.nom, &a.prenom, a.date_naissance))
                || a.ine.as_ref().is_some_and(|i| deja.contains(i))
            {
                (
                    "deja_present",
                    Some("un dossier de cette campagne porte déjà cet élève".to_string()),
                )
            } else if a
                .niveau
                .as_ref()
                .is_some_and(|n| !niveaux.is_empty() && !niveaux.contains(n))
            {
                (
                    "rejet",
                    Some("niveau non proposé par la campagne".to_string()),
                )
            } else if !b.appliquer {
                ("a_creer", None)
            } else {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_inscription_dossier
                        (id, etablissement_id, campagne_id, nature, etat, eleve_nom, eleve_prenom,
                         eleve_date_naissance, eleve_sexe, eleve_ine, niveau_demande)
                     VALUES ($1,$2,$3,'affectes','importe',$4,$5,$6,$7,$8,$9)",
                )
                .bind(id)
                .bind(etab)
                .bind(campagne)
                .bind(&a.nom)
                .bind(&a.prenom)
                .bind(a.date_naissance)
                .bind(&a.sexe)
                .bind(&a.ine)
                .bind(&a.niveau)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let adresse = a.responsable.as_ref().and_then(|r| r.2.clone());
                if let Some((nom, prenom, email, telephone)) = a.responsable.clone() {
                    let r = ResponsableFormulaireDto {
                        nom,
                        prenom,
                        civilite: None,
                        email,
                        telephone,
                        adresse: None,
                        lien: None,
                        meme_foyer: true,
                        autorite_parentale: true,
                        reserve: None,
                    };
                    Self::inserer_responsable_tx(&mut tx, etab, id, 1, &r, &coffre).await?;
                }
                Self::copier_pieces_tx(&mut tx, etab, campagne, id).await?;
                suivi_tx(
                    &mut tx,
                    etab,
                    id,
                    "statut",
                    Some(("brouillon", "importe")),
                    Some("Dossier créé par import de la liste des élèves affectés"),
                    false,
                    Some(actor),
                )
                .await?;
                if let Some(email) = adresse.filter(|_| b.prevenir) {
                    let demarche = match familles.get(&email) {
                        Some(d) => *d,
                        None => {
                            let d = Uuid::new_v4();
                            sqlx::query(
                                "INSERT INTO ent_inscription_demarche
                                    (id, etablissement_id, deposant_email, deposant_role, canal)
                                 VALUES ($1,$2,$3,'responsable','import')",
                            )
                            .bind(d)
                            .bind(etab)
                            .bind(&email)
                            .execute(&mut *tx)
                            .await
                            .map_err(db)?;
                            familles.insert(email.clone(), d);
                            d
                        }
                    };
                    sqlx::query(
                        "UPDATE ent_inscription_dossier
                            SET demarche_id = $3, deposant_email = $4, etat = 'a_completer'
                          WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(etab)
                    .bind(id)
                    .bind(demarche)
                    .bind(&email)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    suivi_tx(
                        &mut tx,
                        etab,
                        id,
                        "statut",
                        Some(("importe", "a_completer")),
                        Some("Famille prévenue"),
                        false,
                        Some(actor),
                    )
                    .await?;
                    sqlx::query(
                        "INSERT INTO ent_inscription_envoi
                            (id, etablissement_id, dossier_id, cle, kind, destinataire, sujet, corps)
                         VALUES ($1,$2,$3,$4,'information',$5,$6,$7)
                         ON CONFLICT (etablissement_id, cle) DO NOTHING",
                    )
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(id)
                    .bind(format!("import-affectes:{demarche}"))
                    .bind(&email)
                    .bind("Dossier d'inscription à compléter")
                    .bind(format!(
                        "Bonjour,\n\n{etablissement} a reçu l'affectation de votre enfant. Complétez son dossier \
                         d'inscription ici, avec cette adresse e-mail :\n{}/web/preinscription\n\n\
                         Aucun compte n'est nécessaire : un code vous est envoyé à la connexion.\n",
                        base_publique().trim_end_matches('/')
                    ))
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
                crees += 1;
                ("cree", None)
            };
            lignes.push(LigneImportAffectesDto {
                ligne: a.ligne,
                nom: a.nom,
                prenom: a.prenom,
                sort: sort.into(),
                motif,
            });
        }
        commit(tx).await?;
        Ok(ImportAffectesDto {
            lignes,
            crees,
            prevenus: u32::try_from(familles.len()).unwrap_or(u32::MAX),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chaque_ligne_dit_son_sort() {
        let r = lire_affectes(
            "nom;prenom;date_naissance;ine;resp1_nom;resp1_email\n\
             Durand;Zoé;01/03/2014;;Durand;Parent@Exemple.fr\n\
             Martin;Ali;pas une date;;;\n\
             DURAND;zoe;01/03/2014;;;\n\
             ;;;;;\n",
        )
        .unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].ligne, r[0].rejet), (2, None));
        assert_eq!(
            r[0].responsable.as_ref().unwrap().2.as_deref(),
            Some("parent@exemple.fr")
        );
        assert!(r[1].rejet.unwrap().contains("date"));
        assert_eq!(r[2].rejet, Some("ligne en double dans le fichier"));
        assert!(lire_affectes("nom;prenom\n").is_err());
        assert!(lire_affectes("nom;prenom;date_naissance;couleur\n").is_err());
    }
}
