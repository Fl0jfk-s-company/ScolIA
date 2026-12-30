//! Socle 2, lot E11 (ELV-25, réversibilité) et socle 4, lot A14 (ADM-67) : exports nominatifs.
//!
//! * **Liste des élèves** (`eleves.exporter`) : colonnes limitées aux groupes de champs du lecteur.
//! * **Responsables** (`dossier_admin.exporter`) : liste ou étiquettes ; adresses protégées jamais écrites.
//! * **Réversibilité d'un élève** (`eleves.exporter`) : JSON réutilisable (identité, identifiants, scolarité,
//!   coordonnées, responsables), sections limitées aux droits.
//!
//! Un élève protégé est **absent** des listes, sauf demande explicite d'un détenteur des données sensibles
//! (il est alors signalé, et les coordonnées de ses responsables restent masquées). Chaque fichier porte une
//! mention non désactivable (R-E7) et sa trace est écrite AVANT qu'il soit servi (journal et traces d'accès).

use std::collections::HashSet;

use chrono::{NaiveDate, Utc};
use domain_eleve::{DomainError, GroupeChamps};
use ent_auth::Action;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::droits_remise::csv_cellule;
use crate::personnels_export::ExportCsv;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const PLAFOND: usize = 20_000;
const ADRESSE_PROTEGEE: &str = "Adresse protégée, voir direction";

/// Filtres d'un export nominatif.
#[derive(Debug, Clone, Default)]
pub struct FiltreExport {
    pub classe: Option<String>,
    /// `actif` (défaut), `preinscrit`, `sorti` ou `tous`.
    pub statut: Option<String>,
    /// Inclure les élèves protégés (données sensibles sur tout l'établissement exigées).
    pub avec_proteges: bool,
}

#[derive(sqlx::FromRow)]
struct LigneEleve {
    id: Uuid,
    nom: String,
    prenom: String,
    status: String,
    classe: Option<String>,
    regime: Option<String>,
    date_entree: Option<NaiveDate>,
    date_sortie: Option<NaiveDate>,
    numero: Option<String>,
    sexe: Option<String>,
    date_naissance: Option<NaiveDate>,
    ine: Option<String>,
    protege: bool,
}

#[derive(sqlx::FromRow)]
struct LigneResponsable {
    personne_id: Uuid,
    eleve_id: Uuid,
    eleve_nom: String,
    eleve_prenom: String,
    classe: Option<String>,
    protege: bool,
    civilite: Option<String>,
    nom: String,
    prenom: Option<String>,
    lien: String,
    autorite_parentale: bool,
    adresse: Option<String>,
    email: Option<String>,
    telephone: Option<String>,
    masquer: bool,
}

fn statut_demande(f: &FiltreExport) -> Result<Option<String>, EntDbError> {
    match f
        .statut
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("actif")
    {
        "tous" => Ok(None),
        s @ ("actif" | "preinscrit" | "sorti") => Ok(Some(s.to_string())),
        _ => Err(EntDbError::SaisieInvalide("statut inconnu")),
    }
}

fn classe_demandee(f: &FiltreExport) -> Option<String> {
    f.classe
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
}

fn texte(v: Option<&str>) -> String {
    v.unwrap_or_default().to_string()
}

fn date(v: Option<NaiveDate>) -> String {
    v.map(|d| d.to_string()).unwrap_or_default()
}

