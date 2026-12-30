//! Socle 10 (emploi du temps), lot T14 — **ateliers à inscription** (EDT-209, EDT-210, CL-81).
//!
//! | Action | Fonction | Droit |
//! |---|---|---|
//! | 209 créer une campagne, ses ateliers ; ouvrir, clore | [`PgEnt::edt_choix_creer_campagne`] … | `edt.choix_eleves` |
//! | 210 classer ses vœux, voir son atelier | [`PgEnt::edt_choix_mes`], [`PgEnt::edt_choix_saisir`] | élève, responsable (rubrique `emploi_du_temps`) |
//! | répartir, ajuster, publier | [`PgEnt::edt_choix_repartir`], [`PgEnt::edt_choix_affecter`], [`PgEnt::edt_choix_publier`] | `edt.choix_eleves` |
//!
//! **Répartition** (le moteur T8b n'existe pas) : simple et déterministe. Les élèves sont rangés par une empreinte de la graine
//! enregistrée et de leur identifiant ; on sert tous les premiers vœux, puis tous les deuxièmes, etc., tant qu'il reste des
//! places. Campagne obligatoire : les élèves restants vont dans l'atelier le moins rempli (hors vœux). Les affectations faites à
//! la main sont gardées d'une répartition à l'autre. La publication est toujours un geste humain.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_auth::{Action, Role};
use ent_types::edt_ateliers::{
    AffectationAtelierBody, AtelierDto, BilanRepartitionDto, CampagneAtelierDto,
    DetailCampagneAtelierDto, InscritAtelierDto, MaCampagneAtelierDto, NouvelAtelierBody,
    NouvelleCampagneAtelierBody, VoeuxAtelierBody,
};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::RefusMetier;

fn refus(message: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, message)
}

#[derive(sqlx::FromRow)]
struct LigneCampagne {
    id: Uuid,
    annee_id: Uuid,
    libelle: String,
    du: NaiveDate,
    au: NaiveDate,
    nb_voeux: i16,
    obligatoire: bool,
    etat: String,
    graine: Option<i64>,
    publiee_le: Option<DateTime<Utc>>,
}

impl From<LigneCampagne> for CampagneAtelierDto {
    fn from(l: LigneCampagne) -> Self {
        Self {
            id: l.id,
            annee_id: l.annee_id,
            libelle: l.libelle,
            du: l.du,
            au: l.au,
            nb_voeux: l.nb_voeux,
            obligatoire: l.obligatoire,
            etat: l.etat,
            graine: l.graine,
            publiee_le: l.publiee_le,
        }
    }
}

#[derive(sqlx::FromRow)]
struct LigneAtelier {
    id: Uuid,
    libelle: String,
    description: Option<String>,
    capacite: i16,
    salle_id: Option<Uuid>,
    salle: Option<String>,
    cours_id: Option<Uuid>,
    intervenant_user_id: Option<Uuid>,
    jour_semaine: Option<i16>,
    heure_debut: Option<NaiveTime>,
    heure_fin: Option<NaiveTime>,
    places_prises: i64,
    premiers_voeux: i64,
}

impl From<LigneAtelier> for AtelierDto {
    fn from(l: LigneAtelier) -> Self {
        Self {
            id: l.id,
            libelle: l.libelle,
            description: l.description,
            capacite: l.capacite,
            salle_id: l.salle_id,
            salle: l.salle,
            cours_id: l.cours_id,
            intervenant_user_id: l.intervenant_user_id,
            jour_semaine: l.jour_semaine,
            heure_debut: l.heure_debut,
            heure_fin: l.heure_fin,
            places_prises: l.places_prises,
            premiers_voeux: l.premiers_voeux,
        }
    }
}

/// Une affectation calculée : élève, atelier, rang du vœu obtenu (`None` : hors vœux).
pub(crate) type Placement = (Uuid, Uuid, Option<i16>);

fn cle_tirage(graine: i64, eleve: Uuid) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(graine.to_be_bytes());
    h.update(eleve.as_bytes());
    h.finalize().into()
}

