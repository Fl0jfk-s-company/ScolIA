//! Portes ouvertes (socle 3, INS-20 à INS-22) : éditions, créneaux par cycle, inscription publique, accueil le jour
//! même (pointage, visiteur sans rendez-vous), équipe par créneau, avis après la visite, archive et export.
//! Gestion : `inscriptions.gerer`. Jour J : `inscriptions.gerer` ou `accueil.visiteurs`.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::accueil_public::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accueil_public::{invitation_ics, mettre_en_file, nouveau_lien, tracer, Message};
use crate::inscriptions::{commit, db, invalide, normaliser_email};
use crate::rdv_inscription::{destinataires, heure, texte};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Validité du lien d'avis après la visite.
pub const JOURS_LIEN_AVIS: i64 = 120;
const CRENEAUX_MAX: usize = 600;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn complet() -> EntDbError {
    EntDbError::Refus(
        crate::RefusMetier::Conflit,
        "ce créneau est complet, choisissez-en un autre",
    )
}

#[derive(sqlx::FromRow)]
struct Edition {
    id: Uuid,
    titre: String,
    jour: NaiveDate,
    statut: String,
    adresse: String,
    plan_url: String,
    telephone: String,
    texte_accueil: String,
    destinataires: Vec<String>,
    max_personnes: i32,
    conservation_mois: i32,
}

const COLS_ED: &str =
    "id, titre, jour, statut, adresse, plan_url, telephone, texte_accueil, destinataires, max_personnes, \
     conservation_mois";

impl Edition {
    fn reglages(&self) -> PoEditionBody {
        PoEditionBody {
            titre: self.titre.clone(),
            jour: self.jour,
            adresse: self.adresse.clone(),
            plan_url: self.plan_url.clone(),
            telephone: self.telephone.clone(),
            texte_accueil: self.texte_accueil.clone(),
            destinataires: self.destinataires.clone(),
            max_personnes: self.max_personnes,
            conservation_mois: self.conservation_mois,
        }
    }
}

async fn edition_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Edition, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_ED} FROM ent_po_edition WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn edition_ouverte_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Option<Edition>, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_ED} FROM ent_po_edition
          WHERE etablissement_id = $1 AND statut = 'ouverte' AND jour >= ent_aujourdhui_etab($1)
          ORDER BY jour LIMIT 1"
    ))
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

/// (créneau, cycle, heure, durée, places, inscriptions comptées).
type LigneCreneau = (Uuid, String, String, i32, i32, i64);

