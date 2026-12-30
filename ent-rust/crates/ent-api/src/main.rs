use ent_api::{app, boot_from_env};

// Console de l'éditeur : violations de la plateforme (socle 27, complément G5 ; pas de route HTTP).
mod console_contacts;
mod console_contrat;
mod console_referentiels;
mod console_support;
mod console_suppression;
mod console_violations;
use tracing_subscriber::EnvFilter;

/// Format des journaux : `text` (défaut, lisible en console) ou `json`
/// (`ENT_LOG_FORMAT=json`) pour un collecteur (Loki / Scaleway Cockpit).
fn format_journal_json() -> bool {
    matches!(
        std::env::var("ENT_LOG_FORMAT")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "json" | "structured" | "structure"
    )
}

fn main() {
    // TLS sortant post-quantique (X25519MLKEM768) : SSO, SMS, SMTP, stockage objet.
    ent_tls::installer();
    let filtre = EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    if format_journal_json() {
        tracing_subscriber::fmt()
            .json()
            .flatten_event(true)
            .with_current_span(true)
            .with_span_list(false)
            .with_env_filter(filtre)
            .init();
    } else {
        tracing_subscriber::fmt().with_env_filter(filtre).init();
    }

    // Certaines chaînes async métier sont très profondes (seed labo, scénarios
    // denses). Les workers tokio ont 2 Mio de pile par défaut : insuffisant en
    // build debug. On élargit la pile (surchargeable par `ENT_WORKER_STACK_MB`).
    let stack_mb = std::env::var("ENT_WORKER_STACK_MB")
        .ok()
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|m| *m >= 2)
        .unwrap_or(16);
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(stack_mb * 1024 * 1024)
        .build()
        .expect("tokio runtime");
    // Tâche de maintenance : `ent-api reprise-pieces …` (pas de serveur HTTP).
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("reprise-pieces") {
        let code = rt.block_on(reprise_pieces(&args[1..]));
        std::process::exit(code);
    }
    // Opérateur de la plateforme : établissements et domaines (B-02, pas de route HTTP).
    if args.first().map(String::as_str) == Some("plateforme-domaine") {
        let code = rt.block_on(plateforme_domaine(&args[1..]));
        std::process::exit(code);
    }
    // Vérification à la main des anciens contacts importés restés ouverts (liste, puis confirmation).
    if args.first().map(String::as_str) == Some("imports-contacts") {
        let code = rt.block_on(console_contacts::lancer(&args[1..]));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("referentiels") {
        let code = rt.block_on(console_referentiels::lancer(&args[1..]));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("plateforme-contrat") {
        let code = rt.block_on(console_contrat::lancer(&args[1..]));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("plateforme-support") {
        let code = rt.block_on(console_support::lancer_support(&args[1..]));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("plateforme-service") {
        let code = rt.block_on(console_support::lancer_service(&args[1..]));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("plateforme-violation") {
        let code = rt.block_on(console_violations::lancer(&args[1..]));
        std::process::exit(code);
    }
    // Exploitation : fin de contrat (suppression d'un établissement) et comptes inactifs, sans route web.
    if args.first().map(String::as_str) == Some("supprimer-etablissement") {
        let code = rt.block_on(console_suppression::lancer_suppression(&args[1..]));
        std::process::exit(code);
    }
    if args.first().map(String::as_str) == Some("comptes-inactifs") {
        let code = rt.block_on(console_suppression::lancer_comptes(&args[1..]));
        std::process::exit(code);
    }
    // Après une restauration, avant la réouverture : refait les suppressions postérieures à la sauvegarde.
    if args.first().map(String::as_str) == Some("rejouer-suppressions") {
        let code = rt.block_on(console_suppression::lancer_rejeu(&args[1..]));
        std::process::exit(code);
    }
    rt.block_on(run_api());
}

const AIDE_PLATEFORME: &str = "\
ent-api plateforme-domaine <commande>
  Outil de l'opérateur ScolIA (accès direct à la base, ENT_DATABASE_URL) : un administrateur
  d'établissement ne peut ni ajouter ni retirer un domaine (audit Fable 1, B-02).

  lister                                    tous les domaines servis et leur établissement
  creer    <slug> <nom>                     CRÉE un établissement (identifiant généré, jamais d'écrasement ;
                                            slug déjà pris refusé) — socle 28, MS0
  preparer      <options>                   MS1a : vérifie une création SANS rien écrire, liste tous les problèmes
  creer-complet <options>                   MS1a : crée l'établissement en UNE transaction (domaine, profil, fuseau,
                                            contrat, santé fermée) ; aucun compte (premier administrateur : MS1b)
      options : --slug=<id> --nom=<nom> --domaine-base=<hôte> --degres=premier,second,post_bac
                [--uai=0761234A] [--secteur=public|prive_sous_contrat|prive_hors_contrat] [--fuseau=Europe/Paris]
                [--contrat=pilote|essai|actif] [--offre=<code>] [--sous-traitance=absent|en_cours|signe]
  operateur-ajouter <email> <operateur|support|equipe> <confidentialite AAAA-MM-JJ> [--creer-compte]
                                            MS1b : donne un rôle de PLATEFORME à un compte (aucun rôle d'établissement) ;
                                            la date est celle de la signature de l'engagement de confidentialité ;
                                            --creer-compte : crée le compte absent, SANS mot de passe utilisable
                                            (à choisir par « mot de passe oublié ») ; affiche l'UUID de l'opérateur
  operateur-desactiver <operateur-uuid>     retire ce rôle (la ligne reste, pour la traçabilité)
  inviter-admin <etablissement-uuid> <operateur-uuid> <email> <nom> [prenom]
                                            MS1b : invite (ou ré-invite, l'ancien lien est annulé) le premier
                                            administrateur ; autre personne : la fiche la suit ; le lien pointe vers le domaine de l'établissement ;
                                            l'opérateur doit être actif dans plt_operateur ; refusé si un
                                            administrateur existe déjà
  declarer <etablissement-uuid> <slug> <nom>  déclare un établissement ou change son slug/nom
  ajouter  <etablissement-uuid> <domaine>   rattache un domaine (hôtes réservés refusés,
                                            domaine d'un autre établissement refusé)
  retirer  <etablissement-uuid> <domaine>   retire un domaine
Code de sortie : 0 succès ; 1 erreur.
";

async fn plateforme_domaine(args: &[String]) -> i32 {
    let commande = args.first().map(String::as_str).unwrap_or("--aide");
    if matches!(commande, "--aide" | "--help" | "-h") {
        print!("{AIDE_PLATEFORME}");
        return 0;
    }
    let etab = |i: usize| args.get(i).and_then(|v| uuid::Uuid::parse_str(v).ok());
    let Ok(url) = std::env::var("ENT_DATABASE_URL") else {
        return erreur_plateforme("ENT_DATABASE_URL requis");
    };
    let ent = match ent_db::PgEnt::connect(&url).await {
        Ok(e) => e,
        Err(e) => return erreur_plateforme(&format!("connexion : {e}")),
    };
    let resultat: Result<String, String> = match (commande, args.len()) {
        ("lister", 1) => ent
            .lister_domaines_plateforme()
            .await
            .map(|l| {
                l.into_iter()
                    .map(|(d, e)| format!("{d}\t{e}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .map_err(|e| e.to_string()),
        ("creer", 3) => ent
            .creer_etablissement_plateforme(&args[1], &args[2])
            .await
            .map(|i| format!("établissement {} créé : {} ({})", i.id, i.slug, i.nom))
            .map_err(|e| e.to_string()),
        ("operateur-ajouter", 4 | 5) => {
            let creer_compte = args.len() == 5;
            if creer_compte && args[4] != "--creer-compte" {
                Err("option inconnue (attendu : --creer-compte)".into())
            } else {
                match chrono::NaiveDate::parse_from_str(&args[3], "%Y-%m-%d") {
                    Err(_) => Err("date de confidentialité invalide (AAAA-MM-JJ)".into()),
                    Ok(le) => ent
                        .ajouter_operateur_plateforme(&args[1], &args[2], le, creer_compte)
                        .await
                        .map(|o| {
                            let compte = if o.compte_cree {
                                " (compte créé, sans mot de passe utilisable)"
                            } else {
                                ""
                            };
                            format!("opérateur {} actif{compte}", o.user_id)
                        })
                        .map_err(|e| e.to_string()),
                }
            }
        }
        ("operateur-desactiver", 2) => match etab(1) {
            Some(id) => ent
                .desactiver_operateur_plateforme(id)
                .await
                .map_err(|e| e.to_string())
                .and_then(|fait| {
                    if fait {
                        Ok(format!("opérateur {id} désactivé"))
                    } else {
                        Err("aucun opérateur de la plateforme avec cet identifiant".into())
                    }
                }),
            None => Err("UUID d'opérateur invalide".into()),
        },
        ("inviter-admin", 5 | 6) => match (etab(1), etab(2)) {
            (Some(id), Some(operateur)) => {
                let domaine = ent
                    .lister_domaines_plateforme()
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|l| {
                        l.into_iter()
                            .find(|(_, e)| *e == id)
                            .map(|(d, _)| d)
                            .ok_or_else(|| "aucun domaine pour cet établissement".to_string())
                    });
                match domaine {
                    Err(e) => Err(e),
                    Ok(d) => ent
                        .inviter_premier_administrateur(
                            id,
                            operateur,
                            &ent_db::mise_en_service::PremierAdministrateur {
                                nom: args[4].clone(),
                                prenom: args.get(5).cloned(),
                                email: args[3].clone(),
                            },
                            &format!("https://{d}"),
                        )
                        .await
                        .map(|_| format!("invitation envoyée au premier administrateur de {id}"))
                        .map_err(|e| e.to_string()),
                }
            }
            _ => Err("UUID d'établissement ou d'opérateur invalide".into()),
        },
        ("preparer" | "creer-complet", _) => cli_creation(&ent, commande, &args[1..]).await,
        ("declarer", 4) => match etab(1) {
            Some(id) => ent
                .declarer_etablissement_plateforme(id, &args[2], &args[3])
                .await
                .map(|i| format!("établissement {} déclaré : {} ({})", i.id, i.slug, i.nom))
                .map_err(|e| e.to_string()),
            None => Err("UUID d'établissement invalide".into()),
        },
        ("ajouter", 3) => match etab(1) {
            Some(id) => ent
                .ajouter_domaine_plateforme(id, &args[2])
                .await
                .map(|d| format!("domaine {d} rattaché à {id}"))
                .map_err(|e| e.to_string()),
            None => Err("UUID d'établissement invalide".into()),
        },
        ("retirer", 3) => match etab(1) {
            Some(id) => ent
                .retirer_domaine_plateforme(id, &args[2])
                .await
                .map_err(|e| e.to_string())
                .and_then(|retire| {
                    if retire {
                        Ok(format!("domaine retiré de {id}"))
                    } else {
                        Err("domaine non servi par cet établissement".into())
                    }
                }),
            None => Err("UUID d'établissement invalide".into()),
        },
        _ => Err("commande ou nombre d'arguments invalide (voir --aide)".into()),
    };
    match resultat {
        Ok(msg) => {
            if !msg.is_empty() {
                println!("{msg}");
            }
            0
        }
        Err(e) => erreur_plateforme(&e),
    }
}

/// MS1a : `preparer` / `creer-complet`. Options `--clé=valeur` ; aucune donnée personnelle n'est lue ni écrite.
async fn cli_creation(
    ent: &ent_db::PgEnt,
    commande: &str,
    opts: &[String],
) -> Result<String, String> {
    use ent_db::mise_en_service::{DemandeCreation, EtatContrat, Secteur, SousTraitance};
    const OPTIONS: [&str; 9] = [
        "slug",
        "nom",
        "uai",
        "secteur",
        "contrat",
        "sous-traitance",
        "degres",
        "fuseau",
        "offre",
    ];
    for o in opts {
        let cle = o
            .strip_prefix("--")
            .and_then(|o| o.split_once('='))
            .map(|(c, _)| c);
        if !cle.is_some_and(|c| c == "domaine-base" || OPTIONS.contains(&c)) {
            return Err(format!("option inconnue : {o} (voir --aide)"));
        }
    }
    let get = |cle: &str| -> Option<String> {
        let prefixe = format!("--{cle}=");
        opts.iter()
            .find_map(|o| o.strip_prefix(&prefixe).map(str::to_string))
    };
    let requis = |cle: &str| get(cle).ok_or_else(|| format!("option --{cle} requise"));
    let secteur = match get("secteur").as_deref() {
        None => Secteur::Public,
        Some(v) => Secteur::parse(v).ok_or("secteur inconnu")?,
    };
    let contrat = match get("contrat").as_deref() {
        None | Some("pilote") => EtatContrat::Pilote,
        Some("essai") => EtatContrat::Essai,
        Some("actif") => EtatContrat::Actif,
        Some(_) => return Err("contrat inconnu (pilote, essai, actif)".into()),
    };
    let sous_traitance = match get("sous-traitance").as_deref() {
        None | Some("absent") => SousTraitance::Absent,
        Some("en_cours") => SousTraitance::EnCours,
        Some("signe") => SousTraitance::Signe,
        Some(_) => return Err("sous-traitance inconnue (absent, en_cours, signe)".into()),
    };
    let demande = DemandeCreation {
        slug: requis("slug")?,
        nom: requis("nom")?,
        uai: get("uai"),
        secteur,
        degres: requis("degres")?
            .split(',')
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty())
            .collect(),
        fuseau: get("fuseau"),
        contrat,
        offre_code: get("offre"),
        debut_le: None,
        sous_traitance,
    };
    let base = requis("domaine-base")?;
    let prep = ent
        .preparer_creation_etablissement(&demande, &base)
        .await
        .map_err(|e| e.to_string())?;
    if !prep.prete() {
        let liste: Vec<String> = prep
            .problemes
            .iter()
            .map(|p| format!("  - {} : {}", p.code, p.message))
            .collect();
        return Err(format!("création impossible :\n{}", liste.join("\n")));
    }
    if commande == "preparer" {
        return Ok(format!(
            "prête : le domaine servi serait {}",
            prep.domaine.unwrap_or_default()
        ));
    }
    let info = ent
        .creer_etablissement_complet(&demande, &base)
        .await
        .map_err(|e| e.to_string())?;
    Ok(format!(
        "établissement {} créé : {} ({}) — domaine {}",
        info.id,
        info.slug,
        info.nom,
        prep.domaine.unwrap_or_default()
    ))
}

fn erreur_plateforme(msg: &str) -> i32 {
    eprintln!("plateforme-domaine : {msg}");
    1
}

const AIDE_REPRISE: &str = "\
ent-api reprise-pieces [options]
  Sort les pièces historiques (BYTEA) de la messagerie et du PAI vers le magasin d'objets.
  Idempotente et reprenable : relancer après un arrêt ne refait que le reste.

  --simulation              ne rien écrire (ni objet, ni registre, ni ligne) ; contrôle tout
  --sauvegarde-verifiee     vider `contenu` après vérification (à n'utiliser qu'après un point
                            de sauvegarde vérifié) ; sans cela : copie vérifiée, BYTEA conservé
  --etablissement <uuid>    un seul établissement (défaut : tous, un par un)
  --table <messagerie|pai|toutes>   (défaut : toutes)
  --lot <n>                 taille d'un lot (défaut 50)
  --limite <n>              s'arrêter proprement après n pièces
  --analyser                après la reprise, analyser les pièces de messagerie en quarantaine (antivirus
                            `CLAMAV_ADDR`, désarmement et normalisation : lot M5) ; sans démon, elles y restent
Code de sortie : 0 tout repris / simulation sans échec ; 1 erreur ; 2 au moins une pièce en échec.
Les journaux et le rapport ne contiennent ni nom de fichier ni clé d'objet.
";

async fn reprise_pieces(args: &[String]) -> i32 {
    use ent_db::reprise_bytea::{OptionsReprise, TablePiece};
    let mut options = OptionsReprise::default();
    let mut etab: Option<uuid::Uuid> = None;
    let mut analyser = false;
    let mut tables: Vec<TablePiece> = TablePiece::TOUTES.to_vec();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut valeur = || it.next().cloned();
        match a.as_str() {
            "--simulation" => options.simulation = true,
            "--sauvegarde-verifiee" => options.vider = true,
            "--analyser" => analyser = true,
            "--etablissement" => match valeur().and_then(|v| uuid::Uuid::parse_str(&v).ok()) {
                Some(u) => etab = Some(u),
                None => return erreur_reprise("--etablissement attend un UUID"),
            },
            "--table" => match valeur().as_deref() {
                Some("toutes") => {}
                Some(v) => match TablePiece::parse(v) {
                    Some(t) => tables = vec![t],
                    None => return erreur_reprise("--table : messagerie, pai ou toutes"),
                },
                None => return erreur_reprise("--table attend une valeur"),
            },
            "--lot" => match valeur()
                .and_then(|v| v.parse::<i64>().ok())
                .filter(|n| *n >= 1)
            {
                Some(n) => options.taille_lot = n,
                None => return erreur_reprise("--lot attend un entier >= 1"),
            },
            "--limite" => match valeur().and_then(|v| v.parse::<u64>().ok()) {
                Some(n) => options.limite_pieces = Some(n),
                None => return erreur_reprise("--limite attend un entier"),
            },
            "--aide" | "--help" | "-h" => {
                print!("{AIDE_REPRISE}");
                return 0;
            }
            _ => return erreur_reprise("option inconnue (voir --aide)"),
        }
    }
    let Ok(url) = std::env::var("ENT_DATABASE_URL") else {
        return erreur_reprise("ENT_DATABASE_URL requis");
    };
    let ent = match ent_db::PgEnt::connect(&url).await {
        Ok(e) => e,
        Err(e) => return erreur_reprise(&format!("connexion : {e}")),
    };
    let rapports = match ent.reprendre_pieces(&tables, etab, &options).await {
        Ok(r) => r,
        Err(e) => {
            return erreur_reprise(&format!(
                "reprise impossible (schéma à jour, migration 601 ? stockage joignable ?) : {e}"
            ))
        }
    };
    let mut echecs = 0;
    for r in &rapports {
        println!("{}", r.resume());
        echecs += r.en_echec.len();
    }
    // M5 : analyse a posteriori des pièces de messagerie (jamais en simulation, jamais sans antivirus).
    if analyser && !options.simulation && tables.contains(&TablePiece::Messagerie) {
        let Some(av) = ent_db::documents_pieces_taches::antivirus_depuis_env() else {
            return erreur_reprise("--analyser exige CLAMAV_ADDR (fermé par défaut : sans antivirus, rien ne sort de quarantaine)");
        };
        let bilan = match etab {
            Some(e) => {
                ent.analyser_pieces_messagerie_etablissement(e, av, 500)
                    .await
            }
            None => ent.analyser_pieces_messagerie_tache(av, 500).await,
        };
        match bilan {
            Ok(b) => println!(
                "Analyse des pièces de messagerie : {} saine(s), {} infectée(s), {} refusée(s), {} en quarantaine{}",
                b.saines,
                b.infectees,
                b.rejetees,
                b.en_quarantaine,
                if b.antivirus_indisponible { " (antivirus indisponible : passe interrompue)" } else { "" }
            ),
            Err(e) => return erreur_reprise(&format!("analyse impossible : {e}")),
        }
    }
    let restantes: u64 = rapports.iter().map(|r| r.restantes).sum();
    println!(
        "Total : {} pièce(s) en échec, {} avec octets encore en base{}",
        echecs,
        restantes,
        if options.simulation {
            " (simulation : rien n'a été écrit)"
        } else {
            ""
        }
    );
    i32::from(echecs > 0) * 2
}

fn erreur_reprise(msg: &str) -> i32 {
    eprintln!("reprise-pieces : {msg}");
    1
}

async fn run_api() {
    let (state, bind) = boot_from_env().await.unwrap_or_else(|e| {
        eprintln!("ent-api boot failed: {e}");
        std::process::exit(1);
    });

    let listener = tokio::net::TcpListener::bind(&bind)
        .await
        .unwrap_or_else(|e| {
            eprintln!("bind {bind}: {e}");
            std::process::exit(1);
        });
    tracing::info!("ent-api listening on http://{bind} (local only)");

    // Socle 2 (S2-8) : SMS en mode réel (OVH, D-004) fail-closed hors labo — une
    // configuration absente ou invalide refuse le démarrage au lieu de retomber
    // silencieusement en mode simulé.
    let non_prod = std::env::var("ENT_ENV")
        .ok()
        .map(|e| e.trim().to_ascii_lowercase())
        .is_some_and(|v| ent_auth::ENVS_NON_PROD.contains(&v.as_str()));
    // Audit 2026-12-19, constat S2 : en production, le mode « souple » laisse le client choisir son établissement
    // quand l'hôte est inconnu : le démarrage est refusé hors `strict` (labo / démo / dev : `ENT_ENV` non productif).
    if let Err(e) = ent_api::tenant::controle_demarrage(non_prod, ent_api::tenant::mode_tenant()) {
        eprintln!("ent-api : {e}");
        std::process::exit(1);
    }
    // Socle 33 (VI0) : le service média simulé est refusé en production.
    if let Err(e) = ent_api::controle_demarrage_visio() {
        eprintln!("ent-api : {e}");
        std::process::exit(1);
    }
    match ent_sms::SmsService::from_env_strict(non_prod) {
        Err(e) => {
            eprintln!("ent-api : {e}");
            std::process::exit(1);
        }
        Ok(sms) => {
            if let Some(e) = sms.erreur_config() {
                tracing::warn!(erreur = %e, "configuration SMS OVH invalide : SMS simulés");
            }
            tracing::info!(
                fournisseur = sms.fournisseur(),
                reel = sms.is_live(),
                "SMS : {}",
                if sms.is_live() {
                    "envoi réel"
                } else {
                    "mode simulé"
                }
            );
        }
    }

    // `ConnectInfo<SocketAddr>` : adresse de la socket, seule IP non falsifiable
    // (base des gardes anti-abus ; voir `client_ip`).
    ent_api::taches::avant_de_servir(&state).await;
    ent_api::taches::pendant(&state, async {
        axum::serve(
            listener,
            app(state.clone()).into_make_service_with_connect_info::<std::net::SocketAddr>(),
        )
        .with_graceful_shutdown(shutdown_signal())
        .await
        .expect("serve");
    })
    .await;
    tracing::info!("ent-api arrêté proprement");
}

/// Attend Ctrl-C ou SIGTERM (arrêt gracieux demandé par l'orchestrateur).
async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("signal d'arrêt reçu — fermeture gracieuse…");
}
