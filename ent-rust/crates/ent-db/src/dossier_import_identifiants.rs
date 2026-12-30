//! Socle 4, lot A10 (ADM-13) : import d'identifiants de personnes et d'élèves par fichier CSV.
//!
//! Format **de ScolIA** (aucun fichier officiel AAF / BEE n'est supposé) :
//! `type;id;nom;prenom;date_naissance;email;systeme;valeur`, `type` = `eleve` ou `responsable`.
//! Aperçu ligne par ligne, puis application de ce qui a été relu (empreinte). Une valeur confirmée n'est jamais
//! remplacée ; l'identifiant d'une personne ne l'est jamais. Droits relus ligne par ligne, côté serveur.

use std::collections::{BTreeMap, HashMap, HashSet};

use domain_eleve::{normaliser_identifiant, ProvenanceIdentifiant, SystemeIdentifiant};
use ent_types::dossier_destinataires::{
    ApercuImportIdentifiantsDto, LigneImportIdentifiantDto, ResultatImportIdentifiantsDto,
};
use sha2::{Digest, Sha256};

use super::*;
use crate::identifiants::AjoutIdentifiant;
use crate::imports::decouper_ligne;

const SYSTEMES_PERSONNE: [&str; 4] = [
    "siecle_personne",
    "onde_responsable",
    "aaf_jointure",
    "ancien_logiciel",
];
const COLONNES: [&str; 8] = [
    "type",
    "id",
    "nom",
    "prenom",
    "date_naissance",
    "email",
    "systeme",
    "valeur",
];
const LIGNES_MAX: usize = 2000;
const TAILLE_MAX: usize = 512 * 1024;

/// Ce qu'une ligne valide écrira.
enum Ecrit {
    Eleve(Uuid, SystemeIdentifiant),
    Personne(Uuid, String),
}

struct Analyse {
    vue: LigneImportIdentifiantDto,
    ecrit: Option<Ecrit>,
}

/// Droits de l'acteur, lus une fois par fichier.
struct Droits {
    eleves: bool,
    badges: bool,
    personnes: bool,
}

fn lire_fichier(contenu: &str) -> Result<Vec<(u32, BTreeMap<&'static str, String>)>, EntDbError> {
    if contenu.len() > TAILLE_MAX {
        return Err(invalide("fichier trop volumineux (512 Ko au plus)"));
    }
    let mut lignes = contenu
        .trim_start_matches('\u{feff}')
        .lines()
        .zip(1u32..)
        .filter(|(l, _)| {
            !l.trim_matches(|c: char| c == ';' || c.is_whitespace())
                .is_empty()
        });
    let Some((entete, _)) = lignes.next() else {
        return Err(invalide("fichier vide"));
    };
    let mut colonnes = Vec::new();
    for c in decouper_ligne(entete) {
        let c = c.trim().to_lowercase();
        if c.is_empty() {
            colonnes.push(None);
            continue;
        }
        let Some(connue) = COLONNES.iter().copied().find(|x| *x == c) else {
            return Err(invalide(
                "colonne inconnue : type;id;nom;prenom;date_naissance;email;systeme;valeur",
            ));
        };
        if colonnes.contains(&Some(connue)) {
            return Err(invalide("colonne présente deux fois dans l'en-tête"));
        }
        colonnes.push(Some(connue));
    }
    if ["type", "systeme", "valeur"]
        .iter()
        .any(|o| !colonnes.contains(&Some(*o)))
    {
        return Err(invalide(
            "en-tête incomplet : type, systeme et valeur sont obligatoires",
        ));
    }
    let mut out = Vec::new();
    for (ligne, n) in lignes {
        if out.len() >= LIGNES_MAX {
            return Err(invalide("trop de lignes (2000 au plus)"));
        }
        let mut m = BTreeMap::new();
        for (c, v) in colonnes.iter().zip(decouper_ligne(ligne)) {
            if let Some(c) = *c {
                let v = v.trim().to_string();
                if !v.is_empty() {
                    m.insert(c, v);
                }
            }
        }
        out.push((n, m));
    }
    Ok(out)
}

fn date_saisie(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .or_else(|_| NaiveDate::parse_from_str(s, "%d/%m/%Y"))
        .ok()
}