async fn creneaux_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    edition: Uuid,
) -> Result<Vec<LigneCreneau>, EntDbError> {
    sqlx::query_as(
        "SELECT c.id, c.cycle, to_char(c.debut, 'HH24:MI'), c.duree_min, c.places,
                (SELECT count(*) FROM ent_po_visite v WHERE v.etablissement_id = c.etablissement_id
                    AND v.creneau_id = c.id AND v.statut <> 'annule')
           FROM ent_po_creneau c
          WHERE c.etablissement_id = $1 AND c.edition_id = $2 ORDER BY c.debut, c.cycle",
    )
    .bind(etab)
    .bind(edition)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn publics(l: Vec<LigneCreneau>) -> Vec<PoCreneauPublicDto> {
    l.into_iter()
        .map(|(id, cycle, heure, _, places, pris)| PoCreneauPublicDto {
            id,
            cycle,
            heure,
            places_restantes: (i64::from(places) - pris).max(0),
        })
        .collect()
}

/// Verrouille un créneau ; `limite` : refuser s'il est plein (le public), pas à l'accueil.
async fn prendre_creneau_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    creneau: Uuid,
    sauf: Option<Uuid>,
    limite: bool,
) -> Result<Uuid, EntDbError> {
    let c: Option<(Uuid, i32)> = sqlx::query_as(
        "SELECT edition_id, places FROM ent_po_creneau WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(creneau)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (edition, places) = c.ok_or_else(introuvable)?;
    if limite {
        let (pris,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_po_visite WHERE etablissement_id = $1 AND creneau_id = $2
                AND statut <> 'annule' AND ($3::uuid IS NULL OR id <> $3)",
        )
        .bind(etab)
        .bind(creneau)
        .bind(sauf)
        .fetch_one(conn)
        .await
        .map_err(db)?;
        if pris >= i64::from(places) {
            return Err(complet());
        }
    }
    Ok(edition)
}

enum Avis {
    Confirmation,
    Annulation,
    Questionnaire,
}

async fn prevenir_visiteur(
    conn: &mut PgConnection,
    etab: Uuid,
    visite: Uuid,
    avis: Avis,
) -> Result<(), EntDbError> {
    #[derive(sqlx::FromRow)]
    struct V {
        email: String,
        titre: String,
        quand: String,
        heure: String,
        debut: DateTime<Utc>,
        duree_min: i32,
        adresse: String,
        plan_url: String,
        telephone: String,
    }
    let v: Option<V> = sqlx::query_as(
        "SELECT v.email, e.titre, to_char(e.jour, 'DD/MM/YYYY') AS quand, to_char(c.debut, 'HH24:MI') AS heure,
                (e.jour + c.debut) AT TIME ZONE ent_accueil_fuseau(v.etablissement_id) AS debut,
                c.duree_min, e.adresse, e.plan_url, e.telephone
           FROM ent_po_visite v
           JOIN ent_po_edition e ON e.etablissement_id = v.etablissement_id AND e.id = v.edition_id
           JOIN ent_po_creneau c ON c.etablissement_id = v.etablissement_id AND c.id = v.creneau_id
          WHERE v.etablissement_id = $1 AND v.id = $2",
    )
    .bind(etab)
    .bind(visite)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(v) = v else { return Ok(()) };
    if v.email.is_empty() {
        return Ok(());
    }
    let jusqu_a = match avis {
        Avis::Questionnaire => Utc::now() + Duration::days(JOURS_LIEN_AVIS),
        _ => v.debut + Duration::days(JOURS_LIEN_AVIS),
    };
    let lien = nouveau_lien(conn, etab, "visite", visite, jusqu_a).await?;
    let lieu = [
        v.adresse.as_str(),
        v.plan_url.as_str(),
        v.telephone.as_str(),
    ]
    .iter()
    .filter(|s| !s.is_empty())
    .copied()
    .collect::<Vec<_>>()
    .join("\n");
    let (sujet, corps, ics) = match avis {
        Avis::Confirmation => (
            "Votre visite aux portes ouvertes",
            format!(
                "Vous êtes inscrit : {}, le {} à {}.\n\n{lieu}\n\nVotre code à présenter à l'accueil, et pour modifier ou annuler : {lien}\n",
                v.titre, v.quand, v.heure
            ),
            Some(invitation_ics(
                visite,
                v.debut,
                v.debut + Duration::minutes(i64::from(v.duree_min)),
                &v.titre,
                &v.adresse,
            )),
        ),
        Avis::Annulation => (
            "Visite annulée",
            format!(
                "Votre inscription du {} à {} ({}) est annulée.\n\n{}\n",
                v.quand, v.heure, v.titre, v.telephone
            ),
            None,
        ),
        Avis::Questionnaire => (
            "Votre avis sur les portes ouvertes",
            format!(
                "Qu'avez-vous pensé de « {} » ? Deux minutes suffisent : {lien}\n",
                v.titre
            ),
            None,
        ),
    };
    mettre_en_file(
        conn,
        etab,
        Message {
            destinataire: &v.email,
            sujet,
            corps,
            ics,
        },
    )
    .await
}

/// Contenu du code présenté à l'accueil : le pointage est ensuite contrôlé par les droits de la personne qui lit.
pub(crate) fn code_visite(visite: Uuid) -> String {
    format!("ENT-PO:{visite}")
}

/// Le code en image vectorielle, avec sa marge blanche de quatre modules.
fn qr_svg(texte: &str) -> Option<String> {
    let q = ent_pdf::Qr::encoder(texte.as_bytes()).ok()?;
    let n = q.taille();
    let mut d = String::new();
    for y in 0..n {
        for x in 0..n {
            if q.module(x, y) {
                d += &format!("M{} {}h1v1h-1z", x + 4, y + 4);
            }
        }
    }
    let c = n + 8;
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {c} {c}\" role=\"img\" aria-label=\"Code de visite\"><rect width=\"{c}\" height=\"{c}\" fill=\"#fff\"/><path d=\"{d}\" fill=\"#000\"/></svg>"
    ))
}

struct Saisie {
    nom: String,
    prenom: String,
    email: String,
    telephone: String,
    nb: i32,
    niveau: String,
}

fn saisie(b: &PoInscriptionBody, max: i32) -> Result<Saisie, EntDbError> {
    let nom = texte(&b.nom, 80, "nom trop long")?;
    if nom.is_empty() {
        return Err(invalide("nom requis"));
    }
    let nb = if b.nb_personnes == 0 {
        1
    } else {
        b.nb_personnes
    };
    if !(1..=max).contains(&nb) {
        return Err(invalide("nombre de personnes hors des bornes"));
    }
    let email = if b.email.trim().is_empty() {
        String::new()
    } else {
        normaliser_email(&b.email)?
    };
    Ok(Saisie {
        nom,
        prenom: texte(&b.prenom, 80, "prénom trop long")?,
        email,
        telephone: texte(&b.telephone, 40, "téléphone trop long")?,
        nb,
        niveau: texte(&b.niveau_enfant, 40, "niveau trop long")?,
    })
}

async fn inserer_visite(
    conn: &mut PgConnection,
    etab: Uuid,
    edition: Uuid,
    creneau: Uuid,
    s: &Saisie,
    origine: &str,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_po_visite (id, etablissement_id, edition_id, creneau_id, nom, prenom, email, telephone,
             nb_personnes, niveau_enfant, origine, statut, venu_le)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,
                 CASE WHEN $11 = 'accueil' THEN 'venu' ELSE 'inscrit' END,
                 CASE WHEN $11 = 'accueil' THEN now() END)",
    )
    .bind(id)
    .bind(etab)
    .bind(edition)
    .bind(creneau)
    .bind(&s.nom)
    .bind(&s.prenom)
    .bind(&s.email)
    .bind(&s.telephone)
    .bind(s.nb)
    .bind(&s.niveau)
    .bind(origine)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(id)
}

