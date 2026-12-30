//! Sorties de groupe de l'internat : **prévenir** (familles, direction, organisateur), rappeler et relancer, et préparation
//! par les professeurs quand l'établissement l'autorise.
//!
//! * consommateur `i4.internat_sorties_avis` des événements de la sortie : accord demandé, sortie soumise, refus,
//!   décision, annulation ;
//! * passage planifié (avec les veilles de l'internat) : rappel aux familles sans réponse à J-2, point à l'organisateur
//!   la veille à midi (heure de l'établissement) ;
//! * relance à la main par l'organisateur, au plus une fois par jour et par destinataire.
//!
//! Aucun nom d'élève ni cause de blocage dans un avis (les causes d'interdiction ne se relaient jamais, §22). Une famille
//! n'est prévenue que par la règle unique du titulaire (`titulaire_libre_tx`) ; un élève majeur est prévenu lui-même.

use super::*;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use ent_types::internat_vie::{
    InterneInvitableDto, PreparationSortieDto, RelanceSortieDto, ResultatRelanceDto,
};
use std::sync::Arc;

pub const CONSOMMATEUR_AVIS_SORTIES: &str = "i4.internat_sorties_avis";

const TYPES: &[&str] = &[
    types::INTERNAT_SORTIE_GROUPE_CREEE,
    types::INTERNAT_SORTIE_GROUPE_AUTORISATION,
    types::INTERNAT_SORTIE_GROUPE_DECIDEE,
    types::INTERNAT_SORTIE_GROUPE_ANNULEE,
];

/// Un événement plus ancien n'est plus signalé (premier passage sur un historique en attente).
const AGE_MAX_HEURES: i64 = 48;

struct Sortie {
    id: Uuid,
    titre: String,
    /// « 12/04 à 14h00 », heure de l'établissement.
    quand: String,
    statut: String,
    cree_par: Uuid,
}

async fn sortie_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Option<Sortie>, EntDbError> {
    let r: Option<(String, String, String, Uuid)> = sqlx::query_as(
        "SELECT g.titre, to_char(g.debut AT TIME ZONE COALESCE( \
                    (SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = g.etablissement_id), \
                    'Europe/Paris'), 'DD/MM \"à\" HH24\"h\"MI'), g.statut, g.cree_par_user_id \
           FROM ent_internat_sortie_groupe g WHERE g.etablissement_id = $1 AND g.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.map(|(titre, quand, statut, cree_par)| Sortie {
        id,
        titre,
        quand,
        statut,
        cree_par,
    }))
}

/// Identifiant déterministe d'un avis planifié ou relancé : un même avis ne part pas deux fois.
fn uuid_de_cle(cle: &str) -> Uuid {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(cle.as_bytes());
    let mut o = [0u8; 16];
    o.copy_from_slice(&h[..16]);
    Uuid::from_bytes(o)
}

struct Avis<'a> {
    nature: &'static str,
    titre: &'static str,
    corps: &'a str,
    eleve: Option<Uuid>,
    source: Uuid,
}

/// Vrai si la personne n'avait pas encore reçu cet avis (et le reçoit maintenant).
async fn prevenir_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    a: &Avis<'_>,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let deja: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_notification WHERE etablissement_id = $1 AND source_event_id = $2 \
                          AND destinataire_user_id = $3 AND kind = $4)",
    )
    .bind(etab)
    .bind(a.source)
    .bind(user)
    .bind(a.nature)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if deja {
        return Ok(false);
    }
    notifier_personne(
        &mut *conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind: a.nature,
            titre: a.titre,
            corps: a.corps,
            eleve_id: a.eleve,
            notification_id: None,
            source_type: "evenement",
            source_id: a.source,
            cle_dedup: format!("sortie_internat:{}:{}", a.source, a.nature),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        a.source,
        maintenant,
    )
    .await?;
    Ok(true)
}

/// Comptes qui répondent pour l'élève : les titulaires pouvant autoriser une sortie, ou l'élève lui-même s'il est majeur.
pub(crate) async fn comptes_famille_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    if eleve_majeur_tx(conn, etab, eleve, jour).await? {
        return sqlx::query_scalar(
            "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY user_id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *conn)
        .await
        .map_err(db);
    }
    let candidats: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT user_id FROM ent_eleve_lien_communicant \
          WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL ORDER BY user_id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::new();
    for u in candidats {
        if titulaire_libre_tx(conn, etab, QuiTitulaire::Compte(u), eleve, jour).await? == Some(true)
        {
            out.push(u);
        }
    }
    Ok(out)
}

