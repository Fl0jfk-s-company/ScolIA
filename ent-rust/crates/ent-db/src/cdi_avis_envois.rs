//! Socle 45 (CDI), lot BIB3 (reste) : relances et avis. Le serveur propose, une personne confirme, les destinataires sont
//! calculés au moment de l'envoi (R-CDI20). Rien ne part le week-end ni pendant les vacances et fermetures (R-CDI8). Aucun
//! titre dans les messages (ils partent aussi par e-mail). La relance de retard à l'emprunteur reste au passage quotidien
//! (`cdi_relances_retard_au`).

use chrono::{Datelike, NaiveDate, Weekday};
use ent_auth::Action;
use ent_types::cdi_avis::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi_manuels::CONCERNE;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

struct Propose {
    dto: AvisCdiDto,
    objet: Uuid,
    eleve: Option<Uuid>,
    comptes: Vec<Uuid>,
    kind: &'static str,
    titre: &'static str,
    corps: String,
}

/// Responsables à solliciter pour un élève mineur ; aucun pour un majeur (R-CDI19).
pub(crate) async fn responsables_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT l.user_id FROM ent_eleve_lien_famille_sollicitable l
           JOIN ent_eleve m ON m.etablissement_id = l.etablissement_id AND m.id = l.eleve_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id IS NOT NULL AND l.autorite_parentale
            AND COALESCE(m.motif_sortie, '') <> 'deces'
            AND NOT COALESCE(ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut, ent_aujourdhui_etab($1)), false)
          ORDER BY l.user_id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(c)
    .await
    .map_err(db)
}

pub(crate) async fn jour_sans_envoi_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    if matches!(jour.weekday(), Weekday::Sat | Weekday::Sun) {
        return Ok(true);
    }
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_periode_vacances WHERE etablissement_id = $1 AND $2 BETWEEN debut AND fin)")
        .bind(etab)
        .bind(jour)
        .fetch_one(c)
        .await
        .map_err(db)
}

async fn reglage_tx(c: &mut PgConnection, etab: Uuid) -> Result<ReglageAvisCdi, EntDbError> {
    let r = sqlx::query("SELECT titre_parents_moins_15, information_pp FROM ent_cdi_avis_reglage WHERE etablissement_id = $1")
        .bind(etab)
        .fetch_optional(c)
        .await
        .map_err(db)?;
    Ok(r.map_or(
        ReglageAvisCdi {
            titre_parents_moins_15: true,
            information_pp: true,
        },
        |r| ReglageAvisCdi {
            titre_parents_moins_15: r.get(0),
            information_pp: r.get(1),
        },
    ))
}

fn propose(
    cle: String,
    sorte: &str,
    libelle: String,
    objet: Uuid,
    eleve: Option<Uuid>,
    comptes: Vec<Uuid>,
    kind: &'static str,
    titre: &'static str,
    corps: String,
) -> Propose {
    Propose {
        dto: AvisCdiDto {
            cle,
            sorte: sorte.into(),
            libelle,
            destinataires: comptes.len() as i64,
        },
        objet,
        eleve,
        comptes,
        kind,
        titre,
        corps,
    }
}