/// Répartition pure et déterministe. `places` : places restantes par atelier, dans l'ordre d'affichage ; `eleves` : élèves à
/// placer et leurs vœux ordonnés. Le résultat ne dépend pas de l'ordre des élèves en entrée.
pub(crate) fn repartir(
    graine: i64,
    places: &[(Uuid, i64)],
    eleves: &[(Uuid, Vec<Uuid>)],
    obligatoire: bool,
) -> Vec<Placement> {
    let mut restant: HashMap<Uuid, i64> = places.iter().copied().collect();
    let mut ordre: Vec<&(Uuid, Vec<Uuid>)> = eleves.iter().collect();
    ordre.sort_by_key(|(e, _)| (cle_tirage(graine, *e), *e));
    let mut places_faites: HashSet<Uuid> = HashSet::new();
    let mut sortie = Vec::new();
    let rangs = ordre.iter().map(|(_, v)| v.len()).max().unwrap_or(0);
    for rang in 0..rangs {
        for (eleve, voeux) in &ordre {
            if places_faites.contains(eleve) {
                continue;
            }
            let Some(atelier) = voeux.get(rang) else {
                continue;
            };
            if let Some(n) = restant.get_mut(atelier).filter(|n| **n > 0) {
                *n -= 1;
                places_faites.insert(*eleve);
                sortie.push((*eleve, *atelier, i16::try_from(rang + 1).ok()));
            }
        }
    }
    if obligatoire {
        // Ceux qui ont exprimé des vœux avant ceux qui n'ont rien demandé (tri stable : le tirage est conservé).
        let mut reste: Vec<_> = ordre
            .iter()
            .filter(|(e, _)| !places_faites.contains(e))
            .collect();
        reste.sort_by_key(|(_, v)| v.is_empty());
        for (eleve, _) in reste {
            // Le plus de places restantes ; à égalité, le premier dans l'ordre d'affichage.
            let mut meilleur: Option<(Uuid, i64)> = None;
            for (id, _) in places {
                let n = restant.get(id).copied().unwrap_or(0);
                if n > 0 && meilleur.is_none_or(|(_, m)| n > m) {
                    meilleur = Some((*id, n));
                }
            }
            let Some((atelier, _)) = meilleur else { break };
            if let Some(n) = restant.get_mut(&atelier) {
                *n -= 1;
            }
            sortie.push((*eleve, atelier, None));
        }
    }
    sortie
}

const COLONNES_CAMPAGNE: &str =
    "id, annee_id, libelle, du, au, nb_voeux, obligatoire, etat, graine, publiee_le";

