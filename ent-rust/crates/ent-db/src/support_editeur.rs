//! Socle 28, lot MS8 : support de l'éditeur. Deux côtés : l'établissement (demandes, accord, refus, coupure) et la console de
//! l'opérateur, qui n'a aucune route.
//!
//! * L'éditeur ne voit rien par défaut. Il demande, la direction accorde pour quatre heures au plus, sur des domaines nommés.
//! * Il ne se connecte jamais à la place de quelqu'un : la console n'affiche que des colonnes choisies ici, en lecture (R-MSE16).
//! * Chaque lecture est inscrite au rapport de l'intervention et dans les consultations du dossier, que la famille voit (27 §11.2).
//! * Ni santé, ni suivi psychologique ou social, ni motif d'absence, ni note, ni coordonnée bancaire.

use crate::internat_nuit::{conflit, db, refus};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::portes::journal_mes;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, Datelike, Months, NaiveDate, NaiveDateTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::support_editeur::*;
use sqlx::PgConnection;
use std::collections::{BTreeSet, HashMap};
use uuid::Uuid;

pub const KIND_AUTORISATION: &str = "support.autorisation";
pub const KIND_REPONSE: &str = "support.reponse";
pub const KIND_URGENCE: &str = "support.urgence";
const LIGNES_MAX: i64 = 200;

fn texte_net(t: &str, min: usize, max: usize, message: &'static str) -> Result<String, EntDbError> {
    let t = t.trim();
    if t.contains('\0') || !(min..=max).contains(&t.chars().count()) {
        return Err(refus(message));
    }
    Ok(t.to_string())
}

/// Écran sans identifiant : les segments qui portent un chiffre sont retirés.
fn ecran_net(e: &str) -> String {
    let v: Vec<&str> = e
        .trim_start_matches("/web")
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .split('/')
        .filter(|s| !s.is_empty() && !s.chars().any(|c| c.is_ascii_digit()))
        .collect();
    v.join("/").chars().take(120).collect()
}

