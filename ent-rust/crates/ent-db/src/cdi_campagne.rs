//! Socle 45 (CDI) : planches à imprimer (CDI-132, CDI-253), campagne de retour de fin d'année (CDI-243, CDI-244) et
//! reprise des prêts en cours (CDI-249).
//!
//! Le bilan par classe ne porte que des nombres : aucune liste nominative de retardataires (R-CDI4).

use std::collections::BTreeMap;

use base64::Engine;
use chrono::{Datelike, NaiveDate};
use domain_eleve::{empreinte_badge, normaliser_texte, CategorieEmprunteur};
use ent_auth::Action;
use ent_pdf::{CarteQr, EtiquetteCode, Meta};
use ent_types::cdi_campagne::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi_pret::{conflit, fait_pret, invalide};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const PLANCHE_MAX: usize = 2000;
const LIGNES_PRETS_MAX: usize = 2000;

fn planche(nom: String, pdf: Vec<u8>, nombre: usize) -> PlancheCdiDto {
    PlancheCdiDto {
        nom,
        pdf_base64: base64::engine::general_purpose::STANDARD.encode(pdf),
        nombre: nombre as i64,
    }
}

fn meta(titre: &str) -> Meta {
    Meta {
        titre: titre.into(),
        auteur: "CDI".into(),
        creation: None,
    }
}

/// La fiche « personne » d'un élève, créée à la première carte ou au premier prêt repris.
async fn fiche_eleve(c: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<Uuid, EntDbError> {
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id, source)
         SELECT $3, e.etablissement_id, e.nom, e.prenom, e.id, 'saisie' FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.id = $2
         ON CONFLICT DO NOTHING",
    )
    .bind(etab)
    .bind(eleve)
    .bind(Uuid::new_v4())
    .execute(&mut *c)
    .await
    .map_err(db)?;
    sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2 AND fusionnee_dans IS NULL")
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *c)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn categorie_id(c: &mut PgConnection, etab: Uuid, code: &str) -> Result<Uuid, EntDbError> {
    let cat = CategorieEmprunteur::parse(code)
        .ok_or_else(|| invalide("catégorie d'emprunteur inconnue"))?;
    sqlx::query_scalar(
        "SELECT id FROM ent_pret_categorie WHERE etablissement_id = $1 AND code = $2",
    )
    .bind(etab)
    .bind(cat.code())
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .ok_or_else(|| conflit("catégories non initialisées : les amorcer d'abord"))
}

fn date_fr(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%d/%m/%Y")
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d"))
        .ok()
}