/// Tout ce qui pourrait partir ce jour-là et n'est pas déjà parti.
async fn proposes_tx(
    c: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Propose>, EntDbError> {
    let reglage = reglage_tx(c, etab).await?;
    let mut v: Vec<Propose> = Vec::new();
    let prets = sqlx::query(
        "SELECT p.id, p.echeance, COALESCE(pe.user_id, ec.user_id), pe.eleve_id, trim(concat_ws(' ', pe.prenom, pe.nom)), COALESCE(n.titre, x.code_barres)
           FROM ent_pret p
           JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.id = p.emprunteur_personne_id
           JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = p.exemplaire_id
           LEFT JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = x.notice_id
           LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = $1 AND ec.eleve_id = pe.eleve_id
           LEFT JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = pe.eleve_id
          WHERE p.etablissement_id = $1 AND p.etat = 'ouvert' AND p.echeance <= $2::date + 2 AND COALESCE(el.motif_sortie, '') <> 'deces'
          ORDER BY p.echeance, p.id LIMIT 2000",
    )
    .bind(etab)
    .bind(jour)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &prets {
        let (pret, echeance, compte, eleve): (Uuid, NaiveDate, Option<Uuid>, Option<Uuid>) =
            (r.get(0), r.get(1), r.get(2), r.get(3));
        let (nom, document): (String, String) = (r.get(4), r.get(5));
        let retard = (jour - echeance).num_days();
        let le = echeance.format("%d/%m/%Y");
        if retard <= 0 {
            v.push(propose(
                format!("rappel:{pret}:{echeance}"),
                "rappel",
                format!("{nom} · {document} · à rendre le {le}"),
                pret,
                None,
                compte.into_iter().collect(),
                "cdi.rappel_echeance",
                "Document du CDI à rendre bientôt",
                format!("Un document emprunté au CDI est à rendre le {le}. Vous pouvez le prolonger dans ScolIA."),
            ));
        } else if retard >= 21 {
            let Some(e) = eleve else { continue };
            let mut comptes = responsables_tx(c, etab, e).await?;
            if comptes.is_empty() {
                // Élève majeur, ou aucun responsable joignable : on ne propose pas un avis « famille ».
                continue;
            }
            comptes.extend(compte);
            let (etape, suite) = if retard >= 45 {
                (45, " Merci de prendre contact avec le CDI.")
            } else {
                (21, "")
            };
            v.push(propose(
                format!("famille{etape}:{pret}:{echeance}"),
                "retard_famille",
                format!("{nom} · {document} · {retard} jours de retard (élève et responsables)"),
                pret,
                Some(e),
                comptes,
                "cdi.retard",
                "Document du CDI à rendre",
                format!("Un document du CDI est à rendre depuis le {le}.{suite}"),
            ));
        }
    }
    if reglage.information_pp {
        let classes = sqlx::query(
            "SELECT c.id, c.libelle, count(DISTINCT p.id), array_remove(array_agg(DISTINCT s.prof_user_id), NULL)
               FROM ent_pret p
               JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.id = p.emprunteur_personne_id
               JOIN ent_affectation a ON a.etablissement_id = $1 AND a.eleve_id = pe.eleve_id AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2)
               JOIN ent_classe c ON c.etablissement_id = $1 AND c.id = a.classe_id
               LEFT JOIN LATERAL (SELECT DISTINCT prof_user_id FROM ent_service_enseignement
                     WHERE etablissement_id = $1 AND classe_id = c.id AND professeur_principal) s ON true
              WHERE p.etablissement_id = $1 AND p.etat = 'ouvert' AND p.echeance <= $2::date - 45
              GROUP BY c.id, c.libelle ORDER BY c.libelle",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        for r in &classes {
            let (classe, libelle, n, profs): (Uuid, String, i64, Vec<Uuid>) =
                (r.get(0), r.get(1), r.get(2), r.get(3));
            let semaine = jour.iso_week();
            v.push(propose(
                format!("pp:{classe}:{}-{}", semaine.year(), semaine.week()),
                "retard_pp",
                format!("{libelle} · professeur principal : {n} document(s) non rendu(s) depuis 45 jours"),
                classe,
                None,
                profs,
                "cdi.retard_pp",
                "Documents du CDI non rendus dans votre classe",
                format!("{libelle} : {n} document(s) du CDI non rendu(s) depuis plus de 45 jours."),
            ));
        }
    }
    let reservations = sqlx::query(
        "SELECT r.id, COALESCE(pe.user_id, ec.user_id), trim(concat_ws(' ', pe.prenom, pe.nom)), n.titre
           FROM ent_reservation r
           JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.id = r.personne_id
           JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = r.notice_id
           LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = $1 AND ec.eleve_id = pe.eleve_id
          WHERE r.etablissement_id = $1 AND r.etat = 'disponible' ORDER BY r.disponible_le, r.id LIMIT 500",
    )
    .bind(etab)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &reservations {
        let (id, compte, nom, titre): (Uuid, Option<Uuid>, String, String) =
            (r.get(0), r.get(1), r.get(2), r.get(3));
        v.push(propose(
            format!("resa:{id}"),
            "reservation",
            format!("{nom} · « {titre} » est mis de côté"),
            id,
            None,
            compte.into_iter().collect(),
            "cdi.reservation_disponible",
            "Votre réservation est disponible",
            "Le document que vous avez réservé vous attend au CDI pendant 7 jours.".into(),
        ));
    }
    // Manuels à rendre : élève qui n'est plus concerné (départ compris) ou classe en campagne de retour.
    let manuels = sqlx::query(&format!(
        "SELECT r.eleve_id, trim(concat_ws(' ', el.prenom, el.nom)), count(*)
           FROM ent_manuel_remise r
           JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = r.eleve_id
          WHERE r.etablissement_id = $1 AND r.rendu_le IS NULL AND COALESCE(el.motif_sortie, '') <> 'deces'
            AND (NOT EXISTS (SELECT 1 FROM ent_manuel_titre t JOIN ent_classe c ON c.etablissement_id = $1 JOIN ent_affectation a ON {CONCERNE}
                             WHERE t.etablissement_id = $1 AND t.id = r.titre_id AND t.retire_le IS NULL AND a.eleve_id = r.eleve_id)
              OR EXISTS (SELECT 1 FROM ent_manuel_campagne k
                          JOIN ent_manuel_passage p ON p.etablissement_id = $1 AND p.campagne_id = k.id
                          JOIN ent_affectation af ON af.etablissement_id = $1 AND af.classe_id = p.classe_id AND af.eleve_id = r.eleve_id
                           AND af.date_debut <= ent_aujourdhui_etab($1) AND (af.date_fin IS NULL OR af.date_fin >= ent_aujourdhui_etab($1))
                         WHERE k.etablissement_id = $1 AND k.sorte = 'retour' AND k.close_le IS NULL))
          GROUP BY r.eleve_id, el.nom, el.prenom ORDER BY el.nom, el.prenom LIMIT 1000"
    ))
    .bind(etab)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    for r in &manuels {
        let (eleve, nom, n): (Uuid, String, i64) = (r.get(0), r.get(1), r.get(2));
        let mut comptes: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL")
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
        comptes.extend(responsables_tx(c, etab, eleve).await?);
        let semaine = jour.iso_week();
        v.push(propose(
            format!("manuel:{eleve}:{}-{}", semaine.year(), semaine.week()),
            "manuel_a_rendre",
            format!("{nom} · {n} manuel(s) à rendre"),
            eleve,
            Some(eleve),
            comptes,
            "manuels.a_rendre",
            "Manuels scolaires à rendre",
            format!("{n} manuel(s) scolaire(s) sont à rendre à l'établissement."),
        ));
    }
    let partis: Vec<String> =
        sqlx::query_scalar("SELECT cle FROM ent_cdi_avis_trace WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&mut *c)
            .await
            .map_err(db)?;
    let partis: std::collections::HashSet<String> = partis.into_iter().collect();
    v.retain(|p| !partis.contains(&p.dto.cle));
    Ok(v)
}

impl PgEnt {
    pub async fn cdi_avis_a_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<AvisAEnvoyerDto, EntDbError> {
        self.cdi_avis_a_envoyer_au(etab, acteur, role, domain_eleve::horloge::jour_paris())
            .await
    }

    pub async fn cdi_avis_a_envoyer_au(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<AvisAEnvoyerDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let envoi_possible = !jour_sans_envoi_tx(&mut tx, etab, jour).await?;
        let avis = proposes_tx(&mut tx, etab, jour)
            .await?
            .into_iter()
            .map(|p| p.dto)
            .collect();
        tx.commit().await.map_err(db)?;
        Ok(AvisAEnvoyerDto {
            envoi_possible,
            avis,
        })
    }

    /// Envoie les avis confirmés. Rend le nombre d'avis partis.
    pub async fn cdi_avis_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        e: EnvoyerAvisCdi,
    ) -> Result<i64, EntDbError> {
        self.cdi_avis_envoyer_au(etab, acteur, role, e, domain_eleve::horloge::jour_paris())
            .await
    }

    pub async fn cdi_avis_envoyer_au(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        e: EnvoyerAvisCdi,
        jour: NaiveDate,
    ) -> Result<i64, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        if e.cles.is_empty() || e.cles.len() > 2000 {
            return Err(refus(RefusMetier::Invalide, "choisissez au moins un avis"));
        }
        let choisis: std::collections::HashSet<&str> = e.cles.iter().map(String::as_str).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if jour_sans_envoi_tx(&mut tx, etab, jour).await? {
            return Err(refus(
                RefusMetier::Conflit,
                "aucun envoi le week-end ni pendant les vacances et les fermetures",
            ));
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(format!("cdi-avis-{etab}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut n = 0;
        for p in proposes_tx(&mut tx, etab, jour).await? {
            if !choisis.contains(p.dto.cle.as_str()) || p.comptes.is_empty() {
                continue;
            }
            let avis = Avis {
                etablissement_id: etab,
                kind: p.kind,
                titre: p.titre,
                corps: &p.corps,
                eleve_id: p.eleve,
                objet_id: p.objet,
                cle: format!("cdi:avis:{}", p.dto.cle),
            };
            notifier_comptes(&mut tx, &avis, &p.comptes).await?;
            sqlx::query("INSERT INTO ent_cdi_avis_trace (id, etablissement_id, sorte, cle, objet_id, destinataires, envoye_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(&p.dto.sorte)
                .bind(&p.dto.cle)
                .bind(p.objet)
                .bind(p.comptes.len() as i32)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            n += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn cdi_avis_reglage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglageAvisCdi, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = reglage_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn cdi_avis_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageAvisCdi,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cdi_avis_reglage (etablissement_id, titre_parents_moins_15, information_pp, modifie_par) VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id) DO UPDATE SET titre_parents_moins_15 = $2, information_pp = $3, modifie_par = $4, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.titre_parents_moins_15)
        .bind(r.information_pp)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// R-CDI3 bis : titres des documents en retard de 21 jours, pour les responsables d'un élève de moins de 15 ans.
    pub async fn cdi_titres_en_retard_for_user(
        &self,
        etab: Uuid,
        user: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<String>, EntDbError> {
        if !self.est_titulaire_autorise(etab, user, eleve).await? {
            return Err(introuvable());
        }
        let jour = domain_eleve::horloge::jour_paris();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !reglage_tx(&mut tx, etab).await?.titre_parents_moins_15 {
            return Ok(Vec::new());
        }
        let titres: Vec<String> = sqlx::query_scalar(
            "SELECT n.titre FROM ent_pret p
               JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.id = p.emprunteur_personne_id
               JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = pe.eleve_id
               JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = p.exemplaire_id
               JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = x.notice_id
              WHERE p.etablissement_id = $1 AND el.id = $2 AND p.etat = 'ouvert' AND p.echeance <= $3::date - 21
                AND el.date_naissance > ($3::date - interval '15 years')::date
              ORDER BY n.titre",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(titres)
    }
}
