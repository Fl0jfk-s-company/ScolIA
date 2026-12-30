//! Socle 9, suite : tableau de bord et alertes des échanges (ITP-110, 111), seuils réglables (ITP-41), acceptation en bloc
//! (ITP-21), comparaison de deux lots (ITP-11), élèves absents d'un fichier complet (ITP-29), effectifs datés et registre
//! des élèves (ITP-60, 61, 125), dossier de transfert (ITP-59), révocation des abonnements de calendrier (ITP-102).
//!
//! Rien ne change seul une fiche : une sortie s'enregistre sur la fiche, par la commande de scolarité.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use ent_types::echanges_suivi::*;
use serde_json::Value;
use uuid::Uuid;

use crate::echanges_securite::PersonnesExport;
use crate::imports::{donnees_map, valider_ligne};
use crate::internat_nuit::refus;
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::structure;
use crate::tenant_tx::TenantTx;

pub const REGLAGE_SEUIL_PCT: &str = "echanges.seuil_volume_pct";
pub const REGLAGE_EFFECTIF_MIN: &str = "echanges.effectif_min_garde_fou";
pub const REGLAGE_ATTENTE_JOURS: &str = "echanges.alerte_attente_jours";

/// Une cellule CSV (`;`) : toujours entre guillemets, sans formule de tableur.
fn cellule(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

fn csv(entetes: &[&str], lignes: &[Vec<String>]) -> Vec<u8> {
    let mut s = String::from("\u{feff}");
    s.push_str(&entetes.join(";"));
    s.push_str("\r\n");
    for l in lignes {
        s.push_str(&l.iter().map(|c| cellule(c)).collect::<Vec<_>>().join(";"));
        s.push_str("\r\n");
    }
    s.into_bytes()
}

/// Ce qui distingue une personne d'un fichier à l'autre : l'INE, sinon nom, prénom et date de naissance.
fn cle_personne(d: &BTreeMap<String, String>) -> (String, String) {
    let (l, _) = valider_ligne(d);
    let n = |v: &str| ent_echanges::normaliser(ent_echanges::Normalisation::Nom, v);
    let cle = l.ine.clone().unwrap_or_else(|| {
        format!(
            "{}|{}|{}",
            n(&l.nom),
            n(&l.prenom),
            l.date_naissance.map(|d| d.to_string()).unwrap_or_default()
        )
    });
    (cle, format!("{} {}", l.nom, l.prenom))
}

impl PgEnt {
    /// ITP-110 et 111 : flux, dernier passage, attentes, rejets et alertes calculées (rien n'est envoyé).
    pub async fn echanges_tableau_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<TableauEchangesDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let exports_visibles = self.exiger_export_officiel(etab, actor, role).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let pct = structure::entier(&mut tx, etab, REGLAGE_SEUIL_PCT).await?;
        let effectif = structure::entier(&mut tx, etab, REGLAGE_EFFECTIF_MIN).await?;
        let jours = structure::entier(&mut tx, etab, REGLAGE_ATTENTE_JOURS).await?;
        let imports: Vec<(String, Option<DateTime<Utc>>, i64, i64)> = sqlx::query_as(
            "SELECT t.format, max(t.applique_le), count(DISTINCT t.id) FILTER (WHERE t.statut = 'previsualise'),
                    count(l.id) FILTER (WHERE l.statut = 'rejet' AND t.statut <> 'annule')
               FROM ent_import_lot t LEFT JOIN ent_import_ligne l ON l.etablissement_id = t.etablissement_id AND l.lot_id = t.id
              WHERE t.etablissement_id = $1 GROUP BY t.format ORDER BY t.format",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let vieux: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_import_lot WHERE etablissement_id = $1 AND statut = 'previsualise'
                AND created_at < now() - make_interval(days => $2::int)",
        )
        .bind(etab)
        .bind(i32::try_from(jours).unwrap_or(7))
        .fetch_one(&mut *tx)
        .await?;
        let refus_sso: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sso_refus WHERE etablissement_id = $1 AND le > now() - interval '7 days'",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await?;
        let mut flux: Vec<FluxEchangeDto> = imports
            .iter()
            .map(|(format, dernier, attente, rejets)| FluxEchangeDto {
                nom: format.clone(),
                sens: "entrant".into(),
                dernier: *dernier,
                en_attente: *attente,
                rejets: *rejets,
            })
            .collect();
        if exports_visibles {
            let sortants: Vec<(String, DateTime<Utc>)> = sqlx::query_as(
                "SELECT type_export, max(cree_le) FROM ent_ech_export WHERE etablissement_id = $1 GROUP BY type_export ORDER BY 1",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await?;
            flux.extend(sortants.into_iter().map(|(nom, le)| FluxEchangeDto {
                nom,
                sens: "sortant".into(),
                dernier: Some(le),
                en_attente: 0,
                rejets: 0,
            }));
        }
        let mut alertes = Vec::new();
        let mut alerte = |niveau: &str, message: String| {
            alertes.push(AlerteEchangeDto {
                niveau: niveau.into(),
                message,
            })
        };
        if vieux > 0 {
            alerte("alerte", format!("{vieux} fichier(s) déposé(s) attendent une validation depuis plus de {jours} jours."));
        }
        let rejets: i64 = imports.iter().map(|i| i.3).sum();
        if rejets > 0 {
            alerte(
                "alerte",
                format!("{rejets} ligne(s) rejetée(s) à corriger ou à écarter."),
            );
        }
        if refus_sso > 0 {
            alerte(
                "info",
                format!("{refus_sso} connexion(s) par compte externe refusée(s) depuis 7 jours."),
            );
        }
        Ok(TableauEchangesDto {
            seuil_volume_pct: pct,
            effectif_min: effectif,
            alerte_attente_jours: jours,
            alertes,
            flux,
        })
    }

    /// ITP-21 : la même décision pour tous les élèves d'un champ et d'une classe d'écart. Un conflit se tranche un par un.
    pub async fn imports_ecarts_decider_bloc_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
        b: &DeciderBlocBody,
    ) -> Result<BlocDto, EntDbError> {
        if !matches!(
            b.classe.as_str(),
            "source_modifiee" | "ecart_initial" | "nouveau"
        ) {
            return Err(refus(
                "un conflit ou une correction locale se décide élève par élève",
            ));
        }
        let vises: Vec<_> = self
            .imports_ecarts_a(etab, actor, role, lot_id)
            .await?
            .into_iter()
            .filter(|e| e.champ == b.champ && e.classe == b.classe)
            .collect();
        if vises.len() > 500 {
            return Err(refus(
                "plus de 500 écarts : traitez le fichier en plusieurs fois",
            ));
        }
        let mut r = BlocDto {
            traites: 0,
            refus: Vec::new(),
        };
        for e in vises {
            match self
                .imports_ecart_decider_a(
                    etab,
                    actor,
                    role,
                    lot_id,
                    e.eleve_id,
                    &b.champ,
                    b.reprendre,
                )
                .await
            {
                Ok(()) => r.traites += 1,
                Err(EntDbError::Forbidden) => return Err(EntDbError::Forbidden),
                Err(err) => r.refus.push(format!("{} : {err}", e.eleve)),
            }
        }
        Ok(r)
    }

    /// ITP-11 : ce qui a changé entre deux fichiers du même format (le plus ancien sert de référence).
    pub async fn imports_comparer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
        autre: Uuid,
    ) -> Result<ComparaisonLotsDto, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lots: Vec<(Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, format, nom_fichier, created_at FROM ent_import_lot WHERE etablissement_id = $1 AND id IN ($2, $3)
              ORDER BY created_at, id",
        )
        .bind(etab)
        .bind(lot)
        .bind(autre)
        .fetch_all(&mut *tx)
        .await?;
        if lot == autre {
            return Err(refus("choisissez deux fichiers différents"));
        }
        let [ancien, recent] = lots.as_slice() else {
            return Err(crate::vie_scolaire::introuvable());
        };
        if ancien.1 != recent.1 {
            return Err(refus("les deux fichiers n'ont pas le même format"));
        }
        let mut lire = BTreeMap::new();
        for (rang, id) in [(0, ancien.0), (1, recent.0)] {
            let l: Vec<(Value,)> = sqlx::query_as(
                "SELECT ent_import_ligne_donnees(l) FROM ent_import_ligne l WHERE l.etablissement_id = $1 AND l.lot_id = $2
                    AND (l.eleve_id IS NULL OR NOT ent_eleve_confidentiel($1, l.eleve_id)) ORDER BY l.numero",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            for (v,) in l {
                let d = donnees_map(&v);
                let (cle, nom) = cle_personne(&d);
                let entree = lire.entry(cle).or_insert_with(|| [None, None]);
                entree[rang] = Some((nom, d));
            }
        }
        let mut r = ComparaisonLotsDto {
            ancien: ancien.2.clone(),
            recent: recent.2.clone(),
            ajoutes: Vec::new(),
            retires: Vec::new(),
            modifies: Vec::new(),
        };
        for (_, [a, b]) in lire {
            match (a, b) {
                (None, Some((nom, _))) => r.ajoutes.push(nom),
                (Some((nom, _)), None) => r.retires.push(nom),
                (Some((_, av)), Some((nom, ap))) => {
                    for champ in [
                        "nom",
                        "prenom",
                        "date_naissance",
                        "sexe",
                        "classe",
                        "regime",
                    ] {
                        let lu = |m: &BTreeMap<String, String>| {
                            m.get(champ)
                                .map(|v| v.trim().to_string())
                                .unwrap_or_default()
                        };
                        let (x, y) = (lu(&av), lu(&ap));
                        if x.to_lowercase() != y.to_lowercase() {
                            r.modifies.push(ChampModifieDto {
                                personne: nom.clone(),
                                champ: champ.into(),
                                avant: x,
                                apres: y,
                            });
                        }
                    }
                }
                (None, None) => {}
            }
        }
        r.ajoutes.sort();
        r.retires.sort();
        Ok(r)
    }

    /// ITP-29 : les élèves présents dans ScolIA qu'un fichier complet (SIECLE, XML) ne cite plus. Un élève déclaré
    /// toujours scolarisé il y a moins d'un an n'est plus proposé.
    pub async fn imports_disparus_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
    ) -> Result<Vec<DisparuDto>, EntDbError> {
        self.exiger_import(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nom: Option<String> = sqlx::query_scalar(
            "SELECT nom_fichier FROM ent_import_lot WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await?;
        let nom = nom.ok_or_else(crate::vie_scolaire::introuvable)?;
        if !nom.to_lowercase().ends_with(".xml") {
            return Err(refus(
                "seul un fichier complet (SIECLE) permet de dire qui a disparu",
            ));
        }
        let l: Vec<(Uuid, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT e.id, e.nom || ' ' || e.prenom, e.classe, d.decision
               FROM ent_eleve e
               LEFT JOIN ent_ech_disparu d ON d.etablissement_id = $1 AND d.lot_id = $2 AND d.eleve_id = e.id
              WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
                AND NOT ent_eleve_confidentiel($1, e.id)
                AND NOT EXISTS (SELECT 1 FROM ent_import_ligne l WHERE l.etablissement_id = $1 AND l.lot_id = $2 AND l.eleve_id = e.id)
                AND NOT EXISTS (SELECT 1 FROM ent_ech_disparu m WHERE m.etablissement_id = $1 AND m.eleve_id = e.id
                                   AND m.lot_id <> $2 AND m.decision = 'maintenu' AND m.decide_le > now() - interval '1 year')
              ORDER BY e.nom, e.prenom, e.id LIMIT 1000",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(|(eleve_id, eleve, classe, decision)| DisparuDto {
                eleve_id,
                eleve,
                classe,
                decision,
            })
            .collect())
    }

    pub async fn imports_disparu_decider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
        b: &DeciderDisparuBody,
    ) -> Result<(), EntDbError> {
        if !matches!(b.decision.as_str(), "maintenu" | "a_sortir") {
            return Err(refus("décision : maintenu ou a_sortir"));
        }
        let motif = b.motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(refus("indiquez un motif de 3 à 300 caractères"));
        }
        if !self
            .imports_disparus_a(etab, actor, role, lot_id)
            .await?
            .iter()
            .any(|d| d.eleve_id == b.eleve_id)
        {
            return Err(crate::vie_scolaire::introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_ech_disparu (id, etablissement_id, eleve_id, lot_id, decision, motif, decide_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, lot_id, eleve_id) DO UPDATE
                SET decision = EXCLUDED.decision, motif = EXCLUDED.motif, decide_par = EXCLUDED.decide_par, decide_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(b.eleve_id)
        .bind(lot_id)
        .bind(&b.decision)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// ITP-60 et 125 : effectifs à une date (passée ou du jour), par niveau, classe, sexe et régime. Agrégés.
    pub async fn exports_effectifs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date: NaiveDate,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_export_officiel(etab, actor, role).await?;
        if date > domain_eleve::horloge::jour_paris() {
            return Err(refus(
                "les effectifs se comptent à une date passée ou d'aujourd'hui",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(String, String, String, String, i64)> = sqlx::query_as(
            "SELECT coalesce(c.niveau, ''), coalesce(c.code, ''), coalesce(e.sexe, ''), coalesce(r.valeur, ''), count(*)
               FROM ent_eleve e
               LEFT JOIN LATERAL (SELECT classe_id FROM ent_affectation a WHERE a.etablissement_id = $1 AND a.eleve_id = e.id
                          AND a.classe_id IS NOT NULL AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2)
                          ORDER BY a.date_debut DESC, a.id LIMIT 1) a ON true
               LEFT JOIN ent_classe c ON c.id = a.classe_id AND c.etablissement_id = $1
               LEFT JOIN LATERAL (SELECT valeur FROM ent_eleve_periode p WHERE p.etablissement_id = $1 AND p.eleve_id = e.id
                          AND p.kind = 'regime' AND p.date_debut <= $2 AND (p.date_fin IS NULL OR p.date_fin >= $2)
                          ORDER BY p.date_debut DESC, p.id LIMIT 1) r ON true
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                AND EXISTS (SELECT 1 FROM ent_eleve_scolarisation s WHERE s.etablissement_id = $1 AND s.eleve_id = e.id
                              AND s.date_entree <= $2 AND (s.date_sortie IS NULL OR s.date_sortie > $2))
              GROUP BY 1, 2, 3, 4 ORDER BY 1, 2, 3, 4",
        )
        .bind(etab)
        .bind(date)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let lignes: Vec<Vec<String>> = l
            .into_iter()
            .map(|x| vec![x.0, x.1, x.2, x.3, x.4.to_string()])
            .collect();
        self.exports_tracer_a(
            etab,
            actor,
            "effectifs",
            &format!("Effectifs au {date}"),
            PersonnesExport::Aucune,
        )
        .await?;
        Ok(csv(
            &["niveau", "classe", "sexe", "regime", "effectif"],
            &lignes,
        ))
    }

    /// ITP-61 : le registre des entrées et sorties, nominatif. Un décès ne s'y lit pas. Les élèves dont la fiche est
    /// protégée n'y figurent pas : leur nombre est donné en dernière ligne.
    pub async fn exports_registre_eleves_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_export_officiel(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        type L = (
            Uuid,
            String,
            String,
            Option<NaiveDate>,
            NaiveDate,
            String,
            Option<String>,
            Option<NaiveDate>,
            Option<String>,
            Option<String>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.date_naissance, s.date_entree, s.motif_entree, s.origine_libelle, s.date_sortie,
                    CASE WHEN s.motif_sortie = 'deces' THEN 'autre' ELSE s.motif_sortie END, s.destination_libelle
               FROM ent_eleve_scolarisation s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
              WHERE s.etablissement_id = $1 AND e.fusionne_dans IS NULL AND NOT ent_eleve_confidentiel($1, e.id)
              ORDER BY s.date_entree, e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let proteges: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT eleve_id) FROM ent_eleve_scolarisation WHERE etablissement_id = $1
                AND ent_eleve_confidentiel($1, eleve_id)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        let personnes: Vec<(&'static str, Uuid)> = l.iter().map(|x| ("eleve", x.0)).collect();
        let date = |d: Option<NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
        let mut lignes: Vec<Vec<String>> = l
            .into_iter()
            .map(|x| {
                vec![
                    x.1,
                    x.2,
                    date(x.3),
                    x.4.to_string(),
                    x.5,
                    x.6.unwrap_or_default(),
                    date(x.7),
                    x.8.unwrap_or_default(),
                    x.9.unwrap_or_default(),
                ]
            })
            .collect();
        if proteges > 0 {
            lignes.push(vec![format!(
                "{proteges} élève(s) à fiche protégée non listé(s)"
            )]);
        }
        self.exports_tracer_a(
            etab,
            actor,
            "registre_eleves",
            "Registre des élèves",
            PersonnesExport::Liste(personnes),
        )
        .await?;
        Ok(csv(
            &[
                "nom",
                "prenom",
                "date_naissance",
                "date_entree",
                "motif_entree",
                "origine",
                "date_sortie",
                "motif_sortie",
                "destination",
            ],
            &lignes,
        ))
    }

    /// ITP-59 : le dossier de transfert d'un élève vers l'établissement d'accueil. Identité, identifiants, scolarité et
    /// responsables selon les droits ; ni santé, ni vie scolaire, ni finances.
    pub async fn exports_dossier_transfert_a(
        &self,
        role: &str,
        etab: Uuid,
        actor: Uuid,
        eleve: Uuid,
        destination: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        let destination = destination.trim();
        if !(2..=200).contains(&destination.chars().count()) {
            return Err(refus(
                "nommez l'établissement d'accueil (2 à 200 caractères)",
            ));
        }
        let brut = self
            .exporter_reversibilite_eleve(role, etab, actor, eleve)
            .await?;
        let mut doc: serde_json::Map<String, Value> = serde_json::from_slice(&brut)
            .map_err(|_| EntDbError::SaisieInvalide("export impossible"))?;
        doc.remove("coordonnees");
        doc.insert("format".into(), Value::from("scolia.transfert.eleve"));
        doc.insert("destination".into(), Value::from(destination));
        self.exports_tracer_a(
            etab,
            actor,
            "transfert",
            &format!("Dossier de transfert vers {destination}"),
            PersonnesExport::Liste(vec![("eleve", eleve)]),
        )
        .await?;
        serde_json::to_vec_pretty(&doc).map_err(|_| EntDbError::SaisieInvalide("export impossible"))
    }

    /// ITP-102 : qui a des abonnements de calendrier en cours (direction).
    pub async fn abonnements_personnes_a(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<AbonnesDto>, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
            "WITH a AS (
                 SELECT user_id, 1 AS agenda, 0 AS edt FROM ent_agenda_abonnement
                  WHERE etablissement_id = $1 AND revoque_le IS NULL AND expire_le > now()
                 UNION ALL
                 SELECT user_id, 0, 1 FROM ent_edt_abonnement
                  WHERE etablissement_id = $1 AND revoque_le IS NULL AND expire_le > now())
             SELECT u.id, coalesce(nullif(btrim(u.display_name), ''), u.email), sum(a.agenda)::BIGINT, sum(a.edt)::BIGINT
               FROM a JOIN ent_user u ON u.id = a.user_id GROUP BY u.id, 2 ORDER BY 2, 1 LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        Ok(l.into_iter()
            .map(|(user_id, personne, agenda, emploi_du_temps)| AbonnesDto {
                user_id,
                personne,
                agenda,
                emploi_du_temps,
            })
            .collect())
    }

    /// ITP-102 : coupe tous les flux d'une personne (incident, départ) ; les adresses cessent aussitôt de répondre.
    pub async fn abonnements_revoquer_personne_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        user: Uuid,
    ) -> Result<i64, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let mut n = 0;
        for sql in [
            "UPDATE ent_agenda_abonnement SET revoque_le = now() WHERE etablissement_id = $1 AND user_id = $2 AND revoque_le IS NULL",
            "UPDATE ent_edt_abonnement SET revoque_le = now() WHERE etablissement_id = $1 AND user_id = $2 AND revoque_le IS NULL",
        ] {
            n += sqlx::query(sql).bind(etab).bind(user).execute(&mut *tx).await?.rows_affected();
        }
        if n == 0 {
            return Err(crate::vie_scolaire::introuvable());
        }
        tx.commit().await?;
        self.audit_acces(
            etab,
            Some(actor),
            "",
            role,
            "abonnements_revocation",
            &format!("{n} abonnement(s) de calendrier révoqué(s)"),
        )
        .await;
        Ok(i64::try_from(n).unwrap_or(i64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_csv_neutralise_les_formules() {
        assert_eq!(cellule("=1+1"), "\"'=1+1\"");
        assert_eq!(cellule("a\"b"), "\"a\"\"b\"");
        assert!(String::from_utf8(csv(&["a"], &[vec!["x".into()]]))
            .unwrap()
            .ends_with("\"x\"\r\n"));
    }
}