impl PgEnt {
    async fn po_exiger_jour_j(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .ins_peut(etab, actor, role, Action::InscriptionsGerer)
            .await?
        {
            return Ok(());
        }
        self.ins_exiger(etab, actor, role, Action::AccueilVisiteurs)
            .await
    }

    // ---------------------------------------------------------------- Public

    /// L'édition ouverte la plus proche, sans aucune donnée de visiteur.
    pub async fn po_publique(&self, etab: Uuid) -> Result<Option<PoPubliqueDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(e) = edition_ouverte_tx(&mut tx, etab).await? else {
            return Ok(None);
        };
        let creneaux = publics(creneaux_tx(&mut tx, etab, e.id).await?);
        Ok(Some(PoPubliqueDto {
            titre: e.titre,
            jour: e.jour,
            adresse: e.adresse,
            plan_url: e.plan_url,
            telephone: e.telephone,
            texte_accueil: e.texte_accueil,
            max_personnes: e.max_personnes,
            creneaux,
        }))
    }

    /// Inscription publique. Une adresse déjà inscrite reçoit de nouveau sa confirmation, sans doublon ; la réponse
    /// est la même dans les deux cas (rien à deviner).
    pub async fn inscrire_po(&self, etab: Uuid, b: &PoInscriptionBody) -> Result<(), EntDbError> {
        // Champ piège rempli : un robot. Réponse normale, rien n'est écrit.
        if !b.site_web.trim().is_empty() {
            return Ok(());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = edition_ouverte_tx(&mut tx, etab)
            .await?
            .ok_or_else(introuvable)?;
        let s = saisie(b, e.max_personnes)?;
        if s.email.is_empty() {
            return Err(invalide("adresse e-mail requise"));
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("po:{}:{}", e.id, s.email))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let deja: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_po_visite WHERE etablissement_id = $1 AND edition_id = $2 AND lower(email) = $3
                AND origine = 'web' AND statut <> 'annule'",
        )
        .bind(etab)
        .bind(e.id)
        .bind(&s.email)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((id,)) = deja {
            prevenir_visiteur(&mut tx, etab, id, Avis::Confirmation).await?;
            return commit(tx).await;
        }
        if prendre_creneau_tx(&mut tx, etab, b.creneau_id, None, true).await? != e.id {
            return Err(introuvable());
        }
        // Le jour même, un créneau dont l'heure est passée n'est plus proposé à l'inscription.
        let (passe,): (bool,) = sqlx::query_as(
            "SELECT (e.jour + c.debut) AT TIME ZONE ent_accueil_fuseau($1) <= now()
               FROM ent_po_creneau c JOIN ent_po_edition e
                 ON e.etablissement_id = c.etablissement_id AND e.id = c.edition_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(b.creneau_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if passe {
            return Err(invalide("Ce créneau est passé, choisissez-en un autre."));
        }
        let id = inserer_visite(&mut tx, etab, e.id, b.creneau_id, &s, "web").await?;
        prevenir_visiteur(&mut tx, etab, id, Avis::Confirmation).await?;
        for d in &e.destinataires {
            mettre_en_file(
                &mut tx,
                etab,
                Message {
                    destinataire: d,
                    sujet: "Portes ouvertes : nouvelle inscription",
                    corps: format!(
                        "Une nouvelle inscription à « {} ». Le planning est dans ScolIA.\n",
                        e.titre
                    ),
                    ics: None,
                },
            )
            .await?;
        }
        commit(tx).await
    }

    pub async fn po_par_lien(&self, etab: Uuid, jeton: &str) -> Result<PoMaVisiteDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.objet_du_lien(&mut tx, etab, "visite", jeton).await?;
        #[derive(sqlx::FromRow)]
        struct V {
            edition_id: Uuid,
            titre: String,
            jour: NaiveDate,
            heure: String,
            cycle: String,
            adresse: String,
            telephone: String,
            statut: String,
            creneau_id: Uuid,
            avis_attendu: bool,
        }
        let v: V = sqlx::query_as(
            "SELECT v.edition_id, e.titre, e.jour, to_char(c.debut, 'HH24:MI') AS heure, c.cycle, e.adresse,
                    e.telephone, v.statut, v.creneau_id,
                    (v.statut <> 'annule' AND v.avis_le IS NULL
                     AND (v.avis_demande_le IS NOT NULL OR e.jour < ent_aujourdhui_etab($1))) AS avis_attendu
               FROM ent_po_visite v
               JOIN ent_po_edition e ON e.etablissement_id = v.etablissement_id AND e.id = v.edition_id
               JOIN ent_po_creneau c ON c.etablissement_id = v.etablissement_id AND c.id = v.creneau_id
              WHERE v.etablissement_id = $1 AND v.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let creneaux = publics(creneaux_tx(&mut tx, etab, v.edition_id).await?);
        let qr_svg = if v.statut == "annule" {
            None
        } else {
            qr_svg(&code_visite(id))
        };
        Ok(PoMaVisiteDto {
            titre: v.titre,
            jour: v.jour,
            heure: v.heure,
            cycle: v.cycle,
            adresse: v.adresse,
            telephone: v.telephone,
            statut: v.statut,
            creneau_id: v.creneau_id,
            avis_attendu: v.avis_attendu,
            creneaux,
            qr_svg,
        })
    }

    pub async fn annuler_po_par_lien(&self, etab: Uuid, jeton: &str) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.objet_du_lien(&mut tx, etab, "visite", jeton).await?;
        let n = sqlx::query(
            "UPDATE ent_po_visite SET statut = 'annule' WHERE etablissement_id = $1 AND id = $2 AND statut = 'inscrit'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("cette inscription ne peut plus être annulée"));
        }
        prevenir_visiteur(&mut tx, etab, id, Avis::Annulation).await?;
        commit(tx).await
    }

    pub async fn changer_po_par_lien(
        &self,
        etab: Uuid,
        jeton: &str,
        creneau: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self.objet_du_lien(&mut tx, etab, "visite", jeton).await?;
        let edition = prendre_creneau_tx(&mut tx, etab, creneau, Some(id), true).await?;
        // Le jour même, un créneau dont l'heure est passée n'est plus proposé au changement non plus.
        let (passe,): (bool,) = sqlx::query_as(
            "SELECT (e.jour + c.debut) AT TIME ZONE ent_accueil_fuseau($1) <= now()
               FROM ent_po_creneau c JOIN ent_po_edition e
                 ON e.etablissement_id = c.etablissement_id AND e.id = c.edition_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(creneau)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if passe {
            return Err(invalide("Ce créneau est passé, choisissez-en un autre."));
        }
        let n = sqlx::query(
            "UPDATE ent_po_visite v SET creneau_id = $3
              WHERE v.etablissement_id = $1 AND v.id = $2 AND v.edition_id = $4 AND v.statut = 'inscrit'
                AND EXISTS (SELECT 1 FROM ent_po_edition e WHERE e.etablissement_id = $1 AND e.id = $4
                              AND e.statut = 'ouverte' AND e.jour >= ent_aujourdhui_etab($1))",
        )
        .bind(etab)
        .bind(id)
        .bind(creneau)
        .bind(edition)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("cette inscription ne peut plus être modifiée"));
        }
        prevenir_visiteur(&mut tx, etab, id, Avis::Confirmation).await?;
        commit(tx).await
    }

    pub async fn donner_avis_po(&self, etab: Uuid, b: &PoAvisBody) -> Result<(), EntDbError> {
        if !(0..=10).contains(&b.note) {
            return Err(invalide("note de 0 à 10"));
        }
        let commentaire = texte(&b.commentaire, 2000, "commentaire trop long")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self
            .objet_du_lien(&mut tx, etab, "visite", &b.jeton)
            .await?;
        let n = sqlx::query(
            "UPDATE ent_po_visite v SET avis_note = $3, avis_commentaire = $4, avis_le = now()
              WHERE v.etablissement_id = $1 AND v.id = $2 AND v.avis_le IS NULL AND v.statut <> 'annule'
                AND (v.avis_demande_le IS NOT NULL OR EXISTS (SELECT 1 FROM ent_po_edition e
                      WHERE e.etablissement_id = $1 AND e.id = v.edition_id AND e.jour < ent_aujourdhui_etab($1)))",
        )
        .bind(etab)
        .bind(id)
        .bind(b.note)
        .bind(commentaire)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("avis déjà donné, ou pas encore attendu"));
        }
        commit(tx).await
    }

    // --------------------------------------------------------------- Gestion

    async fn po_edition_dto(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        e: &Edition,
    ) -> Result<PoEditionDto, EntDbError> {
        let (inscrits, venus, note): (i64, i64, Option<f64>) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE statut <> 'annule'), count(*) FILTER (WHERE statut = 'venu'),
                    avg(avis_note)::float8
               FROM ent_po_visite WHERE etablissement_id = $1 AND edition_id = $2",
        )
        .bind(etab)
        .bind(e.id)
        .fetch_one(conn)
        .await
        .map_err(db)?;
        Ok(PoEditionDto {
            id: e.id,
            statut: e.statut.clone(),
            reglages: e.reglages(),
            inscrits,
            venus,
            note_moyenne: note,
        })
    }

    pub async fn po_editions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PoEditionDto>, EntDbError> {
        self.po_exiger_jour_j(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Edition> = sqlx::query_as(&format!(
            "SELECT {COLS_ED} FROM ent_po_edition WHERE etablissement_id = $1 ORDER BY jour DESC LIMIT 50"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for e in &l {
            out.push(self.po_edition_dto(&mut tx, etab, e).await?);
        }
        Ok(out)
    }

    /// Crée (`id` absent) ou règle une édition ; une édition archivée ne change plus.
    pub async fn regler_po_edition_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Option<Uuid>,
        b: &PoEditionBody,
    ) -> Result<PoEditionDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let titre = texte(&b.titre, 160, "titre trop long")?;
        if titre.is_empty() {
            return Err(invalide("titre requis"));
        }
        let plan = texte(&b.plan_url, 500, "adresse du plan trop longue")?;
        if !plan.is_empty() && !plan.starts_with("https://") {
            return Err(invalide("le lien du plan doit commencer par https://"));
        }
        let max = if b.max_personnes == 0 {
            4
        } else {
            b.max_personnes
        };
        if !(1..=20).contains(&max) {
            return Err(invalide("de 1 à 20 personnes par inscription"));
        }
        if !(0..=60).contains(&b.conservation_mois) {
            return Err(invalide("conservation : de 1 à 60 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour_avant = match id {
            Some(i) => Some(edition_tx(&mut tx, etab, i).await?.jour),
            None => None,
        };
        let requete = match id {
            None => format!(
                "INSERT INTO ent_po_edition (id, etablissement_id, titre, jour, adresse, plan_url, telephone,
                     texte_accueil, destinataires, max_personnes, conservation_mois)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING {COLS_ED}"
            ),
            Some(_) => format!(
                "UPDATE ent_po_edition SET titre = $3, jour = $4, adresse = $5, plan_url = $6, telephone = $7,
                        texte_accueil = $8, destinataires = $9, max_personnes = $10, conservation_mois = $11
                  WHERE id = $1 AND etablissement_id = $2 AND statut <> 'archivee' RETURNING {COLS_ED}"
            ),
        };
        let e: Option<Edition> = sqlx::query_as(&requete)
            .bind(id.unwrap_or_else(Uuid::new_v4))
            .bind(etab)
            .bind(titre)
            .bind(b.jour)
            .bind(texte(&b.adresse, 400, "adresse trop longue")?)
            .bind(plan)
            .bind(texte(&b.telephone, 40, "téléphone trop long")?)
            .bind(texte(&b.texte_accueil, 2000, "texte d'accueil trop long")?)
            .bind(destinataires(&b.destinataires)?)
            .bind(max)
            .bind(match b.conservation_mois {
                0 => conservation_par_defaut(),
                m => m,
            })
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let e = e.ok_or_else(introuvable)?;
        // Date changée : chaque inscrit reçoit la nouvelle, sinon il viendrait le mauvais jour.
        if jour_avant.is_some_and(|j| j != e.jour) {
            let inscrits: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_po_visite WHERE etablissement_id = $1 AND edition_id = $2 AND statut = 'inscrit'",
            )
            .bind(etab)
            .bind(e.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (v,) in inscrits {
                prevenir_visiteur(&mut tx, etab, v, Avis::Confirmation).await?;
            }
        }
        let dto = self.po_edition_dto(&mut tx, etab, &e).await?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "portes_ouvertes_reglage",
            "Réglage d'une édition de portes ouvertes",
        )
        .await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Ouvre, ferme, repasse en brouillon ou archive (définitif).
    pub async fn statut_po_edition_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        statut: &str,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        if !matches!(statut, "brouillon" | "ouverte" | "close" | "archivee") {
            return Err(invalide("statut inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_po_edition SET statut = $3 WHERE etablissement_id = $1 AND id = $2 AND statut <> 'archivee'",
        )
        .bind(etab)
        .bind(id)
        .bind(statut)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("édition archivée ou introuvable"));
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "portes_ouvertes_statut",
            &format!("Portes ouvertes passées en « {statut} »"),
        )
        .await?;
        commit(tx).await
    }

    /// Grille des créneaux : de `de` à `a`, pas `duree_min`, des places par cycle. Rejouable : les places des
    /// créneaux déjà là sont mises à jour.
    pub async fn generer_po_creneaux_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        edition: Uuid,
        b: &PoGrilleBody,
    ) -> Result<usize, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let (de, a) = (heure(&b.de)?, heure(&b.a)?);
        if de >= a
            || !(5..=480).contains(&b.duree_min)
            || b.cycles.is_empty()
            || b.cycles.len() > 10
        {
            return Err(invalide("grille de créneaux incohérente"));
        }
        let pas = Duration::minutes(i64::from(b.duree_min));
        let mut heures = Vec::new();
        let mut h = de;
        while h < a && a - h >= pas {
            heures.push(h);
            h += pas;
        }
        if heures.is_empty() || heures.len() * b.cycles.len() > CRENEAUX_MAX {
            return Err(invalide("grille vide ou trop grande"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if edition_tx(&mut tx, etab, edition).await?.statut == "archivee" {
            return Err(invalide("édition archivée"));
        }
        let mut n = 0;
        for c in &b.cycles {
            let cycle = texte(&c.cycle, 60, "nom de cycle trop long")?;
            if cycle.is_empty() || !(0..=500).contains(&c.places) {
                return Err(invalide("cycle ou nombre de places invalide"));
            }
            for h in &heures {
                sqlx::query(
                    "INSERT INTO ent_po_creneau (id, etablissement_id, edition_id, cycle, debut, duree_min, places)
                     VALUES ($1,$2,$3,$4,$5,$6,$7)
                     ON CONFLICT (etablissement_id, edition_id, cycle, debut)
                     DO UPDATE SET duree_min = $6, places = $7",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(edition)
                .bind(&cycle)
                .bind(h)
                .bind(b.duree_min)
                .bind(c.places)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                n += 1;
            }
        }
        commit(tx).await?;
        Ok(n)
    }

    /// Retire un créneau sans visiteur (même annulé) ; sinon mettre ses places à zéro.
    pub async fn supprimer_po_creneau_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        creneau: Uuid,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_po_creneau c WHERE c.etablissement_id = $1 AND c.id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_po_visite v WHERE v.etablissement_id = $1 AND v.creneau_id = $2)",
        )
        .bind(etab)
        .bind(creneau)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("créneau introuvable ou déjà réservé"));
        }
        commit(tx).await
    }

    /// Planning du jour : par créneau et par cycle, visiteurs, places restantes et équipe.
    pub async fn po_planning_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        edition: Uuid,
    ) -> Result<PoPlanningDto, EntDbError> {
        self.po_exiger_jour_j(etab, actor, role).await?;
        // Les avis des familles ne regardent que ceux qui gèrent les inscriptions, pas l'accueil du jour.
        let voit_avis = self
            .ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await
            .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = edition_tx(&mut tx, etab, edition).await?;
        #[derive(sqlx::FromRow)]
        struct V {
            creneau_id: Uuid,
            id: Uuid,
            nom: String,
            prenom: String,
            email: String,
            telephone: String,
            nb_personnes: i32,
            niveau_enfant: String,
            origine: String,
            statut: String,
            avis_note: Option<i16>,
            avis_commentaire: Option<String>,
        }
        let visites: Vec<V> = sqlx::query_as(
            "SELECT creneau_id, id, nom, prenom, email, telephone, nb_personnes, niveau_enfant, origine, statut,
                    avis_note, avis_commentaire
               FROM ent_po_visite WHERE etablissement_id = $1 AND edition_id = $2 ORDER BY nom, prenom",
        )
        .bind(etab)
        .bind(edition)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let equipe: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(
            "SELECT a.creneau_id, a.id, a.role, a.nom FROM ent_po_affectation a
               JOIN ent_po_creneau c ON c.etablissement_id = a.etablissement_id AND c.id = a.creneau_id
              WHERE a.etablissement_id = $1 AND c.edition_id = $2 ORDER BY a.role, a.nom",
        )
        .bind(etab)
        .bind(edition)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut creneaux: Vec<PoCreneauPlanningDto> = creneaux_tx(&mut tx, etab, edition)
            .await?
            .into_iter()
            .map(
                |(id, cycle, heure, duree_min, places, pris)| PoCreneauPlanningDto {
                    id,
                    cycle,
                    heure,
                    duree_min,
                    places,
                    restantes: (i64::from(places) - pris).max(0),
                    visiteurs: Vec::new(),
                    equipe: Vec::new(),
                },
            )
            .collect();
        for v in visites {
            if let Some(c) = creneaux.iter_mut().find(|c| c.id == v.creneau_id) {
                c.visiteurs.push(PoVisiteurDto {
                    id: v.id,
                    nom: v.nom,
                    prenom: v.prenom,
                    email: v.email,
                    telephone: v.telephone,
                    nb_personnes: v.nb_personnes,
                    niveau_enfant: v.niveau_enfant,
                    origine: v.origine,
                    statut: v.statut,
                    avis_note: v.avis_note.filter(|_| voit_avis),
                    avis_commentaire: v.avis_commentaire.filter(|_| voit_avis),
                });
            }
        }
        for (creneau, id, role, nom) in equipe {
            if let Some(c) = creneaux.iter_mut().find(|c| c.id == creneau) {
                c.equipe.push(PoAffectationDto { id, role, nom });
            }
        }
        let edition = self.po_edition_dto(&mut tx, etab, &e).await?;
        Ok(PoPlanningDto { edition, creneaux })
    }

    /// Visiteur sans rendez-vous saisi à l'accueil : accepté au-delà des places, compté présent.
    pub async fn ajouter_po_accueil_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PoInscriptionBody,
    ) -> Result<(), EntDbError> {
        self.po_exiger_jour_j(etab, actor, role).await?;
        let s = saisie(b, 20)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let edition = prendre_creneau_tx(&mut tx, etab, b.creneau_id, None, false).await?;
        if edition_tx(&mut tx, etab, edition).await?.statut == "archivee" {
            return Err(invalide("édition archivée"));
        }
        inserer_visite(&mut tx, etab, edition, b.creneau_id, &s, "accueil").await?;
        commit(tx).await
    }

    /// Corrige ou déplace un visiteur (au-delà des places si l'équipe le décide) ; `prevenir` renvoie la confirmation.
    pub async fn modifier_po_visite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        visite: Uuid,
        b: &PoInscriptionBody,
    ) -> Result<(), EntDbError> {
        self.po_exiger_jour_j(etab, actor, role).await?;
        let s = saisie(b, 20)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let edition = prendre_creneau_tx(&mut tx, etab, b.creneau_id, Some(visite), false).await?;
        // Adresse corrigée : les liens partis à l'ancienne ne doivent plus rien ouvrir.
        sqlx::query(
            "DELETE FROM ent_accueil_public_jeton j USING ent_po_visite v
              WHERE j.etablissement_id = $1 AND j.objet = 'visite' AND j.objet_id = $2
                AND v.etablissement_id = j.etablissement_id AND v.id = j.objet_id AND lower(v.email) <> lower($3)",
        )
        .bind(etab)
        .bind(visite)
        .bind(&s.email)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_po_visite SET creneau_id = $3, nom = $4, prenom = $5, email = $6, telephone = $7,
                    nb_personnes = $8, niveau_enfant = $9
              WHERE etablissement_id = $1 AND id = $2 AND edition_id = $10",
        )
        .bind(etab)
        .bind(visite)
        .bind(b.creneau_id)
        .bind(&s.nom)
        .bind(&s.prenom)
        .bind(&s.email)
        .bind(&s.telephone)
        .bind(s.nb)
        .bind(&s.niveau)
        .bind(edition)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        if b.prevenir {
            prevenir_visiteur(&mut tx, etab, visite, Avis::Confirmation).await?;
        }
        commit(tx).await
    }

    /// `venu`, `inscrit` (pointage retiré), `annuler` (le visiteur est prévenu) ou `renvoyer` la confirmation.
    pub async fn agir_po_visite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        visite: Uuid,
        action: &str,
    ) -> Result<(), EntDbError> {
        self.po_exiger_jour_j(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let statut: Option<(String,)> = sqlx::query_as(
            "SELECT statut FROM ent_po_visite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(visite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let statut = statut.ok_or_else(introuvable)?.0;
        if statut == "annule" {
            return Err(invalide("inscription annulée"));
        }
        let (nouveau, avis) = match action {
            "venu" => (Some("venu"), None),
            "inscrit" => (Some("inscrit"), None),
            "annuler" => (Some("annule"), Some(Avis::Annulation)),
            "renvoyer" => (None, Some(Avis::Confirmation)),
            _ => return Err(invalide("action inconnue")),
        };
        if let Some(n) = nouveau {
            sqlx::query(
                "UPDATE ent_po_visite SET statut = $3, venu_le = CASE WHEN $3 = 'venu' THEN now() END
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(visite)
            .bind(n)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if let Some(a) = avis {
            prevenir_visiteur(&mut tx, etab, visite, a).await?;
        }
        commit(tx).await
    }

    pub async fn affecter_po_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        creneau: Uuid,
        b: &PoAffectationBody,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let nom = texte(&b.nom, 120, "nom trop long")?;
        if nom.is_empty() || !matches!(b.role.as_str(), "ambassadeur" | "professeur" | "personnel")
        {
            return Err(invalide("nom et rôle requis"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        prendre_creneau_tx(&mut tx, etab, creneau, None, false).await?;
        sqlx::query(
            "INSERT INTO ent_po_affectation (id, etablissement_id, creneau_id, role, nom) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, creneau_id, role, nom) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(creneau)
        .bind(&b.role)
        .bind(nom)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await
    }

    pub async fn retirer_po_affectation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n =
            sqlx::query("DELETE FROM ent_po_affectation WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        commit(tx).await
    }

    /// Demande d'avis aux venus, aux absents ou à tous ; une fois par adresse.
    pub async fn demander_avis_po_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        edition: Uuid,
        cible: &str,
    ) -> Result<usize, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let statut = match cible {
            "venus" => Some("venu"),
            "absents" => Some("inscrit"),
            "tous" => None,
            _ => return Err(invalide("choisissez : venus, absents ou tous")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = edition_tx(&mut tx, etab, edition).await?;
        let (passee,): (bool,) = sqlx::query_as("SELECT $2::date <= ent_aujourdhui_etab($1)")
            .bind(etab)
            .bind(e.jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !passee {
            return Err(invalide("la journée n'a pas encore eu lieu"));
        }
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT ON (lower(email)) id FROM ent_po_visite v
              WHERE etablissement_id = $1 AND edition_id = $2 AND email <> '' AND statut <> 'annule'
                AND ($3::text IS NULL OR statut = $3)
                AND NOT EXISTS (SELECT 1 FROM ent_po_visite w WHERE w.etablissement_id = $1 AND w.edition_id = $2
                                  AND lower(w.email) = lower(v.email) AND w.avis_demande_le IS NOT NULL)
              ORDER BY lower(email), cree_le",
        )
        .bind(etab)
        .bind(edition)
        .bind(statut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id,) in &ids {
            sqlx::query("UPDATE ent_po_visite SET avis_demande_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            prevenir_visiteur(&mut tx, etab, *id, Avis::Questionnaire).await?;
        }
        commit(tx).await?;
        Ok(ids.len())
    }

    /// Nouvelle édition (brouillon) avec les mêmes réglages et les mêmes créneaux.
    pub async fn reconduire_po_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        edition: Uuid,
        b: &PoReconduireBody,
    ) -> Result<PoEditionDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let titre = texte(&b.titre, 160, "titre trop long")?;
        if titre.is_empty() {
            return Err(invalide("titre requis"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        edition_tx(&mut tx, etab, edition).await?;
        let nouvelle: Edition = sqlx::query_as(&format!(
            "INSERT INTO ent_po_edition (id, etablissement_id, titre, jour, adresse, plan_url, telephone,
                 texte_accueil, destinataires, max_personnes, conservation_mois)
             SELECT $3, etablissement_id, $4, $5, adresse, plan_url, telephone, texte_accueil, destinataires,
                    max_personnes, conservation_mois
               FROM ent_po_edition WHERE etablissement_id = $1 AND id = $2
             RETURNING {COLS_ED}"
        ))
        .bind(etab)
        .bind(edition)
        .bind(Uuid::new_v4())
        .bind(titre)
        .bind(b.jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_po_creneau (id, etablissement_id, edition_id, cycle, debut, duree_min, places)
             SELECT gen_random_uuid(), etablissement_id, $3, cycle, debut, duree_min, places
               FROM ent_po_creneau WHERE etablissement_id = $1 AND edition_id = $2",
        )
        .bind(etab)
        .bind(edition)
        .bind(nouvelle.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let dto = self.po_edition_dto(&mut tx, etab, &nouvelle).await?;
        commit(tx).await?;
        Ok(dto)
    }

    /// Planning imprimable (PDF).
    pub async fn po_planning_pdf_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        edition: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let p = self
            .po_planning_for_actor(etab, actor, role, edition)
            .await?;
        let mut lignes = Vec::new();
        for c in &p.creneaux {
            lignes.push(format!(
                "{} — {} ({} place(s) libre(s) sur {})",
                c.heure, c.cycle, c.restantes, c.places
            ));
            for a in &c.equipe {
                lignes.push(format!("    Équipe : {} ({})", a.nom, a.role));
            }
            for v in c.visiteurs.iter().filter(|v| v.statut != "annule") {
                lignes.push(format!(
                    "    [ ] {} {} — {} pers. {}",
                    v.nom, v.prenom, v.nb_personnes, v.telephone
                ));
            }
            lignes.push(String::new());
        }
        Ok(ent_pdf::rendre_lignes(
            ent_pdf::Meta::default(),
            &format!("{} — {}", p.edition.reglages.titre, p.edition.reglages.jour),
            &lignes,
        ))
    }

    /// Export tableur (CSV `;`, lisible par Excel) : créneaux, visiteurs, avis.
    pub async fn po_export_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        edition: Uuid,
    ) -> Result<String, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "portes_ouvertes_export",
            "Export CSV des visiteurs des portes ouvertes",
        )
        .await?;
        commit(tx).await?;
        let p = self
            .po_planning_for_actor(etab, actor, role, edition)
            .await?;
        let mut s = String::from("\u{feff}Créneaux\nheure;cycle;places;libres;équipe\n");
        for c in &p.creneaux {
            let equipe = c
                .equipe
                .iter()
                .map(|a| a.nom.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            s += &ligne_csv(&[
                &c.heure,
                &c.cycle,
                &c.places.to_string(),
                &c.restantes.to_string(),
                &equipe,
            ]);
        }
        s += "\nVisiteurs\nheure;cycle;nom;prénom;courriel;téléphone;personnes;niveau;origine;statut\n";
        for c in &p.creneaux {
            for v in &c.visiteurs {
                s += &ligne_csv(&[
                    &c.heure,
                    &c.cycle,
                    &v.nom,
                    &v.prenom,
                    &v.email,
                    &v.telephone,
                    &v.nb_personnes.to_string(),
                    &v.niveau_enfant,
                    &v.origine,
                    &v.statut,
                ]);
            }
        }
        s += "\nAvis\nnote;commentaire\n";
        for v in p.creneaux.iter().flat_map(|c| &c.visiteurs) {
            if let Some(n) = v.avis_note {
                s += &ligne_csv(&[&n.to_string(), v.avis_commentaire.as_deref().unwrap_or("")]);
            }
        }
        Ok(s)
    }
}

/// Une ligne CSV ; une saisie publique ne doit pas devenir une formule dans le tableur.
pub(crate) fn ligne_csv(champs: &[&str]) -> String {
    let mut l = champs
        .iter()
        .map(|c| {
            let c = if c.starts_with(['=', '+', '-', '@', '\t', '\r']) {
                format!("'{c}")
            } else {
                (*c).to_string()
            };
            format!("\"{}\"", c.replace('"', "\"\""))
        })
        .collect::<Vec<_>>()
        .join(";");
    l.push('\n');
    l
}

#[cfg(test)]
mod tests {
    #[test]
    fn une_saisie_publique_ne_devient_pas_une_formule() {
        let l = super::ligne_csv(&["=HYPERLINK(\"x\")", "a;b"]);
        assert_eq!(l, "\"'=HYPERLINK(\"\"x\"\")\";\"a;b\"\n");
    }
}