/// Comptes qui détiennent l'action sur tout l'établissement (rôle de base ou rôle attribué en cours).
pub(crate) async fn comptes_avec_action_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    action: Action,
) -> Result<Vec<Uuid>, EntDbError> {
    let roles: Vec<String> = crate::voyages_reactions::roles_avec_action(action)
        .into_iter()
        .map(String::from)
        .collect();
    sqlx::query_scalar(
        "SELECT DISTINCT m.user_id FROM ent_membership m \
          WHERE m.etablissement_id = $1 AND m.etat = 'ouvert' \
            AND (m.role = ANY($2) \
                 OR EXISTS (SELECT 1 FROM ent_role_attribution a \
                              JOIN ent_role_droit d ON d.role_id = a.role_id AND d.etablissement_id = a.etablissement_id \
                             WHERE a.etablissement_id = m.etablissement_id AND a.user_id = m.user_id \
                               AND a.clos_le IS NULL AND d.action = $3 AND d.portee = 'etablissement' \
                               AND a.debut <= ent_aujourdhui_etab($1) AND (a.fin IS NULL OR a.fin >= ent_aujourdhui_etab($1)))) \
          ORDER BY m.user_id",
    )
    .bind(etab)
    .bind(&roles)
    .bind(action.code())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

async fn prevenir_direction_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &Sortie,
    nature: &'static str,
    titre: &'static str,
    corps: &str,
    source: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<u32, EntDbError> {
    let mut n = 0;
    for u in comptes_avec_action_tx(conn, etab, Action::InternatSortiesDecider).await? {
        // L'auteur ne décide pas sa propre sortie.
        if u == s.cree_par {
            continue;
        }
        let a = Avis {
            nature,
            titre,
            corps,
            eleve: None,
            source,
        };
        n += u32::from(prevenir_tx(conn, etab, u, &a, maintenant).await?);
    }
    Ok(n)
}

/// Élèves de la sortie dans l'un des états donnés.
async fn eleves_en_etat_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    etats: &[&str],
) -> Result<Vec<Uuid>, EntDbError> {
    let etats: Vec<String> = etats.iter().map(|e| e.to_string()).collect();
    sqlx::query_scalar(
        "SELECT eleve_id FROM ent_internat_sortie_groupe_participant \
          WHERE etablissement_id = $1 AND sortie_groupe_id = $2 AND etat = ANY($3) ORDER BY eleve_id",
    )
    .bind(etab)
    .bind(sortie)
    .bind(etats)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

async fn traiter_evenement(
    conn: &mut PgConnection,
    evt: &EvenementDistribue,
) -> Result<(), EntDbError> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    let maintenant = Utc::now();
    if e.created_at < maintenant - Duration::hours(AGE_MAX_HEURES) {
        return Ok(());
    }
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let Some(s) = sortie_tx(conn, etab, e.aggregate_id).await? else {
        return Ok(());
    };
    let texte = |cle: &str| e.payload.get(cle).and_then(|v| v.as_str()).unwrap_or("");
    let jour = jour_local_tx(conn, etab, maintenant).await?;
    let nom = format!("« {} » ({})", s.titre, s.quand);
    if e.type_name == types::INTERNAT_SORTIE_GROUPE_CREEE {
        // Des élèves ajoutés après l'acceptation remettent aussi la sortie à décider (« nouvelle_decision »).
        if matches!(texte("cause"), "soumission" | "nouvelle_decision") && s.statut == "soumise" {
            let corps = format!("La sortie d'internat {nom} attend la décision de la direction.");
            prevenir_direction_tx(
                conn,
                etab,
                &s,
                "internat_sortie_a_decider",
                "Sortie d'internat à décider",
                &corps,
                e.id,
                maintenant,
            )
            .await?;
        }
    } else if e.type_name == types::INTERNAT_SORTIE_GROUPE_AUTORISATION {
        let Some(eleve) = e.eleve_id else {
            return Ok(());
        };
        let (nature, titre, corps) = match (texte("etat"), texte("cause")) {
            ("en_attente", _) => (
                "internat_sortie_accord",
                "Votre accord est demandé",
                format!("Votre accord est demandé pour la sortie d'internat {nom}. Répondez dans votre espace, rubrique internat."),
            ),
            ("autorise", "accord_annuel") => (
                "internat_sortie_inscrit",
                "Sortie d'internat prévue",
                format!("La sortie d'internat {nom} est couverte par votre autorisation annuelle. Vous pouvez encore la refuser dans votre espace."),
            ),
            ("annulee", _) => (
                "internat_sortie_annulee",
                "Sortie d'internat annulée",
                format!("La sortie d'internat {nom} est annulée."),
            ),
            // Retiré par l'organisateur : la famille qui avait répondu ne doit pas l'attendre (jamais la cause).
            ("retire", _) => (
                "internat_sortie_retrait",
                "Inscription retirée",
                format!("L'inscription à la sortie d'internat {nom} est retirée : le départ n'est plus prévu."),
            ),
            ("refuse", _) => {
                let a = Avis {
                    nature: "internat_sortie_refus",
                    titre: "Refus pour une sortie d'internat",
                    corps: &format!("Un refus a été enregistré pour la sortie {nom} : ouvrez la sortie."),
                    eleve: None,
                    source: e.id,
                };
                prevenir_tx(conn, etab, s.cree_par, &a, maintenant).await?;
                return Ok(());
            }
            _ => return Ok(()),
        };
        // Une réponse déjà donnée entre-temps ne relance pas la demande.
        if texte("etat") == "en_attente"
            && !eleves_en_etat_tx(conn, etab, s.id, &["en_attente"])
                .await?
                .contains(&eleve)
        {
            return Ok(());
        }
        for u in comptes_famille_tx(conn, etab, eleve, jour).await? {
            let a = Avis {
                nature,
                titre,
                corps: &corps,
                eleve: Some(eleve),
                source: e.id,
            };
            prevenir_tx(conn, etab, u, &a, maintenant).await?;
        }
    } else if e.type_name == types::INTERNAT_SORTIE_GROUPE_DECIDEE {
        let accepte = texte("statut") == "acceptee";
        let corps = if accepte {
            format!("La direction a accepté la sortie d'internat {nom}.")
        } else {
            format!("La direction a refusé la sortie d'internat {nom}.")
        };
        let a = Avis {
            nature: "internat_sortie_decision",
            titre: "Décision de la direction",
            corps: &corps,
            eleve: None,
            source: e.id,
        };
        prevenir_tx(conn, etab, s.cree_par, &a, maintenant).await?;
        if !accepte {
            let corps = format!("La sortie d'internat {nom} n'aura pas lieu.");
            for eleve in eleves_en_etat_tx(conn, etab, s.id, &["en_attente", "autorise"]).await? {
                for u in comptes_famille_tx(conn, etab, eleve, jour).await? {
                    let a = Avis {
                        nature: "internat_sortie_annulee",
                        titre: "Sortie d'internat annulée",
                        corps: &corps,
                        eleve: Some(eleve),
                        source: e.id,
                    };
                    prevenir_tx(conn, etab, u, &a, maintenant).await?;
                }
            }
        }
    } else {
        // Annulation : l'internat (responsables) et l'organisateur ; les familles le sont par leur événement.
        let corps = format!("La sortie d'internat {nom} est annulée.");
        let mut destinataires = comptes_avec_action_tx(conn, etab, Action::InternatGerer).await?;
        destinataires.push(s.cree_par);
        for u in destinataires {
            if e.actor_user_id.as_deref() == Some(u.to_string().as_str()) {
                continue;
            }
            let a = Avis {
                nature: "internat_sortie_annulee",
                titre: "Sortie d'internat annulée",
                corps: &corps,
                eleve: None,
                source: e.id,
            };
            prevenir_tx(conn, etab, u, &a, maintenant).await?;
        }
    }
    Ok(())
}

