//! Socle 14, AS2, AS3 et AS5 : choix de sortie des familles, suivi des sorties exceptionnelles, restrictions,
//! départ sans autorisation, contrôle par la carte.

use crate::internat_nuit::{db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use domain_eleve::{ControleSortie, DomainError, SortieCreneau};
use ent_auth::{Action, Role};
use ent_types::sorties_portail::*;
use sqlx::PgConnection;
use uuid::Uuid;

const TEMPORAIRE_JOURS: i64 = 2;
const RESTRICTION_MAX_JOURS: i64 = 366;

fn interdit() -> EntDbError {
    EntDbError::Forbidden
}

fn introuvable() -> EntDbError {
    DomainError::NotFound.into()
}

async fn comptes_famille(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT user_id FROM ent_eleve_lien_famille
          WHERE etablissement_id = $1 AND eleve_id = $2 AND peut_autoriser_sorties",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Avis à la famille d'un élève (aucun motif ni nom dans le texte : écran verrouillé).
pub(crate) async fn aviser_sortie(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    objet: Uuid,
    cle: String,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    let comptes = comptes_famille(conn, etab, eleve).await?;
    notifier_comptes(
        conn,
        &Avis {
            etablissement_id: etab,
            kind: "sorties.avis",
            titre,
            corps,
            eleve_id: Some(eleve),
            objet_id: objet,
            cle,
        },
        &comptes,
    )
    .await?;
    Ok(())
}

/// Restriction active ce jour-là : la date de fin, sinon `None`.
pub(crate) async fn restriction_du_jour(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Option<NaiveDate>, EntDbError> {
    sqlx::query_scalar(
        "SELECT max(au) FROM ent_sortie_restriction
          WHERE etablissement_id = $1 AND eleve_id = $2 AND levee_le IS NULL AND du <= $3 AND au >= $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(db)
}

const NOM_ELEVE: &str = "trim(concat(e.prenom, ' ', e.nom))";

impl PgEnt {
    /// Le compte peut-il agir sur les sorties de cet élève côté famille ? (responsable autorisé, ou élève majeur
    /// sur lui-même).
    async fn agit_pour_l_eleve(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<bool, EntDbError> {
        Ok(match Role::parse(role).ok_or_else(interdit)? {
            Role::Parent => self
                .lien_parent_eleve(etab, actor, eleve)
                .await?
                .is_some_and(|l| l.peut_autoriser_sorties),
            Role::Eleve => {
                let lie = self.eleve_comptes.eleve_id_for_user(etab, actor).await? == Some(eleve);
                lie && {
                    let jour = self.horloge_sortie(etab).await?.0;
                    self.eleve_est_majeur(etab, eleve, jour).await?
                }
            }
            _ => false,
        })
    }

    pub async fn choix_sortie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<ChoixSortieDto, EntDbError> {
        let gere = Self::role_can_gerer_sorties(role);
        let agit = self.agit_pour_l_eleve(etab, actor, role, eleve_id).await?;
        let soi = Role::parse(role) == Some(Role::Eleve)
            && self.eleve_comptes.eleve_id_for_user(etab, actor).await? == Some(eleve_id);
        if !(gere || agit || soi) {
            return Err(interdit());
        }
        if gere {
            self.exiger_eleve_visible(etab, actor, role, eleve_id)
                .await?;
        }
        let eleve = self
            .eleves
            .get(etab, eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        let a = self.sorties.get_autorisation(etab, eleve_id).await?;
        let a = self.accord_affiche(etab, eleve_id, a).await?;
        let p = self
            .plafond_eleve(
                etab,
                eleve.classe.as_deref(),
                eleve.mef.as_deref(),
                eleve.regime.as_deref(),
            )
            .await?;
        let interdit_etab = a.as_ref().is_some_and(|a| a.interdit_etablissement);
        Ok(ChoixSortieDto {
            saisi: a.is_some(),
            matin: a.as_ref().is_some_and(|a| a.matin),
            midi: a.as_ref().is_some_and(|a| a.midi),
            soir: a.as_ref().is_some_and(|a| a.soir),
            permis_matin: p[0],
            permis_midi: p[1],
            permis_soir: p[2],
            interdit: interdit_etab,
            modifiable: (agit || gere) && !interdit_etab,
        })
    }

    /// Annulation depuis la fiche d'un élève : la demande doit être la sienne.
    pub async fn annuler_demande_sortie_eleve_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let d = self
            .sorties
            .get_demande(etab, id)
            .await?
            .ok_or_else(introuvable)?;
        if d.eleve_id != eleve {
            return Err(introuvable());
        }
        self.annuler_demande_sortie_a(etab, actor, role, id, maintenant)
            .await
    }

    /// Annule une demande non encore suivie d'un départ (famille concernée ou vie scolaire).
    pub async fn annuler_demande_sortie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let d = self
            .sorties
            .get_demande(etab, id)
            .await?
            .ok_or_else(introuvable)?;
        let gere = Self::role_can_gerer_sorties(role);
        if !gere
            && !self
                .agit_pour_l_eleve(etab, actor, role, d.eleve_id)
                .await?
        {
            return Err(interdit());
        }
        if !gere && d.jour < self.horloge_sortie(etab).await?.0 {
            return Err(refus("cette sortie est passée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_sortie_demande SET annulee_le = $3, annulee_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL AND sortie_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("demande déjà annulée ou élève déjà sorti"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Marque le départ (`retour = false`) ou le retour d'une sortie acceptée.
    pub async fn pointer_demande_sortie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        retour: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_controle_sortie(role) {
            return Err(interdit());
        }
        let sql = if retour {
            "UPDATE ent_sortie_demande SET retour_le = $3, retour_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND sortie_le IS NOT NULL AND retour_le IS NULL"
        } else {
            // AS3 : une restriction posée après l'accord l'emporte aussi sur le départ au portail.
            "UPDATE ent_sortie_demande d SET sortie_le = $3, sortie_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'acceptee' AND annulee_le IS NULL AND sortie_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_sortie_restriction r
                                 WHERE r.etablissement_id = d.etablissement_id AND r.eleve_id = d.eleve_id
                                   AND r.levee_le IS NULL AND r.du <= d.jour AND r.au >= d.jour)"
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(sql)
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(refus(if retour {
                "aucun départ à clôturer"
            } else {
                "sortie non acceptée, restreinte ou déjà pointée"
            }));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn sorties_du_jour_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<SortieDuJourDto>, EntDbError> {
        if !Self::role_can_controle_sortie(role) && !Self::role_can_gerer_sorties(role) {
            return Err(interdit());
        }
        let jour = self.horloge_sortie(etab).await?.0;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, bool, bool, bool)> = sqlx::query_as(&format!(
            "SELECT d.id, d.eleve_id, {NOM_ELEVE}, d.creneau, d.sortie_le IS NOT NULL, d.retour_le IS NOT NULL, d.imperieuse
               FROM ent_sortie_demande d
               JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.jour = $2 AND d.statut = 'acceptee' AND d.annulee_le IS NULL
              ORDER BY d.creneau, e.nom LIMIT 500"
        ))
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.1).collect();
        let caches = self.eleves_caches_au_tiers(etab, actor, role, &ids).await?;
        Ok(l.into_iter()
            .filter(|x| !caches.contains(&x.1))
            .map(
                |(id, eleve_id, eleve_label, creneau, sortie, revenu, imperieuse)| {
                    SortieDuJourDto {
                        id,
                        eleve_id,
                        eleve_label,
                        creneau,
                        sortie,
                        revenu,
                        imperieuse,
                    }
                },
            )
            .collect())
    }

    /// Sortie pour nécessité impérieuse : la direction l'autorise sans demande écrite, l'appel tenté est noté.
    pub async fn sortie_imperieuse_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SortieImperieuseSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Direction | Role::Admin)) {
            return Err(interdit());
        }
        let creneau = SortieCreneau::parse(&b.creneau).ok_or_else(|| refus("créneau inconnu"))?;
        let (motif, appel) = (b.motif.trim(), b.appel_note.trim());
        if motif.is_empty()
            || motif.chars().count() > 500
            || appel.is_empty()
            || appel.chars().count() > 300
        {
            return Err(refus(
                "indiquez le motif et qui a été appelé (ou pourquoi personne)",
            ));
        }
        self.exiger_eleve_visible(etab, actor, role, b.eleve_id)
            .await?;
        self.eleves
            .get(etab, b.eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        let jour = self.horloge_sortie(etab).await?.0;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sortie_demande (id, etablissement_id, eleve_id, jour, creneau, motif, statut,
                    demande_par_user_id, decided_by_user_id, decided_at, imperieuse, appel_note, created_at)
             VALUES ($1,$2,$3,$4,$5,$6,'acceptee',$7,$7,$8,true,$9,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(jour)
        .bind(creneau.as_str())
        .bind(motif)
        .bind(actor)
        .bind(maintenant)
        .bind(appel)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        aviser_sortie(
            &mut tx,
            etab,
            b.eleve_id,
            id,
            format!("sorties.imperieuse:{id}"),
            "Sortie autorisée par la direction",
            "La direction a autorisé votre enfant à quitter l'établissement. Ouvrez ScolIA et contactez l'établissement.",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Pose une restriction : `sorties.gerer` (un an au plus) ; `sorties.controler` seul (accueil au téléphone) :
    /// temporaire, deux jours, en attente de la confirmation écrite.
    pub async fn poser_restriction_sortie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RestrictionSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let gere = Self::role_can_gerer_sorties(role);
        if !gere && !Self::role_can_controle_sortie(role) {
            return Err(interdit());
        }
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 200 {
            return Err(refus("indiquez le motif (200 caractères au plus)"));
        }
        self.exiger_eleve_visible(etab, actor, role, b.eleve_id)
            .await?;
        self.eleves
            .get(etab, b.eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        let jour = self.horloge_sortie(etab).await?.0;
        let (du, au) = if gere {
            (b.du, b.au)
        } else {
            (jour, jour + Duration::days(TEMPORAIRE_JOURS))
        };
        if au < du || au < jour || au > du + Duration::days(RESTRICTION_MAX_JOURS) {
            return Err(refus("dates de restriction incohérentes (un an au plus)"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sortie_restriction (id, etablissement_id, eleve_id, motif, du, au, temporaire, posee_par, posee_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(motif)
        .bind(du)
        .bind(au)
        .bind(!gere)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        aviser_sortie(
            &mut tx,
            etab,
            b.eleve_id,
            id,
            format!("sorties.restriction:{id}"),
            "Restriction de sortie",
            "Une restriction de sortie concerne votre enfant. Ouvrez ScolIA ou contactez la vie scolaire.",
        )
        .await?;
        if !gere {
            let porteurs = self
                .porteurs_du_droit_conn(&mut tx, etab, Action::SortiesGerer)
                .await?;
            notifier_comptes(
                &mut tx,
                &Avis {
                    etablissement_id: etab,
                    kind: "sorties.restriction_a_confirmer",
                    titre: "Restriction de sortie à confirmer",
                    corps: "Une restriction temporaire a été saisie par téléphone : à confirmer sous 48 h.",
                    eleve_id: Some(b.eleve_id),
                    objet_id: id,
                    cle: format!("sorties.restriction_a_confirmer:{id}"),
                },
                &porteurs,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn lever_restriction_sortie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_sortie_restriction SET levee_le = $3, levee_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND levee_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn restrictions_sortie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RestrictionDto>, EntDbError> {
        if !Self::role_can_gerer_sorties(role) && !Self::role_can_controle_sortie(role) {
            return Err(interdit());
        }
        let jour = self.horloge_sortie(etab).await?.0;
        let gere = Self::role_can_gerer_sorties(role);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, NaiveDate, NaiveDate, bool)> =
            sqlx::query_as(&format!(
                "SELECT r.id, r.eleve_id, {NOM_ELEVE}, r.motif, r.du, r.au, r.temporaire
               FROM ent_sortie_restriction r
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.levee_le IS NULL AND r.au >= $2
              ORDER BY e.nom LIMIT 500"
            ))
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.1).collect();
        let caches = self.eleves_caches_au_tiers(etab, actor, role, &ids).await?;
        Ok(l.into_iter()
            .filter(|x| !caches.contains(&x.1))
            .map(
                |(id, eleve_id, eleve_label, motif, du, au, temporaire)| RestrictionDto {
                    id,
                    eleve_id,
                    eleve_label,
                    // Le motif est pour ceux qui décident ; au portail, le fait suffit.
                    motif: if gere { motif } else { String::new() },
                    du,
                    au,
                    temporaire,
                },
            )
            .collect())
    }

    /// Un élève est parti sans autorisation (tout personnel) : vie scolaire et famille prévenues.
    pub async fn signaler_depart_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DepartSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(interdit());
        }
        let note = b.note.trim();
        if note.chars().count() > 200 {
            return Err(refus("note : 200 caractères au plus"));
        }
        self.exiger_eleve_visible(etab, actor, role, b.eleve_id)
            .await?;
        self.eleves
            .get(etab, b.eleve_id)
            .await?
            .ok_or_else(introuvable)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sortie_parti (id, etablissement_id, eleve_id, auteur_id, note, constate_le)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(actor)
        .bind(note)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let porteurs = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::SortiesGerer)
            .await?;
        notifier_comptes(
            &mut tx,
            &Avis {
                etablissement_id: etab,
                kind: "sorties.parti_sans_autorisation",
                titre: "Élève parti sans autorisation",
                corps: "Un personnel signale un départ sans autorisation : ouvrez ScolIA.",
                eleve_id: Some(b.eleve_id),
                objet_id: id,
                cle: format!("sorties.parti:{id}"),
            },
            &porteurs,
        )
        .await?;
        aviser_sortie(
            &mut tx,
            etab,
            b.eleve_id,
            id,
            format!("sorties.parti_famille:{id}"),
            "Votre enfant a quitté l'établissement",
            "Un départ sans autorisation a été constaté. Contactez l'établissement.",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Élève porteur de ce numéro de carte (`sorties.controler`).
    pub async fn eleve_par_carte_a(
        &self,
        etab: Uuid,
        role: &str,
        numero: &str,
    ) -> Result<(Uuid, String), EntDbError> {
        if !Self::role_can_controle_sortie(role) {
            return Err(interdit());
        }
        let numero = numero.trim();
        if numero.is_empty() || numero.chars().count() > 64 {
            return Err(refus("numéro de carte illisible"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(&format!(
            "SELECT e.id, {NOM_ELEVE} FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.numero_badge = $2 LIMIT 2"
        ))
        .bind(etab)
        .bind(numero)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        match l.as_slice() {
            [un] => Ok(un.clone()),
            [] => Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "carte inconnue ou remplacée",
            )),
            _ => Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "carte attribuée à deux élèves : à corriger au secrétariat",
            )),
        }
    }

    /// Élèves d'une classe avec leur accord (`sorties.gerer`) : liste, relance, export et saisie des coupons.
    pub async fn accords_classe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        classe: &str,
    ) -> Result<Vec<AccordClasseDto>, EntDbError> {
        if !Self::role_can_gerer_sorties(role) {
            return Err(interdit());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, bool, bool, bool, bool, bool)> = sqlx::query_as(&format!(
            "SELECT e.id, {NOM_ELEVE}, a.eleve_id IS NOT NULL, coalesce(a.matin, false), coalesce(a.midi, false),
                    coalesce(a.soir, false), coalesce(a.interdit_etablissement, false)
               FROM ent_eleve e
               LEFT JOIN ent_sortie_autorisation a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
              WHERE e.etablissement_id = $1 AND lower(trim(e.classe)) = lower(trim($2))
              ORDER BY e.nom, e.prenom LIMIT 200"
        ))
        .bind(etab)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let caches = self.eleves_caches_au_tiers(etab, actor, role, &ids).await?;
        Ok(l.into_iter()
            .filter(|x| !caches.contains(&x.0))
            .map(
                |(eleve_id, eleve_label, saisi, matin, midi, soir, interdit)| AccordClasseDto {
                    eleve_id,
                    eleve_label,
                    saisi,
                    matin,
                    midi,
                    soir,
                    interdit,
                },
            )
            .collect())
    }

    /// Relance les familles des élèves sans accord saisi ; une au plus par élève et par jour. Rend le nombre relancé.
    pub async fn relancer_accords_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        classe: &str,
    ) -> Result<usize, EntDbError> {
        let sans: Vec<Uuid> = self
            .accords_classe_a(etab, actor, role, classe)
            .await?
            .into_iter()
            .filter(|a| !a.saisi && !a.interdit)
            .map(|a| a.eleve_id)
            .collect();
        let jour = self.horloge_sortie(etab).await?.0;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for eleve in &sans {
            aviser_sortie(
                &mut tx,
                etab,
                *eleve,
                *eleve,
                format!("sorties.accord_a_choisir:{eleve}:{jour}"),
                "Choisissez les sorties de votre enfant",
                "Les autorisations de sortie de votre enfant ne sont pas encore choisies : ouvrez ScolIA, rubrique Sorties.",
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(sans.len())
    }
}

/// Au-delà, la saisie différée n'est plus fiable.
const APRES_COUP_JOURS: i64 = 7;

impl PgEnt {
    /// Contrôle saisi après coup : mêmes règles que le portail, au jour et à l'heure réels ; la mention de la
    /// saisie différée reste lisible dans le motif du contrôle.
    pub async fn controle_apres_coup_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ControleApresCoupDto,
    ) -> Result<ControleSortie, EntDbError> {
        if !Self::role_can_controle_sortie(role) {
            return Err(EntDbError::Forbidden);
        }
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(refus("indiquez pourquoi la saisie est faite après coup (300 caractères au plus)"));
        }
        let creneau = SortieCreneau::parse(&b.creneau).ok_or_else(|| refus("créneau inconnu"))?;
        let heure = NaiveTime::parse_from_str(&b.heure, "%H:%M").map_err(|_| refus("heure au format HH:MM"))?;
        let (aujourdhui, maintenant) = self.horloge_sortie(etab).await?;
        if (b.jour, heure) > (aujourdhui, maintenant) {
            return Err(refus("un passage ne se saisit pas à l'avance"));
        }
        if (aujourdhui - b.jour).num_days() > APRES_COUP_JOURS {
            return Err(refus("la saisie après coup est limitée aux sept derniers jours"));
        }
        let mut c = self
            .controle_sortie_for_actor(etab, role, actor, b.eleve_id, b.jour, creneau, None, Some(heure))
            .await?;
        let mention = format!("saisi après coup, passage à {} : {motif}", heure.format("%H:%M"));
        c.motif = if c.motif.is_empty() { mention } else { format!("{} ({mention})", c.motif) };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_sortie_controle SET motif = $3, heure_passage = $4, motif_saisie = $5
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.id)
        .bind(&c.motif)
        .bind(heure)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }
}
