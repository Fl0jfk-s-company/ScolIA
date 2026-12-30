//! Invitations à un événement : page publique (réponse sans compte, avec un lien personnel expirant et
//! révocable dont seule l'empreinte est gardée) et gestion par l'équipe (`agenda.evenements.publier` ou `inscriptions.gerer`). La durée de conservation est réglée
//! par événement ; la purge est faite avec celle des rendez-vous et portes ouvertes.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{generate_reset_token, hash_token, Action};
use ent_types::invitations::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accueil_public::{invitation_ics, mettre_en_file, tracer, Message};
use crate::inscriptions::{commit, db, invalide, normaliser_email};
use crate::inscriptions_reactions::base_publique;
use crate::portes_ouvertes::ligne_csv;
use crate::rdv_inscription::{destinataires, texte};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const INVITES_MAX: i64 = 5000;
const LIEN_REQUIS: &str =
    "cette invitation est personnelle : répondez avec le lien reçu, ou demandez-le à nouveau";

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn conflit(message: &'static str) -> EntDbError {
    EntDbError::Refus(crate::RefusMetier::Conflit, message)
}

#[derive(sqlx::FromRow, Clone)]
struct Evenement {
    id: Uuid,
    slug: String,
    statut: String,
    titre: String,
    introduction: String,
    theme: String,
    lieu: String,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
    cloture_le: Option<DateTime<Utc>>,
    places_max: Option<i32>,
    personnes_max: i32,
    liste_obligatoire: bool,
    destinataires: Vec<String>,
    conservation_mois: i32,
    invites: i64,
    oui: i64,
    non: i64,
    personnes: i64,
}

const SELECTION: &str = "SELECT e.id, e.slug, e.statut, e.titre, e.introduction, e.theme, e.lieu, e.debut, e.fin,
        e.cloture_le, e.places_max, e.personnes_max, e.liste_obligatoire, e.destinataires, e.conservation_mois,
        (SELECT count(*) FROM ent_inv_invite i
          WHERE i.etablissement_id = e.etablissement_id AND i.evenement_id = e.id) AS invites,
        (SELECT count(*) FROM ent_inv_reponse r
          WHERE r.etablissement_id = e.etablissement_id AND r.evenement_id = e.id AND r.presence) AS oui,
        (SELECT count(*) FROM ent_inv_reponse r
          WHERE r.etablissement_id = e.etablissement_id AND r.evenement_id = e.id AND NOT r.presence) AS non,
        (SELECT coalesce(sum(r.personnes), 0)::bigint FROM ent_inv_reponse r
          WHERE r.etablissement_id = e.etablissement_id AND r.evenement_id = e.id) AS personnes
   FROM ent_inv_evenement e WHERE e.etablissement_id = $1";

impl Evenement {
    fn reglages(&self) -> InvEvenementBody {
        InvEvenementBody {
            titre: self.titre.clone(),
            introduction: self.introduction.clone(),
            theme: self.theme.clone(),
            lieu: self.lieu.clone(),
            debut: self.debut,
            fin: self.fin,
            cloture_le: self.cloture_le,
            places_max: self.places_max,
            personnes_max: self.personnes_max,
            liste_obligatoire: self.liste_obligatoire,
            destinataires: self.destinataires.clone(),
            conservation_mois: self.conservation_mois,
        }
    }

    fn dto(&self) -> InvEvenementDto {
        InvEvenementDto {
            id: self.id,
            slug: self.slug.clone(),
            statut: self.statut.clone(),
            reglages: self.reglages(),
            invites: self.invites,
            oui: self.oui,
            non: self.non,
            personnes: self.personnes,
        }
    }

    fn ouvert(&self, maintenant: DateTime<Utc>) -> bool {
        self.statut == "publie"
            && self.fin > maintenant
            && self.cloture_le.is_none_or(|c| c > maintenant)
    }

    fn complet(&self) -> bool {
        self.places_max
            .is_some_and(|m| self.personnes >= i64::from(m))
    }
}

async fn par_id(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Evenement, EntDbError> {
    sqlx::query_as(&format!("{SELECTION} AND e.id = $2"))
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Événement visible du public (un brouillon n'existe pas pour lui).
async fn par_slug(
    conn: &mut PgConnection,
    etab: Uuid,
    slug: &str,
) -> Result<Evenement, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECTION} AND e.slug = $2 AND e.statut <> 'brouillon'"
    ))
    .bind(etab)
    .bind(slug)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