impl PgEnt {
    pub async fn cdi_etiquettes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        f: EtiquettesCdiDto,
    ) -> Result<PlancheCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        if f.notice_id.is_none() == f.depuis.is_none() {
            return Err(invalide("choisissez un document ou une date d'entrée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT e.code_barres, n.titre, COALESCE(e.cote, n.cote, '') AS cote
               FROM ent_exemplaire e JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
              WHERE e.etablissement_id = $1 AND e.retire_le IS NULL AND e.code_barres IS NOT NULL
                AND ($2::uuid IS NULL OR e.notice_id = $2)
                AND ($3::date IS NULL OR e.cree_le >= $3)
              ORDER BY cote, n.titre_normalise, e.code_barres
              LIMIT $4",
        )
        .bind(etab)
        .bind(f.notice_id)
        .bind(f.depuis)
        .bind(PLANCHE_MAX as i64 + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if l.is_empty() {
            return Err(conflit("aucun exemplaire à étiqueter"));
        }
        if l.len() > PLANCHE_MAX {
            return Err(conflit(
                "plus de 2000 étiquettes : choisissez une date plus récente",
            ));
        }
        let e: Vec<EtiquetteCode> = l
            .iter()
            .map(|r| EtiquetteCode {
                lignes: vec![r.get("cote"), r.get("titre")],
                code: r.get("code_barres"),
            })
            .collect();
        Ok(planche(
            "etiquettes-cdi.pdf".into(),
            ent_pdf::planche_codes_barres(meta("Étiquettes du CDI"), &e),
            e.len(),
        ))
    }

    /// Émet les cartes d'une classe et rend la planche à imprimer : le jeton n'existe que dans ce PDF (R-CDI9).
    pub async fn cdi_cartes_classe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: CartesClasseDto,
    ) -> Result<PlancheCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cat = categorie_id(&mut tx, etab, &d.categorie).await?;
        let classe: String = sqlx::query_scalar(
            "SELECT code FROM ent_classe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(d.classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let eleves = sqlx::query(
            "SELECT DISTINCT e.id, e.nom, e.prenom FROM ent_affectation a
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND a.classe_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
                AND (e.date_sortie IS NULL OR e.date_sortie > $3)
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(d.classe_id)
        .bind(aujourdhui)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut cartes = Vec::new();
        for r in &eleves {
            let personne = fiche_eleve(&mut tx, etab, r.get("id")).await?;
            let a_carte: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_pret_carte WHERE etablissement_id = $1 AND personne_id = $2 AND revoquee_le IS NULL)",
            )
            .bind(etab)
            .bind(personne)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if a_carte && !d.remplacer {
                continue;
            }
            sqlx::query("UPDATE ent_pret_carte SET revoquee_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND personne_id = $2 AND revoquee_le IS NULL")
                .bind(etab)
                .bind(personne)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let jeton = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
            sqlx::query("INSERT INTO ent_pret_carte (id, etablissement_id, personne_id, categorie_id, jeton_empreinte, emise_par) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(personne)
                .bind(cat)
                .bind(empreinte_badge(etab, &jeton))
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let nom: String = r.get("nom");
            let prenom: String = r.get("prenom");
            cartes.push(CarteQr {
                lignes: vec![nom, prenom, format!("{classe} - CDI")],
                contenu: jeton,
            });
        }
        if cartes.is_empty() {
            return Err(conflit("tous les élèves de la classe ont déjà une carte"));
        }
        let pdf = ent_pdf::planche_cartes_qr(meta("Cartes du CDI"), &cartes)
            .map_err(|_| conflit("impression des cartes impossible"))?;
        tx.commit().await.map_err(db)?;
        Ok(planche(
            format!("cartes-cdi-{classe}.pdf"),
            pdf,
            cartes.len(),
        ))
    }

    /// Un rappel à chaque emprunteur d'un document non rendu, avec la date butoir ; le bilan par classe en nombres.
    pub async fn cdi_campagne_retour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: CampagneRetourDto,
    ) -> Result<BilanCampagneDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let jour = domain_eleve::horloge::jour_paris();
        if d.date_butoir < jour {
            return Err(invalide("la date butoir est passée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !d.apercu && crate::cdi_avis_envois::jour_sans_envoi_tx(&mut tx, etab, jour).await? {
            return Err(conflit("aucun envoi le week-end ni pendant les vacances"));
        }
        // Les prêts de série et les manuels ont leurs propres campagnes.
        let l = sqlx::query(
            "SELECT pe.id AS personne, count(*) AS documents, COALESCE(pe.user_id, ec.user_id) AS compte,
                    COALESCE((SELECT cl.code FROM ent_affectation a
                                JOIN ent_classe cl ON cl.etablissement_id = a.etablissement_id AND cl.id = a.classe_id
                               WHERE a.etablissement_id = pe.etablissement_id AND a.eleve_id = pe.eleve_id
                                 AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2)
                               ORDER BY a.date_debut DESC LIMIT 1), '') AS classe
               FROM ent_pret p
               JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.emprunteur_personne_id
               LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = pe.etablissement_id AND ec.eleve_id = pe.eleve_id
              WHERE p.etablissement_id = $1 AND p.etat = 'ouvert' AND p.serie_pret_id IS NULL AND p.origine <> 'campagne_manuel'
              GROUP BY pe.etablissement_id, pe.id, pe.eleve_id, pe.user_id, ec.user_id
              ORDER BY pe.id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut bilan = BilanCampagneDto {
            emprunteurs: 0,
            documents: 0,
            envoyes: 0,
            sans_compte: 0,
            classes: Vec::new(),
        };
        let mut classes: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        let corps = format!(
            "Merci de rapporter au CDI les documents empruntés avant le {:02}/{:02}/{}.",
            d.date_butoir.day(),
            d.date_butoir.month(),
            d.date_butoir.year()
        );
        for r in &l {
            let documents: i64 = r.get("documents");
            let personne: Uuid = r.get("personne");
            bilan.emprunteurs += 1;
            bilan.documents += documents;
            let c = classes.entry(r.get("classe")).or_default();
            c.0 += 1;
            c.1 += documents;
            let Some(compte) = r.get::<Option<Uuid>, _>("compte") else {
                bilan.sans_compte += 1;
                continue;
            };
            if d.apercu {
                continue;
            }
            let avis = Avis {
                etablissement_id: etab,
                kind: "cdi.campagne_retour",
                titre: "Retour des documents du CDI",
                corps: &corps,
                eleve_id: None,
                objet_id: personne,
                cle: format!("cdi:campagne:{personne}:{}", d.date_butoir),
            };
            notifier_comptes(&mut tx, &avis, &[compte]).await?;
            bilan.envoyes += 1;
        }
        bilan.classes = classes
            .into_iter()
            .map(|(classe, (emprunteurs, documents))| ClasseRetourDto {
                classe,
                emprunteurs,
                documents,
            })
            .collect();
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Reprise des prêts en cours d'un autre logiciel. En-tête :
    /// `code_barres;nom;prenom;date_naissance;ine;date_pret;date_retour` ; l'INE d'abord, sinon nom, prénom et naissance.
    /// Un emprunteur introuvable ou ambigu est écarté et dit, jamais deviné.
    pub async fn cdi_prets_importer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: ImportPretsDto,
    ) -> Result<ResultatImportPretsDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let mut lignes = d.csv.lines();
        let entete = lignes
            .next()
            .unwrap_or_default()
            .trim_start_matches('\u{feff}')
            .to_ascii_lowercase();
        if entete.split(';').map(str::trim).collect::<Vec<_>>()
            != [
                "code_barres",
                "nom",
                "prenom",
                "date_naissance",
                "ine",
                "date_pret",
                "date_retour",
            ]
        {
            return Err(conflit("la première ligne doit être : code_barres;nom;prenom;date_naissance;ine;date_pret;date_retour"));
        }
        let lignes: Vec<&str> = lignes.filter(|l| !l.trim().is_empty()).collect();
        if lignes.is_empty() {
            return Err(conflit(
                "le fichier ne contient aucune ligne après l'en-tête",
            ));
        }
        if lignes.len() > LIGNES_PRETS_MAX {
            return Err(conflit("plus de 2000 lignes : découpez le fichier"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let defaut = categorie_id(&mut tx, etab, &d.categorie).await?;
        let eleves = sqlx::query(
            "SELECT e.id, e.nom, e.prenom, COALESCE(e.ine, '') AS ine, i.date_naissance
               FROM ent_eleve e
               LEFT JOIN ent_eleve_identite i ON i.etablissement_id = e.etablissement_id AND i.eleve_id = e.id AND i.remplacee_par IS NULL
              WHERE e.etablissement_id = $1 AND e.status = 'actif'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let aujourdhui = domain_eleve::horloge::jour_paris();
        let mut r = ResultatImportPretsDto {
            prets: 0,
            erreurs: Vec::new(),
        };
        for (n, brute) in lignes.iter().enumerate() {
            let ou = format!("ligne {}", n + 2);
            let champs: Vec<&str> = brute
                .split(';')
                .map(|c| c.trim().trim_matches('"'))
                .collect();
            let [code, nom, prenom, naissance, ine, date_pret, date_retour] = champs[..] else {
                r.erreurs.push(format!("{ou} : 7 colonnes attendues"));
                continue;
            };
            let (Some(du), Some(au)) = (date_fr(date_pret), date_fr(date_retour)) else {
                r.erreurs
                    .push(format!("{ou} : dates illisibles (jj/mm/aaaa)"));
                continue;
            };
            if du > aujourdhui || au < du {
                r.erreurs.push(format!("{ou} : dates incohérentes"));
                continue;
            }
            let trouves: Vec<Uuid> = if !ine.is_empty() {
                eleves
                    .iter()
                    .filter(|e| e.get::<String, _>("ine").eq_ignore_ascii_case(ine))
                    .map(|e| e.get("id"))
                    .collect()
            } else {
                let (nom, prenom, ne) = (
                    normaliser_texte(nom),
                    normaliser_texte(prenom),
                    date_fr(naissance),
                );
                eleves
                    .iter()
                    .filter(|e| {
                        ne.is_some()
                            && e.get::<Option<NaiveDate>, _>("date_naissance") == ne
                            && normaliser_texte(&e.get::<String, _>("nom")) == nom
                            && normaliser_texte(&e.get::<String, _>("prenom")) == prenom
                    })
                    .map(|e| e.get("id"))
                    .collect()
            };
            let [eleve] = trouves[..] else {
                r.erreurs.push(format!(
                    "{ou} : élève {nom} {prenom} introuvable ou ambigu, à saisir au comptoir"
                ));
                continue;
            };
            let Some(ex) = sqlx::query("SELECT id, statut FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2 AND retire_le IS NULL FOR UPDATE")
                .bind(etab)
                .bind(code)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
            else {
                r.erreurs.push(format!("{ou} : exemplaire « {code} » inconnu"));
                continue;
            };
            if ex.get::<String, _>("statut") != "disponible" {
                r.erreurs.push(format!(
                    "{ou} : l'exemplaire « {code} » n'est pas disponible"
                ));
                continue;
            }
            let exemplaire: Uuid = ex.get("id");
            let personne = fiche_eleve(&mut tx, etab, eleve).await?;
            let carte: Option<Uuid> = sqlx::query_scalar("SELECT categorie_id FROM ent_pret_carte WHERE etablissement_id = $1 AND personne_id = $2 AND revoquee_le IS NULL")
                .bind(etab)
                .bind(personne)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            let pret = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_pret (id, etablissement_id, exemplaire_id, emprunteur_personne_id, categorie_id, ouvert_le, echeance, ouvert_par, origine)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'reprise')",
            )
            .bind(pret)
            .bind(etab)
            .bind(exemplaire)
            .bind(personne)
            .bind(carte.unwrap_or(defaut))
            .bind(du.and_hms_opt(12, 0, 0).map(|d| d.and_utc()))
            .bind(au)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE ent_exemplaire SET statut = 'en_pret', version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(exemplaire)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            crate::cdi::journaliser_exemplaire(
                &mut tx,
                etab,
                exemplaire,
                "statut",
                Some("disponible"),
                Some("en_pret"),
                acteur,
                None,
            )
            .await?;
            fait_pret(
                &mut tx,
                etab,
                Some(pret),
                exemplaire,
                "ouverture",
                acteur,
                None,
            )
            .await?;
            r.prets += 1;
        }
        // L'aperçu fait tout puis annule : il dit exactement ce que l'import fera.
        if d.apercu {
            tx.rollback().await.map_err(db)?;
        } else {
            tx.commit().await.map_err(db)?;
        }
        Ok(r)
    }
}
