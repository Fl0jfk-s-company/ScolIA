//! Rendez-vous d'inscription (socle 3, INS-24) : créneaux internes par direction, réservation par un responsable
//! dont l'adresse est **vérifiée** (jeton de préinscription), rattachement au dossier existant, gestion par lien
//! secret et par l'équipe (`inscriptions.gerer`). Aucun agenda externe.

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use ent_types::accueil_public::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accueil_public::{invitation_ics, mettre_en_file, nouveau_lien, tracer, Message};
use crate::inscriptions::{commit, db, invalide, normaliser_email};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Rendez-vous à venir qu'une même adresse peut tenir en même temps.
pub const PLAFOND_PAR_ADRESSE: i64 = 4;
/// Validité du lien « choisissez un autre créneau ».
pub const JOURS_LIEN_REPLANIFIER: i64 = 14;
/// Créneaux au plus par génération.
const GRILLE_MAX: usize = 1000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

pub(crate) fn texte(s: &str, max: usize, quoi: &'static str) -> Result<String, EntDbError> {
    let s = s.trim();
    if s.chars().count() > max || s.chars().any(|c| c.is_control() && c != '\n') {
        return Err(invalide(quoi));
    }
    Ok(s.to_string())
}

pub(crate) fn heure(s: &str) -> Result<NaiveTime, EntDbError> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").map_err(|_| invalide("heure attendue : HH:MM"))
}

pub(crate) fn destinataires(l: &[String]) -> Result<Vec<String>, EntDbError> {
    if l.len() > 10 {
        return Err(invalide("dix destinataires au plus"));
    }
    l.iter()
        .filter(|e| !e.trim().is_empty())
        .map(|e| normaliser_email(e))
        .collect()
}

#[derive(sqlx::FromRow)]
struct Direction {
    id: Uuid,
    code: String,
    libelle: String,
    actif: bool,
    motif: String,
    lieu: String,
    adresse: String,
    telephone: String,
    texte_accueil: String,
    destinataires: Vec<String>,
    horizon_jours: i32,
    delai_min_heures: i32,
    annulation_min_heures: i32,
    reconfirmation_jours: i32,
    dossier_obligatoire: bool,
    conservation_mois: i32,
}

const COLS_DIR: &str = "id, code, libelle, actif, motif, lieu, adresse, telephone, texte_accueil, destinataires, \
     horizon_jours, delai_min_heures, annulation_min_heures, reconfirmation_jours, dossier_obligatoire, \
     conservation_mois";

impl Direction {
    fn dto(self) -> RdvDirectionDto {
        RdvDirectionDto {
            id: self.id,
            reglages: RdvDirectionBody {
                code: self.code,
                libelle: self.libelle,
                actif: self.actif,
                motif: self.motif,
                lieu: self.lieu,
                adresse: self.adresse,
                telephone: self.telephone,
                texte_accueil: self.texte_accueil,
                destinataires: self.destinataires,
                horizon_jours: self.horizon_jours,
                delai_min_heures: self.delai_min_heures,
                annulation_min_heures: self.annulation_min_heures,
                reconfirmation_jours: self.reconfirmation_jours,
                dossier_obligatoire: self.dossier_obligatoire,
                conservation_mois: self.conservation_mois,
            },
        }
    }
}

#[derive(sqlx::FromRow, Clone)]
struct Rdv {
    id: Uuid,
    direction_id: Uuid,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    statut: String,
    email: String,
    eleve_prenom: String,
}

const COLS_RDV: &str = "id, direction_id, debut, fin, statut, email, eleve_prenom";

