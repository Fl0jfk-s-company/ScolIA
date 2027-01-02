//! Tâches de fond (outbox, expéditions, passages quotidiens, purges, rapprochements), partagées par **tous** les
//! binaires qui servent l'ENT (`ent-api` et le serveur web) : sans elles, la liste « À faire » n'est jamais
//! rapprochée, les publications programmées ne sortent pas et les rappels ne partent pas.

use crate::AppState;

/// Démarre les tâches de fond, attend `travail` (le service HTTP), puis les arrête proprement. Un binaire qui les
/// veut pour toute sa vie passe `std::future::pending()`.
///
/// Une base restaurée dont les effacements ne sont pas refaits (R-RG22) sert, fermée, mais ne lance aucune tâche : elle écrirait à des
/// personnes effacées. Les tâches partent dès que le rejeu est fait, sans redémarrage.
pub async fn pendant<F: std::future::Future>(state: &AppState, travail: F) -> F::Output {
    let mut travail = std::pin::pin!(travail);
    tokio::select! {
        r = &mut travail => return r,
        () = attendre_rejeu(&state.ent) => {}
    }
    let veille = {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                verifier_rejeu(&ent).await;
            }
        })
    };
    let r = taches_pendant(state, travail).await;
    veille.abort();
    r
}

/// À appeler avant la première requête : une base restaurée, ou dont on ne peut pas savoir si elle l'est, se ferme avant de servir.
pub async fn avant_de_servir(state: &AppState) {
    signaler_rejeu(state.ent.rejeu_verifier_au_demarrage().await);
}

/// Compare la base au journal des effacements ; vrai si rien ne manque. Une panne du stockage n'arrête pas un ENT ouvert : elle est
/// signalée, et la porte « Données réelles » refuse de s'ouvrir tant qu'elle dure.
async fn verifier_rejeu(ent: &ent_db::PgEnt) -> bool {
    signaler_rejeu(ent.rejeu_verifier_partout().await)
}

fn signaler_rejeu(etat: Result<bool, ent_db::EntDbError>) -> bool {
    match etat {
        Ok(false) => return true,
        Ok(true) => tracing::error!(
            "base restaurée : des effacements restent à refaire, l'ENT reste fermé (ent-api rejouer-suppressions --executer)"
        ),
        Err(e) => tracing::error!("journal des effacements non vérifié : {e}"),
    }
    false
}

/// Retient les tâches de fond (envois compris) tant qu'aucune vérification n'a réussi : une base restaurée sans le script ne doit
/// rien adresser à une personne effacée parce que le journal était illisible au démarrage.
async fn attendre_rejeu(ent: &ent_db::PgEnt) {
    while !verifier_rejeu(ent).await {
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
    }
}