fn controler(b: &InvEvenementBody) -> Result<InvEvenementBody, EntDbError> {
    let mut s = b.clone();
    s.titre = texte(&b.titre, 160, "titre trop long")?;
    if s.titre.is_empty() {
        return Err(invalide("titre requis"));
    }
    s.introduction = texte(&b.introduction.replace('\r', ""), 4000, "texte trop long")?;
    s.lieu = texte(&b.lieu, 200, "lieu trop long")?;
    if s.theme.is_empty() {
        s.theme = "neutre".into();
    }
    if !matches!(s.theme.as_str(), "neutre" | "remise_diplome") {
        return Err(invalide("présentation inconnue"));
    }
    if s.fin <= s.debut {
        return Err(invalide("la fin doit suivre le début"));
    }
    if s.places_max.is_some_and(|m| m < 1) {
        return Err(invalide("nombre de places : au moins une"));
    }
    if !(1..=20).contains(&s.personnes_max) {
        return Err(invalide("personnes par réponse : de 1 à 20"));
    }
    if !(1..=60).contains(&s.conservation_mois) {
        return Err(invalide("conservation : de 1 à 60 mois"));
    }
    s.destinataires = destinataires(&b.destinataires)?;
    Ok(s)
}

fn nouveau_slug(titre: &str, id: Uuid) -> String {
    let base: String = ent_types::evaluations_v6::normaliser(titre)
        .split_whitespace()
        .filter(|m| m.chars().all(|c| c.is_ascii_alphanumeric()))
        .take(6)
        .collect::<Vec<_>>()
        .join("-");
    let suffixe = &id.simple().to_string()[..8];
    if base.is_empty() {
        suffixe.to_string()
    } else {
        format!("{base}-{suffixe}")
    }
}

/// Prénom et nom saisis (équipe, liste libre).
fn nom_saisi(prenom: &str, nom: &str) -> Result<(String, String), EntDbError> {
    let prenom = texte(prenom, 80, "prénom trop long")?;
    let nom = texte(nom, 80, "nom trop long")?;
    if prenom.is_empty() || nom.is_empty() {
        return Err(invalide("prénom et nom requis"));
    }
    Ok((prenom, nom))
}

async fn invites_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
) -> Result<Vec<(Uuid, String, String, Option<NaiveDate>)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, prenom, nom, naissance FROM ent_inv_invite WHERE etablissement_id = $1 AND evenement_id = $2",
    )
    .bind(etab)
    .bind(evenement)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// (invité, élève) des invités venus de la base des élèves.
async fn invites_lies(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
) -> Result<Vec<(Uuid, Uuid)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, eleve_id FROM ent_inv_invite
          WHERE etablissement_id = $1 AND evenement_id = $2 AND eleve_id IS NOT NULL",
    )
    .bind(etab)
    .bind(evenement)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Élèves protégés parmi `ids`, lus sur la connexion de l'appelant : pas de seconde connexion sous le verrou.