fn empreinte(lignes: &[Analyse]) -> String {
    let mut h = Sha256::new();
    for a in lignes {
        let cible = match &a.ecrit {
            Some(Ecrit::Eleve(id, _)) | Some(Ecrit::Personne(id, _)) => id.to_string(),
            None => String::new(),
        };
        for p in [
            &a.vue.ligne.to_string(),
            &a.vue.statut,
            &cible,
            &a.vue.systeme,
            &a.vue.valeur,
        ] {
            h.update(p.as_bytes());
            h.update([0]);
        }
    }
    h.finalize().iter().map(|o| format!("{o:02x}")).collect()
}

impl PgEnt {
    async fn droits_import(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Droits, EntDbError> {
        let d = Droits {
            eleves: self
                .a_action_etablissement(etab, actor, role, Action::ElevesIdentifiantsGerer)
                .await?,
            badges: self
                .a_action_etablissement(etab, actor, role, Action::ElevesBadgeGerer)
                .await?,
            personnes: self
                .a_action_etablissement(etab, actor, role, Action::PersonnesIdentifiantsGerer)
                .await?,
        };
        if !d.eleves && !d.personnes {
            return Err(EntDbError::Forbidden);
        }
        Ok(d)
    }

    async fn eleve_de_la_ligne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        m: &BTreeMap<&'static str, String>,
    ) -> Result<Result<(Uuid, String), &'static str>, EntDbError> {
        let id = match m.get("id") {
            Some(v) => match Uuid::parse_str(v) {
                Ok(u) => Some(u),
                Err(_) => return Ok(Err("colonne id illisible")),
            },
            None => None,
        };
        let naissance = match m.get("date_naissance") {
            Some(v) => match date_saisie(v) {
                Some(d) => Some(d),
                None => {
                    return Ok(Err(
                        "date de naissance illisible (AAAA-MM-JJ ou JJ/MM/AAAA)",
                    ))
                }
            },
            None => None,
        };
        let (nom, prenom) = (m.get("nom"), m.get("prenom"));
        if id.is_none() && (nom.is_none() || prenom.is_none() || naissance.is_none()) {
            return Ok(Err(
                "désigner l'élève par id, ou par nom, prenom et date_naissance",
            ));
        }
        let trouves: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_eleve
              WHERE etablissement_id = $1 AND fusionne_dans IS NULL
                AND ($2::uuid IS NULL OR id = $2)
                AND ($2::uuid IS NOT NULL OR (lower(btrim(nom)) = lower($3) AND lower(btrim(prenom)) = lower($4)
                                              AND date_naissance = $5))
              LIMIT 6",
        )
        .bind(etab)
        .bind(id)
        .bind(nom)
        .bind(prenom)
        .bind(naissance)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        // Un élève protégé n'existe pas pour un tiers : ni trouvé, ni compté parmi les homonymes.
        let mut visibles = Vec::new();
        for t in trouves {
            if self
                .exiger_eleve_visible(etab, actor, role, t.0)
                .await
                .is_ok()
            {
                visibles.push(t);
            }
        }
        Ok(match visibles.as_slice() {
            [] => Err("élève introuvable"),
            [(id, nom, prenom)] => Ok((*id, format!("{prenom} {nom}"))),
            _ => Err("plusieurs élèves correspondent : préciser la colonne id"),
        })
    }

    async fn personne_de_la_ligne(
        &self,
        etab: Uuid,
        m: &BTreeMap<&'static str, String>,
    ) -> Result<Result<(Uuid, String), &'static str>, EntDbError> {
        let id = match m.get("id") {
            Some(v) => match Uuid::parse_str(v) {
                Ok(u) => Some(u),
                Err(_) => return Ok(Err("colonne id illisible")),
            },
            None => None,
        };
        let (nom, prenom, email) = (m.get("nom"), m.get("prenom"), m.get("email"));
        if id.is_none() && email.is_none() && (nom.is_none() || prenom.is_none()) {
            return Ok(Err(
                "désigner la personne par id, par email, ou par nom et prenom",
            ));
        }
        let trouves: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT id, nom, prenom FROM ent_personne
              WHERE etablissement_id = $1 AND fusionnee_dans IS NULL
                AND ($2::uuid IS NULL OR id = $2)
                AND ($2::uuid IS NOT NULL OR (
                        ($5::text IS NULL OR lower(btrim(email)) = lower($5))
                    AND ($3::text IS NULL OR lower(btrim(nom)) = lower($3))
                    AND ($4::text IS NULL OR lower(btrim(prenom)) = lower($4))))
              LIMIT 2",
        )
        .bind(etab)
        .bind(id)
        .bind(nom)
        .bind(prenom)
        .bind(email)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(match trouves.as_slice() {
            [] => Err("personne introuvable"),
            [(id, nom, prenom)] => Ok((
                *id,
                format!("{} {nom}", prenom.clone().unwrap_or_default())
                    .trim()
                    .to_string(),
            )),
            _ => Err("plusieurs personnes correspondent : préciser la colonne id ou email"),
        })
    }

    async fn analyser_import(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contenu: &str,
    ) -> Result<Vec<Analyse>, EntDbError> {
        let droits = self.droits_import(etab, actor, role).await?;
        let lignes = lire_fichier(contenu)?;
        // (cible, système) et (élève ?, système, valeur) déjà pris par une ligne précédente du fichier.
        let mut cibles: HashMap<(Uuid, String), String> = HashMap::new();
        let mut valeurs: HashSet<(bool, String, String)> = HashSet::new();
        let mut out = Vec::with_capacity(lignes.len());
        for (numero, m) in lignes {
            let mut vue = LigneImportIdentifiantDto {
                ligne: numero,
                statut: "erreur".to_string(),
                cible: ["nom", "prenom"]
                    .iter()
                    .filter_map(|c| m.get(c).cloned())
                    .collect::<Vec<_>>()
                    .join(" "),
                systeme: m.get("systeme").cloned().unwrap_or_default(),
                valeur: m.get("valeur").cloned().unwrap_or_default(),
                message: None,
            };
            let mut ecrit = None;
            let r = self
                .analyser_ligne(
                    etab,
                    actor,
                    role,
                    &droits,
                    &m,
                    &mut vue,
                    &mut cibles,
                    &mut valeurs,
                )
                .await?;
            match r {
                Ok(e) => ecrit = e,
                Err(msg) => vue.message = Some(msg),
            }
            out.push(Analyse { vue, ecrit });
        }
        Ok(out)
    }

    /// `Ok(Ok(Some))` = à écrire ; `Ok(Ok(None))` = déjà présent ; `Ok(Err)` = ligne refusée.
    #[allow(clippy::too_many_arguments)]
    async fn analyser_ligne(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        droits: &Droits,
        m: &BTreeMap<&'static str, String>,
        vue: &mut LigneImportIdentifiantDto,
        cibles: &mut HashMap<(Uuid, String), String>,
        valeurs: &mut HashSet<(bool, String, String)>,
    ) -> Result<Result<Option<Ecrit>, String>, EntDbError> {
        macro_rules! refuser {
            ($m:expr) => {
                return Ok(Err($m.to_string()))
            };
        }
        let est_eleve = match m.get("type").map(|t| t.to_lowercase()).as_deref() {
            Some("eleve" | "élève") => true,
            Some("responsable" | "personne") => false,
            _ => refuser!("type attendu : eleve ou responsable"),
        };
        let (Some(systeme), Some(valeur)) = (m.get("systeme"), m.get("valeur")) else {
            refuser!("systeme et valeur obligatoires");
        };
        if est_eleve {
            let Some(s) = SystemeIdentifiant::parse(&systeme.to_uppercase()) else {
                refuser!("système inconnu pour un élève : INE, SIECLE_ELEVE, ONDE, AAF_JOINTURE, BADGE, ANCIEN_LOGICIEL");
            };
            if !(droits.eleves || s.est_badge() && droits.badges) {
                refuser!("vos droits ne permettent pas cet identifiant d'élève");
            }
            let valeur = match normaliser_identifiant(s, valeur) {
                Ok(v) => v,
                Err(_) => refuser!("valeur refusée pour ce système"),
            };
            let (eleve, nom) = match self.eleve_de_la_ligne(etab, actor, role, m).await? {
                Ok(t) => t,
                Err(e) => refuser!(e),
            };
            vue.cible = nom;
            vue.systeme = s.code().to_string();
            vue.valeur = valeur.clone();
            if self
                .exiger_pas_de_conflit(etab, actor, role, eleve)
                .await
                .is_err()
            {
                refuser!("conflit d'intérêts : à faire par un collègue");
            }
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            if let Some(champ) = domain_eleve::champ_catalogue_du_systeme(s) {
                if Self::exiger_champs_modifiables(&mut tx, etab, &[champ])
                    .await
                    .is_err()
                {
                    refuser!("champ géré par une source externe ou verrouillé");
                }
            }
            let actifs: Vec<(String, String)> = sqlx::query_as(
                "SELECT valeur, statut FROM ent_eleve_identifiant
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND systeme = $3 AND statut <> 'revoque'
                    AND valide_au IS NULL",
            )
            .bind(etab)
            .bind(eleve)
            .bind(s.code())
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if actifs.iter().any(|(v, _)| v.eq_ignore_ascii_case(&valeur)) {
                vue.statut = "deja".to_string();
                return Ok(Ok(None));
            }
            let un_seul = s != SystemeIdentifiant::AncienLogiciel;
            if un_seul && actifs.iter().any(|(_, st)| st == "confirme") {
                refuser!("une valeur confirmée existe : elle n'est pas remplacée");
            }
            let collision: Option<Uuid> =
                sqlx::query_scalar("SELECT ent_eleve_identifiant_collision($1,$2,$3,$4)")
                    .bind(etab)
                    .bind(eleve)
                    .bind(s.code())
                    .bind(&valeur)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
            if collision.is_some() {
                refuser!("valeur déjà portée par un autre élève");
            }
            if un_seul
                && cibles
                    .insert((eleve, s.code().to_string()), valeur.clone())
                    .is_some()
            {
                refuser!("autre ligne du fichier pour le même élève et le même système");
            }
            if s.unique_par_etablissement()
                && !valeurs.insert((true, s.code().to_string(), valeur.to_lowercase()))
            {
                refuser!("valeur présente deux fois dans le fichier");
            }
            let remplace = un_seul && actifs.iter().any(|(_, st)| st != "conteste");
            vue.statut = if remplace { "remplacer" } else { "ajouter" }.to_string();
            if remplace {
                vue.message = Some("remplace une valeur non confirmée".to_string());
            }
            Ok(Ok(Some(Ecrit::Eleve(eleve, s))))
        } else {
            if !droits.personnes {
                refuser!("vos droits ne permettent pas les identifiants de responsables");
            }
            let systeme = systeme.to_lowercase();
            if !SYSTEMES_PERSONNE.contains(&systeme.as_str()) {
                refuser!("système inconnu pour un responsable : siecle_personne, onde_responsable, aaf_jointure, ancien_logiciel");
            }
            if valeur.chars().count() > 80 {
                refuser!("identifiant trop long (80 caractères au plus)");
            }
            let (personne, nom) = match self.personne_de_la_ligne(etab, m).await? {
                Ok(t) => t,
                Err(e) => refuser!(e),
            };
            vue.cible = nom;
            vue.systeme = systeme.clone();
            if self
                .exiger_pas_de_conflit_personne(etab, actor, role, personne)
                .await
                .is_err()
            {
                refuser!("conflit d'intérêts : à faire par un collègue");
            }
            let existants: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT personne_id, valeur FROM ent_personne_identifiant
                  WHERE etablissement_id = $1 AND systeme = $2 AND revoque_le IS NULL
                    AND (personne_id = $3 OR valeur = $4)",
            )
            .bind(etab)
            .bind(&systeme)
            .bind(personne)
            .bind(valeur)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
            if existants.iter().any(|(p, v)| *p == personne && v == valeur) {
                vue.statut = "deja".to_string();
                return Ok(Ok(None));
            }
            if existants.iter().any(|(p, _)| *p == personne) {
                refuser!("la personne a déjà un identifiant pour ce système : le retirer d'abord");
            }
            if !existants.is_empty() {
                refuser!("identifiant déjà attribué à une autre personne");
            }
            if cibles
                .insert((personne, systeme.clone()), valeur.clone())
                .is_some()
            {
                refuser!("autre ligne du fichier pour la même personne et le même système");
            }
            if !valeurs.insert((false, systeme.clone(), valeur.clone())) {
                refuser!("valeur présente deux fois dans le fichier");
            }
            vue.statut = "ajouter".to_string();
            Ok(Ok(Some(Ecrit::Personne(personne, systeme))))
        }
    }

    /// Aperçu : rien n'est écrit.
    pub async fn apercu_import_identifiants_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contenu: &str,
    ) -> Result<ApercuImportIdentifiantsDto, EntDbError> {
        let lignes = self.analyser_import(etab, actor, role, contenu).await?;
        let empreinte = empreinte(&lignes);
        let compte = |s: &str| lignes.iter().filter(|a| a.vue.statut == s).count() as u32;
        Ok(ApercuImportIdentifiantsDto {
            empreinte,
            a_ajouter: compte("ajouter"),
            a_remplacer: compte("remplacer"),
            deja: compte("deja"),
            erreurs: compte("erreur"),
            lignes: lignes.into_iter().map(|a| a.vue).collect(),
        })
    }

    /// Applique les lignes valides de l'aperçu relu, en une transaction. Refusé si les données ont changé depuis.
    pub async fn appliquer_import_identifiants_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contenu: &str,
        relue: &str,
    ) -> Result<ResultatImportIdentifiantsDto, EntDbError> {
        let lignes = self.analyser_import(etab, actor, role, contenu).await?;
        if empreinte(&lignes) != relue {
            return Err(EntDbError::ConflitDossier(
                "les données ont changé depuis l'aperçu : le relire",
            ));
        }
        let mut r = ResultatImportIdentifiantsDto {
            ajoutes: 0,
            remplaces: 0,
            ignorees: 0,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for a in &lignes {
            match &a.ecrit {
                None => {
                    r.ignorees += 1;
                    continue;
                }
                Some(Ecrit::Eleve(eleve, systeme)) => {
                    let ecrit = Self::ecrire_identifiant(
                        &mut tx,
                        &AjoutIdentifiant {
                            etablissement_id: etab,
                            eleve_id: *eleve,
                            systeme: *systeme,
                            valeur: a.vue.valeur.clone(),
                            provenance: if systeme.est_badge() {
                                ProvenanceIdentifiant::Badge
                            } else {
                                ProvenanceIdentifiant::Saisie
                            },
                            valide_du: None,
                            preuve_document_id: None,
                            acteur: Some(actor),
                        },
                    )
                    .await?;
                    if ecrit.collision {
                        return Err(EntDbError::ConflitDossier(
                            "les données ont changé depuis l'aperçu : le relire",
                        ));
                    }
                }
                Some(Ecrit::Personne(personne, systeme)) => {
                    if !identifiants_personnes::inserer_identifiant_tx(
                        &mut tx,
                        etab,
                        *personne,
                        systeme,
                        &a.vue.valeur,
                        actor,
                    )
                    .await?
                    {
                        return Err(EntDbError::ConflitDossier(
                            "les données ont changé depuis l'aperçu : le relire",
                        ));
                    }
                    journal_tx(
                        &mut tx,
                        etab,
                        None,
                        "identifiant_personne_ajoute",
                        "Identifiant d'une personne importé",
                        json!({ "personne_id": personne, "systeme": systeme, "source": "import" }),
                        false,
                        actor,
                    )
                    .await?;
                }
            }
            if a.vue.statut == "remplacer" {
                r.remplaces += 1;
            } else {
                r.ajoutes += 1;
            }
        }
        commit(tx).await?;
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_du_fichier() {
        let l = lire_fichier("\u{feff}type;nom;systeme;valeur;\n\neleve;Dupont;INE;1234;\n;;;;\n")
            .unwrap();
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].0, 3);
        assert_eq!(l[0].1.get("valeur").map(String::as_str), Some("1234"));
        assert!(lire_fichier("type;systeme\n").is_err());
        assert!(lire_fichier("type;systeme;valeur;inconnue\n").is_err());
    }
}
