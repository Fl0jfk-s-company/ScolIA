//! Socle 40, lot R6 — le mois de restauration. Le 40 publie des **quantités**, jamais un montant (R-RS29) : le
//! règlement financier et la facturation (`finances_repas.rs`) décident du prix.
//!
//! * R-RS5 : chaque jour est jugé par la fonction de droit unique (`calculer_droit`), ici sur des entrées lues en lot ;
//! * R-RS30 : valider crée une **version** ; recalculer après correction en crée une autre, rien n'est effacé ;
//! * R-RS31 : mode suivi : on range à côté ce que l'outil officiel a facturé, et on compare élève par élève ;
//! * R-RS27 : la fin d'inscription pour impayé est une décision écrite de la direction, après contact et proposition
//!   d'aide ; aucun repas n'est jamais refusé automatiquement.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate};
use domain_eleve::{
    calculer_droit, service_ouvert_le, CauseNonRepas, DomainError, EntreeDroit, FormuleCode,
    JoursMasque, StatutDroit,
};
use ent_auth::{Action, Role};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::restauration_r1::fermetures_restauration;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages::champ_csv;
use crate::TenantTx;

/// Catégories neutres d'une demande de remise (jamais une maladie).
pub const MOTIFS_REMISE: [&str; 4] = ["absence_justifiee", "stage", "depart", "autre"];

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r6", e))
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Les quantités d'un élève à un service pour un mois.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Quantites {
    pub dus: i32,
    pub reserves: i32,
    pub servis: i32,
    pub non_comptes: i32,
    pub hors_droit: i32,
    /// Jours dus couverts par une remise accordée.
    pub remises: i32,
}

/// Un jour d'un élève à un service, tel que lu en base.
#[derive(Debug, Clone)]
pub struct JourLu {
    pub entree: EntreeDroit,
    pub sous_remise: bool,
}

/// Compte des jours, **avec la fonction de droit unique**. Renvoie aussi le détail des non-comptés par cause.
pub fn compter(jours: &[JourLu]) -> (Quantites, BTreeMap<&'static str, i32>) {
    let mut q = Quantites::default();
    let mut causes: BTreeMap<&'static str, i32> = BTreeMap::new();
    for j in jours {
        let d = calculer_droit(&j.entree);
        match d.statut {
            StatutDroit::Du => {
                q.dus += 1;
                if j.sous_remise {
                    q.remises += 1;
                }
            }
            StatutDroit::NonDu => {
                q.non_comptes += 1;
                *causes
                    .entry(d.cause_principale.map_or("autre", CauseNonRepas::as_str))
                    .or_default() += 1;
            }
            StatutDroit::HorsDroit => q.hors_droit += 1,
            StatutDroit::Rien => {}
        }
        if j.entree.reservation_confirmee {
            q.reserves += 1;
        }
        if j.entree.a_passe {
            q.servis += 1;
        }
    }
    (q, causes)
}