async fn eleves_proteges_conn(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<std::collections::HashSet<Uuid>, EntDbError> {
    let l: Vec<Uuid> = sqlx::query_scalar(
        "SELECT e.id FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.id = ANY($2) AND ent_eleve_confidentiel($1, e.id)",
    )
    .bind(etab)
    .bind(ids)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

/// Ce prénom et ce nom sont-ils ceux de l'un de ces invités (masquage des élèves protégés) ?
fn porte_le_nom(
    invites: &[(Uuid, String, String, Option<NaiveDate>)],
    prenom: &str,
    nom: &str,
) -> bool {
    invites
        .iter()
        .any(|i| meme_nom((&i.1, &i.2), (prenom, nom)))
}

/// Les réponses et la capacité se décident une par une.
async fn verrouiller(conn: &mut PgConnection, evenement: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
        .bind(format!("inv:{evenement}"))
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// L'invité désigné par un lien valide ; un élève protégé est traité comme un lien inconnu (E7).
async fn invite_du_lien(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
    jeton: &str,
) -> Result<(Uuid, String, String), EntDbError> {
    if jeton.is_empty() || jeton.len() > 256 {
        return Err(introuvable());
    }
    sqlx::query_as(
        "SELECT i.id, i.prenom, i.nom FROM ent_inv_invite i
          WHERE i.etablissement_id = $1 AND i.evenement_id = $2 AND i.lien_hash = $3 AND i.lien_expire_le > now()
            AND (i.eleve_id IS NULL OR NOT ent_eleve_confidentiel(i.etablissement_id, i.eleve_id))",
    )
    .bind(etab)
    .bind(evenement)
    .bind(hash_token(jeton))
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

struct Contact {
    invite: Uuid,
    repondu: bool,
    adresses: Vec<String>,
}

/// Où joindre chaque invité : l'adresse saisie, ou pour un élève celles des responsables ayant l'autorité
/// parentale. Les élèves protégés ne sont pas contactés.
async fn contacts(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
) -> Result<Vec<Contact>, EntDbError> {
    let l: Vec<(Uuid, bool, Vec<String>)> = sqlx::query_as(
        "SELECT i.id,
                EXISTS (SELECT 1 FROM ent_inv_reponse r WHERE r.etablissement_id = i.etablissement_id
                           AND r.evenement_id = i.evenement_id AND r.invite_id = i.id),
                CASE WHEN i.eleve_id IS NULL THEN array_remove(ARRAY[nullif(btrim(i.email), '')], NULL)
                     ELSE ARRAY(SELECT DISTINCT u.email FROM ent_eleve_lien_annonces_sollicitable l
                                  JOIN ent_membership m ON m.user_id = l.user_id
                                                       AND m.etablissement_id = l.etablissement_id
                                  JOIN ent_user u ON u.id = l.user_id
                                 WHERE l.etablissement_id = i.etablissement_id AND l.eleve_id = i.eleve_id
                                   AND l.autorite_parentale AND m.role = 'parent' AND u.email LIKE '%@%')
                END
           FROM ent_inv_invite i
          WHERE i.etablissement_id = $1 AND i.evenement_id = $2
            AND (i.eleve_id IS NULL OR NOT ent_eleve_confidentiel(i.etablissement_id, i.eleve_id))",
    )
    .bind(etab)
    .bind(evenement)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(invite, repondu, adresses)| Contact {
            invite,
            repondu,
            adresses,
        })
        .collect())
}

/// Remplace le lien de l'invité ; il vaut jusqu'à la fin de l'événement. Le jeton est dans le fragment (`#`) :
/// il ne part ni dans les journaux du serveur ni dans l'en-tête Referer.
async fn poser_lien(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &Evenement,
    invite: Uuid,
) -> Result<String, EntDbError> {
    let (brut, empreinte) = generate_reset_token();
    sqlx::query(
        "UPDATE ent_inv_invite SET lien_hash = $3, lien_expire_le = $4 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(invite)
    .bind(empreinte)
    .bind(e.fin)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(format!(
        "{}/web/evenement/{}#lien={brut}",
        base_publique().trim_end_matches('/'),
        e.slug
    ))
}

async fn envoyer_lien(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &Evenement,
    invite: Uuid,
    adresses: &[String],
) -> Result<(), EntDbError> {
    let lien = poser_lien(conn, etab, e, invite).await?;
    for a in adresses {
        // Aucun nom dans le courriel : une adresse saisie à la main n'est pas vérifiée.
        mettre_en_file(
            conn,
            etab,
            Message {
                destinataire: a,
                sujet: &format!("Votre invitation : {}", e.titre),
                corps: format!(
                    "Bonjour,\n\nVous êtes invité : {}\nLe {}\n{}\n\nRépondre avec votre lien personnel (ne le \
                     transférez pas) : {lien}\n",
                    e.titre,
                    date_fr(e.debut),
                    e.lieu
                ),
                ics: None,
            },
        )
        .await?;
    }
    Ok(())
}

struct Ecriture<'a> {
    invite_id: Option<Uuid>,
    prenom: &'a str,
    nom: &'a str,
    email: &'a str,
    presence: bool,
    personnes: i32,
    origine: &'a str,
}

/// Enregistre la réponse (nouvelle, ou celle désignée par `existante`), dans la limite des places.
async fn ecrire_reponse(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &Evenement,
    existante: Option<(Uuid, i32)>,
    r: Ecriture<'_>,
) -> Result<(), EntDbError> {
    let personnes = if r.presence {
        if !(1..=e.personnes_max).contains(&r.personnes) {
            return Err(invalide("nombre de personnes non autorisé"));
        }
        r.personnes
    } else {
        0
    };
    let deja = existante.map_or(0, |x| x.1);
    // Une réponse qui ne demande pas plus de places qu'avant passe toujours.
    if personnes > deja
        && e.places_max
            .is_some_and(|m| e.personnes - i64::from(deja) + i64::from(personnes) > i64::from(m))
    {
        return Err(conflit("il ne reste pas assez de places"));
    }
    match existante {
        Some((id, _)) => {
            sqlx::query(
                "UPDATE ent_inv_reponse SET presence = $3, personnes = $4, origine = $5, email = $6,
                        modifie_le = now() WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(r.presence)
            .bind(personnes)
            .bind(r.origine)
            .bind(r.email)
            .execute(conn)
            .await
            .map_err(db)?;
        }
        None => {
            sqlx::query(
                "INSERT INTO ent_inv_reponse (id, etablissement_id, evenement_id, invite_id, prenom, nom, email,
                        presence, personnes, origine) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(e.id)
            .bind(r.invite_id)
            .bind(r.prenom)
            .bind(r.nom)
            .bind(r.email)
            .bind(r.presence)
            .bind(personnes)
            .bind(r.origine)
            .execute(conn)
            .await
            .map_err(db)?;
        }
    }
    Ok(())
}

async fn reponse_existante(
    conn: &mut PgConnection,
    etab: Uuid,
    evenement: Uuid,
    invite: Option<Uuid>,
    email: &str,
    prenom: &str,
    nom: &str,
) -> Result<Option<(Uuid, i32, String)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, personnes, email FROM ent_inv_reponse
          WHERE etablissement_id = $1 AND evenement_id = $2
            AND CASE WHEN $3::uuid IS NOT NULL THEN invite_id = $3
                     ELSE invite_id IS NULL AND email = $4 AND lower(prenom) = lower($5) AND lower(nom) = lower($6) END
          LIMIT 1",
    )
    .bind(etab)
    .bind(evenement)
    .bind(invite)
    .bind(email)
    .bind(prenom)
    .bind(nom)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

fn date_fr(t: DateTime<Utc>) -> String {
    crate::assiduite::heure_paris(t)
        .format("%d/%m/%Y à %H:%M")
        .to_string()
}

impl PgEnt {
    async fn inv_exiger(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .ins_peut(etab, actor, role, Action::AgendaEvenementsPublier)
            .await?
        {
            return Ok(());
        }
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await
    }

    /// Invités d'un événement que cet acteur ne doit pas voir (élèves protégés dont il est un tiers).
    async fn inv_caches(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        evenement: Uuid,
    ) -> Result<std::collections::HashSet<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lies = invites_lies(&mut tx, etab, evenement).await?;
        commit(tx).await?;
        let ids: Vec<Uuid> = lies.iter().map(|x| x.1).collect();
        let caches = self.eleves_caches_au_tiers(etab, actor, role, &ids).await?;
        Ok(lies
            .into_iter()
            .filter(|l| caches.contains(&l.1))
            .map(|l| l.0)
            .collect())
    }

    // -- Public ----------------------------------------------------------------

    pub async fn inv_publique(&self, etab: Uuid, slug: &str) -> Result<InvPubliqueDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = par_slug(&mut tx, etab, slug).await?;
        commit(tx).await?;
        Ok(InvPubliqueDto {
            ouvert: e.ouvert(Utc::now()),
            complet: e.complet(),
            titre: e.titre,
            introduction: e.introduction,
            theme: e.theme,
            lieu: e.lieu,
            debut: e.debut,
            fin: e.fin,
            cloture_le: e.cloture_le,
            personnes_max: e.personnes_max,
            liste_obligatoire: e.liste_obligatoire,
        })
    }

    /// Réponse publique. Avec un lien personnel : l'invité désigné. Sans lien : réponse libre, seulement si la
    /// liste n'est pas obligatoire, jamais rattachée à un invité.
    pub async fn inv_repondre(
        &self,
        etab: Uuid,
        slug: &str,
        b: &InvRepondreBody,
    ) -> Result<(), EntDbError> {
        // Champ piège rempli : un robot. Réponse normale, rien n'est écrit.
        if !b.site_web.trim().is_empty() {
            return Ok(());
        }
        let email = normaliser_email(&b.email)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = par_slug(&mut tx, etab, slug).await?.id;
        verrouiller(&mut tx, id).await?;
        let e = par_id(&mut tx, etab, id).await?;
        if !e.ouvert(Utc::now()) {
            return Err(conflit("les réponses sont closes"));
        }
        if b.presence && !(1..=e.personnes_max).contains(&b.personnes) {
            return Err(invalide("nombre de personnes non autorisé"));
        }
        let jeton = b.jeton.as_deref().map(str::trim).filter(|j| !j.is_empty());
        let (invite, prenom, nom) = match jeton {
            Some(j) => {
                let (i, prenom, nom) = invite_du_lien(&mut tx, etab, e.id, j).await?;
                (Some(i), prenom, nom)
            }
            None if e.liste_obligatoire => return Err(invalide(LIEN_REQUIS)),
            None => {
                let (prenom, nom) = nom_saisi(&b.prenom, &b.nom)?;
                (None, prenom, nom)
            }
        };
        let invites = invites_tx(&mut tx, etab, e.id).await?;
        let lies = invites_lies(&mut tx, etab, e.id).await?;
        let ids: Vec<Uuid> = lies.iter().map(|x| x.1).collect();
        let proteges = eleves_proteges_conn(&mut tx, etab, &ids).await?;
        let caches: Vec<_> = invites
            .into_iter()
            .filter(|i| lies.iter().any(|l| l.0 == i.0 && proteges.contains(&l.1)))
            .collect();
        let existante =
            reponse_existante(&mut tx, etab, e.id, invite, &email, &prenom, &nom).await?;
        // Le porteur du lien est l'invité : il peut changer d'adresse.
        if invite.is_none() && existante.as_ref().is_some_and(|x| x.2 != email) {
            return Err(conflit(
                "une réponse est déjà enregistrée ; pour la modifier, utilisez la même adresse ou contactez \
                 l'établissement",
            ));
        }
        ecrire_reponse(
            &mut tx,
            etab,
            &e,
            existante.map(|x| (x.0, x.1)),
            Ecriture {
                invite_id: invite,
                prenom: &prenom,
                nom: &nom,
                email: &email,
                presence: b.presence,
                personnes: b.personnes,
                origine: "web",
            },
        )
        .await?;
        let reponse = if b.presence {
            format!("Vous serez présent ({} personne(s)).", b.personnes)
        } else {
            "Vous ne pourrez pas venir.".to_string()
        };
        let modifier = if invite.is_some() {
            "Pour la modifier, répondez de nouveau avec votre lien personnel."
        } else {
            "Pour la modifier, répondez de nouveau sur la page de l'invitation avec cette adresse."
        };
        // Le courriel ne reprend aucun nom : l'adresse saisie n'est pas vérifiée.
        mettre_en_file(
            &mut tx,
            etab,
            Message {
                destinataire: &email,
                sujet: &format!("Votre réponse : {}", e.titre),
                corps: format!(
                    "Bonjour,\n\nVotre réponse est enregistrée. {reponse}\n\n{}\nLe {}\n{}\n\n{modifier}",
                    e.titre,
                    date_fr(e.debut),
                    e.lieu
                ),
                ics: b
                    .presence
                    .then(|| invitation_ics(e.id, e.debut, e.fin, &e.titre, &e.lieu)),
            },
        )
        .await?;
        for d in &e.destinataires {
            mettre_en_file(
                &mut tx,
                etab,
                Message {
                    destinataire: d,
                    sujet: &format!("Réponse à l'invitation : {}", e.titre),
                    // Le nom d'un élève protégé ne part pas par courriel.
                    corps: if porte_le_nom(&caches, &prenom, &nom) {
                        format!("Nouvelle réponse : {reponse}")
                    } else {
                        format!("{prenom} {nom} : {reponse}")
                    },
                    ics: None,
                },
            )
            .await?;
        }
        commit(tx).await
    }

    /// Ce que voit le porteur d'un lien personnel.
    pub async fn inv_lien_consulter(
        &self,
        etab: Uuid,
        slug: &str,
        jeton: &str,
    ) -> Result<InvLienDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = par_slug(&mut tx, etab, slug).await?;
        let (invite, prenom, nom) = invite_du_lien(&mut tx, etab, e.id, jeton.trim()).await?;
        // Adresse proposée d'un invité extérieur : celle où le lien a été envoyé.
        let connue: Option<String> = sqlx::query_scalar(
            "SELECT email FROM ent_inv_invite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(invite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let r: Option<(bool, i32, String)> = sqlx::query_as(
            "SELECT presence, personnes, email FROM ent_inv_reponse
              WHERE etablissement_id = $1 AND evenement_id = $2 AND invite_id = $3",
        )
        .bind(etab)
        .bind(e.id)
        .bind(invite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(InvLienDto {
            prenom,
            nom,
            presence: r.as_ref().map(|r| r.0),
            personnes: r.as_ref().map_or(1, |r| r.1),
            email: r.map(|r| r.2).or(connue).unwrap_or_default(),
        })
    }

    /// Renvoie leur lien aux invités joignables à cette adresse. Ne dit jamais si l'adresse est connue.
    pub async fn inv_lien_renvoyer(
        &self,
        etab: Uuid,
        slug: &str,
        email: &str,
    ) -> Result<(), EntDbError> {
        let email = normaliser_email(email)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = par_slug(&mut tx, etab, slug).await?.id;
        verrouiller(&mut tx, id).await?;
        let e = par_id(&mut tx, etab, id).await?;
        if e.ouvert(Utc::now()) {
            for c in contacts(&mut tx, etab, e.id).await? {
                if c.adresses.iter().any(|a| a.eq_ignore_ascii_case(&email)) {
                    // Le nouveau lien remplace l'ancien : l'autre responsable le reçoit aussi, sinon le sien
                    // cesserait de valoir sans qu'il le sache.
                    envoyer_lien(&mut tx, etab, &e, c.invite, &c.adresses).await?;
                }
            }
        }
        commit(tx).await
    }

    // -- Équipe ----------------------------------------------------------------

    /// Envoie leur lien personnel aux invités sans réponse. Rend (envoyés, sans adresse).
    pub async fn inv_envoyer_liens(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(u64, u64), EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let caches = self.inv_caches(etab, actor, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        let e = par_id(&mut tx, etab, id).await?;
        if !e.ouvert(Utc::now()) {
            return Err(conflit("publiez la page avant d'envoyer les liens"));
        }
        let (mut envoyes, mut sans_adresse) = (0, 0);
        for c in contacts(&mut tx, etab, e.id).await? {
            if c.repondu || caches.contains(&c.invite) {
                continue;
            }
            if c.adresses.is_empty() {
                sans_adresse += 1;
            } else {
                envoyer_lien(&mut tx, etab, &e, c.invite, &c.adresses).await?;
                envoyes += 1;
            }
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_liens",
            "Liens personnels envoyés",
        )
        .await?;
        commit(tx).await?;
        Ok((envoyes, sans_adresse))
    }

    /// Nouveau lien à remettre à la main ; le précédent cesse de valoir.
    pub async fn inv_lien_creer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        invite: Uuid,
    ) -> Result<String, EntDbError> {
        let evenement = self.inv_invite_visible(etab, actor, role, invite).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = par_id(&mut tx, etab, evenement).await?;
        if e.fin <= Utc::now() {
            return Err(conflit("l'événement est passé"));
        }
        let lien = poser_lien(&mut tx, etab, &e, invite).await?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_lien",
            "Lien personnel créé",
        )
        .await?;
        commit(tx).await?;
        Ok(lien)
    }

    pub async fn inv_lien_annuler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        invite: Uuid,
    ) -> Result<(), EntDbError> {
        self.inv_invite_visible(etab, actor, role, invite).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_inv_invite SET lien_hash = NULL, lien_expire_le = NULL
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(invite)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_lien_annuler",
            "Lien personnel annulé",
        )
        .await?;
        commit(tx).await
    }

    /// L'événement d'un invité que cet acteur a le droit de voir.
    async fn inv_invite_visible(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        invite: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let evenement: Option<Uuid> = sqlx::query_scalar(
            "SELECT evenement_id FROM ent_inv_invite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(invite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        let evenement = evenement.ok_or_else(introuvable)?;
        if self
            .inv_caches(etab, actor, role, evenement)
            .await?
            .contains(&invite)
        {
            return Err(introuvable());
        }
        Ok(evenement)
    }

    pub async fn inv_liste(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<InvEvenementDto>, EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Evenement> = sqlx::query_as(&format!("{SELECTION} ORDER BY e.debut DESC"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        commit(tx).await?;
        Ok(l.iter().map(Evenement::dto).collect())
    }

    pub async fn inv_creer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &InvEvenementBody,
    ) -> Result<Uuid, EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let s = controler(b)?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_inv_evenement (id, etablissement_id, slug, titre, introduction, theme, lieu, debut, fin,
                    cloture_le, places_max, personnes_max, liste_obligatoire, destinataires, conservation_mois,
                    cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16)",
        )
        .bind(id)
        .bind(etab)
        .bind(nouveau_slug(&s.titre, id))
        .bind(&s.titre)
        .bind(&s.introduction)
        .bind(&s.theme)
        .bind(&s.lieu)
        .bind(s.debut)
        .bind(s.fin)
        .bind(s.cloture_le)
        .bind(s.places_max)
        .bind(s.personnes_max)
        .bind(s.liste_obligatoire)
        .bind(&s.destinataires)
        .bind(s.conservation_mois)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_creer",
            "Invitation à un événement créée",
        )
        .await?;
        commit(tx).await?;
        Ok(id)
    }

    pub async fn inv_modifier(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &InvEvenementBody,
    ) -> Result<(), EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let s = controler(b)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_inv_evenement SET titre = $3, introduction = $4, theme = $5, lieu = $6, debut = $7, fin = $8,
                    cloture_le = $9, places_max = $10, personnes_max = $11, liste_obligatoire = $12,
                    destinataires = $13, conservation_mois = $14
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&s.titre)
        .bind(&s.introduction)
        .bind(&s.theme)
        .bind(&s.lieu)
        .bind(s.debut)
        .bind(s.fin)
        .bind(s.cloture_le)
        .bind(s.places_max)
        .bind(s.personnes_max)
        .bind(s.liste_obligatoire)
        .bind(&s.destinataires)
        .bind(s.conservation_mois)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_modifier",
            "Invitation à un événement modifiée",
        )
        .await?;
        commit(tx).await
    }

    /// Publier, clore ou repasser en brouillon.
    pub async fn inv_statut(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        statut: &str,
    ) -> Result<(), EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        if !matches!(statut, "brouillon" | "publie" | "clos") {
            return Err(invalide("statut inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_inv_evenement SET statut = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(statut)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_statut",
            "Publication d'une invitation changée",
        )
        .await?;
        commit(tx).await
    }

    /// Efface l'événement, sa liste et les réponses.
    pub async fn inv_supprimer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n =
            sqlx::query("DELETE FROM ent_inv_evenement WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_supprimer",
            "Invitation à un événement supprimée",
        )
        .await?;
        commit(tx).await
    }

    pub async fn inv_detail(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<InvDetailDto, EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let caches = self.inv_caches(etab, actor, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let evenement = par_id(&mut tx, etab, id).await?.dto();
        let invites: Vec<(Uuid, String, String, String, Option<bool>, bool)> = sqlx::query_as(
            "SELECT i.id, i.prenom, i.nom, i.classe, r.presence,
                    coalesce(i.lien_expire_le > now(), false) FROM ent_inv_invite i
               LEFT JOIN ent_inv_reponse r ON r.etablissement_id = i.etablissement_id AND r.invite_id = i.id
                    AND r.evenement_id = i.evenement_id
              WHERE i.etablissement_id = $1 AND i.evenement_id = $2 ORDER BY i.classe, i.nom, i.prenom",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        type Ligne = (
            Uuid,
            Option<Uuid>,
            String,
            String,
            String,
            String,
            bool,
            i32,
            String,
            DateTime<Utc>,
        );
        let reponses: Vec<Ligne> = sqlx::query_as(
            "SELECT r.id, r.invite_id, r.prenom, r.nom, coalesce(i.classe, ''), r.email, r.presence, r.personnes,
                    r.origine, r.modifie_le
               FROM ent_inv_reponse r
               LEFT JOIN ent_inv_invite i ON i.etablissement_id = r.etablissement_id AND i.id = r.invite_id
              WHERE r.etablissement_id = $1 AND r.evenement_id = $2 ORDER BY r.nom, r.prenom",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let classes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT classe FROM ent_eleve
              WHERE etablissement_id = $1 AND status = 'actif' AND coalesce(classe, '') <> '' ORDER BY classe",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        // E7 : une réponse libre au nom d'un élève caché (liste non obligatoire) reste cachée au tiers.
        let noms_caches: Vec<(Uuid, String, String, Option<NaiveDate>)> = invites
            .iter()
            .filter(|x| caches.contains(&x.0))
            .map(|x| (x.0, x.1.clone(), x.2.clone(), None))
            .collect();
        Ok(InvDetailDto {
            evenement,
            masques: caches.len() as i64,
            invites: invites
                .into_iter()
                .filter(|x| !caches.contains(&x.0))
                .map(
                    |(id, prenom, nom, classe, presence, lien_actif)| InvInviteDto {
                        id,
                        prenom,
                        nom,
                        classe,
                        presence,
                        lien_actif,
                    },
                )
                .collect(),
            reponses: reponses
                .into_iter()
                .filter(|x| match x.1 {
                    Some(i) => !caches.contains(&i),
                    None => !porte_le_nom(&noms_caches, &x.2, &x.3),
                })
                .map(|x| InvReponseDto {
                    id: x.0,
                    invite_id: x.1,
                    prenom: x.2,
                    nom: x.3,
                    classe: x.4,
                    email: x.5,
                    presence: x.6,
                    personnes: x.7,
                    origine: x.8,
                    modifie_le: x.9,
                })
                .collect(),
            classes,
        })
    }

    /// Ajoute les élèves actifs des classes choisies et des personnes saisies ; sans doublon.
    pub async fn inv_ajouter_invites(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &InvInvitesAjoutBody,
    ) -> Result<u64, EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        if b.classes.len() > 200 || b.personnes.len() > 1000 {
            return Err(invalide("liste trop longue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        par_id(&mut tx, etab, id).await?;
        let mut ajoutes = sqlx::query(
            "INSERT INTO ent_inv_invite (id, etablissement_id, evenement_id, eleve_id, prenom, nom, classe, naissance)
             SELECT gen_random_uuid(), $1, $2, id, prenom, nom, coalesce(classe, ''), date_naissance FROM ent_eleve
              WHERE etablissement_id = $1 AND status = 'actif' AND classe = ANY($3)
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(id)
        .bind(&b.classes)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        for p in &b.personnes {
            let (prenom, nom) = nom_saisi(&p.prenom, &p.nom)?;
            let email = match p.email.as_deref().map(str::trim).filter(|e| !e.is_empty()) {
                Some(e) => Some(normaliser_email(e)?),
                None => None,
            };
            ajoutes += sqlx::query(
                "INSERT INTO ent_inv_invite (id, etablissement_id, evenement_id, prenom, nom, naissance, email)
                 SELECT $1, $2, $3, $4, $5, $6, $7 WHERE NOT EXISTS (SELECT 1 FROM ent_inv_invite
                    WHERE etablissement_id = $2 AND evenement_id = $3 AND lower(prenom) = lower($4)
                      AND lower(nom) = lower($5) AND naissance IS NOT DISTINCT FROM $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(prenom)
            .bind(nom)
            .bind(p.naissance)
            .bind(email)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        }
        let total: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_inv_invite WHERE etablissement_id = $1 AND evenement_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if total > INVITES_MAX {
            return Err(invalide("cinq mille invités au plus"));
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_invites",
            "Liste d'invités complétée",
        )
        .await?;
        commit(tx).await?;
        Ok(ajoutes)
    }

    /// Retire un invité, et sa réponse avec lui.
    pub async fn inv_retirer_invite(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        invite: Uuid,
    ) -> Result<(), EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let mut lecture = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let vise: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT evenement_id, id FROM ent_inv_invite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(invite)
        .fetch_optional(&mut *lecture)
        .await
        .map_err(db)?;
        commit(lecture).await?;
        if let Some((evenement, Some(i))) = vise {
            if self
                .inv_caches(etab, actor, role, evenement)
                .await?
                .contains(&i)
            {
                return Err(introuvable());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_inv_invite WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(invite)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_retirer",
            "Invité retiré d'une liste",
        )
        .await?;
        commit(tx).await
    }

    /// Réponse saisie par l'équipe : remplace celle déjà donnée, même après la clôture.
    pub async fn inv_saisir(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &InvSaisieBody,
    ) -> Result<(), EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let email = if b.email.trim().is_empty() {
            String::new()
        } else {
            normaliser_email(&b.email)?
        };
        if let Some(i) = b.invite_id {
            if self.inv_caches(etab, actor, role, id).await?.contains(&i) {
                return Err(introuvable());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller(&mut tx, id).await?;
        let e = par_id(&mut tx, etab, id).await?;
        let (prenom, nom) = match b.invite_id {
            Some(i) => invites_tx(&mut tx, etab, id)
                .await?
                .into_iter()
                .find(|x| x.0 == i)
                .map(|x| (x.1, x.2))
                .ok_or_else(introuvable)?,
            None => nom_saisi(&b.prenom, &b.nom)?,
        };
        let existante =
            reponse_existante(&mut tx, etab, id, b.invite_id, &email, &prenom, &nom).await?;
        // Sans adresse saisie, celle de la famille est gardée.
        let email = match (&existante, email.is_empty()) {
            (Some(x), true) => x.2.clone(),
            _ => email,
        };
        ecrire_reponse(
            &mut tx,
            etab,
            &e,
            existante.map(|x| (x.0, x.1)),
            Ecriture {
                invite_id: b.invite_id,
                prenom: &prenom,
                nom: &nom,
                email: &email,
                presence: b.presence,
                personnes: b.personnes,
                origine: "equipe",
            },
        )
        .await?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_saisir",
            "Réponse à une invitation saisie",
        )
        .await?;
        commit(tx).await
    }

    pub async fn inv_supprimer_reponse(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        reponse: Uuid,
    ) -> Result<(), EntDbError> {
        self.inv_exiger(etab, actor, role).await?;
        let mut lecture = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let vise: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT evenement_id, invite_id FROM ent_inv_reponse WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(reponse)
        .fetch_optional(&mut *lecture)
        .await
        .map_err(db)?;
        commit(lecture).await?;
        if let Some((evenement, Some(i))) = vise {
            if self
                .inv_caches(etab, actor, role, evenement)
                .await?
                .contains(&i)
            {
                return Err(introuvable());
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("DELETE FROM ent_inv_reponse WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(reponse)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_reponse_supprimer",
            "Réponse à une invitation effacée",
        )
        .await?;
        commit(tx).await
    }

    /// Export tableur : réponses puis invités sans réponse.
    pub async fn inv_export(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<String, EntDbError> {
        let d = self.inv_detail(etab, actor, role, id).await?;
        let mut s = ligne_csv(&[
            "Nom",
            "Prénom",
            "Classe",
            "Présence",
            "Personnes",
            "Adresse",
        ]);
        for r in &d.reponses {
            s += &ligne_csv(&[
                &r.nom,
                &r.prenom,
                &r.classe,
                if r.presence { "oui" } else { "non" },
                &r.personnes.to_string(),
                &r.email,
            ]);
        }
        for i in d.invites.iter().filter(|i| i.presence.is_none()) {
            s += &ligne_csv(&[&i.nom, &i.prenom, &i.classe, "sans réponse", "", ""]);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        tracer(
            &mut tx,
            etab,
            actor,
            role,
            "inv_export",
            "Export CSV d'une invitation",
        )
        .await?;
        commit(tx).await?;
        Ok(s)
    }
}