fn assembler(entetes: &[&str], lignes: &[Vec<String>]) -> Vec<u8> {
    let mut out = String::from("\u{feff}");
    out.push_str(&entetes.join(","));
    out.push_str("\r\n");
    for l in lignes {
        let cellules: Vec<String> = l.iter().map(|c| csv_cellule(c)).collect();
        out.push_str(&cellules.join(","));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

impl PgEnt {
    /// Mention non désactivable portée par chaque fichier (auteur, date, numéro d'export).
    async fn mention_export(
        &self,
        etab: Uuid,
        acteur: Uuid,
        export: Uuid,
    ) -> Result<String, EntDbError> {
        let auteur: Option<String> = sqlx::query_scalar(
            "SELECT COALESCE(NULLIF(btrim(display_name), ''), email) FROM ent_user WHERE id = $1",
        )
        .bind(acteur)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        Ok(format!(
            "Document confidentiel - export {export} du {} par {}",
            domain_eleve::horloge::jour_paris().format("%d/%m/%Y"),
            auteur.unwrap_or_else(|| acteur.to_string())
        ))
    }

    async fn exiger_action_export(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// ELV-25 : liste nominative des élèves (CSV).
    pub async fn exporter_eleves_pour_acteur(
        &self,
        role: &str,
        etab: Uuid,
        acteur: Uuid,
        f: &FiltreExport,
    ) -> Result<ExportCsv, EntDbError> {
        self.exiger_action_export(etab, acteur, role, Action::ElevesExporter)
            .await?;
        let statut = statut_demande(f)?;
        let profil = self.profil_champs(etab, acteur, role).await?;
        if f.avec_proteges && !profil.ouvert_partout(GroupeChamps::Sensible) {
            return Err(EntDbError::Forbidden);
        }
        let lignes: Vec<LigneEleve> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.status, e.classe, e.regime, e.date_entree, e.date_sortie, e.numero,
                    e.sexe, e.date_naissance, e.ine, ent_eleve_confidentiel($1, e.id) AS protege
               FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                AND ($2::text IS NULL OR e.status = $2)
                AND ($3::text IS NULL OR lower(e.classe) = lower($3))
              ORDER BY lower(e.classe) NULLS LAST, lower(e.nom), lower(e.prenom), e.id
              LIMIT $4",
        )
        .bind(etab)
        .bind(statut)
        .bind(classe_demandee(f))
        .bind(PLAFOND as i64 + 1)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await?;
        if lignes.len() > PLAFOND {
            return Err(EntDbError::SaisieInvalide(
                "trop de lignes : filtrer par classe ou par statut",
            ));
        }
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
        let caches = self.proteges_caches(etab, role, &profil, &ids).await?;
        let export = Uuid::new_v4();
        let mention = self.mention_export(etab, acteur, export).await?;
        let rows: Vec<Vec<String>> = lignes
            .iter()
            .filter(|l| !caches.contains(&l.id) && profil.voit_designation(l.id))
            .filter(|l| f.avec_proteges || !l.protege)
            .map(|l| {
                let g = profil.pour(l.id);
                let sco = g.ouvert(GroupeChamps::Scolarite);
                let civil = g.ouvert(GroupeChamps::EtatCivil);
                let si = |ouvert: bool, v: String| if ouvert { v } else { String::new() };
                vec![
                    l.nom.clone(),
                    l.prenom.clone(),
                    texte(l.classe.as_deref()),
                    l.status.clone(),
                    si(sco, texte(l.numero.as_deref())),
                    si(sco, texte(l.regime.as_deref())),
                    si(sco, date(l.date_entree)),
                    si(sco, date(l.date_sortie)),
                    si(civil, texte(l.sexe.as_deref())),
                    si(civil, date(l.date_naissance)),
                    si(
                        g.ouvert(GroupeChamps::Identifiants),
                        texte(l.ine.as_deref()),
                    ),
                    if l.protege {
                        "élève protégé".into()
                    } else {
                        String::new()
                    },
                    mention.clone(),
                ]
            })
            .collect();
        let libelle = format!(
            "Export de la liste nominative des élèves ({} lignes, export {export})",
            rows.len()
        );
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "liste_export_eleves",
            &libelle,
            false,
        )
        .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        Ok(ExportCsv {
            nom: format!("eleves-{jour}.csv"),
            contenu: assembler(
                &[
                    "nom",
                    "prenom",
                    "classe",
                    "statut",
                    "numero",
                    "regime",
                    "date_entree",
                    "date_sortie",
                    "sexe",
                    "date_naissance",
                    "ine",
                    "protection",
                    "mention",
                ],
                &rows,
            ),
            lignes: rows.len() as i64,
        })
    }

    /// Responsables actifs des élèves retenus ; `sollicitables` écarte les personnes à ne pas solliciter.
    async fn responsables_a_exporter(
        &self,
        etab: Uuid,
        statut: Option<String>,
        classe: Option<String>,
        eleve: Option<Uuid>,
        sollicitables: bool,
    ) -> Result<Vec<LigneResponsable>, EntDbError> {
        let vue = if sollicitables {
            "ent_eleve_lien_famille_sollicitable"
        } else {
            "ent_eleve_lien_famille"
        };
        // Protégée : la personne elle-même, un membre de son foyer, ou un responsable d'un élève protégé.
        let sql = format!(
            "SELECT e.id AS eleve_id, e.nom AS eleve_nom, e.prenom AS eleve_prenom, e.classe,
                    ent_eleve_confidentiel($1, e.id) AS protege,
                    p.id AS personne_id, p.civilite, p.nom, p.prenom, l.lien, l.autorite_parentale, p.adresse, p.email, p.telephone,
                    (EXISTS (SELECT 1 FROM ent_adresse_protegee a
                              WHERE a.etablissement_id = $1 AND a.personne_id = p.id)
                     OR EXISTS (SELECT 1 FROM ent_foyer_membre m1
                                  JOIN ent_foyer_membre m2 ON m2.etablissement_id = m1.etablissement_id
                                       AND m2.foyer_id = m1.foyer_id AND m2.au IS NULL
                                  JOIN ent_adresse_protegee a2 ON a2.etablissement_id = m2.etablissement_id
                                       AND a2.personne_id = m2.personne_id
                                 WHERE m1.etablissement_id = $1 AND m1.personne_id = p.id AND m1.au IS NULL)
                     OR EXISTS (SELECT 1 FROM ent_eleve_lien x
                                 WHERE x.etablissement_id = $1 AND x.personne_id = p.id
                                   AND ent_eleve_confidentiel($1, x.eleve_id))) AS masquer
               FROM ent_eleve e
               JOIN {vue} l ON l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id
               JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                AND ($2::text IS NULL OR e.status = $2)
                AND ($3::text IS NULL OR lower(e.classe) = lower($3))
                AND ($4::uuid IS NULL OR e.id = $4)
              ORDER BY lower(e.classe) NULLS LAST, lower(e.nom), lower(e.prenom), e.id, l.created_at, p.id
              LIMIT $5"
        );
        let lignes: Vec<LigneResponsable> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(statut)
            .bind(classe)
            .bind(eleve)
            .bind(PLAFOND as i64 + 1)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await?;
        if lignes.len() > PLAFOND {
            return Err(EntDbError::SaisieInvalide(
                "trop de lignes : filtrer par classe",
            ));
        }
        Ok(lignes)
    }

    /// ADM-67 : responsables des élèves (CSV), ou étiquettes d'adresses (`etiquettes`).
    pub async fn exporter_responsables_pour_acteur(
        &self,
        role: &str,
        etab: Uuid,
        acteur: Uuid,
        f: &FiltreExport,
        etiquettes: bool,
    ) -> Result<ExportCsv, EntDbError> {
        self.exiger_action_export(etab, acteur, role, Action::DossierAdminExporter)
            .await?;
        let statut = statut_demande(f)?;
        let profil = self.profil_champs(etab, acteur, role).await?;
        if f.avec_proteges && !profil.ouvert_partout(GroupeChamps::Sensible) {
            return Err(EntDbError::Forbidden);
        }
        let lignes = self
            .responsables_a_exporter(etab, statut, classe_demandee(f), None, etiquettes)
            .await?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.eleve_id).collect();
        let caches = self.proteges_caches(etab, role, &profil, &ids).await?;
        let lignes: Vec<LigneResponsable> = lignes
            .into_iter()
            .filter(|l| !caches.contains(&l.eleve_id) && (f.avec_proteges || !l.protege))
            .collect();
        // R-A18 : les responsables d'un élève avec lequel l'agent est en conflit ne sortent pas.
        let personnes: Vec<Uuid> = lignes.iter().map(|l| l.personne_id).collect();
        let conflit = self
            .personnes_en_conflit(etab, acteur, role, &personnes)
            .await?;
        let lignes: Vec<LigneResponsable> = lignes
            .into_iter()
            .filter(|l| !conflit.contains(&l.personne_id))
            .collect();
        let export = Uuid::new_v4();
        let mention = self.mention_export(etab, acteur, export).await?;
        let nom_complet = |l: &LigneResponsable| {
            let civilite = match l.civilite.as_deref() {
                Some("mme") => "Mme ",
                Some("m") => "M. ",
                _ => "",
            };
            format!("{civilite}{} {}", texte(l.prenom.as_deref()), l.nom)
                .trim()
                .to_string()
        };
        let (entetes, rows): (&[&str], Vec<Vec<String>>) = if etiquettes {
            // Une étiquette par adresse : deux parents au même domicile ou une fratrie n'en font qu'une.
            let mut adresses: Vec<(String, Vec<String>)> = Vec::new();
            for l in lignes.iter().filter(|l| l.autorite_parentale && !l.masquer) {
                let Some(adresse) = l
                    .adresse
                    .as_deref()
                    .map(str::trim)
                    .filter(|a| !a.is_empty())
                else {
                    continue;
                };
                let nom = nom_complet(l);
                match adresses.iter_mut().find(|(a, _)| a == adresse) {
                    Some((_, noms)) => {
                        if !noms.contains(&nom) {
                            noms.push(nom);
                        }
                    }
                    None => adresses.push((adresse.to_string(), vec![nom])),
                }
            }
            (
                &["destinataire", "adresse", "mention"],
                adresses
                    .into_iter()
                    .map(|(a, noms)| vec![noms.join(" et "), a, mention.clone()])
                    .collect(),
            )
        } else {
            (
                &[
                    "eleve_nom",
                    "eleve_prenom",
                    "classe",
                    "responsable",
                    "lien",
                    "autorite_parentale",
                    "adresse",
                    "email",
                    "telephone",
                    "protection",
                    "mention",
                ],
                lignes
                    .iter()
                    .map(|l| {
                        let ouvert = |v: &Option<String>| {
                            if l.masquer {
                                String::new()
                            } else {
                                texte(v.as_deref())
                            }
                        };
                        vec![
                            l.eleve_nom.clone(),
                            l.eleve_prenom.clone(),
                            texte(l.classe.as_deref()),
                            nom_complet(l),
                            l.lien.clone(),
                            if l.autorite_parentale {
                                "oui".into()
                            } else {
                                "non".into()
                            },
                            if l.masquer {
                                ADRESSE_PROTEGEE.into()
                            } else {
                                texte(l.adresse.as_deref())
                            },
                            ouvert(&l.email),
                            ouvert(&l.telephone),
                            if l.protege {
                                "élève protégé".into()
                            } else {
                                String::new()
                            },
                            mention.clone(),
                        ]
                    })
                    .collect(),
            )
        };
        let quoi = if etiquettes {
            "étiquettes d'adresses"
        } else {
            "liste des responsables"
        };
        let libelle = format!("Export : {quoi} ({} lignes, export {export})", rows.len());
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "liste_export_responsables",
            &libelle,
            false,
        )
        .await?;
        let prefixe = if etiquettes {
            "etiquettes"
        } else {
            "responsables"
        };
        let jour = self.aujourdhui_etablissement(etab).await?;
        Ok(ExportCsv {
            nom: format!("{prefixe}-{jour}.csv"),
            contenu: assembler(entetes, &rows),
            lignes: rows.len() as i64,
        })
    }

    /// E11 : export de réversibilité d'un élève (JSON). Élève caché à ce tiers ou absent : `404`.
    pub async fn exporter_reversibilite_eleve(
        &self,
        role: &str,
        etab: Uuid,
        acteur: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_action_export(etab, acteur, role, Action::ElevesExporter)
            .await?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let Some(e) = self.get_eleve(etab, eleve).await? else {
            return Err(DomainError::NotFound.into());
        };
        let g = self.profil_champs(etab, acteur, role).await?.pour(e.id);
        let mut e = e;
        e.minimise_groupes(&g);
        let export = Uuid::new_v4();
        let mention = self.mention_export(etab, acteur, export).await?;
        let mut omis: HashSet<&str> = HashSet::new();

        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let numero: Option<String> = sqlx::query_scalar(
            "SELECT numero FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await?;
        let mut scolarisations: Vec<Value> = Vec::new();
        let mut periodes: Vec<Value> = Vec::new();
        if g.ouvert(GroupeChamps::Scolarite) {
            type Sco = (
                NaiveDate,
                String,
                Option<String>,
                Option<NaiveDate>,
                Option<String>,
                Option<String>,
            );
            let l: Vec<Sco> = sqlx::query_as(
                "SELECT date_entree, motif_entree, origine_libelle, date_sortie, motif_sortie, destination_libelle
                   FROM ent_eleve_scolarisation WHERE etablissement_id = $1 AND eleve_id = $2
                  ORDER BY date_entree, id",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await?;
            scolarisations = l
                .into_iter()
                .map(|(entree, motif, origine, sortie, motif_sortie, destination)| {
                    json!({ "date_entree": entree, "motif_entree": motif, "origine": origine,
                            "date_sortie": sortie, "motif_sortie": motif_sortie, "destination": destination })
                })
                .collect();
            let p: Vec<(String, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
                "SELECT kind, valeur, date_debut, date_fin FROM ent_eleve_periode
                  WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY kind, date_debut, id",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await?;
            periodes = p
                .into_iter()
                .map(|(kind, valeur, du, au)| json!({ "nature": kind, "valeur": valeur, "du": du, "au": au }))
                .collect();
        } else {
            omis.insert("scolarite");
        }
        drop(tx);

        let identifiants: Vec<Value> = match self
            .identifiants_pour_acteur(etab, acteur, role, eleve)
            .await
        {
            Ok(l) => l
                .into_iter()
                .map(|i| {
                    json!({ "systeme": i.systeme, "valeur": i.valeur, "statut": i.statut,
                            "du": i.valide_du, "au": i.valide_au })
                })
                .collect(),
            Err(EntDbError::Forbidden) => {
                omis.insert("identifiants");
                Vec::new()
            }
            Err(x) => return Err(x),
        };
        let coordonnees: Vec<Value> = match self.coordonnees_eleve_pour_acteur(role, etab, acteur, eleve).await {
            Ok(l) => l
                .into_iter()
                .filter(|c| c.statut == "active")
                .map(|c| json!({ "type": c.type_, "valeur": c.valeur, "usages": c.usages, "du": c.du }))
                .collect(),
            Err(EntDbError::Forbidden) => {
                omis.insert("coordonnees");
                Vec::new()
            }
            Err(x) => return Err(x),
        };
        let responsables: Vec<Value> = if self
            .a_action_etablissement(etab, acteur, role, Action::DossierAdminExporter)
            .await?
        {
            let lignes = self
                .responsables_a_exporter(etab, None, None, Some(eleve), false)
                .await?;
            let personnes: Vec<Uuid> = lignes.iter().map(|l| l.personne_id).collect();
            let conflit = self
                .personnes_en_conflit(etab, acteur, role, &personnes)
                .await?;
            if !conflit.is_empty() {
                omis.insert("responsables_en_conflit_d_interet");
            }
            lignes
                .into_iter()
                .filter(|l| !conflit.contains(&l.personne_id))
                .map(|l| {
                    let ouvert = |v: Option<String>| if l.masquer { None } else { v };
                    json!({ "civilite": l.civilite, "nom": l.nom, "prenom": l.prenom, "lien": l.lien,
                            "autorite_parentale": l.autorite_parentale,
                            "adresse": if l.masquer { Some(ADRESSE_PROTEGEE.to_string()) } else { l.adresse },
                            "email": ouvert(l.email), "telephone": ouvert(l.telephone) })
                })
                .collect()
        } else {
            omis.insert("responsables");
            Vec::new()
        };

        let mut omis: Vec<&str> = omis.into_iter().collect();
        omis.sort_unstable();
        let document = json!({
            "format": "scolia.reversibilite.eleve",
            "version": 1,
            "export": { "id": export, "date": Utc::now(), "mention": mention,
                        "perimetre": "identité, identifiants, scolarité, coordonnées, responsables",
                        "sections_omises_faute_de_droit": omis },
            "eleve": {
                "id": e.id, "numero": numero, "nom": e.nom, "prenom": e.prenom, "sexe": e.sexe,
                "date_naissance": e.date_naissance, "ine": e.ine, "statut": e.status.as_str(),
                "classe": e.classe, "regime": e.regime, "mef": e.mef,
            },
            "identifiants": identifiants,
            "scolarisations": scolarisations,
            "periodes": periodes,
            "coordonnees": coordonnees,
            "responsables": responsables,
        });
        let octets = serde_json::to_vec_pretty(&document)
            .map_err(|_| EntDbError::SaisieInvalide("export impossible"))?;
        let libelle = format!("Export de réversibilité de l'élève (export {export})");
        self.tracer_consultation(
            etab,
            acteur,
            role,
            Some(eleve),
            "export_eleve",
            &libelle,
            false,
        )
        .await?;
        Ok(octets)
    }
}