async fn direction_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Direction, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_DIR} FROM ent_rdv_insc_direction WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn rdv_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Rdv, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_RDV} FROM ent_rdv_insc WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Verrouille un créneau **libre** de cette direction et rend ses bornes.
async fn prendre_creneau_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    direction: &Direction,
    creneau: Uuid,
    sauf_rdv: Option<Uuid>,
    public: bool,
) -> Result<(DateTime<Utc>, DateTime<Utc>), EntDbError> {
    let c: Option<(DateTime<Utc>, DateTime<Utc>, i32, bool)> = sqlx::query_as(
        "SELECT debut, fin, capacite, ferme FROM ent_rdv_insc_creneau
          WHERE etablissement_id = $1 AND id = $2 AND direction_id = $3 FOR UPDATE",
    )
    .bind(etab)
    .bind(creneau)
    .bind(direction.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((debut, fin, capacite, ferme)) = c else {
        return Err(introuvable());
    };
    let maintenant = Utc::now();
    if public
        && (ferme
            || debut < maintenant + Duration::hours(i64::from(direction.delai_min_heures))
            || debut > maintenant + Duration::days(i64::from(direction.horizon_jours)))
    {
        return Err(invalide("ce créneau n'est plus proposé"));
    }
    let (pris,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_rdv_insc
          WHERE etablissement_id = $1 AND creneau_id = $2 AND ($3::uuid IS NULL OR id <> $3)
            AND (statut IN ('confirme','honore','non_venu') OR creneau_bloque)",
    )
    .bind(etab)
    .bind(creneau)
    .bind(sauf_rdv)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if pris >= i64::from(capacite) {
        return Err(EntDbError::Refus(
            crate::RefusMetier::Conflit,
            "ce créneau vient d'être pris, choisissez-en un autre",
        ));
    }
    Ok((debut, fin))
}

/// Ce qui part à la famille.
enum Avis<'a> {
    Confirme,
    Annule(&'a str),
    Replanifier(&'a str),
    Reconfirmer,
}

async fn prevenir_famille(
    conn: &mut PgConnection,
    etab: Uuid,
    d: &Direction,
    r: &Rdv,
    avis: Avis<'_>,
) -> Result<(), EntDbError> {
    let (quand,): (String,) = sqlx::query_as(
        "SELECT to_char($2::timestamptz AT TIME ZONE ent_accueil_fuseau($1), 'DD/MM/YYYY à HH24:MI')",
    )
    .bind(etab)
    .bind(r.debut)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let jusqu_a = match avis {
        Avis::Replanifier(_) => Utc::now() + Duration::days(JOURS_LIEN_REPLANIFIER),
        _ => r.debut + Duration::days(1),
    };
    let lien = nouveau_lien(conn, etab, "rdv", r.id, jusqu_a).await?;
    let mot = |m: &str| {
        if m.is_empty() {
            String::new()
        } else {
            format!("\n\nMot de l'établissement : {m}")
        }
    };
    let coordonnees = [d.lieu.as_str(), d.adresse.as_str(), d.telephone.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("\n");
    let (sujet, corps, ics) = match avis {
        Avis::Confirme => (
            "Votre rendez-vous d'inscription",
            format!(
                "Votre rendez-vous ({}) pour {} est confirmé le {quand}.\n\n{coordonnees}\n\n\
                 Pour le déplacer ou l'annuler : {lien}\n",
                d.libelle, r.eleve_prenom
            ),
            Some(invitation_ics(
                r.id,
                r.debut,
                r.fin,
                &format!("{} — {}", d.motif, d.libelle),
                &format!("{} {}", d.lieu, d.adresse),
            )),
        ),
        Avis::Annule(m) => (
            "Rendez-vous d'inscription annulé",
            format!(
                "Le rendez-vous du {quand} ({}) est annulé.{}\n\n{}\n",
                d.libelle,
                mot(m),
                d.telephone
            ),
            None,
        ),
        Avis::Replanifier(m) => (
            "Choisissez un autre créneau",
            format!(
                "Le rendez-vous du {quand} ({}) ne peut pas avoir lieu.{}\n\n\
                 Choisissez un autre créneau (lien valable {JOURS_LIEN_REPLANIFIER} jours) : {lien}\n",
                d.libelle,
                mot(m)
            ),
            None,
        ),
        Avis::Reconfirmer => (
            "Confirmez votre rendez-vous d'inscription",
            format!(
                "Votre rendez-vous ({}) est prévu le {quand}.\n\nConfirmez votre venue, ou déplacez-la : {lien}\n\n\
                 Sans réponse, le rendez-vous est maintenu.\n",
                d.libelle
            ),
            None,
        ),
    };
    mettre_en_file(
        conn,
        etab,
        Message {
            destinataire: &r.email,
            sujet,
            corps,
            ics,
        },
    )
    .await
}

/// Avis à la direction quand un parent réserve, déplace ou annule. Aucune donnée de l'enfant dans le courriel.
async fn prevenir_direction(
    conn: &mut PgConnection,
    etab: Uuid,
    d: &Direction,
    quoi: &str,
) -> Result<(), EntDbError> {
    for dest in &d.destinataires {
        mettre_en_file(
            conn,
            etab,
            Message {
                destinataire: dest,
                sujet: "Rendez-vous d'inscription",
                corps: format!(
                    "Un responsable a {quoi} un rendez-vous ({}). Le détail est dans ScolIA, \
                     rubrique « Rendez-vous d'inscription ».\n",
                    d.libelle
                ),
                ics: None,
            },
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    // ------------------------------------------------------------- Réglages

    pub async fn rdv_insc_directions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RdvDirectionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Direction> = sqlx::query_as(&format!(
            "SELECT {COLS_DIR} FROM ent_rdv_insc_direction WHERE etablissement_id = $1 ORDER BY libelle"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(Direction::dto).collect())
    }

    /// Crée ou règle une direction (identifiée par son code public).
    pub async fn regler_rdv_insc_direction_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RdvDirectionBody,
    ) -> Result<RdvDirectionDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let code = b.code.trim().to_lowercase();
        if !(2..=40).contains(&code.len())
            || !code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(invalide(
                "code : 2 à 40 caractères (lettres sans accent, chiffres, tirets)",
            ));
        }
        let libelle = texte(&b.libelle, 120, "libellé trop long")?;
        if libelle.is_empty() {
            return Err(invalide("libellé requis"));
        }
        if !(1..=365).contains(&b.horizon_jours)
            || !(0..=720).contains(&b.delai_min_heures)
            || !(0..=336).contains(&b.annulation_min_heures)
            || !(0..=30).contains(&b.reconfirmation_jours)
            || !(0..=60).contains(&b.conservation_mois)
        {
            return Err(invalide("délai hors des bornes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Direction = sqlx::query_as(&format!(
            "INSERT INTO ent_rdv_insc_direction (id, etablissement_id, code, libelle, actif, motif, lieu, adresse,
                 telephone, texte_accueil, destinataires, horizon_jours, delai_min_heures, annulation_min_heures,
                 reconfirmation_jours, dossier_obligatoire, conservation_mois)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)
             ON CONFLICT (etablissement_id, code) DO UPDATE SET libelle = $4, actif = $5, motif = $6, lieu = $7,
                 adresse = $8, telephone = $9, texte_accueil = $10, destinataires = $11, horizon_jours = $12,
                 delai_min_heures = $13, annulation_min_heures = $14, reconfirmation_jours = $15,
                 dossier_obligatoire = $16, conservation_mois = $17
             RETURNING {COLS_DIR}"
        ))
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(code)
        .bind(libelle)
        .bind(b.actif)
        .bind(texte(&b.motif, 200, "motif trop long")?)
        .bind(texte(&b.lieu, 300, "lieu trop long")?)
        .bind(texte(&b.adresse, 400, "adresse trop longue")?)
        .bind(texte(&b.telephone, 40, "téléphone trop long")?)
        .bind(texte(&b.texte_accueil, 2000, "texte d'accueil trop long")?)
        .bind(destinataires(&b.destinataires)?)
        .bind(b.horizon_jours)
        .bind(b.delai_min_heures)
        .bind(b.annulation_min_heures)
        .bind(b.reconfirmation_jours)
        .bind(b.dossier_obligatoire)
        .bind(match b.conservation_mois {
            0 => conservation_par_defaut(),
            m => m,
        })
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "rdv_inscription_reglage",
            "Réglage des rendez-vous d'inscription",
        )
        .await?;
        commit(tx).await?;
        Ok(d.dto())
    }

    /// Ajoute la grille d'un jour (et des semaines suivantes) ; les créneaux déjà là sont gardés.
    pub async fn generer_rdv_insc_creneaux_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        direction: Uuid,
        b: &RdvGenererBody,
    ) -> Result<u64, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let (de, a) = (heure(&b.de)?, heure(&b.a)?);
        let capacite = b.capacite.unwrap_or(1);
        if de >= a
            || !(5..=240).contains(&b.duree_min)
            || !(1..=50).contains(&capacite)
            || b.semaines_de_plus > 26
        {
            return Err(invalide("grille de créneaux incohérente"));
        }
        let hote = texte(&b.hote, 120, "nom trop long")?;
        let pas = Duration::minutes(i64::from(b.duree_min));
        let mut heures = Vec::new();
        let mut h = de;
        while h < a && a - h >= pas {
            heures.push(h);
            h += pas;
        }
        if heures.is_empty() || heures.len() * (b.semaines_de_plus as usize + 1) > GRILLE_MAX {
            return Err(invalide("grille vide ou trop grande"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        direction_tx(&mut tx, etab, direction).await?;
        let mut crees = 0;
        for semaine in 0..=b.semaines_de_plus {
            let jour = b.jour + Duration::weeks(i64::from(semaine));
            for h in &heures {
                crees += sqlx::query(
                    "INSERT INTO ent_rdv_insc_creneau (id, etablissement_id, direction_id, debut, fin, capacite, hote)
                     VALUES ($1,$2,$3, ($4::date + $5::time) AT TIME ZONE ent_accueil_fuseau($2),
                             ($4::date + $5::time) AT TIME ZONE ent_accueil_fuseau($2) + make_interval(mins => $6),
                             $7, $8)
                     ON CONFLICT (etablissement_id, direction_id, debut, hote) DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(direction)
                .bind(jour)
                .bind(h)
                .bind(b.duree_min)
                .bind(capacite)
                .bind(&hote)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
            }
        }
        commit(tx).await?;
        Ok(crees)
    }

    pub async fn rdv_insc_creneaux_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        direction: Uuid,
    ) -> Result<Vec<RdvCreneauGestionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, i32, i64, String, bool)> = sqlx::query_as(
            "SELECT c.id, c.debut, c.fin, c.capacite,
                    (SELECT count(*) FROM ent_rdv_insc r WHERE r.etablissement_id = c.etablissement_id
                        AND r.creneau_id = c.id AND (r.statut IN ('confirme','honore','non_venu') OR r.creneau_bloque)),
                    c.hote, c.ferme
               FROM ent_rdv_insc_creneau c
              WHERE c.etablissement_id = $1 AND c.direction_id = $2 AND c.fin > now()
              ORDER BY c.debut LIMIT 2000",
        )
        .bind(etab)
        .bind(direction)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, debut, fin, capacite, pris, hote, ferme)| RdvCreneauGestionDto {
                    id,
                    debut,
                    fin,
                    capacite,
                    pris,
                    hote,
                    ferme,
                },
            )
            .collect())
    }

    /// Ferme ou rouvre un créneau : les rendez-vous déjà pris restent.
    pub async fn fermer_rdv_insc_creneau_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        creneau: Uuid,
        ferme: bool,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rdv_insc_creneau SET ferme = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(creneau)
        .bind(ferme)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        commit(tx).await
    }

    // ---------------------------------------------------------------- Public

    pub async fn rdv_insc_directions_publiques(
        &self,
        etab: Uuid,
    ) -> Result<Vec<RdvDirectionPubliqueDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Direction> = sqlx::query_as(&format!(
            "SELECT {COLS_DIR} FROM ent_rdv_insc_direction WHERE etablissement_id = $1 AND actif ORDER BY libelle"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|d| RdvDirectionPubliqueDto {
                code: d.code,
                libelle: d.libelle,
                motif: d.motif,
                lieu: d.lieu,
                adresse: d.adresse,
                telephone: d.telephone,
                texte_accueil: d.texte_accueil,
                dossier_obligatoire: d.dossier_obligatoire,
            })
            .collect())
    }

    /// Créneaux libres d'une direction (aucune donnée personnelle).
    pub async fn rdv_insc_creneaux_libres(
        &self,
        etab: Uuid,
        code: &str,
    ) -> Result<Vec<RdvCreneauDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>, i64)> = sqlx::query_as(
            "SELECT id, debut, fin, restantes FROM (
                 SELECT c.id, c.debut, c.fin, c.capacite -
                        (SELECT count(*) FROM ent_rdv_insc r WHERE r.etablissement_id = c.etablissement_id
                            AND r.creneau_id = c.id
                            AND (r.statut IN ('confirme','honore','non_venu') OR r.creneau_bloque)) AS restantes
                   FROM ent_rdv_insc_creneau c
                   JOIN ent_rdv_insc_direction d ON d.etablissement_id = c.etablissement_id AND d.id = c.direction_id
                  WHERE c.etablissement_id = $1 AND d.code = $2 AND d.actif AND NOT c.ferme
                    AND c.debut >= now() + make_interval(hours => d.delai_min_heures)
                    AND c.debut <= now() + make_interval(days => d.horizon_jours)) x
              WHERE restantes > 0 ORDER BY debut LIMIT 500",
        )
        .bind(etab)
        .bind(code)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, debut, fin, places_restantes)| RdvCreneauDto {
                id,
                debut,
                fin,
                places_restantes,
            })
            .collect())
    }

    /// Dossiers et rendez-vous de l'adresse vérifiée.
    pub async fn rdv_insc_espace(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<RdvEspaceDto, EntDbError> {
        let v = self.resoudre_jeton_preinscription(etab, jeton).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lus: Vec<(Uuid, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, eleve_prenom || ' ' || eleve_nom, COALESCE(niveau_demande, ''), eleve_id FROM ent_inscription_dossier
              WHERE etablissement_id = $1 AND deposant_email = $2 ORDER BY created_at DESC LIMIT 20",
        )
        .bind(etab)
        .bind(&v.email)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut dossiers: Vec<(Uuid, String, String)> = Vec::with_capacity(lus.len());
        for (id, nom, niveau, eleve) in lus {
            if !crate::inscriptions_accords::lien_ferme_tx(&mut tx, etab, eleve, &v.email).await? {
                dossiers.push((id, nom, niveau));
            }
        }
        let rdv: Vec<(String, String, DateTime<Utc>, String, String, String, String, String, bool)> = sqlx::query_as(
            "SELECT d.code, d.libelle, r.debut, r.statut, r.eleve_prenom, d.lieu, d.adresse, d.telephone,
                    r.reconfirme_le IS NOT NULL
               FROM ent_rdv_insc r
               JOIN ent_rdv_insc_direction d ON d.etablissement_id = r.etablissement_id AND d.id = r.direction_id
              WHERE r.etablissement_id = $1 AND r.email = $2 ORDER BY r.debut DESC LIMIT 20",
        )
        .bind(etab)
        .bind(&v.email)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(RdvEspaceDto {
            email: v.email,
            dossiers: dossiers
                .into_iter()
                .map(|(id, eleve, niveau)| RdvDossierDto { id, eleve, niveau })
                .collect(),
            rendez_vous: rdv
                .into_iter()
                .map(
                    |(
                        direction,
                        libelle,
                        debut,
                        statut,
                        eleve,
                        lieu,
                        adresse,
                        telephone,
                        reconfirme,
                    )| {
                        RdvFamilleDto {
                            direction,
                            libelle,
                            debut,
                            statut,
                            eleve,
                            lieu,
                            adresse,
                            telephone,
                            reconfirme,
                        }
                    },
                )
                .collect(),
        })
    }

    /// Réservation par un responsable vérifié.
    pub async fn reserver_rdv_insc(
        &self,
        etab: Uuid,
        jeton: &str,
        b: &RdvReserverBody,
    ) -> Result<(), EntDbError> {
        let v = self.resoudre_jeton_preinscription(etab, jeton).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux réservations simultanées d'une même adresse passent l'une après l'autre (plafond, doublon).
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("rdv:{etab}:{}", v.email))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let d: Direction = sqlx::query_as(&format!(
            "SELECT {COLS_DIR} FROM ent_rdv_insc_direction WHERE etablissement_id = $1 AND code = $2 AND actif"
        ))
        .bind(etab)
        .bind(b.direction.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;

        let mut prenom = texte(&b.eleve_prenom, 80, "prénom trop long")?;
        let mut nom = texte(&b.eleve_nom, 80, "nom trop long")?;
        let mut naissance = b.eleve_naissance;
        let mut niveau = texte(&b.niveau, 40, "niveau trop long")?;
        match b.dossier_id {
            Some(id) => {
                // Le dossier doit être celui de cette adresse : sinon « introuvable », sans rien révéler.
                let dossier: Option<(String, String, Option<NaiveDate>, String, Option<Uuid>)> = sqlx::query_as(
                    "SELECT eleve_prenom, eleve_nom, eleve_date_naissance, COALESCE(niveau_demande, ''), eleve_id
                       FROM ent_inscription_dossier
                      WHERE etablissement_id = $1 AND id = $2 AND deposant_email = $3",
                )
                .bind(etab)
                .bind(id)
                .bind(&v.email)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (p, n, dn, niv, eleve) = dossier.ok_or_else(introuvable)?;
                if crate::inscriptions_accords::lien_ferme_tx(&mut tx, etab, eleve, &v.email)
                    .await?
                {
                    return Err(introuvable());
                }
                (prenom, nom, naissance, niveau) = (p, n, dn, niv);
            }
            None if d.dossier_obligatoire => {
                return Err(invalide(
                    "déposez d'abord la préinscription de votre enfant, puis choisissez son dossier",
                ));
            }
            None => {
                if prenom.is_empty() || nom.is_empty() {
                    return Err(invalide("prénom et nom de l'enfant requis"));
                }
            }
        }
        let (deja, meme): (i64, i64) = sqlx::query_as(
            "SELECT count(*),
                    count(*) FILTER (WHERE direction_id = $3 AND lower(eleve_prenom) = lower($4)
                                       AND lower(eleve_nom) = lower($5))
               FROM ent_rdv_insc
              WHERE etablissement_id = $1 AND email = $2 AND statut IN ('confirme','a_replanifier') AND debut > now()",
        )
        .bind(etab)
        .bind(&v.email)
        .bind(d.id)
        .bind(&prenom)
        .bind(&nom)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if meme > 0 {
            return Err(EntDbError::Refus(
                crate::RefusMetier::Conflit,
                "un rendez-vous est déjà prévu pour cet enfant : déplacez-le avec le lien reçu",
            ));
        }
        if deja >= PLAFOND_PAR_ADRESSE {
            return Err(invalide("nombre de rendez-vous à venir atteint"));
        }
        let (debut, fin) = prendre_creneau_tx(&mut tx, etab, &d, b.creneau_id, None, true).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rdv_insc (id, etablissement_id, direction_id, creneau_id, debut, fin, email,
                 responsable_nom, telephone, eleve_prenom, eleve_nom, eleve_naissance, niveau, regime,
                 etablissement_origine, dossier_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)",
        )
        .bind(id)
        .bind(etab)
        .bind(d.id)
        .bind(b.creneau_id)
        .bind(debut)
        .bind(fin)
        .bind(&v.email)
        .bind(texte(&b.responsable_nom, 120, "nom trop long")?)
        .bind(texte(&b.telephone, 40, "téléphone trop long")?)
        .bind(&prenom)
        .bind(&nom)
        .bind(naissance)
        .bind(&niveau)
        .bind(texte(&b.regime, 40, "régime trop long")?)
        .bind(texte(&b.etablissement_origine, 200, "nom d'établissement trop long")?)
        .bind(b.dossier_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = rdv_tx(&mut tx, etab, id).await?;
        prevenir_famille(&mut tx, etab, &d, &r, Avis::Confirme).await?;
        prevenir_direction(&mut tx, etab, &d, "pris").await?;
        commit(tx).await
    }

    /// Le rendez-vous désigné par un lien secret.
    pub async fn rdv_insc_par_lien(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<RdvFamilleDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.objet_du_lien(&mut tx, etab, "rdv", jeton).await?;
        let (direction, libelle, debut, statut, eleve, lieu, adresse, telephone, reconfirme): (
            String, String, DateTime<Utc>, String, String, String, String, String, bool,
        ) = sqlx::query_as(
            "SELECT d.code, d.libelle, r.debut, r.statut, r.eleve_prenom, d.lieu, d.adresse, d.telephone,
                    r.reconfirme_le IS NOT NULL
               FROM ent_rdv_insc r
               JOIN ent_rdv_insc_direction d ON d.etablissement_id = r.etablissement_id AND d.id = r.direction_id
              WHERE r.etablissement_id = $1 AND r.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        Ok(RdvFamilleDto {
            direction,
            libelle,
            debut,
            statut,
            eleve,
            lieu,
            adresse,
            telephone,
            reconfirme,
        })
    }

    /// Annulation par la famille. Trop tard : annulé quand même, mais le créneau n'est pas remis en ligne.
    pub async fn annuler_rdv_insc_par_lien(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.objet_du_lien(&mut tx, etab, "rdv", jeton).await?;
        let r = rdv_tx(&mut tx, etab, id).await?;
        if !matches!(r.statut.as_str(), "confirme" | "a_replanifier") {
            return Err(invalide("ce rendez-vous ne peut plus être annulé"));
        }
        if r.statut == "confirme" && r.debut <= Utc::now() {
            return Err(invalide("ce rendez-vous a déjà eu lieu"));
        }
        let d = direction_tx(&mut tx, etab, r.direction_id).await?;
        let tardif = r.statut == "confirme"
            && r.debut - Utc::now() < Duration::hours(i64::from(d.annulation_min_heures));
        sqlx::query(
            "UPDATE ent_rdv_insc SET statut = 'annule', creneau_bloque = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(tardif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        prevenir_famille(&mut tx, etab, &d, &r, Avis::Annule("")).await?;
        prevenir_direction(&mut tx, etab, &d, "annulé").await?;
        commit(tx).await
    }

    /// La famille change de créneau (ou en choisit un nouveau à la demande de l'établissement).
    pub async fn deplacer_rdv_insc_par_lien(
        &self,
        etab: Uuid,
        jeton: &str,
        creneau: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.objet_du_lien(&mut tx, etab, "rdv", jeton).await?;
        let r = rdv_tx(&mut tx, etab, id).await?;
        let d = direction_tx(&mut tx, etab, r.direction_id).await?;
        if !matches!(r.statut.as_str(), "confirme" | "a_replanifier") {
            return Err(invalide("ce rendez-vous ne peut plus être déplacé"));
        }
        if r.statut == "confirme"
            && r.debut - Utc::now() < Duration::hours(i64::from(d.annulation_min_heures))
        {
            return Err(invalide(
                "trop tard pour déplacer ce rendez-vous : appelez l'établissement",
            ));
        }
        let (debut, fin) = prendre_creneau_tx(&mut tx, etab, &d, creneau, Some(id), true).await?;
        sqlx::query(
            "UPDATE ent_rdv_insc SET creneau_id = $3, debut = $4, fin = $5, statut = 'confirme',
                    reconfirmation_demandee_le = NULL, reconfirme_le = NULL
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(creneau)
        .bind(debut)
        .bind(fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = rdv_tx(&mut tx, etab, id).await?;
        prevenir_famille(&mut tx, etab, &d, &r, Avis::Confirme).await?;
        prevenir_direction(&mut tx, etab, &d, "déplacé").await?;
        commit(tx).await
    }

    pub async fn reconfirmer_rdv_insc_par_lien(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.objet_du_lien(&mut tx, etab, "rdv", jeton).await?;
        let n = sqlx::query(
            "UPDATE ent_rdv_insc SET reconfirme_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'confirme'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("ce rendez-vous n'est plus à confirmer"));
        }
        commit(tx).await
    }

    // ---------------------------------------------------------------- Équipe

    /// Liste et recherche (nom de l'enfant, du responsable ou adresse).
    pub async fn rdv_insc_liste_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        q: &str,
        passes: bool,
    ) -> Result<Vec<RdvGestionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        #[derive(sqlx::FromRow)]
        struct L {
            id: Uuid,
            direction_id: Uuid,
            direction: String,
            debut: DateTime<Utc>,
            fin: DateTime<Utc>,
            statut: String,
            email: String,
            responsable_nom: String,
            telephone: String,
            eleve_prenom: String,
            eleve_nom: String,
            eleve_naissance: Option<NaiveDate>,
            niveau: String,
            regime: String,
            etablissement_origine: String,
            dossier_id: Option<Uuid>,
            fratrie_ids: Vec<Uuid>,
            fratrie: Vec<String>,
            note_interne: String,
            mot_famille: String,
            reconfirme: bool,
        }
        let motif = format!(
            "%{}%",
            q.trim()
                .chars()
                .take(80)
                .collect::<String>()
                .replace('\\', "\\\\")
                .replace('%', "\\%")
                .replace('_', "\\_")
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<L> = sqlx::query_as(
            "SELECT r.id, r.direction_id, d.libelle AS direction, r.debut, r.fin, r.statut, r.email,
                    r.responsable_nom, r.telephone, r.eleve_prenom, r.eleve_nom, r.eleve_naissance, r.niveau,
                    r.regime, r.etablissement_origine, r.dossier_id,
                    ARRAY(SELECT e.id
                            FROM ent_personne p
                            JOIN ent_eleve_lien_actif l ON l.etablissement_id = p.etablissement_id AND l.personne_id = p.id
                            JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
                           WHERE p.etablissement_id = r.etablissement_id AND lower(p.email) = r.email
                             AND lower(e.prenom) <> lower(r.eleve_prenom)
                           GROUP BY e.id ORDER BY e.id) AS fratrie_ids,
                    ARRAY(SELECT e.prenom || ' ' || e.nom
                            FROM ent_personne p
                            JOIN ent_eleve_lien_actif l ON l.etablissement_id = p.etablissement_id AND l.personne_id = p.id
                            JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
                           WHERE p.etablissement_id = r.etablissement_id AND lower(p.email) = r.email
                             AND lower(e.prenom) <> lower(r.eleve_prenom)
                           GROUP BY e.id, e.prenom, e.nom ORDER BY e.id) AS fratrie,
                    r.note_interne, r.mot_famille, r.reconfirme_le IS NOT NULL AS reconfirme
               FROM ent_rdv_insc r
               JOIN ent_rdv_insc_direction d ON d.etablissement_id = r.etablissement_id AND d.id = r.direction_id
              WHERE r.etablissement_id = $1
                AND ($2 OR r.debut > now() - interval '1 day')
                AND (r.eleve_nom ILIKE $3 OR r.eleve_prenom ILIKE $3 OR r.responsable_nom ILIKE $3 OR r.email ILIKE $3)
              ORDER BY CASE WHEN $2 THEN r.debut END DESC, r.debut LIMIT 500",
        )
        .bind(etab)
        .bind(passes)
        .bind(motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        // Les fiches protégées ne se devinent pas par une fratrie.
        let lies: Vec<Uuid> = l.iter().flat_map(|l| l.fratrie_ids.clone()).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, actor, role, &lies)
            .await?;
        Ok(l.into_iter()
            .map(|l| RdvGestionDto {
                id: l.id,
                direction_id: l.direction_id,
                direction: l.direction,
                debut: l.debut,
                fin: l.fin,
                statut: l.statut,
                email: l.email,
                responsable_nom: l.responsable_nom,
                telephone: l.telephone,
                eleve_prenom: l.eleve_prenom,
                eleve_nom: l.eleve_nom,
                eleve_naissance: l.eleve_naissance,
                niveau: l.niveau,
                regime: l.regime,
                etablissement_origine: l.etablissement_origine,
                dossier_id: l.dossier_id,
                fratrie: l
                    .fratrie_ids
                    .iter()
                    .zip(l.fratrie)
                    .filter(|(id, _)| !caches.contains(id))
                    .map(|(_, nom)| nom)
                    .collect(),
                note_interne: l.note_interne,
                mot_famille: l.mot_famille,
                reconfirme: l.reconfirme,
            })
            .collect())
    }

    /// Geste de l'équipe sur un rendez-vous ; la famille est prévenue de tout changement d'horaire.
    pub async fn agir_rdv_insc_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RdvActionBody,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let message = texte(&b.message, 1000, "message trop long")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rdv_tx(&mut tx, etab, id).await?;
        let d = direction_tx(&mut tx, etab, r.direction_id).await?;
        let vivant = matches!(r.statut.as_str(), "confirme" | "a_replanifier");
        let exiger_vivant = || {
            if vivant {
                Ok(())
            } else {
                Err(invalide("ce rendez-vous est clos"))
            }
        };
        match b.action.as_str() {
            "note" => {
                sqlx::query("UPDATE ent_rdv_insc SET note_interne = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(&message)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            "annuler" | "replanifier" => {
                exiger_vivant()?;
                let statut = if b.action == "annuler" {
                    "annule"
                } else {
                    "a_replanifier"
                };
                sqlx::query(
                    "UPDATE ent_rdv_insc SET statut = $3, mot_famille = $4, creneau_bloque = FALSE
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(statut)
                .bind(&message)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                if b.action == "replanifier" {
                    // L'établissement ne peut pas recevoir à cette heure : le créneau ne revient pas en ligne
                    // (l'équipe peut le rouvrir).
                    sqlx::query(
                        "UPDATE ent_rdv_insc_creneau c SET ferme = TRUE FROM ent_rdv_insc r
                          WHERE r.etablissement_id = $1 AND r.id = $2
                            AND c.etablissement_id = r.etablissement_id AND c.id = r.creneau_id",
                    )
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
                let avis = if b.action == "annuler" {
                    Avis::Annule(&message)
                } else {
                    Avis::Replanifier(&message)
                };
                prevenir_famille(&mut tx, etab, &d, &r, avis).await?;
            }
            "confirmer" | "renvoyer" => {
                exiger_vivant()?;
                if b.action == "renvoyer" && r.statut == "a_replanifier" {
                    prevenir_famille(&mut tx, etab, &d, &r, Avis::Replanifier(&message)).await?;
                } else {
                    if b.action == "confirmer" {
                        if r.statut == "a_replanifier" {
                            if r.debut <= Utc::now() {
                                return Err(invalide(
                                    "cette heure est passée : choisissez un autre créneau",
                                ));
                            }
                            // Le créneau a pu être repris par une autre famille entre-temps.
                            let (creneau,): (Option<Uuid>,) = sqlx::query_as(
                                "SELECT creneau_id FROM ent_rdv_insc WHERE etablissement_id = $1 AND id = $2",
                            )
                            .bind(etab)
                            .bind(id)
                            .fetch_one(&mut *tx)
                            .await
                            .map_err(db)?;
                            if let Some(c) = creneau {
                                prendre_creneau_tx(&mut tx, etab, &d, c, Some(id), false).await?;
                            }
                        }
                        sqlx::query(
                            "UPDATE ent_rdv_insc SET statut = 'confirme', reconfirme_le = now()
                              WHERE etablissement_id = $1 AND id = $2",
                        )
                        .bind(etab)
                        .bind(id)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    }
                    // « renvoyer » ne vaut pas confirmation par la famille.
                    prevenir_famille(&mut tx, etab, &d, &r, Avis::Confirme).await?;
                }
            }
            "deplacer" => {
                exiger_vivant()?;
                let (creneau, debut, fin) = match (b.creneau_id, b.jour, b.heure.as_deref()) {
                    (Some(c), _, _) => {
                        let (debut, fin) =
                            prendre_creneau_tx(&mut tx, etab, &d, c, Some(id), false).await?;
                        (Some(c), debut, fin)
                    }
                    (None, Some(jour), Some(h)) => {
                        let (debut,): (DateTime<Utc>,) = sqlx::query_as(
                            "SELECT ($2::date + $3::time) AT TIME ZONE ent_accueil_fuseau($1)",
                        )
                        .bind(etab)
                        .bind(jour)
                        .bind(heure(h)?)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db)?;
                        (None, debut, debut + (r.fin - r.debut))
                    }
                    _ => return Err(invalide("choisissez un créneau ou un jour et une heure")),
                };
                sqlx::query(
                    "UPDATE ent_rdv_insc SET creneau_id = $3, debut = $4, fin = $5, statut = 'confirme',
                            creneau_bloque = FALSE, reconfirmation_demandee_le = NULL, reconfirme_le = NULL
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(creneau)
                .bind(debut)
                .bind(fin)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let r = rdv_tx(&mut tx, etab, id).await?;
                prevenir_famille(&mut tx, etab, &d, &r, Avis::Confirme).await?;
            }
            "honore" | "non_venu" => {
                if r.debut > Utc::now() + Duration::hours(1) {
                    return Err(invalide("le rendez-vous n'a pas encore eu lieu"));
                }
                if r.statut == "annule" || r.statut == "a_replanifier" {
                    return Err(invalide("ce rendez-vous est clos"));
                }
                sqlx::query(
                    "UPDATE ent_rdv_insc SET statut = $3 WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&b.action)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            _ => return Err(invalide("action inconnue")),
        }
        if matches!(b.action.as_str(), "annuler" | "replanifier" | "deplacer") {
            tracer(
                &mut tx,
                etab,
                actor,
                role,
                &format!("rdv_inscription_{}", b.action),
                "Rendez-vous d'inscription modifié par l'établissement",
            )
            .await?;
        }
        commit(tx).await
    }

    /// Tâche horaire : demande de reconfirmation N jours avant (réglage de la direction), une seule fois.
    pub async fn demander_reconfirmations_rdv_insc(&self) -> Result<usize, EntDbError> {
        let lignes: Vec<(Uuid, Uuid)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("reconfirmation_rdv_inscription"),
            "SELECT r.etablissement_id, r.id FROM ent_rdv_insc r
               JOIN ent_rdv_insc_direction d ON d.etablissement_id = r.etablissement_id AND d.id = r.direction_id
              WHERE r.statut = 'confirme' AND r.reconfirmation_demandee_le IS NULL AND r.reconfirme_le IS NULL
                AND d.reconfirmation_jours > 0 AND r.debut > now() + interval '1 day'
                AND r.debut <= now() + make_interval(days => d.reconfirmation_jours)
                AND r.cree_le < r.debut - make_interval(days => d.reconfirmation_jours)
              LIMIT 200",
        )
        .await
        .map_err(db)?;
        let mut n = 0;
        for (etab, id) in lignes {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let r = rdv_tx(&mut tx, etab, id).await?;
            let marque = sqlx::query(
                "UPDATE ent_rdv_insc SET reconfirmation_demandee_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'confirme' AND reconfirmation_demandee_le IS NULL",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if marque == 1 {
                let d = direction_tx(&mut tx, etab, r.direction_id).await?;
                prevenir_famille(&mut tx, etab, &d, &r, Avis::Reconfirmer).await?;
                n += 1;
            }
            commit(tx).await?;
        }
        Ok(n)
    }
}