/// Campagne verrouillée pour la durée de la transaction (les transitions et les affectations se suivent).
async fn campagne_verrouillee(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneCampagne, EntDbError> {
    sqlx::query_as::<_, LigneCampagne>(&format!(
        "SELECT {COLONNES_CAMPAGNE} FROM ent_edt_choix_campagne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn ateliers(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<AtelierDto>, EntDbError> {
    let lignes: Vec<LigneAtelier> = sqlx::query_as(
        "SELECT s.id, s.libelle, s.description, s.capacite, s.salle_id, sa.libelle AS salle, s.cours_id, s.intervenant_user_id,
                s.jour_semaine, s.heure_debut, s.heure_fin,
                (SELECT count(*) FROM ent_edt_choix_affectation x
                  WHERE x.etablissement_id = s.etablissement_id AND x.session_id = s.id) AS places_prises,
                (SELECT count(*) FROM ent_edt_choix v
                  WHERE v.etablissement_id = s.etablissement_id AND v.session_id = s.id AND v.rang = 1) AS premiers_voeux
           FROM ent_edt_choix_session s
           LEFT JOIN ent_salle sa ON sa.id = s.salle_id AND sa.etablissement_id = s.etablissement_id
          WHERE s.etablissement_id = $1 AND s.campagne_id = $2
          ORDER BY s.libelle, s.id",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(lignes.into_iter().map(AtelierDto::from).collect())
}

/// Élèves du public : affectés à une classe ou un groupe admis pendant ce qui reste du cycle (un élève parti en cours de cycle
/// ne bloque plus la publication ; cycle fini : ceux du dernier jour). `seul` restreint à un élève.
async fn admis(
    conn: &mut PgConnection,
    etab: Uuid,
    c: &LigneCampagne,
    seul: Option<Uuid>,
) -> Result<Vec<(Uuid, String, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL AND ($6::uuid IS NULL OR e.id = $6)
            AND EXISTS (SELECT 1 FROM ent_edt_choix_public p
                          JOIN ent_affectation a ON a.etablissement_id = p.etablissement_id
                           AND (a.classe_id = p.classe_id OR a.groupe_id = p.groupe_id)
                         WHERE p.etablissement_id = $1 AND p.campagne_id = $2 AND a.eleve_id = e.id AND a.annee_id = $3
                           AND a.date_debut <= $5
                           AND (a.date_fin IS NULL OR a.date_fin >= least($5, greatest($4, ent_aujourdhui_etab($1)))))
          ORDER BY e.nom, e.prenom, e.id",
    )
    .bind(etab)
    .bind(c.id)
    .bind(c.annee_id)
    .bind(c.du)
    .bind(c.au)
    .bind(seul)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn voeux(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<HashMap<Uuid, Vec<Uuid>>, EntDbError> {
    let lignes: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT eleve_id, session_id FROM ent_edt_choix
          WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY eleve_id, rang",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut m: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (e, s) in lignes {
        m.entry(e).or_default().push(s);
    }
    Ok(m)
}

impl PgEnt {
    async fn exiger_choix(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        self.exiger_edt(a, Action::EdtChoixEleves).await
    }

    /// Les campagnes de l'établissement, de la plus récente à la plus ancienne.
    pub async fn edt_choix_campagnes(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<CampagneAtelierDto>, EntDbError> {
        self.exiger_choix(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let lignes: Vec<LigneCampagne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CAMPAGNE} FROM ent_edt_choix_campagne WHERE etablissement_id = $1 ORDER BY du DESC, libelle, id"
        ))
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes.into_iter().map(CampagneAtelierDto::from).collect())
    }

    /// EDT-209 : crée une campagne en brouillon avec son public.
    pub async fn edt_choix_creer_campagne(
        &self,
        a: &Acteur<'_>,
        b: &NouvelleCampagneAtelierBody,
    ) -> Result<CampagneAtelierDto, EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let libelle = b.libelle.trim();
        if libelle.is_empty()
            || libelle.chars().count() > 120
            || b.au < b.du
            || !(1..=5).contains(&b.nb_voeux)
            || (b.classe_ids.is_empty() && b.groupe_ids.is_empty())
        {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (debut, fin): (NaiveDate, NaiveDate) =
            sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(b.annee_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if b.du < debut || b.au > fin {
            return Err(invalide());
        }
        let id = Uuid::new_v4();
        let ligne: LigneCampagne = sqlx::query_as(&format!(
            "INSERT INTO ent_edt_choix_campagne (id, etablissement_id, annee_id, libelle, du, au, nb_voeux, obligatoire, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) RETURNING {COLONNES_CAMPAGNE}"
        ))
        .bind(id)
        .bind(etab)
        .bind(b.annee_id)
        .bind(libelle)
        .bind(b.du)
        .bind(b.au)
        .bind(b.nb_voeux)
        .bind(b.obligatoire)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let classes: HashSet<Uuid> = b.classe_ids.iter().copied().collect();
        let groupes: HashSet<Uuid> = b.groupe_ids.iter().copied().collect();
        for (classe, groupe) in classes
            .into_iter()
            .map(|c| (Some(c), None))
            .chain(groupes.into_iter().map(|g| (None, Some(g))))
        {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND id = $3)
                     OR EXISTS (SELECT 1 FROM ent_groupe WHERE etablissement_id = $1 AND annee_id = $2 AND id = $4)",
            )
            .bind(etab)
            .bind(b.annee_id)
            .bind(classe)
            .bind(groupe)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
            sqlx::query(
                "INSERT INTO ent_edt_choix_public (id, etablissement_id, campagne_id, classe_id, groupe_id) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(classe)
            .bind(groupe)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(ligne.into())
    }

    /// Détail pour le personnel : ateliers, élèves du public avec vœux et affectation. Les élèves sous confidentialité renforcée
    /// que l'acteur ne doit pas voir sont retirés de la liste (ils restent répartis).
    pub async fn edt_choix_detail(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<DetailCampagneAtelierDto, EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let profil = self.profil_champs(etab, a.user_id, a.role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let c = campagne_verrouillee(&mut tx, etab, id).await?;
        let liste = ateliers(&mut tx, etab, id).await?;
        let eleves = admis(&mut tx, etab, &c, None).await?;
        let mut demandes = voeux(&mut tx, etab, id).await?;
        let affectations: Vec<(Uuid, Uuid, Option<i16>, bool)> = sqlx::query_as(
            "SELECT eleve_id, session_id, rang, manuel FROM ent_edt_choix_affectation
              WHERE etablissement_id = $1 AND campagne_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        let caches = self.proteges_caches(etab, a.role, &profil, &ids).await?;
        let affectations: HashMap<Uuid, (Uuid, Option<i16>, bool)> = affectations
            .into_iter()
            .map(|(e, s, r, m)| (e, (s, r, m)))
            .collect();
        let inscrits = eleves
            .into_iter()
            .filter(|e| !caches.contains(&e.0))
            .map(|(eleve_id, nom, prenom)| {
                let x = affectations.get(&eleve_id);
                InscritAtelierDto {
                    eleve_id,
                    nom,
                    prenom,
                    voeux: demandes.remove(&eleve_id).unwrap_or_default(),
                    atelier_id: x.map(|x| x.0),
                    rang: x.and_then(|x| x.1),
                    manuel: x.is_some_and(|x| x.2),
                }
            })
            .collect();
        Ok(DetailCampagneAtelierDto {
            campagne: c.into(),
            ateliers: liste,
            inscrits,
        })
    }

    /// EDT-209 : ajoute un atelier à une campagne en brouillon. La salle doit avoir la capacité ; deux ateliers au même moment
    /// ne partagent ni salle ni intervenant.
    pub async fn edt_choix_ajouter_atelier(
        &self,
        a: &Acteur<'_>,
        campagne: Uuid,
        b: &NouvelAtelierBody,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let libelle = b.libelle.trim();
        let description = b
            .description
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty());
        let heures_ok = match (b.heure_debut, b.heure_fin) {
            (None, None) => true,
            (Some(d), Some(f)) => f > d,
            _ => false,
        };
        if libelle.is_empty()
            || libelle.chars().count() > 120
            || description.is_some_and(|d| d.chars().count() > 500)
            || !(1..=500).contains(&b.capacite)
            || !heures_ok
            || b.jour_semaine.is_some_and(|j| !(1..=7).contains(&j))
        {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let c = campagne_verrouillee(&mut tx, etab, campagne).await?;
        if c.etat != "brouillon" {
            return Err(refus(
                "les ateliers se définissent avant l'ouverture de la campagne",
            ));
        }
        if let Some(salle) = b.salle_id {
            let capacite: Option<i32> = sqlx::query_scalar(
                "SELECT capacite FROM ent_salle WHERE etablissement_id = $1 AND id = $2 AND actif",
            )
            .bind(etab)
            .bind(salle)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
            if capacite.is_some_and(|n| i32::from(b.capacite) > n) {
                return Err(refus("la salle n'a pas assez de places pour cet atelier"));
            }
        }
        if let Some(cours) = b.cours_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_cours WHERE etablissement_id = $1 AND id = $2 AND annee_id = $3 AND ferme_le IS NULL)",
            )
            .bind(etab)
            .bind(cours)
            .bind(c.annee_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        if let Some(qui) = b.intervenant_user_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                                   AND role NOT IN ('parent', 'eleve'))",
            )
            .bind(etab)
            .bind(qui)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        if let (Some(jour), Some(debut), Some(fin)) = (b.jour_semaine, b.heure_debut, b.heure_fin) {
            let pris: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_edt_choix_session
                                 WHERE etablissement_id = $1 AND campagne_id = $2 AND jour_semaine = $3
                                   AND heure_debut < $5 AND heure_fin > $4
                                   AND (salle_id = $6 OR intervenant_user_id = $7))",
            )
            .bind(etab)
            .bind(campagne)
            .bind(jour)
            .bind(debut)
            .bind(fin)
            .bind(b.salle_id)
            .bind(b.intervenant_user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if pris {
                return Err(refus(
                    "la salle ou l'intervenant est déjà pris par un autre atelier à cette heure",
                ));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_edt_choix_session (id, etablissement_id, campagne_id, libelle, description, capacite, salle_id,
                 cours_id, intervenant_user_id, jour_semaine, heure_debut, heure_fin)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)",
        )
        .bind(id)
        .bind(etab)
        .bind(campagne)
        .bind(libelle)
        .bind(description)
        .bind(b.capacite)
        .bind(b.salle_id)
        .bind(b.cours_id)
        .bind(b.intervenant_user_id)
        .bind(b.jour_semaine)
        .bind(b.heure_debut)
        .bind(b.heure_fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire un atelier d'une campagne en brouillon.
    pub async fn edt_choix_retirer_atelier(
        &self,
        a: &Acteur<'_>,
        atelier: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let campagne: Uuid = sqlx::query_scalar(
            "SELECT campagne_id FROM ent_edt_choix_session WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(atelier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if campagne_verrouillee(&mut tx, etab, campagne).await?.etat != "brouillon" {
            return Err(refus(
                "les ateliers se définissent avant l'ouverture de la campagne",
            ));
        }
        sqlx::query("DELETE FROM ent_edt_choix_session WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(atelier)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ouvre la saisie des vœux (au moins un atelier), ou la rouvre après une clôture trop rapide (rien n'est encore réparti).
    pub async fn edt_choix_ouvrir(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if !matches!(
            campagne_verrouillee(&mut tx, etab, id).await?.etat.as_str(),
            "brouillon" | "close"
        ) {
            return Err(refus(
                "seule une campagne en préparation ou close peut être ouverte",
            ));
        }
        if ateliers(&mut tx, etab, id).await?.is_empty() {
            return Err(refus(
                "ajoutez au moins un atelier avant d'ouvrir la campagne",
            ));
        }
        sqlx::query("UPDATE ent_edt_choix_campagne SET etat = 'ouverte', ouverte_le = now(), close_le = NULL WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt la saisie des vœux.
    pub async fn edt_choix_clore(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if campagne_verrouillee(&mut tx, etab, id).await?.etat != "ouverte" {
            return Err(refus("la campagne n'est pas ouverte"));
        }
        sqlx::query("UPDATE ent_edt_choix_campagne SET etat = 'close', close_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Répartit les élèves (campagne close ou déjà répartie). Rejouable : même graine, mêmes vœux, même résultat ; les
    /// affectations faites à la main sont gardées.
    pub async fn edt_choix_repartir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<BilanRepartitionDto, EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let c = campagne_verrouillee(&mut tx, etab, id).await?;
        if !matches!(c.etat.as_str(), "close" | "repartie") {
            return Err(refus("clôturez la saisie des vœux avant de répartir"));
        }
        let graine = c.graine.unwrap_or_else(|| {
            let mut o = [0u8; 8];
            o.copy_from_slice(&Uuid::new_v4().as_bytes()[..8]);
            i64::from_be_bytes(o)
        });
        let eleves = admis(&mut tx, etab, &c, None).await?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        // Les affectations automatiques sont recalculées ; celles d'élèves sortis du public disparaissent.
        sqlx::query(
            "DELETE FROM ent_edt_choix_affectation
              WHERE etablissement_id = $1 AND campagne_id = $2 AND (NOT manuel OR NOT (eleve_id = ANY($3)))",
        )
        .bind(etab)
        .bind(id)
        .bind(&ids)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let manuels: Vec<(Uuid, Option<i16>)> = sqlx::query_as(
            "SELECT eleve_id, rang FROM ent_edt_choix_affectation WHERE etablissement_id = $1 AND campagne_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let places: Vec<(Uuid, i64)> = ateliers(&mut tx, etab, id)
            .await?
            .into_iter()
            .map(|s| (s.id, i64::from(s.capacite) - s.places_prises))
            .collect();
        let mut demandes = voeux(&mut tx, etab, id).await?;
        let deja: HashSet<Uuid> = manuels.iter().map(|m| m.0).collect();
        let a_placer: Vec<(Uuid, Vec<Uuid>)> = ids
            .iter()
            .filter(|e| !deja.contains(e))
            .map(|e| (*e, demandes.remove(e).unwrap_or_default()))
            .collect();
        let placements = repartir(graine, &places, &a_placer, c.obligatoire);
        for (eleve, atelier, rang) in &placements {
            sqlx::query(
                "INSERT INTO ent_edt_choix_affectation (etablissement_id, campagne_id, eleve_id, session_id, rang, par)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .bind(atelier)
            .bind(rang)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_edt_choix_campagne SET etat = 'repartie', graine = $3, repartie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(graine)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let affectes = (placements.len() + manuels.len()) as i64;
        let premier = placements.iter().filter(|p| p.2 == Some(1)).count()
            + manuels.iter().filter(|m| m.1 == Some(1)).count();
        Ok(BilanRepartitionDto {
            affectes,
            premier_voeu: premier as i64,
            sans_atelier: ids.len() as i64 - affectes,
        })
    }

    /// Ajustement à la main avant publication : déplacer un élève ou le retirer de son atelier.
    pub async fn edt_choix_affecter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: &AffectationAtelierBody,
    ) -> Result<(), EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        self.exiger_eleve_visible(etab, a.user_id, a.role, b.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let c = campagne_verrouillee(&mut tx, etab, id).await?;
        if !matches!(c.etat.as_str(), "close" | "repartie") {
            return Err(refus(
                "l'ajustement se fait après la clôture des vœux et avant la publication",
            ));
        }
        if admis(&mut tx, etab, &c, Some(b.eleve_id)).await?.is_empty() {
            return Err(introuvable());
        }
        sqlx::query("DELETE FROM ent_edt_choix_affectation WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3")
            .bind(etab)
            .bind(id)
            .bind(b.eleve_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(atelier) = b.atelier_id {
            let cible = ateliers(&mut tx, etab, id)
                .await?
                .into_iter()
                .find(|s| s.id == atelier)
                .ok_or_else(introuvable)?;
            if cible.places_prises >= i64::from(cible.capacite) {
                return Err(refus("cet atelier est complet"));
            }
            let rang: Option<i16> = sqlx::query_scalar(
                "SELECT rang FROM ent_edt_choix WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 AND session_id = $4",
            )
            .bind(etab)
            .bind(id)
            .bind(b.eleve_id)
            .bind(atelier)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_edt_choix_affectation (etablissement_id, campagne_id, eleve_id, session_id, rang, manuel, par)
                 VALUES ($1,$2,$3,$4,$5,true,$6)",
            )
            .bind(etab)
            .bind(id)
            .bind(b.eleve_id)
            .bind(atelier)
            .bind(rang)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Publie les listes. Un atelier rattaché à un cours y inscrit ses élèves pour la durée du cycle (socle 5).
    pub async fn edt_choix_publier(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.exiger_choix(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let c = campagne_verrouillee(&mut tx, etab, id).await?;
        if c.etat != "repartie" {
            return Err(refus("répartissez les élèves avant de publier"));
        }
        let presents: Vec<Uuid> = admis(&mut tx, etab, &c, None)
            .await?
            .into_iter()
            .map(|e| e.0)
            .collect();
        if c.obligatoire {
            let affectes: HashSet<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM ent_edt_choix_affectation WHERE etablissement_id = $1 AND campagne_id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .into_iter()
            .collect();
            if presents.iter().any(|e| !affectes.contains(e)) {
                return Err(refus(
                    "des élèves n'ont pas d'atelier alors que la campagne est obligatoire",
                ));
            }
        }
        sqlx::query(
            "INSERT INTO ent_cours_membre (id, etablissement_id, cours_id, eleve_id, nature, motif_code, du, au, cree_par)
             SELECT gen_random_uuid(), x.etablissement_id, s.cours_id, x.eleve_id, 'inclusion', 'decloisonnement', $3, $4, $5
               FROM ent_edt_choix_affectation x
               JOIN ent_edt_choix_session s ON s.id = x.session_id AND s.etablissement_id = x.etablissement_id
              WHERE x.etablissement_id = $1 AND x.campagne_id = $2 AND s.cours_id IS NOT NULL AND x.eleve_id = ANY($6)
                AND NOT EXISTS (SELECT 1 FROM ent_cours_membre m
                                 WHERE m.etablissement_id = x.etablissement_id AND m.cours_id = s.cours_id
                                   AND m.eleve_id = x.eleve_id AND m.nature = 'inclusion' AND m.annulee_le IS NULL
                                   AND m.du <= $4 AND (m.au IS NULL OR m.au >= $3))",
        )
        .bind(etab)
        .bind(id)
        .bind(c.du)
        .bind(c.au)
        .bind(a.user_id)
        .bind(&presents)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_edt_choix_campagne SET etat = 'publiee', publiee_le = now(), publiee_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// L'élève visé par une saisie ou une lecture « pour soi » : le sien, un enfant du responsable, ou (personnel avec le droit)
    /// l'élève désigné. L'accès est celui de l'emploi du temps de l'élève (D-022).
    async fn eleve_choix(&self, a: &Acteur<'_>, demande: Option<Uuid>) -> Result<Uuid, EntDbError> {
        let eleve = match Role::parse(a.role) {
            Some(Role::Eleve) => match demande {
                Some(e) => Some(e),
                None => {
                    self.eleve_id_for_compte(a.etablissement_id, a.user_id)
                        .await?
                }
            },
            Some(Role::Parent) => demande,
            Some(r) if r.is_staff() => {
                self.exiger_choix(a).await?;
                demande
            }
            _ => return Err(EntDbError::Forbidden),
        }
        .ok_or_else(invalide)?;
        self.edt_acces_eleve(a, eleve).await?;
        Ok(eleve)
    }

    /// EDT-210 : les campagnes ouvertes à un élève, ses vœux et, après publication, son atelier.
    pub async fn edt_choix_mes(
        &self,
        a: &Acteur<'_>,
        eleve_id: Option<Uuid>,
    ) -> Result<Vec<MaCampagneAtelierDto>, EntDbError> {
        let eleve = self.eleve_choix(a, eleve_id).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<LigneCampagne> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CAMPAGNE} FROM ent_edt_choix_campagne
              WHERE etablissement_id = $1 AND etat <> 'brouillon' ORDER BY du DESC, libelle, id"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for c in lignes {
            let atelier_id: Option<Uuid> = if c.etat == "publiee" {
                sqlx::query_scalar(
                    "SELECT session_id FROM ent_edt_choix_affectation WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3",
                )
                .bind(etab)
                .bind(c.id)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
            } else {
                None
            };
            // L'élève qui a changé de classe depuis garde l'atelier publié à son nom.
            if atelier_id.is_none() && admis(&mut tx, etab, &c, Some(eleve)).await?.is_empty() {
                continue;
            }
            let mut liste = ateliers(&mut tx, etab, c.id).await?;
            for s in &mut liste {
                s.places_prises = 0;
                s.premiers_voeux = 0;
            }
            let demandes: Vec<Uuid> = sqlx::query_scalar(
                "SELECT session_id FROM ent_edt_choix WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3 ORDER BY rang",
            )
            .bind(etab)
            .bind(c.id)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut campagne = CampagneAtelierDto::from(c);
            campagne.graine = None;
            sortie.push(MaCampagneAtelierDto {
                campagne,
                ateliers: liste,
                voeux: demandes,
                atelier_id,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    /// EDT-210 : enregistre les vœux ordonnés (remplace les précédents), tant que la campagne est ouverte.
    pub async fn edt_choix_saisir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        b: &VoeuxAtelierBody,
    ) -> Result<(), EntDbError> {
        let eleve = self.eleve_choix(a, b.eleve_id).await?;
        let etab = a.etablissement_id;
        if b.atelier_ids.iter().collect::<HashSet<_>>().len() != b.atelier_ids.len() {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let c = campagne_verrouillee(&mut tx, etab, id).await?;
        if admis(&mut tx, etab, &c, Some(eleve)).await?.is_empty() {
            return Err(introuvable());
        }
        if c.etat != "ouverte" {
            return Err(refus("la saisie des vœux n'est pas ouverte"));
        }
        if b.atelier_ids.len() > usize::try_from(c.nb_voeux).unwrap_or(0) {
            return Err(invalide());
        }
        let connus: HashSet<Uuid> = ateliers(&mut tx, etab, id)
            .await?
            .into_iter()
            .map(|s| s.id)
            .collect();
        if !b.atelier_ids.iter().all(|x| connus.contains(x)) {
            return Err(introuvable());
        }
        sqlx::query("DELETE FROM ent_edt_choix WHERE etablissement_id = $1 AND campagne_id = $2 AND eleve_id = $3")
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (rang, atelier) in (1i16..).zip(&b.atelier_ids) {
            sqlx::query(
                "INSERT INTO ent_edt_choix (etablissement_id, campagne_id, eleve_id, rang, session_id, saisi_par)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .bind(rang)
            .bind(atelier)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn premiers_voeux_d_abord_capacite_respectee_et_determinisme() {
        let places = [(id(100), 2), (id(200), 10)];
        let mut eleves: Vec<(Uuid, Vec<Uuid>)> =
            (1..=6).map(|n| (id(n), vec![id(100), id(200)])).collect();
        let r = repartir(42, &places, &eleves, false);
        assert_eq!(r.len(), 6);
        assert_eq!(
            r.iter()
                .filter(|p| p.1 == id(100) && p.2 == Some(1))
                .count(),
            2
        );
        assert_eq!(
            r.iter()
                .filter(|p| p.1 == id(200) && p.2 == Some(2))
                .count(),
            4
        );
        eleves.reverse();
        assert_eq!(
            repartir(42, &places, &eleves, false),
            r,
            "l'ordre d'entrée ne compte pas"
        );
        // Le tirage dépend de la graine : sur 20 graines, les gagnants changent.
        let gagnants: HashSet<Vec<Uuid>> = (0..20)
            .map(|g| {
                let mut v: Vec<Uuid> = repartir(g, &places, &eleves, false)
                    .iter()
                    .filter(|p| p.1 == id(100))
                    .map(|p| p.0)
                    .collect();
                v.sort();
                v
            })
            .collect();
        assert!(gagnants.len() > 1);
    }

    #[test]
    fn hors_voeux_seulement_si_obligatoire() {
        let places = [(id(100), 1), (id(200), 1)];
        let eleves = vec![
            (id(1), vec![id(100)]),
            (id(2), vec![id(100)]),
            (id(3), vec![]),
        ];
        assert_eq!(repartir(7, &places, &eleves, false).len(), 1);
        let r = repartir(7, &places, &eleves, true);
        assert_eq!(r.len(), 2);
        // La place restante va à celui qui avait demandé, avant celui qui n'a rien demandé ; le troisième reste sans place.
        assert!(r.iter().all(|p| p.0 != id(3)));
        assert_eq!(r.iter().filter(|p| p.2.is_none()).count(), 1);
    }
}