async fn maintenant_local(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<NaiveDateTime, EntDbError> {
    sqlx::query_scalar("SELECT now() AT TIME ZONE ent_accueil_fuseau($1)")
        .bind(etab)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Prévient les comptes qui portent une action, une seule fois par objet.
async fn prevenir(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    action: Action,
    kind: &'static str,
    (titre, corps): (&str, &str),
    objet: Uuid,
) -> Result<(), EntDbError> {
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    for compte in crate::acces_controle::comptes_avec_action(ent, conn, etab, jour, action).await? {
        avertir(conn, etab, compte, kind, titre, corps, objet).await?;
    }
    Ok(())
}

async fn avertir(
    conn: &mut PgConnection,
    etab: Uuid,
    compte: Uuid,
    kind: &'static str,
    titre: &str,
    corps: &str,
    objet: Uuid,
) -> Result<(), EntDbError> {
    notifier_personne(
        conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: compte,
            kind,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "systeme",
            source_id: objet,
            cle_dedup: format!("{kind}:{objet}"),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        objet,
        Utc::now(),
    )
    .await?;
    Ok(())
}

// ── Côté établissement ────────────────────────────────────────────────────────────────────────────────────────────────

impl PgEnt {
    /// Demandes, autorisations, urgences, rapport par mois. La direction voit tout ; le secrétariat, ce qu'il a ouvert.
    pub async fn support(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<SupportVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::SupportDemander)
            .await?;
        let peut_autoriser = self
            .a_action_etablissement(etab, acteur, role, Action::SupportAutoriser)
            .await?;
        self.support_vue(etab, (!peut_autoriser).then_some(acteur), peut_autoriser)
            .await
    }

    async fn support_vue(
        &self,
        etab: Uuid,
        auteur: Option<Uuid>,
        tout: bool,
    ) -> Result<SupportVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type D = (
            Uuid,
            i32,
            String,
            String,
            String,
            String,
            String,
            Option<String>,
            DateTime<Utc>,
            bool,
            DateTime<Utc>,
        );
        let demandes: Vec<D> = sqlx::query_as(
            "SELECT d.id, d.numero, d.categorie, d.gravite, d.objet, d.etat, coalesce(nullif(btrim(u.display_name), ''), u.email), CASE WHEN o.user_id IS NOT NULL THEN coalesce(o.nom, 'Équipe ScolIA') END,
                    d.echeance_le, d.etat = 'ouverte' AND d.echeance_le < now(), d.cree_le
               FROM sup_demande d JOIN ent_user u ON u.id = d.ouverte_par LEFT JOIN plt_operateur o ON o.user_id = d.prise_par
              WHERE d.etablissement_id = $1 AND ($2::uuid IS NULL OR d.ouverte_par = $2)
              ORDER BY d.etat IN ('resolue', 'close'), d.modifie_le DESC, d.id LIMIT 100",
        )
        .bind(etab)
        .bind(auteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let messages: Vec<(Uuid, String, bool, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT m.demande_id, coalesce(o.nom, nullif(btrim(u.display_name), ''), u.email, 'Équipe ScolIA'), m.operateur_id IS NOT NULL, m.texte, m.le
               FROM sup_message m LEFT JOIN ent_user u ON u.id = m.auteur_user_id LEFT JOIN plt_operateur o ON o.user_id = m.operateur_id
              WHERE m.etablissement_id = $1 AND m.demande_id = ANY($2) ORDER BY m.le, m.id",
        )
        .bind(etab)
        .bind(demandes.iter().map(|d| d.0).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut fils: HashMap<Uuid, Vec<MessageSupport>> = HashMap::new();
        for (d, auteur, editeur, texte, le) in messages {
            fils.entry(d).or_default().push(MessageSupport {
                auteur,
                editeur,
                texte,
                le,
            });
        }
        let mut vue = SupportVue {
            demandes: demandes
                .into_iter()
                .map(
                    |(
                        id,
                        numero,
                        categorie,
                        gravite,
                        objet,
                        etat,
                        ouverte_par,
                        prise_par,
                        echeance_le,
                        en_retard,
                        cree_le,
                    )| DemandeSupport {
                        messages: fils.remove(&id).unwrap_or_default(),
                        id,
                        numero,
                        categorie,
                        gravite,
                        objet,
                        etat,
                        ouverte_par,
                        prise_par,
                        echeance_le,
                        en_retard,
                        cree_le,
                    },
                )
                .collect(),
            peut_autoriser: tout,
            ..Default::default()
        };
        vue.intervenants =
            sqlx::query_as::<_, (String, String, NaiveDate)>(&format!("SELECT {EQUIPE}"))
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .map(|(nom, fonction, confidentialite_le)| IntervenantSupport {
                    nom,
                    fonction,
                    confidentialite_le,
                })
                .collect();
        if !tout {
            return Ok(vue);
        }
        vue.autorisations = autorisations(&mut tx, etab, None).await?;
        vue.urgences = sqlx::query_as::<_, (String, String, DateTime<Utc>)>(
            "SELECT coalesce(o.nom, 'Équipe ScolIA'), x.motif, x.le FROM sup_urgence x JOIN plt_operateur o ON o.user_id = x.operateur_id
              WHERE x.etablissement_id = $1 ORDER BY x.le DESC LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .map(|(intervenant, motif, le)| UrgenceSupport { intervenant, motif, le })
        .collect();
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let premier = jour.with_day(1).unwrap_or(jour);
        for recul in 0..6u32 {
            let debut = premier
                .checked_sub_months(Months::new(recul))
                .unwrap_or(premier);
            let fin = debut.checked_add_months(Months::new(1)).unwrap_or(debut);
            let (demandes, autorisations, consultations, urgences): (i64, i64, i64, i64) = sqlx::query_as(
                "SELECT (SELECT count(*) FROM sup_demande WHERE etablissement_id = $1 AND cree_le >= $2 AND cree_le < $3),
                        (SELECT count(*) FROM sup_autorisation WHERE etablissement_id = $1 AND decidee_le >= $2 AND decidee_le < $3
                            AND etat IN ('accordee', 'revoquee')),
                        (SELECT count(*) FROM sup_consultation WHERE etablissement_id = $1 AND le >= $2 AND le < $3),
                        (SELECT count(*) FROM sup_urgence WHERE etablissement_id = $1 AND le >= $2 AND le < $3)",
            )
            .bind(etab)
            .bind(debut)
            .bind(fin)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if demandes + autorisations + consultations + urgences > 0 {
                vue.mois.push(MoisSupport {
                    mois: debut,
                    demandes,
                    autorisations,
                    consultations,
                    urgences,
                });
            }
        }
        Ok(vue)
    }

    pub async fn support_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &OuvrirDemande,
    ) -> Result<i32, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::SupportDemander)
            .await?;
        if !CATEGORIES.iter().any(|c| c.0 == b.categorie) {
            return Err(refus("choisissez de quoi il s'agit"));
        }
        let heures = GRAVITES
            .iter()
            .find(|g| g.0 == b.gravite)
            .map(|g| g.2)
            .ok_or(refus("dites si c'est bloquant, gênant ou une question"))?;
        let objet = texte_net(&b.objet, 5, 160, "l'objet tient en 5 à 160 caractères")?;
        let texte = texte_net(
            &b.texte,
            5,
            4000,
            "décrivez en quelques mots, 4 000 caractères au plus",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('sup_demande' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (numero, recentes): (i32, i64) = sqlx::query_as(
            "SELECT coalesce(max(numero), 0) + 1, count(*) FILTER (WHERE ouverte_par = $2 AND cree_le > now() - interval '1 day')
               FROM sup_demande WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recentes >= 20 {
            return Err(conflit(
                "vingt demandes aujourd'hui : complétez plutôt une demande ouverte",
            ));
        }
        let echeance = echeance_ouvree(maintenant_local(&mut tx, etab).await?, heures);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO sup_demande (id, etablissement_id, numero, ouverte_par, categorie, gravite, objet, ecran_code, version, echeance_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9, $10::timestamp AT TIME ZONE ent_accueil_fuseau($2))",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(acteur)
        .bind(&b.categorie)
        .bind(&b.gravite)
        .bind(&objet)
        .bind(ecran_net(&b.ecran_code))
        .bind(env!("CARGO_PKG_VERSION"))
        .bind(echeance)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        message(&mut tx, etab, id, Some(acteur), None, &texte).await?;
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "support",
            &format!("Demande n° {numero} ouverte à l'équipe ScolIA"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(numero)
    }

    /// Répondre rouvre une demande qui attendait la réponse de l'établissement.
    pub async fn support_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let texte = texte_net(
            texte,
            1,
            4000,
            "écrivez un message, 4 000 caractères au plus",
        )?;
        let mut tx = self.demande_accessible(etab, acteur, role, demande).await?;
        let etat: String = sqlx::query_scalar(
            "UPDATE sup_demande SET modifie_le = now(),
                    etat = CASE WHEN etat IN ('attente', 'resolue') THEN CASE WHEN prise_par IS NULL THEN 'ouverte' ELSE 'prise' END ELSE etat END
              WHERE etablissement_id = $1 AND id = $2 RETURNING etat",
        )
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if etat == "close" {
            return Err(conflit("cette demande est close : rouvrez-la d'abord"));
        }
        message(&mut tx, etab, demande, Some(acteur), None, &texte).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn support_changer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
        etat: &str,
    ) -> Result<(), EntDbError> {
        if !["close", "ouverte"].contains(&etat) {
            return Err(refus("une demande se clôt ou se rouvre"));
        }
        let mut tx = self.demande_accessible(etab, acteur, role, demande).await?;
        sqlx::query(
            "UPDATE sup_demande SET modifie_le = now(), resolue_le = CASE WHEN $3 = 'close' THEN coalesce(resolue_le, now()) END,
                    etat = CASE WHEN $3 = 'ouverte' AND prise_par IS NOT NULL THEN 'prise' ELSE $3 END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande)
        .bind(etat)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Demande close : l'accès accordé s'arrête, et une demande d'accès restée sans réponse tombe.
        if etat == "close" {
            sqlx::query(
                "UPDATE sup_autorisation SET etat = CASE etat WHEN 'accordee' THEN 'revoquee' ELSE 'refusee' END,
                        revoquee_par = CASE WHEN etat = 'accordee' THEN $3 END, revoquee_le = CASE WHEN etat = 'accordee' THEN now() END,
                        decidee_par = CASE WHEN etat = 'accordee' THEN decidee_par ELSE $3 END, decidee_le = coalesce(decidee_le, now())
                  WHERE etablissement_id = $1 AND demande_id = $2 AND (etat = 'demandee' OR (etat = 'accordee' AND fin_le > now()))",
            )
            .bind(etab)
            .bind(demande)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Transaction ouverte sur une demande de la personne, ou n'importe laquelle pour la direction.
    async fn demande_accessible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande: Uuid,
    ) -> Result<TenantTx<'_>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::SupportDemander)
            .await?;
        let tout = self
            .a_action_etablissement(etab, acteur, role, Action::SupportAutoriser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let trouve: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM sup_demande WHERE etablissement_id = $1 AND id = $2 AND ($3 OR ouverte_par = $4) FOR UPDATE",
        )
        .bind(etab)
        .bind(demande)
        .bind(tout)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        trouve.ok_or(DomainError::NotFound)?;
        Ok(tx)
    }

    /// Accorder (avec mot de passe ou passkey) ou refuser. L'accès commence tout de suite et se ferme seul.
    pub async fn support_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        b: &DeciderAutorisation,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::SupportAutoriser)
            .await?;
        if b.accorder {
            self.verifier_mot_de_passe_actuel(
                etab,
                acteur,
                b.mot_de_passe.as_deref().unwrap_or(""),
            )
            .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String,)> = sqlx::query_as(
            "UPDATE sup_autorisation a SET etat = CASE WHEN $3 THEN 'accordee' ELSE 'refusee' END, decidee_par = $4, decidee_le = now(),
                    fin_le = CASE WHEN $3 THEN now() + make_interval(mins => a.duree_minutes) END
               FROM plt_operateur o
              WHERE a.etablissement_id = $1 AND a.id = $2 AND a.etat = 'demandee' AND o.user_id = a.operateur_id
                AND a.demandee_le > now() - interval '7 days'
              RETURNING coalesce(o.nom, 'Équipe ScolIA')",
        )
        .bind(etab)
        .bind(id)
        .bind(b.accorder)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nom,) = l.ok_or(conflit(
            "cette demande d'accès a déjà reçu une réponse, ou a plus de sept jours",
        ))?;
        let mot = if b.accorder { "accordé" } else { "refusé" };
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "support",
            &format!("Accès aux données {mot} à {nom} (équipe ScolIA)"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Coupe un accès en cours : la lecture suivante est refusée.
    pub async fn support_revoquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::SupportAutoriser)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE sup_autorisation SET etat = 'revoquee', revoquee_par = $3, revoquee_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'accordee' AND fin_le > now()",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("cet accès est déjà fermé"));
        }
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "support",
            "Accès de l'équipe ScolIA aux données coupé",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

async fn message(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    auteur: Option<Uuid>,
    operateur: Option<Uuid>,
    texte: &str,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO sup_message (id, etablissement_id, demande_id, auteur_user_id, operateur_id, texte) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(demande)
        .bind(auteur)
        .bind(operateur)
        .bind(texte)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn autorisations(
    conn: &mut PgConnection,
    etab: Uuid,
    seule: Option<Uuid>,
) -> Result<Vec<AutorisationSupport>, EntDbError> {
    #[derive(sqlx::FromRow)]
    struct L {
        id: Uuid,
        numero: i32,
        objet: String,
        nom: String,
        motif: String,
        duree_minutes: i16,
        noms_visibles: bool,
        sujet: Option<String>,
        etat: String,
        demandee_le: DateTime<Utc>,
        decidee_par: Option<String>,
        decidee_le: Option<DateTime<Utc>>,
        fin_le: Option<DateTime<Utc>>,
    }
    let l: Vec<L> = sqlx::query_as(
        "SELECT a.id, d.numero, d.objet, coalesce(o.nom, 'Équipe ScolIA') AS nom, a.motif, a.duree_minutes, a.noms_visibles,
                coalesce(e.prenom || ' ' || e.nom, nullif(btrim(c.libelle), ''), c.code) AS sujet,
                CASE WHEN a.etat = 'accordee' AND a.fin_le <= now() THEN 'terminee' ELSE a.etat END AS etat, a.demandee_le,
                coalesce(nullif(btrim(u.display_name), ''), u.email) AS decidee_par, a.decidee_le, a.fin_le
           FROM sup_autorisation a
           JOIN sup_demande d ON d.etablissement_id = a.etablissement_id AND d.id = a.demande_id
           JOIN plt_operateur o ON o.user_id = a.operateur_id
           LEFT JOIN ent_user u ON u.id = a.decidee_par
           LEFT JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
           LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
          WHERE a.etablissement_id = $1 AND ($2::uuid IS NULL OR a.id = $2)
          ORDER BY a.etat = 'demandee' DESC, a.demandee_le DESC, a.id LIMIT 60",
    )
    .bind(etab)
    .bind(seule)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = l.iter().map(|x| x.id).collect();
    let mut domaines: HashMap<Uuid, Vec<String>> = HashMap::new();
    for (a, d) in sqlx::query_as::<_, (Uuid, String)>(
        "SELECT autorisation_id, domaine FROM sup_autorisation_domaine WHERE etablissement_id = $1 AND autorisation_id = ANY($2) ORDER BY domaine",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    {
        domaines.entry(a).or_default().push(d);
    }
    let mut lues: HashMap<Uuid, Vec<ConsultationSupport>> = HashMap::new();
    for (a, domaine, lignes, noms_visibles, le) in
        sqlx::query_as::<_, (Uuid, String, i32, bool, DateTime<Utc>)>(
            "SELECT autorisation_id, domaine, lignes, noms_visibles, le FROM sup_consultation
          WHERE etablissement_id = $1 AND autorisation_id = ANY($2) ORDER BY le, id",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?
    {
        lues.entry(a).or_default().push(ConsultationSupport {
            domaine,
            lignes,
            noms_visibles,
            le,
        });
    }
    Ok(l.into_iter()
        .map(|x| AutorisationSupport {
            domaines: domaines.remove(&x.id).unwrap_or_default(),
            consultations: lues.remove(&x.id).unwrap_or_default(),
            id: x.id,
            demande_numero: x.numero,
            demande_objet: x.objet,
            intervenant: x.nom,
            motif: x.motif,
            duree_minutes: x.duree_minutes,
            noms_visibles: x.noms_visibles,
            sujet: x.sujet,
            etat: x.etat,
            demandee_le: x.demandee_le,
            decidee_par: x.decidee_par,
            decidee_le: x.decidee_le,
            fin_le: x.fin_le,
        })
        .collect())
}

// ── Côté console de l'opérateur ───────────────────────────────────────────────────────────────────────────────────────

/// Demande d'accès préparée par la console.
#[derive(Debug, Clone, Default)]
pub struct DemanderAcces {
    pub motif: String,
    pub domaines: Vec<String>,
    pub duree_minutes: i16,
    pub noms_visibles: bool,
    pub eleve: Option<Uuid>,
    pub classe: Option<Uuid>,
}

/// Ce que la console affiche : des titres et des lignes de texte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VueSupport {
    pub titres: Vec<&'static str>,
    pub lignes: Vec<Vec<String>>,
}

/// Référence stable et sans signification, pour parler d'une ligne sans nommer personne.
fn reference(id: Uuid) -> String {
    id.simple().to_string()[..8].to_string()
}

/// Équipe habilitée : nom, rôle, date de l'engagement de confidentialité.
const EQUIPE: &str = "coalesce(o.nom, 'Équipe ScolIA') AS nom, o.role, (o.confidentialite_signee_le AT TIME ZONE 'Europe/Paris')::date
       FROM plt_operateur o WHERE o.actif AND o.role IN ('operateur', 'support') ORDER BY o.nom, o.user_id";

/// Personne active de l'équipe, et son nom. `role` vide : exploitation ou support.
async fn operateur(
    conn: &mut PgConnection,
    qui: Uuid,
    role: Option<&str>,
) -> Result<String, EntDbError> {
    let l: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT nom FROM plt_operateur WHERE user_id = $1 AND actif AND role IN ('operateur', 'support') AND ($2::text IS NULL OR role = $2)",
    )
    .bind(qui)
    .bind(role)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.ok_or(refus(
        "intervenant inconnu, inactif, ou non habilité à ce geste",
    ))?
    .0
    .ok_or(refus(
        "posez d'abord le nom montré aux établissements (commande nommer)",
    ))
}

impl PgEnt {
    /// Nom montré aux établissements. L'habilitation elle-même se donne par `plateforme-domaine operateur-ajouter`.
    pub async fn plateforme_operateur_nommer(
        &self,
        qui: Uuid,
        nom: &str,
    ) -> Result<(), EntDbError> {
        let nom = texte_net(nom, 2, 120, "nom de 2 à 120 caractères")?;
        let n = sqlx::query(
            "UPDATE plt_operateur SET nom = $2, modifie_le = now() WHERE user_id = $1 AND actif",
        )
        .bind(qui)
        .bind(nom)
        .execute(self.pool())
        .await
        .map_err(db)?
        .rows_affected();
        (n == 1).then_some(()).ok_or(DomainError::NotFound.into())
    }

    pub async fn plateforme_operateurs(
        &self,
    ) -> Result<Vec<(Uuid, IntervenantSupport)>, EntDbError> {
        Ok(
            sqlx::query_as::<_, (Uuid, String, String, NaiveDate)>(&format!(
                "SELECT o.user_id, {EQUIPE}"
            ))
            .fetch_all(self.pool())
            .await
            .map_err(db)?
            .into_iter()
            .map(|(id, nom, fonction, confidentialite_le)| {
                (
                    id,
                    IntervenantSupport {
                        nom,
                        fonction,
                        confidentialite_le,
                    },
                )
            })
            .collect(),
        )
    }

    /// File du support pour un établissement : ce qui reste à faire d'abord.
    pub async fn plateforme_support_file(&self, etab: Uuid) -> Result<SupportVue, EntDbError> {
        self.support_vue(etab, None, true).await
    }

    /// Répond et change l'état ; la personne qui a ouvert la demande est prévenue.
    pub async fn plateforme_support_repondre(
        &self,
        etab: Uuid,
        numero: i32,
        qui: Uuid,
        texte: &str,
        etat: &str,
    ) -> Result<(), EntDbError> {
        let texte = texte_net(
            texte,
            1,
            4000,
            "écrivez un message, 4 000 caractères au plus",
        )?;
        if !["prise", "attente", "resolue"].contains(&etat) {
            return Err(refus("état : prise, attente ou resolue"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        operateur(&mut tx, qui, None).await?;
        let l: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "UPDATE sup_demande SET etat = $3, prise_par = $4, modifie_le = now(), resolue_le = CASE WHEN $3 = 'resolue' THEN now() END
              WHERE etablissement_id = $1 AND numero = $2 AND etat <> 'close' RETURNING id, ouverte_par, objet",
        )
        .bind(etab)
        .bind(numero)
        .bind(etat)
        .bind(qui)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (id, auteur, objet) = l.ok_or(DomainError::NotFound)?;
        message(&mut tx, etab, id, None, Some(qui), &texte).await?;
        let titre = if etat == "resolue" {
            "Votre demande est résolue"
        } else {
            "L'équipe ScolIA vous a répondu"
        };
        avertir(
            &mut tx,
            etab,
            auteur,
            KIND_REPONSE,
            titre,
            &format!("Demande n° {numero} : {objet}"),
            Uuid::new_v4(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Demande à la direction d'ouvrir des données. Rien ne s'ouvre avant son accord.
    pub async fn plateforme_support_demander_acces(
        &self,
        etab: Uuid,
        numero: i32,
        qui: Uuid,
        b: &DemanderAcces,
    ) -> Result<Uuid, EntDbError> {
        let motif = texte_net(&b.motif, 5, 500, "le motif tient en 5 à 500 caractères")?;
        let domaines: BTreeSet<&str> = b.domaines.iter().map(String::as_str).collect();
        if domaines.is_empty()
            || domaines
                .iter()
                .any(|d| !DOMAINES_SUPPORT.iter().any(|x| x.0 == *d))
        {
            return Err(refus(
                "domaines : comptes, structure, absences, notes, facturation",
            ));
        }
        if !(15..=240).contains(&b.duree_minutes) {
            return Err(refus("durée : de 15 à 240 minutes"));
        }
        if b.eleve.is_some() && b.classe.is_some() {
            return Err(refus("un élève ou une classe, pas les deux"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom = operateur(&mut tx, qui, Some("support")).await?;
        let demande: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM sup_demande WHERE etablissement_id = $1 AND numero = $2 AND etat <> 'close'")
                .bind(etab)
                .bind(numero)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (demande,) = demande.ok_or(DomainError::NotFound)?;
        if let Some(sujet) = b.eleve.or(b.classe) {
            let table = if b.eleve.is_some() {
                "ent_eleve"
            } else {
                "ent_classe"
            };
            let (existe,): (bool,) = sqlx::query_as(&format!(
                "SELECT EXISTS (SELECT 1 FROM {table} WHERE etablissement_id = $1 AND id = $2)"
            ))
            .bind(etab)
            .bind(sujet)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(DomainError::NotFound.into());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO sup_autorisation (id, etablissement_id, demande_id, operateur_id, motif, duree_minutes, noms_visibles, eleve_id, classe_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(demande)
        .bind(qui)
        .bind(&motif)
        .bind(b.duree_minutes)
        .bind(b.noms_visibles)
        .bind(b.eleve)
        .bind(b.classe)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for d in &domaines {
            sqlx::query("INSERT INTO sup_autorisation_domaine (etablissement_id, autorisation_id, domaine) VALUES ($1,$2,$3)")
                .bind(etab)
                .bind(id)
                .bind(d)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journal_mes(
            &mut tx,
            etab,
            None,
            "support",
            &format!(
                "{nom} (équipe ScolIA) demande un accès aux données pour la demande n° {numero}"
            ),
        )
        .await?;
        prevenir(
            self,
            &mut tx,
            etab,
            Action::SupportAutoriser,
            KIND_AUTORISATION,
            ("Accès aux données demandé", "L'équipe ScolIA demande à lire des données pour vous dépanner. Rien ne s'ouvre sans votre accord."),
            id,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// La « vue support » : quelques colonnes d'un domaine, bornées par l'autorisation, sans nom sauf accord exprès.
    ///
    /// L'autorisation est relue sous verrou à chaque appel : une coupure vaut pour la lecture suivante. La trace est écrite dans la
    /// même transaction que la lecture.
    pub async fn plateforme_support_lire(
        &self,
        etab: Uuid,
        autorisation: Uuid,
        qui: Uuid,
        domaine: &str,
    ) -> Result<VueSupport, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        operateur(&mut tx, qui, Some("support")).await?;
        let l: Option<(bool, Option<Uuid>, Option<Uuid>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT a.noms_visibles, a.eleve_id, a.classe_id, a.decidee_le FROM sup_autorisation a
              WHERE a.etablissement_id = $1 AND a.id = $2 AND a.operateur_id = $3 AND a.etat = 'accordee' AND a.fin_le > now()
                AND EXISTS (SELECT 1 FROM sup_autorisation_domaine d WHERE d.etablissement_id = a.etablissement_id
                               AND d.autorisation_id = a.id AND d.domaine = $4)
                FOR SHARE OF a",
        )
        .bind(etab)
        .bind(autorisation)
        .bind(qui)
        .bind(domaine)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (noms, eleve, classe, accordee_le) = l.ok_or(EntDbError::Forbidden)?;
        let (vue, eleves) = lire_domaine(&mut tx, etab, domaine, noms, eleve, classe).await?;
        sqlx::query("INSERT INTO sup_consultation (id, etablissement_id, autorisation_id, domaine, lignes, noms_visibles) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(autorisation)
            .bind(domaine)
            .bind(vue.lignes.len() as i32)
            .bind(noms)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tracer(&mut tx, etab, qui, domaine, accordee_le, &eleves).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Panne bloquante sans responsable joignable : files et compteurs, aucune donnée de personne. La direction est prévenue aussitôt.
    pub async fn plateforme_support_urgence(
        &self,
        etab: Uuid,
        qui: Uuid,
        motif: &str,
    ) -> Result<VueSupport, EntDbError> {
        let motif = texte_net(motif, 5, 500, "le motif tient en 5 à 500 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom = operateur(&mut tx, qui, Some("operateur")).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO sup_urgence (id, etablissement_id, operateur_id, motif) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(etab)
            .bind(qui)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal_mes(
            &mut tx,
            etab,
            None,
            "support",
            &format!("Accès technique d'urgence de {nom} (équipe ScolIA) : {motif}"),
        )
        .await?;
        prevenir(
            self,
            &mut tx,
            etab,
            Action::SupportAutoriser,
            KIND_URGENCE,
            ("Intervention technique d'urgence", "L'équipe ScolIA est intervenue sur une panne. Aucune donnée de personne n'a été ouverte."),
            id,
        )
        .await?;
        let (planifiees, retard, echecs, sessions): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_ntf_remise WHERE etablissement_id = $1 AND statut = 'planifiee'),
                    (SELECT count(*) FROM ent_ntf_remise WHERE etablissement_id = $1 AND statut = 'planifiee'
                        AND planifiee_pour < now() - interval '15 minutes'),
                    (SELECT count(*) FROM ent_ntf_remise WHERE etablissement_id = $1 AND statut IN ('echec_temporaire', 'echec_definitif')
                        AND created_at > now() - interval '1 day'),
                    (SELECT count(*) FROM ent_session WHERE etablissement_id = $1 AND revoked_at IS NULL AND expires_at > now())",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ligne = |a: &str, n: i64| vec![a.to_string(), n.to_string()];
        Ok(VueSupport {
            titres: vec!["Mesure", "Nombre"],
            lignes: vec![
                ligne("Envois en attente", planifiees),
                ligne("Envois en retard de plus de 15 minutes", retard),
                ligne("Envois en échec depuis 24 heures", echecs),
                ligne("Connexions ouvertes", sessions),
            ],
        })
    }
}

type Lecture = (VueSupport, BTreeSet<Uuid>);

/// Restriction commune : un élève, ou les élèves actuels d'une classe, ou tous.
const SUJET: &str = "($2::uuid IS NULL OR e.id = $2) AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM ent_affectation af
        WHERE af.etablissement_id = e.etablissement_id AND af.eleve_id = e.id AND af.classe_id = $3
          AND af.date_debut <= ent_aujourdhui_etab($1) AND (af.date_fin IS NULL OR af.date_fin >= ent_aujourdhui_etab($1))))";

async fn lire_domaine(
    conn: &mut PgConnection,
    etab: Uuid,
    domaine: &str,
    noms: bool,
    eleve: Option<Uuid>,
    classe: Option<Uuid>,
) -> Result<Lecture, EntDbError> {
    let jour = |d: DateTime<Utc>| d.format("%Y-%m-%d %H:%M").to_string();
    // Identité restreinte : jamais nommée au support, même avec l'accord sur les noms, ni l'élève ni les comptes qui lui sont liés.
    let proteges: BTreeSet<Uuid> = sqlx::query_scalar(
        "WITH p AS (SELECT e.id FROM ent_eleve e WHERE e.etablissement_id = $1 AND ent_eleve_confidentiel($1, e.id))
         SELECT id FROM p
         UNION SELECT ec.user_id FROM ent_eleve_compte ec JOIN p ON p.id = ec.eleve_id WHERE ec.etablissement_id = $1
         UNION SELECT l.user_id FROM ent_eleve_lien l JOIN p ON p.id = l.eleve_id WHERE l.etablissement_id = $1 AND l.user_id IS NOT NULL",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    let qui = |id: Uuid, nom: &str| {
        if noms && !proteges.contains(&id) {
            nom.to_string()
        } else {
            reference(id)
        }
    };
    let mut eleves = BTreeSet::new();
    let borne = eleve.is_some() || classe.is_some();
    // Lecture bornée à un élève ou à une classe : ces dossiers sont ouverts, quel que soit le domaine ; chacun reçoit sa trace. Les
    // comptes d'élèves lus sans borne aussi.
    if borne || domaine == "comptes" {
        let ids: Vec<Uuid> = sqlx::query_scalar(&format!(
            "SELECT e.id FROM ent_eleve e WHERE e.etablissement_id = $1 AND {SUJET}
                AND ($4 OR EXISTS (SELECT 1 FROM ent_eleve_compte ec WHERE ec.etablissement_id = $1 AND ec.eleve_id = e.id
                     AND ec.user_id IN (SELECT u.id FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                                         WHERE m.etablissement_id = $1 ORDER BY m.role, u.id LIMIT {LIGNES_MAX})))"
        ))
        .bind(etab)
        .bind(eleve)
        .bind(classe)
        .bind(borne)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        eleves.extend(ids);
    }
    let vue = match domaine {
        "comptes" => {
            // Borné à un élève ou à une classe : les comptes de ces élèves et de leurs responsables.
            let l: Vec<(Uuid, String, String, bool, bool, i64, Option<DateTime<Utc>>)> = sqlx::query_as(
                &format!(
                    "SELECT u.id, coalesce(nullif(btrim(u.display_name), ''), u.email), m.role, u.activation_attendue,
                            m.etat = 'ouvert',
                            (SELECT count(*) FROM ent_passkey_credential k WHERE k.user_id = u.id),
                            (SELECT max(s.created_at) FROM ent_session s WHERE s.user_id = u.id AND s.etablissement_id = m.etablissement_id)
                       FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                      WHERE m.etablissement_id = $1 AND (NOT $4 OR EXISTS (
                            SELECT 1 FROM ent_eleve e WHERE e.etablissement_id = $1 AND {SUJET}
                               AND (EXISTS (SELECT 1 FROM ent_eleve_compte ec WHERE ec.etablissement_id = $1 AND ec.eleve_id = e.id AND ec.user_id = u.id)
                                    OR EXISTS (SELECT 1 FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.eleve_id = e.id AND l.user_id = u.id))))
                      ORDER BY m.role, u.id LIMIT {LIGNES_MAX}"
                ),
            )
            .bind(etab)
            .bind(eleve)
            .bind(classe)
            .bind(borne)
            .fetch_all(conn)
            .await
            .map_err(db)?;
            VueSupport {
                titres: vec![
                    "Compte",
                    "Profil",
                    "Activation",
                    "Accès ouvert",
                    "Passkeys",
                    "Dernière connexion",
                ],
                lignes: l
                    .into_iter()
                    .map(|(id, nom, role, attente, actif, k, vu)| {
                        vec![
                            qui(id, &nom),
                            role,
                            if attente { "en attente" } else { "faite" }.into(),
                            if actif { "oui" } else { "non" }.into(),
                            k.to_string(),
                            vu.map_or("jamais".into(), jour),
                        ]
                    })
                    .collect(),
            }
        }
        "structure" => {
            let l: Vec<(Uuid, String, String, Option<String>, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(&format!(
                "SELECT e.id, e.nom || ' ' || e.prenom, e.status, coalesce(nullif(btrim(c.libelle), ''), c.code), a.date_debut, a.date_fin
                   FROM ent_eleve e JOIN ent_affectation a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                   LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                  WHERE e.etablissement_id = $1 AND {SUJET} ORDER BY a.date_debut DESC, e.id LIMIT {LIGNES_MAX}"
            ))
            .bind(etab)
            .bind(eleve)
            .bind(classe)
            .fetch_all(conn)
            .await
            .map_err(db)?;
            VueSupport {
                titres: vec!["Élève", "État", "Classe", "Depuis", "Jusqu'au"],
                lignes: l
                    .into_iter()
                    .map(|(id, nom, etat, classe, du, au)| {
                        eleves.insert(id);
                        vec![
                            qui(id, &nom),
                            etat,
                            classe.unwrap_or_default(),
                            du.to_string(),
                            au.map(|d| d.to_string()).unwrap_or_default(),
                        ]
                    })
                    .collect(),
            }
        }
        "absences" => {
            // Ni motif, ni qualification : ils peuvent dire une maladie.
            let l: Vec<(Uuid, String, NaiveDate, NaiveDate, String, String)> = sqlx::query_as(&format!(
                "SELECT e.id, e.nom || ' ' || e.prenom, x.jour_debut, x.jour_fin, x.etat, x.source
                   FROM ent_asd_absence x JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
                  WHERE x.etablissement_id = $1 AND {SUJET} ORDER BY x.jour_debut DESC, x.id LIMIT {LIGNES_MAX}"
            ))
            .bind(etab)
            .bind(eleve)
            .bind(classe)
            .fetch_all(conn)
            .await
            .map_err(db)?;
            VueSupport {
                titres: vec!["Élève", "Du", "Au", "État", "Origine"],
                lignes: l
                    .into_iter()
                    .map(|(id, nom, du, au, etat, source)| {
                        eleves.insert(id);
                        vec![qui(id, &nom), du.to_string(), au.to_string(), etat, source]
                    })
                    .collect(),
            }
        }
        "notes" => {
            // Les évaluations et leur état, jamais une note. Bornée à un élève ou une classe : celles où ils ont un résultat.
            let l: Vec<(Uuid, NaiveDate, String, bool, i64)> = sqlx::query_as(&format!(
                "SELECT v.id, v.date_eval, v.etat, v.publiee_le IS NOT NULL,
                        (SELECT count(*) FROM eva_resultat r WHERE r.etablissement_id = v.etablissement_id AND r.evaluation_id = v.id)
                   FROM eva_evaluation v
                  WHERE v.etablissement_id = $1 AND (NOT $4 OR EXISTS (
                        SELECT 1 FROM eva_resultat r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
                         WHERE r.etablissement_id = v.etablissement_id AND r.evaluation_id = v.id AND {SUJET}))
                  ORDER BY v.date_eval DESC, v.id LIMIT {LIGNES_MAX}"
            ))
            .bind(etab)
            .bind(eleve)
            .bind(classe)
            .bind(borne)
            .fetch_all(conn)
            .await
            .map_err(db)?;
            VueSupport {
                titres: vec!["Évaluation", "Date", "État", "Publiée", "Résultats"],
                lignes: l
                    .into_iter()
                    .map(|(id, le, etat, publiee, n)| {
                        vec![
                            reference(id),
                            le.to_string(),
                            etat,
                            if publiee { "oui" } else { "non" }.into(),
                            n.to_string(),
                        ]
                    })
                    .collect(),
            }
        }
        "facturation" => {
            let l: Vec<(String, String, i64, Option<DateTime<Utc>>)> = sqlx::query_as(&format!(
                "SELECT f.numero, f.statut, f.total_centimes, f.emise_at FROM ent_fac_facture f
                  WHERE f.etablissement_id = $1 AND (NOT $4 OR EXISTS (
                        SELECT 1 FROM ent_fac_ligne g JOIN ent_eleve e ON e.etablissement_id = g.etablissement_id AND e.id = g.eleve_id
                         WHERE g.etablissement_id = f.etablissement_id AND g.facture_id = f.id AND {SUJET}))
                  ORDER BY f.created_at DESC, f.id LIMIT {LIGNES_MAX}"
            ))
            .bind(etab)
            .bind(eleve)
            .bind(classe)
            .bind(borne)
            .fetch_all(conn)
            .await
            .map_err(db)?;
            VueSupport {
                titres: vec!["Facture", "État", "Total", "Émise le"],
                lignes: l
                    .into_iter()
                    .map(|(numero, statut, total, emise)| {
                        vec![
                            numero,
                            statut,
                            crate::contrat::euros(total),
                            emise.map(jour).unwrap_or_default(),
                        ]
                    })
                    .collect(),
            }
        }
        _ => return Err(EntDbError::Forbidden),
    };
    Ok((vue, eleves))
}

/// Une ligne par dossier d'élève ouvert, visible de la famille : « Support ScolIA, intervention autorisée le … ».
async fn tracer(
    conn: &mut PgConnection,
    etab: Uuid,
    qui: Uuid,
    domaine: &str,
    accordee_le: DateTime<Utc>,
    eleves: &BTreeSet<Uuid>,
) -> Result<(), EntDbError> {
    if eleves.is_empty() {
        return Ok(());
    }
    let maintenant = Utc::now();
    sqlx::query("SELECT public.acc_trace_assurer_partitions($1)")
        .bind(maintenant.date_naive())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let action = format!("support_{domaine}");
    for e in eleves {
        sqlx::query(
            "INSERT INTO acc_trace (id, etablissement_id, le, acteur_compte_id, acteur_role, fonction_code, fonction_libelle, service_code,
                                    service_libelle, nature, section, action, sujet_eleve_id, affichable, protegee, support_editeur,
                                    support_intervention_le)
             VALUES ($1,$2,$3,$4,'support','support','Support ScolIA','support','Support ScolIA','consultation',
                     public.acc_trace_section($5), $5, $6, true, public.acc_trace_protegee($2, $6, public.acc_trace_section($5)), true,
                     ent_aujourdhui_etab($2, $7))",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(maintenant)
        .bind(qui)
        .bind(&action)
        .bind(e)
        .bind(accordee_le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Conservation : une demande close depuis trois ans part avec ses messages, ses autorisations et leur rapport ; une intervention
/// d'urgence, trois ans après ; un dépôt de comparaison et ses écarts, deux ans après.
impl PgEnt {
    pub async fn support_nettoyer(&self, etab: Uuid, jour: NaiveDate) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM sup_demande WHERE etablissement_id = $1 AND etat IN ('resolue', 'close') AND modifie_le < $2::date - interval '3 years'",
        )
        .bind(etab)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let m = sqlx::query("DELETE FROM rep_doublon_depot WHERE etablissement_id = $1 AND depose_le < $2::date - interval '2 years'")
            .bind(etab)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        let u = sqlx::query("DELETE FROM sup_urgence WHERE etablissement_id = $1 AND le < $2::date - interval '3 years'")
            .bind(etab)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n + m + u)
    }

    pub async fn support_nettoyer_partout(&self) -> Result<i64, EntDbError> {
        let mut n = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("support_nettoyage"),
        )
        .await?
        {
            let jour = self.jour_etablissement(etab).await?;
            match self.support_nettoyer(etab, jour).await {
                Ok(x) => n += x as i64,
                Err(e) => tracing::warn!(error = %e, "support : nettoyage non fait"),
            }
        }
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_ecran_part_sans_identifiant() {
        assert_eq!(
            ecran_net("/web/eleves/6f1c3c80-1111/notes?x=1"),
            "eleves/notes"
        );
        assert_eq!(ecran_net(""), "");
    }

    #[test]
    fn une_reference_ne_dit_pas_l_identifiant_entier() {
        assert_eq!(reference(Uuid::nil()).len(), 8);
    }
}