struct AvisSorties;

impl Consommateur for AvisSorties {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_AVIS_SORTIES
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move { traiter_evenement(tx, evt).await.map_err(|e| e.to_string()) })
    }
}

pub(crate) fn consommateur_avis_sorties() -> Arc<dyn Consommateur> {
    Arc::new(AvisSorties)
}

/// Préparation par les professeurs autorisée par l'établissement ?
async fn professeurs_creent_tx(conn: &mut PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
    let v: Option<bool> = sqlx::query_scalar(
        "SELECT groupe_professeurs_creent FROM ent_internat_parametres_vie WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(v.unwrap_or(false))
}

/// Le compte est un professeur et l'établissement l'autorise à préparer des sorties.
pub(super) async fn professeur_autorise_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    role: &str,
) -> Result<bool, EntDbError> {
    Ok(matches!(Role::parse(role), Some(Role::Prof)) && professeurs_creent_tx(conn, etab).await?)
}

impl PgEnt {
    /// Organiser une sortie (`id` : la sortie visée, `None` à la création) : `internat.gerer`, ou un professeur autorisé
    /// sur SA sortie seulement.
    pub(super) async fn groupe_organiser_sortie(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        match self
            .fin_exiger(etab, actor, role, Action::InternatGerer)
            .await
        {
            Ok(()) => return Ok(()),
            Err(EntDbError::Forbidden) => {}
            Err(e) => return Err(e),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !professeur_autorise_tx(&mut tx, etab, role).await? {
            return Err(EntDbError::Forbidden);
        }
        if let Some(id) = id {
            let auteur: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_internat_sortie_groupe \
                  WHERE etablissement_id = $1 AND id = $2 AND cree_par_user_id = $3)",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !auteur {
                return Err(EntDbError::Forbidden);
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ce que l'écran de préparation peut proposer : droit de préparer, réglage, internes invitables (nom seulement).
    pub async fn preparation_sortie_groupe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PreparationSortieDto, EntDbError> {
        let gestionnaire = match self
            .fin_exiger(etab, actor, role, Action::InternatGerer)
            .await
        {
            Ok(()) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let regle = professeurs_creent_tx(&mut tx, etab).await?;
        let peut_preparer =
            gestionnaire || (matches!(Role::parse(role), Some(Role::Prof)) && regle);
        let mut internes = Vec::new();
        if peut_preparer {
            let jour = jour_local_tx(&mut tx, etab, maintenant).await?;
            let lignes: Vec<(Uuid, String, String)> = sqlx::query_as(
                "SELECT e.id, e.prenom, e.nom FROM ent_eleve e \
                  WHERE e.etablissement_id = $1 AND (e.date_sortie IS NULL OR e.date_sortie > $2) \
                    AND EXISTS (SELECT 1 FROM ent_internat_sejour s WHERE s.etablissement_id = e.etablissement_id \
                                  AND s.eleve_id = e.id AND s.du <= $2 AND (s.au IS NULL OR s.au >= $2)) \
                  ORDER BY e.nom, e.prenom, e.id LIMIT 600",
            )
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (id, prenom, nom) in lignes {
                if !self
                    .eleve_cache_au_tiers_conn(&mut tx, etab, actor, role, id)
                    .await?
                {
                    internes.push(InterneInvitableDto {
                        eleve_id: id,
                        nom_affiche: format!("{nom} {prenom}"),
                    });
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(PreparationSortieDto {
            peut_preparer,
            peut_regler: gestionnaire,
            professeurs_peuvent_creer: regle,
            internes,
        })
    }

    /// Réglage d'établissement : les professeurs peuvent-ils préparer des sorties d'internes ? (`internat.gerer`)
    pub async fn regler_sorties_professeurs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        autorise: bool,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_internat_parametres_vie (etablissement_id, groupe_professeurs_creent) VALUES ($1, $2) \
             ON CONFLICT (etablissement_id) DO UPDATE SET groupe_professeurs_creent = $2, modifie_le = now(), modifie_par = $3",
        )
        .bind(etab)
        .bind(autorise)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Relance à la main par l'organisateur : les familles sans réponse, ou la direction. Une fois par jour au plus.
    pub async fn relancer_sortie_groupe_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RelanceSortieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ResultatRelanceDto, EntDbError> {
        self.groupe_organiser_sortie(etab, actor, role, Some(id))
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(s) = sortie_tx(&mut tx, etab, id).await? else {
            return Err(DomainError::NotFound.into());
        };
        let debut: DateTime<Utc> = sqlx::query_scalar(
            "SELECT debut FROM ent_internat_sortie_groupe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if maintenant >= debut {
            return Err(conflit("cette sortie a commencé"));
        }
        let jour = jour_local_tx(&mut tx, etab, maintenant).await?;
        let nom = format!("« {} » ({})", s.titre, s.quand);
        let mut r = ResultatRelanceDto::default();
        match b.cible.as_str() {
            "familles" => {
                if !matches!(s.statut.as_str(), "soumise" | "acceptee") {
                    return Err(conflit("cette sortie n'attend pas de réponse"));
                }
                let corps =
                    format!("Rappel : votre réponse est attendue pour la sortie d'internat {nom}.");
                for eleve in eleves_en_etat_tx(&mut tx, etab, id, &["en_attente"]).await? {
                    let comptes = comptes_famille_tx(&mut tx, etab, eleve, jour).await?;
                    if comptes.is_empty() {
                        r.eleves_sans_destinataire += 1;
                    }
                    let source = uuid_de_cle(&format!("relance:{id}:{eleve}:{jour}"));
                    for u in comptes {
                        let a = Avis {
                            nature: "internat_sortie_relance",
                            titre: "Réponse attendue",
                            corps: &corps,
                            eleve: Some(eleve),
                            source,
                        };
                        if prevenir_tx(&mut tx, etab, u, &a, maintenant).await? {
                            r.destinataires += 1;
                        } else {
                            r.deja_relances += 1;
                        }
                    }
                }
            }
            "direction" => {
                if s.statut != "soumise" {
                    return Err(conflit("cette sortie n'attend pas de décision"));
                }
                let corps = format!("Rappel : la sortie d'internat {nom} attend toujours la décision de la direction.");
                let source = uuid_de_cle(&format!("relance-direction:{id}:{jour}"));
                r.destinataires = prevenir_direction_tx(
                    &mut tx,
                    etab,
                    &s,
                    "internat_sortie_relance_direction",
                    "Décision attendue",
                    &corps,
                    source,
                    maintenant,
                )
                .await?;
            }
            _ => return Err(refus("cible de relance inconnue (familles, direction)")),
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Passage planifié : rappel à J-2 aux familles sans réponse, point à l'organisateur la veille à midi. Idempotent ;
    /// ne rattrape rien après le départ. Renvoie le nombre de personnes nouvellement prévenues.
    pub(crate) async fn sorties_groupe_rappels_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sorties: Vec<(Uuid, bool, bool)> = sqlx::query_as(
            "SELECT g.id, g.debut - interval '48 hours' <= $2, \
                    ((((g.debut AT TIME ZONE f.fuseau)::date - 1) + time '12:00') AT TIME ZONE f.fuseau) <= $2 \
               FROM ent_internat_sortie_groupe g, \
                    (SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1), \
                                     'Europe/Paris') AS fuseau) f \
              WHERE g.etablissement_id = $1 AND g.statut IN ('soumise', 'acceptee') AND g.debut > $2 \
                AND g.debut - interval '48 hours' <= $2 ORDER BY g.debut, g.id",
        )
        .bind(etab)
        .bind(maintenant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let jour = jour_local_tx(&mut tx, etab, maintenant).await?;
        let mut n = 0;
        for (id, j2, veille) in sorties {
            let Some(s) = sortie_tx(&mut tx, etab, id).await? else {
                continue;
            };
            let nom = format!("« {} » ({})", s.titre, s.quand);
            if j2 {
                let corps = format!("Rappel : votre réponse est attendue pour la sortie d'internat {nom}. Sans réponse, le départ ne sera pas possible.");
                let source = uuid_de_cle(&format!("j2:{id}"));
                for eleve in eleves_en_etat_tx(&mut tx, etab, id, &["en_attente"]).await? {
                    for u in comptes_famille_tx(&mut tx, etab, eleve, jour).await? {
                        let a = Avis {
                            nature: "internat_sortie_rappel",
                            titre: "Réponse attendue",
                            corps: &corps,
                            eleve: Some(eleve),
                            source,
                        };
                        n += usize::from(prevenir_tx(&mut tx, etab, u, &a, maintenant).await?);
                    }
                }
            }
            if veille {
                let (autorises, attente, refus_n): (i64, i64, i64) = sqlx::query_as(
                    "SELECT count(*) FILTER (WHERE etat = 'autorise'), count(*) FILTER (WHERE etat = 'en_attente'), \
                            count(*) FILTER (WHERE etat IN ('refuse', 'non_autorise')) \
                       FROM ent_internat_sortie_groupe_participant WHERE etablissement_id = $1 AND sortie_groupe_id = $2",
                )
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                let decision = if s.statut == "soumise" {
                    " La direction n'a pas encore décidé."
                } else {
                    ""
                };
                let corps = format!(
                    "Point sur la sortie d'internat {nom} : {autorises} autorisé(s), {attente} sans réponse, {refus_n} ne partira(ont) pas.{decision}"
                );
                let a = Avis {
                    nature: "internat_sortie_veille",
                    titre: "Sortie d'internat demain",
                    corps: &corps,
                    eleve: None,
                    source: uuid_de_cle(&format!("veille:{id}")),
                };
                n += usize::from(prevenir_tx(&mut tx, etab, s.cree_par, &a, maintenant).await?);
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