/// Premier et dernier jour du mois qui contient `jour`.
pub fn bornes_mois(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    let debut = jour.with_day(1).expect("premier du mois");
    let suivant = if debut.month() == 12 {
        NaiveDate::from_ymd_opt(debut.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(debut.year(), debut.month() + 1, 1)
    }
    .expect("mois suivant");
    (debut, suivant - Duration::days(1))
}

/// Lit le fichier de comparaison : `eleve_id;service_id;…;repas_officiel`. Les lignes sans nombre sont ignorées.
pub fn lire_officiel(csv: &str) -> Result<Vec<(Uuid, Uuid, i32)>, &'static str> {
    let mut v = Vec::new();
    for (i, ligne) in csv.lines().enumerate() {
        let ligne = ligne.trim().trim_start_matches('\u{feff}');
        if ligne.is_empty() || (i == 0 && ligne.starts_with("eleve_id")) {
            continue;
        }
        let mut champs = ligne.split(';');
        let eleve = champs.next().and_then(|c| Uuid::parse_str(c.trim()).ok());
        let service = champs.next().and_then(|c| Uuid::parse_str(c.trim()).ok());
        let (Some(eleve), Some(service)) = (eleve, service) else {
            return Err("fichier illisible : gardez les deux premières colonnes de l'export");
        };
        let Some(dernier) = champs.next_back().map(str::trim) else {
            return Err("fichier illisible : la colonne « repas_officiel » manque");
        };
        if dernier.is_empty() {
            continue;
        }
        match dernier.parse::<i32>() {
            Ok(n) if (0..=200).contains(&n) => v.push((eleve, service, n)),
            _ => return Err("la colonne « repas_officiel » attend un nombre de repas"),
        }
    }
    if v.len() > 10_000 {
        return Err("fichier trop long");
    }
    Ok(v)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LigneMois {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub activite_id: Uuid,
    pub service: String,
    #[serde(flatten)]
    pub quantites: Quantites,
    /// Non-comptés par cause (calcul du jour).
    pub causes: Vec<(String, i32)>,
    /// Repas dus de la dernière version validée du même mois.
    pub dus_valides: Option<i32>,
    /// Repas dus du mois précédent validé (contrôle des variations).
    pub dus_mois_precedent: Option<i32>,
    pub repas_officiel: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MoisRestauration {
    pub mois: NaiveDate,
    pub version: Option<i32>,
    pub lignes: Vec<LigneMois>,
    pub terminee: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DemandeRemise {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub motif: String,
    pub statut: String,
}

impl PgEnt {
    /// Qui voit le mois et les exports : la comptabilité (lecture de la facturation) ou la restauration.
    pub(crate) async fn repas_exiger_lecture_mois(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if Self::role_can_manage_repas(role) {
            return Ok(());
        }
        self.fin_exiger(etab, acteur, role, Action::FacturationLire)
            .await
    }

    /// La famille (lien), l'élève majeur pour lui-même, ou la restauration (fiche visible). Renvoie vrai pour le
    /// personnel.
    pub(crate) async fn repas_famille_ou_gestion(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<bool, EntDbError> {
        if Self::role_can_manage_repas(role) {
            self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
            return Ok(true);
        }
        match Role::parse(role) {
            Some(Role::Parent) if self.lien_parent_eleve(etab, acteur, eleve).await?.is_some() => {
                Ok(false)
            }
            Some(Role::Eleve)
                if self.eleve_id_for_compte(etab, acteur).await? == Some(eleve)
                    && self
                        .eleve_est_majeur(etab, eleve, domain_eleve::horloge::jour_paris())
                        .await? =>
            {
                Ok(false)
            }
            _ => Err(EntDbError::Forbidden),
        }
    }

    /// Quantités de tous les élèves concernés sur `du..=au` : `(élève, service) -> (quantités, causes)`.
    async fn repas_quantites(
        &self,
        etab: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<BTreeMap<(Uuid, Uuid), (Quantites, BTreeMap<&'static str, i32>)>, EntDbError> {
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etab)
            .await
            .map_err(db)?;
        let services: Vec<(Uuid, JoursMasque)> = sqlx::query(
            "SELECT id, ouvert_lun, ouvert_mar, ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim
               FROM ent_repas_activite WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| {
            (
                r.get("id"),
                JoursMasque {
                    lun: r.get("ouvert_lun"),
                    mar: r.get("ouvert_mar"),
                    mer: r.get("ouvert_mer"),
                    jeu: r.get("ouvert_jeu"),
                    ven: r.get("ouvert_ven"),
                    sam: r.get("ouvert_sam"),
                    dim: r.get("ouvert_dim"),
                },
            )
        })
        .collect();

        let grilles = sqlx::query(
            "SELECT eleve_id, activite_id, date_debut, date_fin, lun, mar, mer, jeu, ven, sam, dim
               FROM ent_eleve_grille_repas
              WHERE etablissement_id = $1 AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $2)",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut inscrit: HashSet<(Uuid, Uuid, NaiveDate)> = HashSet::new();
        for g in &grilles {
            let debut: NaiveDate = g.get("date_debut");
            let fin: Option<NaiveDate> = g.get("date_fin");
            let masque = JoursMasque {
                lun: g.get("lun"),
                mar: g.get("mar"),
                mer: g.get("mer"),
                jeu: g.get("jeu"),
                ven: g.get("ven"),
                sam: g.get("sam"),
                dim: g.get("dim"),
            };
            let mut j = debut.max(du);
            let dernier = fin.map_or(au, |f| f.min(au));
            while j <= dernier {
                if masque.actif_le(j) {
                    inscrit.insert((g.get("eleve_id"), g.get("activite_id"), j));
                }
                j += Duration::days(1);
            }
        }
        let reserves: HashSet<(Uuid, Uuid, NaiveDate)> =
            sqlx::query_as::<_, (Uuid, Uuid, NaiveDate)>(
                "SELECT eleve_id, activite_id, jour FROM ent_repas_reservation
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND annule_le IS NULL",
            )
            .bind(etab)
            .bind(du)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .collect();
        let passes: HashSet<(Uuid, Uuid, NaiveDate)> = sqlx::query_as::<_, (Uuid, Uuid, NaiveDate)>(
            "SELECT eleve_id, activite_id, jour FROM ent_repas_passage
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND NOT annule AND eleve_id IS NOT NULL",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let mut causes: HashMap<(Uuid, Uuid, NaiveDate), Vec<CauseNonRepas>> = HashMap::new();
        for r in sqlx::query(
            "SELECT eleve_id, activite_id, jour, cause FROM ent_repas_non_repas_v
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let cause: String = r.get("cause");
            if let Some(c) = CauseNonRepas::parse(&cause) {
                causes
                    .entry((r.get("eleve_id"), r.get("activite_id"), r.get("jour")))
                    .or_default()
                    .push(c);
            }
        }
        let remises: Vec<(Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, du, au FROM ent_repas_demande_remise
              WHERE etablissement_id = $1 AND statut = 'accordee' AND du <= $3 AND au >= $2",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let fermetures = fermetures_restauration(&mut tx, etab, du, au).await?;
        // Un élève parti ne doit plus rien, même si son inscription n'a pas été close.
        let presences: HashMap<Uuid, (Option<NaiveDate>, Option<NaiveDate>)> =
            sqlx::query_as::<_, (Uuid, Option<NaiveDate>, Option<NaiveDate>)>(
                "SELECT id, date_entree, date_sortie FROM ent_eleve
                  WHERE etablissement_id = $1 AND (date_sortie < $3 OR date_entree > $2)",
            )
            .bind(etab)
            .bind(du)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .map(|r| (r.0, (r.1, r.2)))
            .collect();
        drop(tx);
        let present = |eleve: Uuid, j: NaiveDate| {
            presences.get(&eleve).is_none_or(|(entree, sortie)| {
                entree.is_none_or(|d| d <= j) && sortie.is_none_or(|d| j <= d)
            })
        };

        let concernes: std::collections::BTreeSet<(Uuid, Uuid)> = inscrit
            .iter()
            .chain(&reserves)
            .chain(&passes)
            .map(|k| (k.0, k.1))
            .collect();
        let masques: HashMap<Uuid, JoursMasque> = services.into_iter().collect();
        let mut v = BTreeMap::new();
        for (eleve, activite) in concernes {
            let Some(masque) = masques.get(&activite) else {
                continue;
            };
            let mut jours = Vec::new();
            let mut j = du;
            while j <= au {
                let k = (eleve, activite, j);
                let inscrit_ce_jour = inscrit.contains(&k) && present(eleve, j);
                let reserve = reserves.contains(&k) && present(eleve, j);
                jours.push(JourLu {
                    entree: EntreeDroit {
                        formule: if inscrit_ce_jour {
                            Some(FormuleCode::Forfait)
                        } else if reserve {
                            Some(FormuleCode::Reservation)
                        } else {
                            None
                        },
                        service_ouvert: service_ouvert_le(*masque, j, &fermetures),
                        jour_inscrit: inscrit_ce_jour,
                        reservation_confirmee: reserve,
                        causes: causes.get(&k).cloned().unwrap_or_default(),
                        a_passe: passes.contains(&k),
                    },
                    sous_remise: remises.iter().any(|r| r.0 == eleve && r.1 <= j && j <= r.2),
                });
                j += Duration::days(1);
            }
            v.insert((eleve, activite), compter(&jours));
        }
        Ok(v)
    }

    /// Dernière version validée d'un mois : `(version, (élève, service) -> (dus, repas officiel))`.
    async fn repas_derniere_version(
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        mois: NaiveDate,
    ) -> Result<Option<(Uuid, i32, HashMap<(Uuid, Uuid), (i32, Option<i32>)>)>, EntDbError> {
        let Some((id, version)): Option<(Uuid, i32)> = sqlx::query_as(
            "SELECT id, version FROM ent_repas_mois WHERE etablissement_id = $1 AND mois = $2
              ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(mois)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        else {
            return Ok(None);
        };
        let lignes: Vec<(Uuid, Uuid, i32, Option<i32>)> = sqlx::query_as(
            "SELECT eleve_id, activite_id, dus, repas_officiel FROM ent_repas_mois_ligne
              WHERE etablissement_id = $1 AND mois_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        Ok(Some((
            id,
            version,
            lignes
                .into_iter()
                .map(|l| ((l.0, l.1), (l.2, l.3)))
                .collect(),
        )))
    }

    /// Le mois calculé aujourd'hui, comparé à la dernière version validée et au mois précédent (RES-210, RES-213).
    pub async fn repas_mois_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<MoisRestauration, EntDbError> {
        self.repas_exiger_lecture_mois(etab, acteur, role).await?;
        let (du, au) = bornes_mois(mois);
        let calcul = self.repas_quantites(etab, du, au).await?;
        let ids: Vec<Uuid> = calcul.keys().map(|k| k.0).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let courant = Self::repas_derniere_version(&mut tx, etab, du).await?;
        let (precedent_debut, _) = bornes_mois(du - Duration::days(1));
        let precedent = Self::repas_derniere_version(&mut tx, etab, precedent_debut).await?;
        let noms: HashMap<Uuid, (String, String, Option<String>)> = sqlx::query_as::<_, (Uuid, String, String, Option<String>)>(
            "SELECT id, nom, prenom, classe FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|r| (r.0, (r.1, r.2, r.3)))
        .collect();
        let services: HashMap<Uuid, String> = sqlx::query_as::<_, (Uuid, String)>(
            "SELECT id, libelle FROM ent_repas_activite WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        drop(tx);
        let mut lignes: Vec<LigneMois> = calcul
            .into_iter()
            .filter(|(k, _)| !caches.contains(&k.0))
            .map(|((eleve, activite), (quantites, causes))| {
                let (nom, prenom, classe) = noms.get(&eleve).cloned().unwrap_or_default();
                let valide = courant.as_ref().and_then(|c| c.2.get(&(eleve, activite)));
                LigneMois {
                    eleve_id: eleve,
                    nom,
                    prenom,
                    classe,
                    activite_id: activite,
                    service: services.get(&activite).cloned().unwrap_or_default(),
                    quantites,
                    causes: causes
                        .into_iter()
                        .map(|(c, n)| (c.to_string(), n))
                        .collect(),
                    dus_valides: valide.map(|v| v.0),
                    dus_mois_precedent: precedent
                        .as_ref()
                        .and_then(|p| p.2.get(&(eleve, activite)))
                        .map(|v| v.0),
                    repas_officiel: valide.and_then(|v| v.1),
                }
            })
            .collect();
        lignes.sort_by(|a, b| {
            (&a.classe, &a.nom, &a.prenom, &a.service)
                .cmp(&(&b.classe, &b.nom, &b.prenom, &b.service))
        });
        Ok(MoisRestauration {
            mois: du,
            version: courant.map(|c| c.1),
            lignes,
            terminee: au < domain_eleve::horloge::jour_paris(),
        })
    }

    /// Valide le mois (RES-211) : fige une nouvelle version des quantités. Le mois doit être terminé.
    pub async fn repas_mois_valider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<i32, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::FacturationGerer)
            .await?;
        let (du, au) = bornes_mois(mois);
        if au >= domain_eleve::horloge::jour_paris() {
            return Err(invalide("le mois doit être terminé"));
        }
        let calcul = self.repas_quantites(etab, du, au).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('repas_mois:' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let ancien = Self::repas_derniere_version(&mut tx, etab, du).await?;
        let version = ancien.as_ref().map_or(1, |a| a.1 + 1);
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_repas_mois (id, etablissement_id, mois, version, valide_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(id)
            .bind(etab)
            .bind(du)
            .bind(version)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for ((eleve, activite), (q, _)) in calcul {
            // La comparaison déjà saisie suit la nouvelle version.
            let officiel = ancien
                .as_ref()
                .and_then(|a| a.2.get(&(eleve, activite)))
                .and_then(|v| v.1);
            sqlx::query(
                "INSERT INTO ent_repas_mois_ligne
                        (id, etablissement_id, mois_id, eleve_id, activite_id, dus, reserves, servis, non_comptes,
                         hors_droit, remises, repas_officiel)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .bind(activite)
            .bind(q.dus)
            .bind(q.reserves)
            .bind(q.servis)
            .bind(q.non_comptes)
            .bind(q.hors_droit)
            .bind(q.remises)
            .bind(officiel)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(version)
    }

    /// Export CSV du mois (RES-214), avec la colonne à remplir par l'outil officiel.
    pub async fn repas_mois_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<String, EntDbError> {
        let m = self.repas_mois_for_actor(etab, acteur, role, mois).await?;
        let mut s = String::from(
            "eleve_id;service_id;nom;prenom;classe;service;dus;servis;non_comptes;hors_droit;remises;repas_officiel\n",
        );
        for l in m.lignes {
            let q = l.quantites;
            s.push_str(&format!(
                "{};{};{};{};{};{};{};{};{};{};{};{}\n",
                l.eleve_id,
                l.activite_id,
                champ_csv(&l.nom),
                champ_csv(&l.prenom),
                champ_csv(l.classe.as_deref().unwrap_or("")),
                champ_csv(&l.service),
                q.dus,
                q.servis,
                q.non_comptes,
                q.hors_droit,
                q.remises,
                l.repas_officiel.map(|n| n.to_string()).unwrap_or_default(),
            ));
        }
        Ok(s)
    }

    /// Range les repas facturés par l'outil officiel à côté de la dernière version validée (R-RS31). Renvoie le
    /// nombre de lignes reconnues.
    pub async fn repas_mois_officiel_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        mois: NaiveDate,
        csv: &str,
    ) -> Result<usize, EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::FacturationGerer)
            .await?;
        let lues = lire_officiel(csv).map_err(invalide)?;
        let (du, _) = bornes_mois(mois);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some((id, _, _)) = Self::repas_derniere_version(&mut tx, etab, du).await? else {
            return Err(invalide("validez d'abord le mois"));
        };
        let mut n = 0;
        for (eleve, activite, repas) in lues {
            n += sqlx::query(
                "UPDATE ent_repas_mois_ligne SET repas_officiel = $5, modifie_le = now()
                  WHERE etablissement_id = $1 AND mois_id = $2 AND eleve_id = $3 AND activite_id = $4",
            )
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .bind(activite)
            .bind(repas)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected() as usize;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Passages d'un jour pour l'outil qui facture (RES-235). Une fiche cachée au demandeur sort sans son nom.
    pub async fn repas_passages_export_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<String, EntDbError> {
        self.repas_exiger_lecture_mois(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(Uuid, String, String, Option<String>, String, String)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom, e.classe, a.libelle, p.source
               FROM ent_repas_passage p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
               JOIN ent_repas_activite a ON a.etablissement_id = p.etablissement_id AND a.id = p.activite_id
              WHERE p.etablissement_id = $1 AND p.jour = $2 AND NOT p.annule
              ORDER BY a.code, e.classe, e.nom, e.prenom",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let mut s = String::from("jour;eleve_id;nom;prenom;classe;service;source\n");
        for (id, nom, prenom, classe, service, source) in rows {
            let (nom, prenom, classe) = if caches.contains(&id) {
                ("fiche protégée".to_string(), String::new(), None)
            } else {
                (nom, prenom, classe)
            };
            s.push_str(&format!(
                "{jour};{id};{};{};{};{};{}\n",
                champ_csv(&nom),
                champ_csv(&prenom),
                champ_csv(classe.as_deref().unwrap_or("")),
                champ_csv(&service),
                champ_csv(&source),
            ));
        }
        Ok(s)
    }

    /// La famille (ou l'élève majeur, ou le personnel pour elle) demande une remise sur justificatif (RES-246).
    pub async fn repas_remise_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.repas_famille_ou_gestion(etab, acteur, role, eleve)
            .await?;
        if !MOTIFS_REMISE.contains(&motif) {
            return Err(invalide("motif inconnu"));
        }
        let aujourd_hui = domain_eleve::horloge::jour_paris();
        if au < du || (au - du).num_days() > 186 || du < aujourd_hui - Duration::days(186) {
            return Err(invalide(
                "période invalide (six mois au plus, pas plus ancienne que six mois)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (chevauche,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_repas_demande_remise WHERE etablissement_id = $1 AND eleve_id = $2
                              AND statut <> 'refusee' AND du <= $4 AND au >= $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if chevauche {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "une demande couvre déjà ces jours",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_repas_demande_remise (id, etablissement_id, eleve_id, du, au, motif, demandee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les demandes de remise : d'un élève (famille ou personnel) ou toutes celles à décider (comptabilité).
    pub async fn repas_remises_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeRemise>, EntDbError> {
        match eleve {
            Some(e) => {
                self.repas_famille_ou_gestion(etab, acteur, role, e).await?;
            }
            None => self.repas_exiger_lecture_mois(etab, acteur, role).await?,
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT r.id, r.eleve_id, e.nom, e.prenom, r.du, r.au, r.motif, r.statut
               FROM ent_repas_demande_remise r
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1
                AND (($2::uuid IS NOT NULL AND r.eleve_id = $2) OR ($2::uuid IS NULL AND r.statut = 'deposee'))
              ORDER BY r.cree_le DESC LIMIT 500",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let ids: Vec<Uuid> = rows.iter().map(|r| r.get("eleve_id")).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        Ok(rows
            .iter()
            .filter(|r| !caches.contains(&r.get::<Uuid, _>("eleve_id")))
            .map(|r| DemandeRemise {
                id: r.get("id"),
                eleve_id: r.get("eleve_id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                du: r.get("du"),
                au: r.get("au"),
                motif: r.get("motif"),
                statut: r.get("statut"),
            })
            .collect())
    }

    /// Décide d'une demande de remise (comptabilité).
    pub async fn repas_remise_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        accordee: bool,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::FacturationGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_repas_demande_remise
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'deposee' FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        sqlx::query(
            "UPDATE ent_repas_demande_remise SET statut = $3, decidee_par = $4, decidee_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(if accordee { "accordee" } else { "refusee" })
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Fin d'inscription au service pour impayé (RES-219, R-RS27) : **direction seulement**, après un contact daté et
    /// une proposition d'aide. Les grilles en cours sont closes à `date_fin` ; rien n'est visible au self.
    #[allow(clippy::too_many_arguments)]
    pub async fn repas_fin_inscription_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        date_fin: NaiveDate,
        contact_le: NaiveDate,
        aide_proposee: bool,
    ) -> Result<(), EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Direction | Role::Admin)) {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let aujourd_hui = domain_eleve::horloge::jour_paris();
        controle_fin_inscription(aujourd_hui, date_fin, contact_le, aide_proposee)
            .map_err(invalide)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a_venir: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_grille_repas
                             WHERE etablissement_id = $1 AND eleve_id = $2 AND date_debut > $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(date_fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if a_venir {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "une inscription commence après cette date : choisissez une fin postérieure à son début",
            ));
        }
        let n = sqlx::query(
            "UPDATE ent_eleve_grille_repas SET date_fin = $3
              WHERE etablissement_id = $1 AND eleve_id = $2 AND date_debut <= $3 AND (date_fin IS NULL OR date_fin > $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(date_fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("aucune inscription en cours à clore à cette date"));
        }
        sqlx::query(
            "INSERT INTO ent_repas_fin_inscription
                    (id, etablissement_id, eleve_id, date_fin, contact_le, aide_proposee, decidee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(date_fin)
        .bind(contact_le)
        .bind(aide_proposee)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// Règle R-RS27 : préavis d'au moins sept jours, contact passé, aide proposée.
pub fn controle_fin_inscription(
    aujourd_hui: NaiveDate,
    date_fin: NaiveDate,
    contact_le: NaiveDate,
    aide_proposee: bool,
) -> Result<(), &'static str> {
    if !aide_proposee {
        return Err("proposez d'abord une aide (fonds social) à la famille");
    }
    if contact_le > aujourd_hui {
        return Err("le contact avec la famille doit avoir eu lieu");
    }
    if date_fin < aujourd_hui + Duration::days(7) {
        return Err("laissez au moins sept jours avant la fin");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn le(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).expect("date")
    }

    fn jour(causes: Vec<CauseNonRepas>, a_passe: bool, sous_remise: bool) -> JourLu {
        JourLu {
            entree: EntreeDroit {
                formule: Some(FormuleCode::Forfait),
                service_ouvert: true,
                jour_inscrit: true,
                reservation_confirmee: false,
                causes,
                a_passe,
            },
            sous_remise,
        }
    }

    #[test]
    fn le_mois_compte_avec_la_fonction_de_droit() {
        let (q, c) = compter(&[
            jour(vec![], true, false),
            jour(vec![], false, true),
            jour(vec![CauseNonRepas::Voyage], false, true),
        ]);
        assert_eq!((q.dus, q.servis, q.non_comptes, q.remises), (2, 1, 1, 1));
        assert_eq!(c.get("voyage"), Some(&1));
    }

    #[test]
    fn bornes_du_mois_et_decembre() {
        assert_eq!(bornes_mois(le(12, 15)), (le(12, 1), le(12, 31)));
        assert_eq!(bornes_mois(le(2, 28)), (le(2, 1), le(2, 28)));
    }

    #[test]
    fn fichier_officiel_les_lignes_vides_sont_ignorees() {
        let (e, a) = (Uuid::new_v4(), Uuid::new_v4());
        let csv =
            format!("eleve_id;service_id;nom;repas_officiel\n{e};{a};\"X;Y\";12\n{e};{a};Z;\n");
        assert_eq!(lire_officiel(&csv), Ok(vec![(e, a, 12)]));
        assert!(lire_officiel("abc;def;3").is_err());
    }

    #[test]
    fn fin_pour_impaye_exige_aide_contact_et_preavis() {
        let t = le(10, 1);
        assert!(controle_fin_inscription(t, le(10, 8), t, true).is_ok());
        assert!(controle_fin_inscription(t, le(10, 8), t, false).is_err());
        assert!(controle_fin_inscription(t, le(10, 7), t, true).is_err());
        assert!(controle_fin_inscription(t, le(10, 20), le(10, 2), true).is_err());
    }
}