async fn taches_pendant<F: std::future::Future>(state: &AppState, travail: F) -> F::Output {
    // Socle 2 (S2-0) : distribution de l'outbox (réactions entre domaines) en
    // tâche de fond. Désactivable (`ENT_OUTBOX_DISTRIBUTEUR=0`) pour un
    // déploiement où un processus dédié s'en charge.
    let distributeur = distributeur_actif().then(|| {
        let d = std::sync::Arc::new(
            state
                .ent
                .distributeur(ent_db::outbox::ConfigDistribution::default()),
        );
        (d.clone(), d.lancer())
    });

    // Socle 1 A8 : les retraits de passkeys demandés avec délai s'appliquent seuls.
    let ent = state.ent.clone();
    tokio::spawn(async move {
        loop {
            match ent.appliquer_retraits_passkeys_echus().await {
                Ok(0) => {}
                Ok(n) => tracing::info!("{n} retrait(s) de passkeys appliqué(s)"),
                Err(e) => tracing::warn!("retraits de passkeys : {e}"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        }
    });

    // Socle 16 M8 : à la majorité de l'élève, ses responsables sortent des fils ouverts par l'établissement.
    let ent = state.ent.clone();
    tokio::spawn(async move {
        loop {
            if let Err(e) = ent.appliquer_majorite_messagerie_tache().await {
                tracing::warn!("majorité dans la messagerie : {e}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });

    // Cases « professeur principal » cochées avant qu'elles ne nomment la mission : rattrapées une fois.
    let ent = state.ent.clone();
    tokio::spawn(async move {
        match ent.pp_rattraper_partout().await {
            Ok(0) => {}
            Ok(n) => tracing::info!("{n} mission(s) de professeur principal rattrapée(s)"),
            Err(e) => tracing::warn!("rattrapage des professeurs principaux : {e}"),
        }
    });

    // Inscriptions (I0) : expédition des messages mis en file par les réactions, hors de
    // toute transaction métier (reprise et échecs tracés en base).
    let expediteur_inscriptions = distributeur_actif().then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                // Socle 3 (I5) : publie les décisions dont l'heure programmée par la direction est venue
                // (aucune décision n'est prise ici), puis expédie les messages qu'elles mettent en file.
                if let Some(r) = ent
                    .tache_de_fond_valeur("inscriptions.decisions_echues", &instance_id(), || {
                        ent.publier_decisions_echues_tache(chrono::Utc::now())
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(
                            n,
                            "décisions d'inscription publiées à l'heure programmée"
                        ),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("publication des décisions d'inscription : {e}"),
                    }
                }
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("inscriptions.sans_reponse", &instance_id(), || {
                        ent.clore_reinscriptions_echues_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("réinscriptions sans réponse : {e}");
                }
                if let Err(e) = ent.expedier_envois_accueil_public(50).await {
                    tracing::warn!("expédition des envois d'accueil : {e}");
                }
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("inscriptions.envois", &instance_id(), || {
                        ent.expedier_envois_inscriptions(50)
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("expédition des envois d'inscription : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            }
        })
    });
    // S2-5 (ADM-04) : balayage des délégations échues (enregistre l'expiration et publie
    // `delegation.expiree` une fois). Les droits, eux, s'éteignent par la date seule.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                // Socle 31 (AU1) : passage tracé, verrou entre instances.
                if let Err(e) = ent
                    .tache_de_fond("delegation.balayage", &instance_id(), || async {
                        ent.delegations_balayer(domain_eleve::today_utc())
                            .await
                            .map(|_| 0)
                    })
                    .await
                {
                    tracing::warn!("balayage des délégations : {e}");
                }
                if let Err(e) = ent.purger_passages_taches().await {
                    tracing::warn!("purge du journal des passages : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(600)).await;
            }
        });
    }
    // Premier degré : prévient des appels non clôturés à l'heure limite (une fois par personne et demi-journée).
    if distributeur_actif() {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = ent
                    .tache_de_fond("ecole.appels_retard", &instance_id(), || async {
                        ent.ecole_alerter_appels_en_retard(chrono::Utc::now())
                            .await
                            .map(|n| n as i64)
                    })
                    .await
                {
                    tracing::warn!("alerte des appels en retard : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(600)).await;
            }
        });
    }
    // Socle 10, lot T4 (EDT-238) : un changement de dernière minute sans accusé une heure avant alerte la vie scolaire.
    if distributeur_actif() {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = ent
                    .tache_de_fond("edt.accuses", &instance_id(), || async {
                        ent.edt_alerter_non_accuses(chrono::Utc::now()).await.map(|n| n as i64)
                    })
                    .await
                {
                    tracing::warn!("alerte des changements non vus : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            }
        });
    }
    // Socle 10, lot T2 : les séances suivent les fermetures, jours fériés, grilles et services changés après publication.
    if distributeur_actif() {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Err(e) = ent
                    .tache_de_fond("edt.regeneration", &instance_id(), || async {
                        ent.edt_regenerer_en_attente().await.map(|n| n as i64)
                    })
                    .await
                {
                    tracing::warn!("recalcul des séances : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Rendez-vous d'inscription et portes ouvertes : reconfirmation avant le jour (une fois par rendez-vous) et purge.
    if distributeur_actif() {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let _ = ent
                    .tache_de_fond(
                        "inscriptions.rdv_reconfirmations",
                        &instance_id(),
                        || async {
                            let mut echec = false;
                            match ent.demander_reconfirmations_rdv_insc().await {
                                Ok(n) if n > 0 => {
                                    tracing::info!(n, "reconfirmations de rendez-vous demandées")
                                }
                                Ok(_) => {}
                                Err(e) => {
                                    echec = true;
                                    tracing::warn!("reconfirmation des rendez-vous : {e}")
                                }
                            }
                            if let Err(e) = ent.purger_accueil_public().await {
                                echec = true;
                                tracing::warn!("purge des rendez-vous et visiteurs : {e}");
                            }
                            if let Err(e) = ent
                                .purger_listes_crous(domain_eleve::horloge::jour_paris())
                                .await
                            {
                                echec = true;
                                tracing::warn!("purge des listes CROUS : {e}");
                            }
                            etapes(echec)
                        },
                    )
                    .await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Demandes (N1) : un établissement neuf reçoit les services et les démarches par défaut, sans geste de sa part.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let r = ent
                    .tache_de_fond("demandes.ouverture", &instance_id(), || async {
                        let n = ent.ouvrir_demandes_partout().await?;
                        if n > 0 {
                            tracing::info!(demarches = n, "démarches ouvertes par défaut");
                        }
                        Ok(n as i64)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("ouverture des démarches : {e}");
                }
                let r = ent
                    .tache_de_fond("portail.nettoyage", &instance_id(), || async {
                        let n = ent.portail_nettoyer_partout().await?;
                        if n > 0 {
                            tracing::info!(
                                lignes = n,
                                "rappels de l'année passée et nombres d'audience anciens effacés"
                            );
                        }
                        Ok(n)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("nettoyage du portail : {e}");
                }
                let r = ent
                    .tache_de_fond("support.nettoyage", &instance_id(), || async {
                        ent.support_nettoyer_partout().await
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("nettoyage du support : {e}");
                }
                let r = ent
                    .tache_de_fond("comptes.relances_activation", &instance_id(), || async {
                        let n = ent
                            .activation_relancer_partout(&crate::routes::base_url_publique())
                            .await?;
                        if n > 0 {
                            tracing::info!(comptes = n, "comptes non activés relancés");
                        }
                        Ok(n)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("relances d'activation : {e}");
                }
                let r = ent
                    .tache_de_fond("appel.operations.purge", &instance_id(), || async {
                        let n = ent.purger_operations_appel_partout().await?;
                        Ok(n as i64)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("purge du journal d'appel hors ligne : {e}");
                }
                let r = ent
                    .tache_de_fond("demandes.purge", &instance_id(), || async {
                        let n = ent.purger_demandes_partout().await?;
                        if n > 0 {
                            tracing::info!(demandes = n, "demandes échues purgées");
                        }
                        Ok(i64::from(n))
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("purge des demandes : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(600)).await;
            }
        });
    }
    // Socle 31 : passage des règles que l'établissement a créées puis fait valider (aucune par défaut). Toutes les heures :
    // chaque règle ne produit qu'une fois par élève et par période, et seulement des tâches.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(180)).await;
            loop {
                let r = ent
                    .tache_de_fond("regles.balayage", &instance_id(), || async {
                        let n = ent.regles_balayer_partout().await?;
                        if n > 0 {
                            tracing::info!(taches = n, "tâches créées par les règles");
                        }
                        // Sous le même verrou : une seule instance purge le journal.
                        if let Err(e) = ent.regles_journal_purger_partout().await {
                            tracing::warn!("purge du journal des règles : {e}");
                        }
                        Ok(n as i64)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("passage des règles : {e}");
                }
                let r = ent
                    .tache_de_fond("controles.passage", &instance_id(), || async {
                        Ok(ent.controles_passer_partout().await? as i64)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("passage des contrôles : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 5 (S3, STR-94) : exécution des levées programmées de fermetures exceptionnelles. Une
    // levée = un événement ; la levée programmée est effacée dans la même transaction, donc la
    // tâche est rejouable sans doublon de message.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let r = ent
                    .tache_de_fond("structure.fermetures_levees", &instance_id(), || async {
                        let n = ent.structure_fermetures_levees_tache().await?;
                        if n > 0 {
                            tracing::info!(fermetures = n, "levées programmées exécutées");
                        }
                        Ok(n as i64)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("levées programmées de fermetures : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 5 (STR-16, STR-20) : ouvertures d'année programmées et fin des réouvertures temporaires.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let r = ent
                    .tache_de_fond("structure.annees_scolaires", &instance_id(), || async {
                        Ok(ent.ref_annees_tache().await? as i64)
                    })
                    .await;
                if let Err(e) = r {
                    tracing::warn!("années scolaires : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 12 (AS4) : arrêt du décompte du mois terminé, au jour métier de chaque établissement. Idempotent :
    // un mois déjà arrêté n'est jamais réécrit, la tâche peut tourner à chaque passage.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("assiduite.arret_mois", &instance_id(), || {
                        ent.assiduite_arret_mois_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(mois = n, "mois d'assiduité arrêtés"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("arrêt du mois d'assiduité : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 12 (AS5) : relance graduée des absences sans motif, au jour métier de chaque établissement. Inactive
    // tant que `vie_scolaire.relance_justificatif` n'est pas basculée sur la brique ; idempotente (une étape ne
    // part qu'une fois par épisode).
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("assiduite.relance_justificatif", &instance_id(), || {
                        ent.assiduite_relance_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(etapes = n, "relances d'assiduité"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("relance d'assiduité : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 12 (AS6) : vérification de l'appel au jour métier de chaque établissement (chaque minute) : relance
    // automatique de l'appel non fait (une seule fois par séance, à `début + délai`) et alerte de l'élève exclu de
    // cours non arrivé. Idempotente : la base garantit l'unicité de la relance.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("assiduite.verification", &instance_id(), || {
                        ent.assiduite_verification_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(faits = n, "vérification d'assiduité"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("vérification d'assiduité : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 13, lot D0 (DV-03) : effacement R511-13 IV des sanctions échues, au jour métier de chaque établissement,
    // en profondeur et par paquets, puis rejeu du registre. Idempotent (une sanction effacée ne l'est qu'une fois).
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let r = ent
                    .tache_de_fond(
                        "discipline.effacement_sanctions",
                        &instance_id(),
                        || async {
                            let n = ent.discipline_effacement_tache().await?;
                            if n > 0 {
                                tracing::info!(sanctions = n, "sanctions effacées (R511-13 IV)");
                            }
                            Ok(n as i64)
                        },
                    )
                    .await;
                if let Err(e) = r {
                    tracing::warn!("effacement des sanctions : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 13, lot D2 (DIS-153) : rappel de la veille des retenues du lendemain, une fois par affectation
    // (idempotent : la base marque `rappel_emis_le`). Toutes les heures, au jour métier de chaque établissement.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("discipline.rappels_retenue", &instance_id(), || {
                        ent.discipline_rappels_retenue_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(rappels = n, "rappels de retenue"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("rappels de retenue : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 13 (EQ072) : séances de retenue des huit prochaines semaines, une fois par jour, idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("discipline.seances_retenue", &instance_id(), || {
                        ent.discipline_seances_auto_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(seances = n, "séances de retenue créées"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("séances de retenue : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(86400)).await;
            }
        });
    }
    // Rappels et préparations du quotidien (signatures, lectures, candidats, majorités, bourses, orientation, paie) :
    // toutes les heures, idempotent, chaque automatisme a sa case sur la page des réglages.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("automatismes.quotidien", &instance_id(), || {
                        ent.automatismes_p32_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(gestes = n, "rappels et préparations automatiques"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("automatismes du quotidien : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 48, lot CG3b : brouillons des demandes d'achat récurrentes arrivées à échéance (idempotent : une échéance, une issue)
    // et relances des demandes soumises sans décision. Toutes les heures, au jour de Paris.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let _ = ent
                    .tache_de_fond("achats.passage", &instance_id(), || async {
                        let mut echec = false;
                        match ent.cg_achats_tache().await {
                            Ok((g, r)) if g + r > 0 => tracing::info!(
                                brouillons = g,
                                relances = r,
                                "achats récurrents et relances"
                            ),
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("achats récurrents et relances : {e}")
                            }
                        }
                        etapes(echec)
                    })
                    .await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 13, lot D10 (DIS-238) : évaluation des règles de vigilance actives, au jour métier de chaque
    // établissement. Toutes les heures ; idempotente (une alerte non close par élève et par règle, un fait compté une
    // fois). Une alerte n'est jamais une sanction (R-DS14).
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("discipline.vigilance", &instance_id(), || {
                        ent.discipline_vigilance_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(alertes = n, "alertes de vigilance"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("vigilance : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 41 (I2) : rappel d'un appel de nuit non validé à l'heure limite (une seule fois par niveau :
    // surveillant, puis CPE d'astreinte). Chaque minute ; idempotent, la base garantit l'unicité.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("internat.rappels", &instance_id(), || {
                        ent.internat_rappels_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(rappels = n, "rappels d'appel de nuit"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("rappels d'appel de nuit : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 41 (I3) : veille des sorties de l'internat : cas « retard de retour » et « non récupéré » au-delà du
    // seuil, sorties jamais utilisées qui expirent, sorties à venir revues (personne devenue interdite). Chaque
    // minute ; idempotent (un seul cas ouvert par élève et par nuit).
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("internat.sorties", &instance_id(), || {
                        ent.internat_sorties_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => {
                            tracing::info!(sorties = n, "veille des sorties d'internat")
                        }
                        Ok(_) => {}
                        Err(e) => tracing::warn!("veille des sorties d'internat : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 43 (R-PS18) : élèves non récupérés après la fin d'une activité de garde, chaque minute ; idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("periscolaire.non_recuperes", &instance_id(), || {
                        ent.periscolaire_veille_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(alertes = n, "élèves non récupérés"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("veille des non récupérés : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 40 (RES-181) : prévisions J-7, J-1 et J0 figées seules ; idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("repas.previsions", &instance_id(), || ent.repas_previsions_tache())
                    .await
                    .transpose()
                {
                    tracing::warn!("prévision des repas : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(900)).await;
            }
        });
    }
    // Socle 40 (RES-148) : rappel du jeudi aux habitués de la réservation ; une clé par semaine, rejouable.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("repas.rappels", &instance_id(), || ent.repas_rappels_tache())
                    .await
                    .transpose()
                {
                    tracing::warn!("rappel de réservation des repas : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 40 (RES-120) : inscription au service des élèves dont l'inscription vient d'être validée ; idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("repas.inscriptions", &instance_id(), || ent.repas_inscriptions_tache())
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(eleves = n, "inscriptions à la restauration posées"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("inscriptions à la restauration : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(900)).await;
            }
        });
    }
    // Socle 47 (IND-154) : résumé hebdomadaire de pilotage aux abonnés, le lundi ; une fois par semaine et par personne.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("pilotage.resume_hebdo", &instance_id(), || ent.pilotage_resume_tache())
                    .await
                    .transpose()
                {
                    tracing::warn!("résumé de pilotage : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 40 (RES-225) : signal facultatif au CPE ; ne fait rien sans réglage ; idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("repas.signal_cpe", &instance_id(), || ent.repas_signal_cpe_tache())
                    .await
                    .transpose()
                {
                    tracing::warn!("signal restauration au CPE : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(21600)).await;
            }
        });
    }
    // Socle 43 (PSC-132) : propositions de places échues ; ne fait rien sans réglage ; idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("periscolaire.propositions", &instance_id(), || ent.periscolaire_propositions_tache())
                    .await
                    .transpose()
                {
                    tracing::warn!("propositions de places périscolaires : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(21600)).await;
            }
        });
    }
    // Socle 45 (BIB6) : élèves attendus au CDI et non arrivés, toutes les 5 minutes.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("cdi.non_arrives", &instance_id(), || ent.cdi_non_arrives_tache())
                    .await
                    .transpose()
                {
                    tracing::warn!("non arrivés au CDI : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(300)).await;
            }
        });
    }
    // Socle 35 (IN9) : rappel avant la fin d'un accès de personne de confiance.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("inclusion.delegations", &instance_id(), || ent.inclusion_delegations_rappel_tache())
                    .await
                    .transpose()
                {
                    tracing::warn!("rappel des accès de confiance : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(21600)).await;
            }
        });
    }
    // Socle 14 (AC0) : anonymisation des visites de plus de 6 mois, chaque heure ; idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let _ = ent
                    .tache_de_fond("accueil.registre", &instance_id(), || async {
                        let mut echec = false;
                        match ent.accueil_tache().await {
                            Ok(n) if n > 0 => {
                                tracing::info!(
                                    visites = n,
                                    "anonymisation du registre des visiteurs"
                                )
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("anonymisation du registre des visiteurs : {e}")
                            }
                        }
                        etapes(echec)
                    })
                    .await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 2 (S2-8) : expédition des notifications (e-mail, SMS, push) et rappels
    // de rendez-vous, en tâches de fond. Désactivables (`ENT_NOTIFICATIONS_EXPEDITEUR=0`).
    let expediteur = notifications_actives().then(|| {
        let x = std::sync::Arc::new(
            state
                .ent
                .expediteur(ent_db::notifications::ConfigExpedition::default()),
        );
        // Socle 16 : e-mail de secours des messages avec les familles restés non lus (délai réglé par établissement).
        let _courriels = {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    if let Some(Err(e)) = ent
                        .tache_de_fond_valeur(
                            "messagerie.courriels_secours",
                            &instance_id(),
                            || ent.msg_courriels_secours_tache(),
                        )
                        .await
                        .transpose()
                    {
                        tracing::warn!("e-mails de secours de la messagerie : {e}");
                    }
                }
            })
        };
        // Socle 33 : rappels des rendez-vous en visio et fermeture des salles dépassées.
        {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                    let media = crate::visio_classe_media::serveur_media()
                        .ok()
                        .map(|(_, m)| m);
                    if let Some(Err(e)) = ent
                        .tache_de_fond_valeur("visio.passage", &instance_id(), || {
                            ent.visio_passage_tache(media.as_deref(), chrono::Utc::now())
                        })
                        .await
                        .transpose()
                    {
                        tracing::warn!(error = %e, "passage de la visioconférence en échec");
                    }
                }
            });
        }
        let rappels = {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                loop {
                    if let Some(Err(e)) = ent
                        .tache_de_fond_valeur("rdv.rappels", &instance_id(), || async {
                            let maintenant = chrono::Utc::now();
                            // Les deux moteurs, même quand le premier échoue.
                            let anciens = ent.emettre_rappels_rdv_regles(maintenant).await;
                            let nouveaux = ent.agenda_rappels_rdv(maintenant, None).await?;
                            Ok(anciens? + nouveaux)
                        })
                        .await
                        .transpose()
                    {
                        tracing::warn!(error = %e, "rappels de rendez-vous en échec");
                    }
                    // RD-05 : rendez-vous dont le responsable a perdu son lien avec l'enfant.
                    if let Some(Err(e)) = ent
                        .tache_de_fond_valeur("rdv.liens_rompus", &instance_id(), || {
                            ent.reviser_rdv_liens_rompus(chrono::Utc::now(), None)
                        })
                        .await
                        .transpose()
                    {
                        tracing::warn!(error = %e, "revue des rendez-vous à lien rompu en échec");
                    }
                    // R-AG13 : rendez-vous individuels dont la famille n'est plus joignable → « à revoir ».
                    if let Err(e) = ent.agenda_reviser_rdv_liens(chrono::Utc::now(), None).await {
                        tracing::warn!(error = %e, "revue des rendez-vous individuels en échec");
                    }
                    // AGD-208 : place libérée proposée au premier de la liste d'attente d'une campagne.
                    if let Err(e) = ent
                        .agenda_campagne_attente_servir(chrono::Utc::now(), None)
                        .await
                    {
                        tracing::warn!(error = %e, "liste d'attente des campagnes en échec");
                    }
                    // D-058 : un cours rétabli dans la salle fait tomber la réservation.
                    if let Some(Err(e)) = ent
                        .tache_de_fond_valeur("agenda.reservations_edt", &instance_id(), || {
                            ent.agenda_reviser_reservations_edt(chrono::Utc::now(), None)
                        })
                        .await
                        .transpose()
                    {
                        tracing::warn!(error = %e, "revue des réservations de lieux en échec");
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                }
            })
        };
        (x.clone(), x.lancer(), rappels)
    });

    // Socle 2 (E4) : tâche quotidienne de l'élève (statuts dérivés, majorité, identités
    // annoncées devenues effectives). Idempotente, lancée toutes les heures car « le jour »
    // dépend du fuseau de chaque établissement. Désactivable (`ENT_TACHES_ELEVES=0`).
    let taches_eleves = taches_eleves_actives().then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("eleve.tache_quotidienne", &instance_id(), || {
                        ent.tache_nocturne_eleves()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(b) => tracing::info!(?b, "tâche quotidienne des élèves"),
                        Err(e) => tracing::warn!("tâche quotidienne des élèves : {e}"),
                    }
                }
                // Lot E6 (ELV-22) : détection des doublons, une fois par jour et par établissement
                // (le passage du jour est mémorisé en base ; les appels suivants ne font rien).
                if let Some(r) = ent
                    .tache_de_fond_valeur("eleve.doublons", &instance_id(), || {
                        ent.tache_doublons_eleves()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => {
                            tracing::info!(etablissements = n, "détection des doublons d'élèves")
                        }
                        Ok(_) => {}
                        Err(e) => tracing::warn!("détection des doublons d'élèves : {e}"),
                    }
                }
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("paiements.mandats_caducs", &instance_id(), || {
                        ent.mandats_caducs_tache(domain_eleve::horloge::jour_paris())
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("caducité des mandats : {e}");
                }
                // Stages : le calendrier les passe « en cours » puis « terminé » (sans effet quand rien n'a changé).
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("stages.avancement", &instance_id(), || {
                        ent.avancer_etats_stages_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("avancement des stages : {e}");
                }
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("stages.relances", &instance_id(), || {
                        ent.relancer_periodes_stage_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("relances de stage : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        })
    });

    // Suites du 18 novembre : passages quotidiens des voyages (alertes d'échéance des acomptes fournisseurs, purge
    // à 30 jours des exports CSV de l'argent) et balayage borné des objets orphelins (photos d'élèves, exports),
    // sur le MÊME planificateur : idempotent, lancé toutes les heures car « le jour » dépend du fuseau de chaque
    // établissement ; y passe aussi l'arrêt automatique des notes des périodes (socle 21, M8). Désactivable (`ENT_TACHES_VOYAGES_OBJETS=0`).
    let taches_voyages_objets = taches_voyages_objets_actives().then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(120)).await;
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("voyages.passages_quotidiens", &instance_id(), || {
                        ent.passages_quotidiens(None)
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(b)
                            if b.acomptes_alertes
                                + b.exports_purges
                                + b.photos_orphelines
                                + b.exports_orphelins
                                + b.copies_documents
                                + b.periodes_arretees
                                + b.publications_automatiques
                                + b.fin_de_periode
                                + b.regie_relances
                                + b.pilotage_calculs
                                + b.voyages_rappels_relances
                                + b.erreurs
                                > 0 =>
                        {
                            tracing::info!(
                                ?b,
                                "passages quotidiens des voyages et balayage des objets"
                            )
                        }
                        Ok(_) => {}
                        Err(e) => tracing::warn!(
                            "passages quotidiens des voyages et balayage des objets : {e}"
                        ),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        })
    });

    // Socle 21 (V3b, F7) : publications automatiques des évaluations (programmées, délai maximal, rappels), boucle
    // DÉDIÉE toutes les 5 minutes : une publication programmée sort au plus 6 minutes après l'heure choisie
    // (`passages_quotidiens::RETARD_MAX_PUBLICATION_PROGRAMMEE_SECONDES`). Idempotent. Désactivable
    // (`ENT_PUBLICATIONS_EVALUATIONS=0`).
    let publications_evaluations =
        (!valeur_desactivante(&std::env::var("ENT_PUBLICATIONS_EVALUATIONS").unwrap_or_default()))
            .then(|| {
                let ent = state.ent.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(150)).await;
                    loop {
                        if let Some(r) = ent
                            .tache_de_fond_valeur(
                                "evaluations.publications_auto",
                                &instance_id(),
                                || ent.eva_v3_publications_automatiques_tous(chrono::Utc::now()),
                            )
                            .await
                            .transpose()
                        {
                            match r {
                                Ok(b) if b.programmees + b.delai_max + b.rappels > 0 => {
                                    tracing::info!(?b, "publications automatiques des évaluations")
                                }
                                Ok(_) => {}
                                Err(e) => tracing::warn!(
                                    "publications automatiques des évaluations : {e}"
                                ),
                            }
                        }
                        // Lot V15 (EVA-247) : mises en ligne programmées des bulletins, même cadence.
                        if let Some(r) = ent
                            .tache_de_fond_valeur(
                                "evaluations.mises_en_ligne",
                                &instance_id(),
                                || ent.eva_v15_publications_programmees_tous(chrono::Utc::now()),
                            )
                            .await
                            .transpose()
                        {
                            match r {
                                Ok(b) if b.executees + b.echouees > 0 => {
                                    tracing::info!(?b, "mises en ligne programmées des bulletins")
                                }
                                Ok(_) => {}
                                Err(e) => {
                                    tracing::warn!("mises en ligne programmées des bulletins : {e}")
                                }
                            }
                        }
                        tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                    }
                })
            });

    // Socle 29 (P2) : rapprochement de l'index des tâches (reprise initiale, appels non faits,
    // réparation des événements perdus). Idempotent, toutes les 10 minutes ; l'affichage ne dépend
    // jamais de lui (revérification à la lecture, R-PO3). Désactivable (`ENT_AFAIRE_RAPPROCHEMENT=0`).
    let rapprochement_afaire = (std::env::var("ENT_AFAIRE_RAPPROCHEMENT").as_deref() != Ok("0"))
        .then(|| {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(90)).await;
                loop {
                    if let Some(r) = ent
                        .tache_de_fond_valeur("afaire.rapprochement", &instance_id(), || {
                            ent.rapprocher_afaire_tous(chrono::Utc::now())
                        })
                        .await
                        .transpose()
                    {
                        match r {
                            Ok(n) if n > 0 => {
                                tracing::info!(ecarts = n, "rapprochement de l'index des tâches")
                            }
                            Ok(_) => {}
                            Err(e) => tracing::warn!("rapprochement de l'index des tâches : {e}"),
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(600)).await;
                }
            })
        });

    // Socle 15 (A2) : purge programmée des pièces et du fil des absences de personnel à leur date de
    // conservation (jamais sous gel), une fois par heure et par établissement (le jour dépend du fuseau de
    // chaque établissement). Idempotente. Désactivable (`ENT_TACHES_ABSENCES=0`).
    let taches_absences =
        (std::env::var("ENT_TACHES_ABSENCES").unwrap_or_default() != "0").then(|| {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(90)).await;
                loop {
                    // Impact des absences à venir : rattrape une nouvelle version d'EDT (CAP-46).
                    if let Some(r) = ent
                        .tache_de_fond_valeur("absences.impacts", &instance_id(), || {
                            ent.recalculer_impacts_a_venir()
                        })
                        .await
                        .transpose()
                    {
                        match r {
                            Ok(b) if b.a_revoir > 0 => {
                                tracing::info!(?b, "impacts d'absences à revoir")
                            }
                            Ok(_) => {}
                            Err(e) => tracing::warn!("recalcul des impacts d'absences : {e}"),
                        }
                    }
                    if let Some(Err(e)) = ent
                        .tache_de_fond_valeur("remplacements.purge", &instance_id(), || {
                            ent.purger_remplacements_echus()
                        })
                        .await
                        .transpose()
                    {
                        tracing::warn!("purge des demandes de remplacement : {e}");
                    }
                    if let Some(r) = ent
                        .tache_de_fond_valeur("absences.purge_pieces", &instance_id(), || {
                            ent.purger_echeances(None)
                        })
                        .await
                        .transpose()
                    {
                        match r {
                            Ok(b) if b.pieces_purgees > 0 || b.messages_supprimes > 0 => {
                                tracing::info!(?b, "purge des pièces d'absences de personnel")
                            }
                            Ok(_) => {}
                            Err(e) => {
                                tracing::warn!("purge des pièces d'absences de personnel : {e}")
                            }
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                }
            })
        });

    // Socle 15 (A4) : expiration des sollicitations de remplacement (20 minutes le jour même), envoi de celles
    // que la plage calme avait différées, alerte d'accusé manquant. Chaque minute, idempotente.
    let sollicitations_absences = (std::env::var("ENT_TACHES_ABSENCES").unwrap_or_default() != "0")
        .then(|| {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(45)).await;
                loop {
                    if let Some(r) = ent
                        .tache_de_fond_valeur("absences.sollicitations", &instance_id(), || {
                            ent.traiter_sollicitations()
                        })
                        .await
                        .transpose()
                    {
                        match r {
                            Ok(b) if b.expirees > 0 || b.accuses_manquants > 0 => {
                                tracing::info!(?b, "sollicitations de remplacement")
                            }
                            Ok(_) => {}
                            Err(e) => tracing::warn!("sollicitations de remplacement : {e}"),
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            })
        });

    // Socle 27 (G5) : alertes H-24 et H-6 avant l'échéance de notification à la CNIL d'une violation non réglée.
    // Toutes les 5 minutes, idempotente (une alerte par palier et par violation).
    let violations_echeances = (std::env::var("ENT_TACHES_VIOLATIONS").unwrap_or_default() != "0")
        .then(|| {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(75)).await;
                loop {
                    if let Some(r) = ent
                        .tache_de_fond_valeur("violations.echeances", &instance_id(), || {
                            ent.violations_echeances_tache()
                        })
                        .await
                        .transpose()
                    {
                        match r {
                            Ok(n) if n > 0 => tracing::info!(n, "alertes d'échéance CNIL envoyées"),
                            Ok(_) => {}
                            Err(e) => tracing::warn!("alertes d'échéance CNIL : {e}"),
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                }
            })
        });

    // Calendrier de l'année (I-029) : dates calculées recalculées chaque jour.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(80)).await;
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("annee.jalons", &instance_id(), || {
                        ent.jalons_passage_quotidien(chrono::Utc::now())
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("calendrier de l'année : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(86_400)).await;
            }
        });
    }

    // Socle 15 (A5) : état du remplacement des absences longues (« nommé » → « en cours » → « terminé »), une
    // seule notification par étape. Chaque minute, idempotente.
    let remplacements_absences = (std::env::var("ENT_TACHES_ABSENCES").unwrap_or_default() != "0")
        .then(|| {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(50)).await;
                loop {
                    if let Some(r) = ent
                        .tache_de_fond_valeur("planning.remplacements", &instance_id(), || {
                            ent.avancer_etats_remplacement()
                        })
                        .await
                        .transpose()
                    {
                        match r {
                            Ok(b) if b.etapes_changees > 0 => {
                                tracing::info!(?b, "état du remplacement")
                            }
                            Ok(_) => {}
                            Err(e) => tracing::warn!("état du remplacement : {e}"),
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(60)).await;
                }
            })
        });

    // Socle 15 (A6) : remontée hebdomadaire du remplacement de courte durée. Chaque heure, idempotente : elle ne
    // prépare que la semaine passée, une seule fois (S-1516 : lundi, paramétrable plus tard).
    let remontees_rcd =
        (std::env::var("ENT_TACHES_ABSENCES").unwrap_or_default() != "0").then(|| {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(70)).await;
                loop {
                    if let Some(r) = ent
                        .tache_de_fond_valeur("rcd.remontees", &instance_id(), || {
                            ent.preparer_remontees_hebdomadaires()
                        })
                        .await
                        .transpose()
                    {
                        match r {
                            Ok(b) if b.preparees > 0 => {
                                tracing::info!(?b, "remontées RCD préparées")
                            }
                            Ok(_) => {}
                            Err(e) => tracing::warn!("remontées RCD : {e}"),
                        }
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
                }
            })
        });

    // Facturation : une passe par établissement et par jour (brouillons à jour, aides et gestes, relances proposées ;
    // jamais d'envoi ni d'émission). Désactivable (`ENT_TACHES_FACTURATION=0`).
    if std::env::var("ENT_TACHES_FACTURATION").as_deref() != Ok("0") {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(120)).await;
            loop {
                let _ = ent
                    .tache_de_fond("finances.facturation", &instance_id(), || async {
                        let mut echec = false;
                        if let Err(e) = ent.finances_passe_tous().await {
                            echec = true;
                            tracing::warn!("passe de facturation : {e}");
                        }
                        etapes(echec)
                    })
                    .await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }

    // Comptabilité (CG1) : les faits des finances passent en brouillard, les oublis sont signalés.
    if std::env::var("ENT_TACHES_COMPTABILITE").as_deref() != Ok("0") {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(180)).await;
            loop {
                let _ = ent
                    .tache_de_fond("comptabilite.faits", &instance_id(), || async {
                        let mut echec = false;
                        if let Err(e) = ent.cg_comptabilisation_planifiee_tous().await {
                            echec = true;
                            tracing::warn!("comptabilisation planifiée : {e}");
                        }
                        etapes(echec)
                    })
                    .await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }

    // Socle 36 (SO3, R-SOC35) : une préoccupation non prise en charge dans le délai de l'établissement devient
    // visible de la cellule de protection. Idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("suivi.escalade_preoccupations", &instance_id(), || {
                        ent.preoccupations_escalader_tache()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(paliers = n, "préoccupations escaladées"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("escalade des préoccupations : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(600)).await;
            }
        });
    }
    // Socle 36 (SO9, SOC-331) : déménagement ou nouveau responsable après un dossier de protection récent, la cellule est prévenue.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent.tache_de_fond_valeur("suivi.alertes_dossier", &instance_id(), || ent.so9_alertes_tache()).await.transpose() {
                    tracing::warn!("alertes de dossier : {e}");
                }
                // SOC-246 : trop de dossiers ouverts en une heure par un même compte.
                if let Some(Err(e)) = ent.tache_de_fond_valeur("suivi.lecture_massive", &instance_id(), || ent.suivi_lectures_massives_tache()).await.transpose() {
                    tracing::warn!("alerte de lecture massive : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent.tache_de_fond_valeur("stages.purge", &instance_id(), || ent.stages_purge_tache()).await.transpose() {
                    tracing::warn!("purge des données de stage : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(86400)).await;
            }
        });
    }
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent.tache_de_fond_valeur("stages.conventions_incompletes", &instance_id(), || ent.stages_alertes_incompletes_tache()).await.transpose() {
                    tracing::warn!("conventions incomplètes : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent.tache_de_fond_valeur("examens.campagnes_relances", &instance_id(), || ent.examens_campagnes_tache()).await.transpose() {
                    tracing::warn!("relances d'aménagements : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent.tache_de_fond_valeur("examens.rappel_veille", &instance_id(), || ent.examens_rappels_tache()).await.transpose() {
                    tracing::warn!("rappels d'épreuves : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Rappels d'orientation (activités, échéances Affelnet et Parcoursup, suivis sans solution). Idempotents.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent.tache_de_fond_valeur("orientation.rappels", &instance_id(), || ent.orientation_rappels_tache()).await.transpose() {
                    tracing::warn!("rappels d'orientation : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Demandes en retard et heures non déclarées (avis au service), résumé hebdomadaire du cahier aux familles
    // (préparé seulement le dimanche à partir de 17 h). Idempotents.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("demandes.retards", &instance_id(), || {
                        ent.demandes_retards_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("demandes en retard : {e}");
                }
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("demandes.hse_non_declarees", &instance_id(), || {
                        ent.demandes_hse_non_declarees_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("heures non déclarées : {e}");
                }
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("cahier.resume_hebdomadaire", &instance_id(), || {
                        ent.cdt_resumes_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("résumé hebdomadaire du cahier : {e}");
                }
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("formulaires.avis", &instance_id(), || {
                        ent.frm_avis_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("avis des formulaires : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(900)).await;
            }
        });
    }
    // Socle 17 : une publication programmée part à son heure ; une publication arrivée à sa date de fin s'éteint.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("publications.echeances", &instance_id(), || {
                        ent.pub_echeances_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("échéances des publications : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 17, AN6 : résumé hebdomadaire des publications non lues (jour et heure réglés par l'établissement).
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("publications.resume", &instance_id(), || {
                        ent.pub_resume_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("résumé hebdomadaire des publications : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(900)).await;
            }
        });
    }
    // Socle 27 : alertes à 10 puis 3 jours de l'échéance d'une demande de droits. Idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("droits.echeances", &instance_id(), || {
                        ent.droits_echeances_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("alertes d'échéance des demandes de droits : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }

    // Socle 44 (astreinte) : alertes de sécurité oubliées et sans accusé (relais).
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("materiel.veille", &instance_id(), || {
                        ent.materiel_veille_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("veille du matériel : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        });
    }
    // Socle 44 (RM8, RM9) : préventif, conventions et rentrée. Idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("materiel.preventif", &instance_id(), || {
                        ent.preventif_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("entretien préventif : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("materiel.rentree", &instance_id(), || {
                        ent.rentree_rappels_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("rappels de rentrée : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 36 (SO4) : demandes d'élèves adressées à un adulte qui ne peut pas les lire. Idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("suivi.demandes_sans_lecteur", &instance_id(), || {
                        ent.demandes_sans_lecteur_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("demandes sans lecteur : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 44 (RM7) : échéances de sécurité des locaux. Idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("securite_locaux.echeances", &instance_id(), || {
                        ent.securite_rappels_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("rappels de sécurité des locaux : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 44 (RM5) : copies prêtes non retirées, fichiers orphelins et fichiers à imprimer échus.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("copies.repro", &instance_id(), || {
                        ent.copies_repro_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("passage de la reprographie : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }

    // Audit EQ081 : propositions de signalement d'absentéisme préparées sans attendre qu'on les demande.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("assiduite.signalements", &instance_id(), || {
                        ent.assiduite_signalements_tache()
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("préparation des signalements d'assiduité : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(6 * 3600)).await;
            }
        });
    }

    // EQ100 : campagnes d'inscription programmées, ouvertes et fermées à leurs dates. Toutes les heures ; idempotent.
    {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur(
                        "inscriptions.campagnes_programmees",
                        &instance_id(),
                        || ent.campagnes_programmees_tache(domain_eleve::horloge::jour_paris()),
                    )
                    .await
                    .transpose()
                {
                    match r {
                        Ok(n) if n > 0 => tracing::info!(campagnes = n, "campagnes programmées"),
                        Ok(_) => {}
                        Err(e) => tracing::warn!("campagnes programmées : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        });
    }
    // Socle 27 (G12) : gels des demandes de droit, retours et sorties d'élèves, reprise des effacements validés. Toutes
    // les heures, idempotent. Désactivable (`ENT_TACHE_CONFORMITE=0`).
    let _conformite = (!valeur_desactivante(
        &std::env::var("ENT_TACHE_CONFORMITE").unwrap_or_default(),
    ))
    .then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(180)).await;
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("rgpd.conformite", &instance_id(), || {
                        ent.tache_conformite()
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(b) if b != Default::default() => {
                            tracing::info!(?b, "tâche de conformité")
                        }
                        Ok(_) => {}
                        Err(e) => tracing::warn!("tâche de conformité : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        })
    });

    // Personnel : échéances (fins d'essai, de CDD, visites) recalculées et avenants échus appliqués, toutes les
    // six heures car « le jour » dépend du fuseau. Idempotent. Désactivable (`ENT_TACHES_RH=0`).
    let _echeances_rh = (std::env::var("ENT_TACHES_RH").unwrap_or_default() != "0").then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(180)).await;
            loop {
                if let Some(r) = ent
                    .tache_de_fond_valeur("personnel.echeances", &instance_id(), || {
                        ent.rh_passage_nocturne(chrono::Utc::now())
                    })
                    .await
                    .transpose()
                {
                    match r {
                        Ok(_) => {}
                        Err(e) => tracing::warn!("échéances du personnel : {e}"),
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(21600)).await;
            }
        })
    });

    // Socle 49 (RH3c) : mois échus acquis, congés validés au socle 15 décomptés, annulés recrédités. Idempotent.
    // Désactivable avec les autres tâches RH (`ENT_TACHES_RH=0`).
    let _compteurs_rh = (std::env::var("ENT_TACHES_RH").unwrap_or_default() != "0").then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(200)).await;
            loop {
                if let Some(Err(e)) = ent
                    .tache_de_fond_valeur("rh.compteurs", &instance_id(), || {
                        ent.rh_passage_compteurs(chrono::Utc::now())
                    })
                    .await
                    .transpose()
                {
                    tracing::warn!("compteurs de congés : {e}");
                }
                // Formations obligatoires à recycler ou périmées : un avis par échéance, jamais deux.
                if let Err(e) = ent.rh_prevenir_formations(chrono::Utc::now()).await {
                    tracing::warn!("avis de formation : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(900)).await;
            }
        })
    });

    // MSE-D01 : purge périodique des sessions et jetons expirés (désactivable : `ENT_PURGE_PERIODE_SECONDES`
    // bornée entre 60 s et 24 h ; une heure par défaut).
    let purge_periodique =
        crate::purge::lancer(state.ent.clone(), crate::purge::periode_depuis_env());

    // Socle 15 (A7) : heures constatées depuis les appels faits (socle 12) et file DSN J+5. Toutes les cinq minutes,
    // idempotentes : une heure déjà constatée n'est jamais recréée.
    let heures_absences =
        (std::env::var("ENT_TACHES_ABSENCES").unwrap_or_default() != "0").then(|| {
            let ent = state.ent.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(90)).await;
                loop {
                    let _ = ent
                        .tache_de_fond("paie.heures_dsn", &instance_id(), || async {
                            let mut echec = false;
                            match ent.constater_heures_assurees().await {
                                Ok(b) if b.constatees > 0 => {
                                    tracing::info!(?b, "heures constatées")
                                }
                                Ok(_) => {}
                                Err(e) => {
                                    echec = true;
                                    tracing::warn!("heures constatées : {e}")
                                }
                            }
                            if let Err(e) = ent.preparer_dsn_planifie().await {
                                echec = true;
                                tracing::warn!("file DSN : {e}");
                            }
                            // A8 : rattrapages dus (création manquante, créneaux assurés par l'appel, relance J+10, échéance).
                            // A9 : une fermeture de l'établissement neutralise les absences du jour (impacts « sans objet »).
                            if let Err(e) = ent.neutraliser_absences_fermees().await {
                                echec = true;
                                tracing::warn!("fermeture : {e}");
                            }
                            match ent.suivre_rattrapages().await {
                                Ok(b)
                                    if b.crees + b.relances + b.alertes_echeance + b.soldes > 0 =>
                                {
                                    tracing::info!(?b, "rattrapages suivis")
                                }
                                Ok(_) => {}
                                Err(e) => {
                                    echec = true;
                                    tracing::warn!("rattrapages : {e}")
                                }
                            }
                            etapes(echec)
                        })
                        .await;
                    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
                }
            })
        });

    // Socle 7 (D5b) : analyse antivirus des pièces en quarantaine et purge des objets des pièces infectées.
    // Fermé par défaut : sans `CLAMAV_ADDR`, l'analyse n'est pas lancée et aucune pièce ne sort de quarantaine.
    // `ENT_TACHES_PIECES=0` désactive les deux tâches (processus dédié).
    let taches_pieces_actives = std::env::var("ENT_TACHES_PIECES").unwrap_or_default() != "0";
    let analyse_pieces = if !taches_pieces_actives {
        None
    } else if let Some(av) = ent_db::documents_pieces_taches::antivirus_depuis_env() {
        let ent = state.ent.clone();
        Some(tokio::spawn(async move {
            loop {
                let _ = ent
 .tache_de_fond("documents.analyse", &instance_id(), || async {
 let mut echec = false;
                match ent.analyser_pieces_tache(av.clone(), 20).await {
                    Ok(b) if b.antivirus_indisponible => {
                        tracing::warn!("antivirus indisponible : pièces maintenues en quarantaine")
                    }
                    Ok(b) if b.analyses != Default::default() => {
                        tracing::info!(analyses = ?b.analyses, "pièces analysées")
                    }
                    Ok(_) => {}
                    Err(e) => {
 echec = true;
 tracing::warn!("analyse des pièces : {e}")
 },
                }
                // Messagerie (M5) : mêmes règles — pièces jointes en quarantaine, antivirus puis normalisation.
                match ent.analyser_pieces_messagerie_tache(av.clone(), 20).await {
                    Ok(b) if b.antivirus_indisponible => {
                        tracing::warn!("antivirus indisponible : pièces de messagerie maintenues en quarantaine")
                    }
                    Ok(b) if b != Default::default() => {
                        tracing::info!(analyses = ?b, "pièces de messagerie analysées")
                    }
                    Ok(_) => {}
                    Err(e) => {
 echec = true;
 tracing::warn!("analyse des pièces de messagerie : {e}")
 },
                }
                if let Err(e) = ent.col_analyser_pieces_tache(av.clone(), 20).await {
                    echec = true;
 tracing::warn!("analyse des pièces entre collègues : {e}");
                }
 etapes(echec)
 })
 .await;
                tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        }))
    } else {
        tracing::warn!(
            "CLAMAV_ADDR absente : aucune analyse antivirus, les pièces déposées restent en quarantaine (fermé par défaut)"
        );
        None
    };
    // Socle 7 (D7) : envois de documents par lot, dont les envois programmés. `ENT_TACHES_LOTS=0` désactive la tâche.
    let lots_documents = (std::env::var("ENT_TACHES_LOTS").unwrap_or_default() != "0").then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                let _ = ent
                    .tache_de_fond("documents.envois_lots", &instance_id(), || async {
                        let mut echec = false;
                        let moteur = crate::moteur_documents::MoteurDocuments::depuis_env();
                        if let Err(e) = ent.traiter_envois_documents_tache(&moteur.moteur()).await {
                            echec = true;
                            tracing::warn!("envois de documents par lot : {e}");
                        }
                        etapes(echec)
                    })
                    .await;
                tokio::time::sleep(std::time::Duration::from_secs(30)).await;
            }
        })
    });
    let purge_pieces = taches_pieces_actives.then(|| {
        let ent = state.ent.clone();
        let retention = ent_db::documents_pieces_taches::retention_infectees_depuis_env();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(120)).await;
            loop {
                let _ = ent
                    .tache_de_fond("conservation.purges", &instance_id(), || async {
                        let mut echec = false;
                        // Socle 27 (G3a, E1) : destruction des pièces d'identité des demandes de droits closes, demandée
                        // à la clôture et rejouée tant que le magasin ne l'a pas confirmée.
                        match ent.droits_destruction_pieces_tache().await {
                            Ok(n) if n > 0 => {
                                tracing::info!(
                                    n,
                                    "pièces d'identité de demandes de droits détruites"
                                )
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("destruction des pièces d'identité (droits) : {e}")
                            }
                        }
                        // Retour d'un absent : son suppléant sort de ses conversations.
                        match ent.suppleances_echues_tache().await {
                            Ok(n) if n > 0 => {
                                tracing::info!(n, "suppléances de messagerie terminées")
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("fin des suppléances de messagerie : {e}")
                            }
                        }
                        // Conservation de la messagerie entre collègues (durée réglée par établissement).
                        if let Err(e) = ent.col_purger_tache().await {
                            echec = true;
                            tracing::warn!("purge de la messagerie entre collègues : {e}");
                        }
                        // Socle 27 (G3b) : objets des extraits remis, supprimés à la fin de la mise à disposition (7 jours).
                        match ent.droits_extraits_purger_tache().await {
                            Ok(n) if n > 0 => tracing::info!(n, "fichiers d'extraits RGPD purgés"),
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("purge des extraits RGPD : {e}")
                            }
                        }
                        // Socle 30 (assistant IA) : conversations échues effacées (démarrage puis toutes les heures).
                        match ent.ia_conversations_purger_tous().await {
                            Ok(n) if n > 0 => {
                                tracing::info!(n, "conversations de l'assistant effacées")
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("effacement des conversations de l'assistant : {e}")
                            }
                        }
                        // Socle 30 (CH3) : contenu des actions proposées et jamais confirmées, effacé après leur délai.
                        match ent.brouillon_purger_tous().await {
                            Ok(n) if n > 0 => {
                                tracing::info!(n, "contenus de brouillons de l'assistant effacés")
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("effacement des brouillons de l'assistant : {e}")
                            }
                        }
                        // Socle 28 (MS5) : essais de reprise de fichier jamais repris et lignes écartées, effacés après 30 jours.
                        match ent.reprise_essais_purger_tous().await {
                            Ok(n) if n > 0 => {
                                tracing::info!(n, "lignes d'essais de reprise effacées")
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("effacement des essais de reprise : {e}")
                            }
                        }
                        // Socle 30 (AST-281) : le détail nominatif du journal de l'assistant est effacé après un an.
                        match ent.ia_journal_purger_tous().await {
                            Ok(n) if n > 0 => {
                                tracing::info!(n, "lignes du journal de l'assistant dépersonnalisées")
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("dépersonnalisation du journal de l'assistant : {e}")
                            }
                        }
                        // Socle 27 (G4) : partitions mensuelles des traces d'accès créées à l'avance (mois courant et deux suivants).
                        if let Err(e) = ent.acces_partitions_assurer().await {
                            echec = true;
                            tracing::warn!("partitions des traces d'accès : {e}");
                        }
                        // Alertes d'accès (RGP-196) puis purge des partitions échues (RGP-198) : idempotentes, une fois par heure.
                        match ent.acces_alertes_evaluer_tous_a(chrono::Utc::now()).await {
                            Ok(n) if n > 0 => tracing::info!(n, "alertes d'accès créées"),
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("alertes d'accès : {e}")
                            }
                        }
                        match ent.acces_purger_a(chrono::Utc::now()).await {
                            Ok(r) if !r.purgees.is_empty() || !r.differees.is_empty() => {
                                tracing::info!(
                                    purgees = r.purgees.len(),
                                    differees = r.differees.len(),
                                    "purge des traces d'accès"
                                )
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("purge des traces d'accès : {e}")
                            }
                        }
                        match ent.purger_objets_pieces_infectees_tache(retention).await {
                            Ok(b) if b.purges > 0 || b.echecs > 0 => {
                                tracing::info!(?b, "objets de pièces infectées purgés")
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("purge des pièces infectées : {e}")
                            }
                        }
                        // Messagerie (M5) : originaux des pièces refusées (infectées 7 jours, rejetées 30 jours par défaut).
                        let (j_inf, j_rej) = ent_db::retention_pieces_msg_depuis_env();
                        match ent
                            .purger_pieces_messagerie_refusees_tache(j_inf, j_rej)
                            .await
                        {
                            Ok(b) if b.purges > 0 || b.echecs > 0 => {
                                tracing::info!(
                                    ?b,
                                    "originaux de pièces de messagerie refusées purgés"
                                )
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("purge des pièces de messagerie refusées : {e}")
                            }
                        }
                        // Socle 48 (CG20) : fichiers des courriels de factures rejetés, après le délai réglé par établissement.
                        match ent.cg_courriels_purger_tache().await {
                            Ok(n) if n > 0 => tracing::info!(n, "courriels rejetés purgés"),
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("purge des courriels rejetés : {e}")
                            }
                        }
                        // Socle 3 (I3) : fichiers des dossiers d'inscription non aboutis, après le délai de recours.
                        match ent
                            .purger_pieces_non_aboutis_tache(
                                ent_db::inscriptions_pieces::PURGE_NON_ABOUTIS_JOURS,
                            )
                            .await
                        {
                            Ok(b) if b.dossiers > 0 || b.echecs > 0 => {
                                tracing::info!(
                                    ?b,
                                    "pièces de dossiers d'inscription non aboutis purgées"
                                )
                            }
                            Ok(_) => {}
                            Err(e) => {
                                echec = true;
                                tracing::warn!("purge des pièces d'inscription : {e}")
                            }
                        }
                        etapes(echec)
                    })
                    .await;
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        })
    });

    // Socle 32 (espaces de travail, ET0–ET1) : réservations de quota expirées, corbeille (30 jours), élagage des versions et
    // analyse antivirus des fichiers déposés. **Fermé par défaut** : sans `CLAMAV_ADDR`, rien n'est analysé et aucun fichier
    // déposé n'est visible des autres membres. Une fois par heure (et au démarrage) : proposition d'un espace pour chaque cours
    // de l'année en cours qui n'en a pas (ETR-100, idempotente). `ENT_TACHES_ESPACES=0` désactive la tâche (processus dédié).
    let taches_espaces = (std::env::var("ENT_TACHES_ESPACES").unwrap_or_default() != "0").then(|| {
        let ent = state.ent.clone();
        let antivirus = ent_db::documents_pieces_taches::antivirus_depuis_env();
        if antivirus.is_none() {
            tracing::warn!("CLAMAV_ADDR absente : les fichiers déposés dans les espaces restent invisibles des autres membres (fermé par défaut)");
        }
        tokio::spawn(async move {
            let mut derniere_proposition: Option<std::time::Instant> = None;
            loop {
 let _ = ent
 .tache_de_fond("espaces.passage", &instance_id(), || async {
 let mut echec = false;
                if derniere_proposition.is_none_or(|d| d.elapsed().as_secs() >= 3600) {
                    derniere_proposition = Some(std::time::Instant::now());
                    match ent.espaces_proposer_cours_tous_etablissements(chrono::Utc::now()).await {
                        Ok(b) if b.proposes > 0 => tracing::info!(?b, "espaces : espaces de cours proposés"),
                        Ok(_) => {}
                        Err(e) => {
 echec = true;
 tracing::warn!("espaces : proposition des espaces de cours : {e}")
 },
                    }
                }
                match ent.espaces_tache_tous_etablissements(antivirus.clone(), chrono::Utc::now()).await {
                    Ok((liberees, purge, elaguees, analyse)) => {
                        if liberees + purge.effaces + purge.gardes + elaguees + analyse.saines + analyse.infectees > 0 {
                            tracing::info!(liberees, ?purge, elaguees, ?analyse, "espaces : tâches de fond");
                        }
                        if analyse.indisponibles > 0 {
                            tracing::warn!(indisponibles = analyse.indisponibles, "espaces : analyse indisponible, fichiers maintenus invisibles");
                        }
                    }
                    Err(e) => {
 echec = true;
 tracing::warn!("espaces : tâches de fond : {e}")
 },
                }
 etapes(echec)
 })
 .await;
 tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            }
        })
    });

    // Socle 7, lot D6 : les circuits de signature dont l'échéance est passée sont clos, une fois par heure.
    let echeances_signatures = distributeur_actif().then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
                match ent.expirer_circuits_tous_etablissements().await {
                    Ok(n) if n > 0 => tracing::info!(expires = n, "signatures : circuits échus clos"),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("signatures : expiration des circuits : {e}"),
                }
                // Socle 6, PRS-104 : la fenêtre d'observation est d'une heure, la passe aussi.
                if let Err(e) = ent.acces_massifs_signaler_tous_etablissements().await {
                    tracing::warn!("accès massifs : {e}");
                }
                // Socle 45, CDI-280 : exemplaires de série restés chez un élève sorti du cours.
                if let Err(e) = ent.cdi_series_hors_cours_tous_etablissements().await {
                    tracing::warn!("CDI : veille des séries : {e}");
                }
                // Socle 20, CDT-266 : aménagements de délai appliqués par défaut aux travaux publiés.
                if let Err(e) = ent.cdt_amenagements_auto_tous_etablissements().await {
                    tracing::warn!("cahier : aménagements par défaut : {e}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
            }
        })
    });

    // Socle 33, lot VI12 : purge de la visio (détail des connexions à 30 jours, journal, contacts, enregistrements expirés),
    // une fois par jour. Sans service d'enregistrement réel, les fichiers à effacer sont signalés, jamais perdus de vue.
    let purge_visio = distributeur_actif().then(|| {
        let ent = state.ent.clone();
        tokio::spawn(async move {
            loop {
 let _ = ent
 .tache_de_fond("visio.purge", &instance_id(), || async {
 let mut echec = false;
                match ent.visio_purger_tous_etablissements(None, chrono::Utc::now()).await {
                    Ok(b) if b.enregistrements_restants > 0 => {
                        tracing::warn!(?b, "visio : enregistrements expirés non effacés (aucun service d'enregistrement)")
                    }
                    Ok(_) => {}
                    Err(e) => {
 echec = true;
 tracing::warn!("visio : purge planifiée : {e}")
 },
                }
 etapes(echec)
 })
 .await;
 tokio::time::sleep(std::time::Duration::from_secs(86_400)).await;
            }
        })
    });

    let resultat = travail.await;
    if let Some(t) = echeances_signatures {
        t.abort();
    }
    if let Some(t) = purge_visio {
        t.abort();
    }
    purge_periodique.abort();
    if let Some(t) = lots_documents {
        t.abort();
    }
    if let Some(t) = expediteur_inscriptions {
        t.abort();
    }
    if let Some(t) = taches_eleves {
        t.abort();
    }
    if let Some(t) = taches_voyages_objets {
        t.abort();
    }
    if let Some(t) = publications_evaluations {
        t.abort();
    }
    if let Some(t) = rapprochement_afaire {
        t.abort();
    }
    if let Some(t) = taches_absences {
        t.abort();
    }
    if let Some(t) = analyse_pieces {
        t.abort();
    }
    if let Some(t) = purge_pieces {
        t.abort();
    }
    if let Some(t) = taches_espaces {
        t.abort();
    }
    if let Some(t) = sollicitations_absences {
        t.abort();
    }
    if let Some(t) = violations_echeances {
        t.abort();
    }
    if let Some(t) = remplacements_absences {
        t.abort();
    }
    if let Some(t) = remontees_rcd {
        t.abort();
    }
    if let Some(t) = heures_absences {
        t.abort();
    }
    if let Some((d, tache)) = distributeur {
        d.arreter();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), tache).await;
    }
    if let Some((x, tache, rappels)) = expediteur {
        x.arreter();
        rappels.abort();
        let _ = tokio::time::timeout(std::time::Duration::from_secs(10), tache).await;
    }
    resultat
}

/// Identifiant de l'instance pour le journal des passages (hôte et processus ; aucune donnée personnelle).
fn instance_id() -> String {
    let hote = std::env::var("HOSTNAME").unwrap_or_else(|_| "local".to_string());
    format!(
        "{}:{}",
        hote.chars().take(60).collect::<String>(),
        std::process::id()
    )
}

fn notifications_actives() -> bool {
    !matches!(
        std::env::var("ENT_NOTIFICATIONS_EXPEDITEUR")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "false" | "non" | "off"
    )
}

/// Passages quotidiens des voyages et balayage des objets : actifs sauf `ENT_TACHES_VOYAGES_OBJETS=0|false|non|off`.
fn taches_voyages_objets_actives() -> bool {
    !valeur_desactivante(&std::env::var("ENT_TACHES_VOYAGES_OBJETS").unwrap_or_default())
}

fn valeur_desactivante(v: &str) -> bool {
    matches!(
        v.trim().to_ascii_lowercase().as_str(),
        "0" | "false" | "non" | "off"
    )
}

/// Résultat d'un passage à plusieurs étapes : en échec si l'une d'elles a échoué (journal des tâches de fond).
fn etapes(echec: bool) -> Result<i64, ent_db::EntDbError> {
    if echec {
        return Err(ent_db::EntDbError::ConflitDossier(
            "une étape a échoué",
        ));
    }
    Ok(0)
}

fn taches_eleves_actives() -> bool {
    !matches!(
        std::env::var("ENT_TACHES_ELEVES")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "false" | "non" | "off"
    )
}

fn distributeur_actif() -> bool {
    !matches!(
        std::env::var("ENT_OUTBOX_DISTRIBUTEUR")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "false" | "non" | "off"
    )
}

#[cfg(test)]
mod tests_planificateur {
    use super::valeur_desactivante;

    /// Les passages quotidiens des voyages se désactivent par la variable d'environnement, comme les autres tâches.
    #[test]
    fn la_variable_desactive_les_passages_quotidiens() {
        for v in ["0", "false", "NON", " off "] {
            assert!(valeur_desactivante(v), "{v}");
        }
        for v in ["", "1", "true", "oui"] {
            assert!(!valeur_desactivante(v), "{v}");
        }
    }
}

#[cfg(test)]
mod tests_declarations {
    /// Une tâche de fond non déclarée au catalogue est refusée à chaque passage : elle ne tournerait jamais.
    #[test]
    fn toute_tache_lancee_est_declaree() {
        let source = include_str!("taches.rs");
        let mut vus = 0;
        for morceau in source.split(".tache_de_fond").skip(1) {
            let Some(reste) = morceau.split_once('(').map(|(_, r)| r.trim_start()) else { continue };
            let Some(code) = reste.strip_prefix('"').and_then(|r| r.split_once('"')).map(|(c, _)| c) else { continue };
            assert!(ent_db::auto_taches::tache_declaree(code).is_some(), "tâche non déclarée : {code}");
            vus += 1;
        }
        assert!(vus > 5, "lecture des tâches lancées");
    }
}
