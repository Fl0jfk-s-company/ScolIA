//! Outils d'**exploitation** (aucune route web) :
//! * `ent-api supprimer-etablissement <uuid>` : suppression réelle en fin de contrat (RGP-291, RGP-292) ;
//! * `ent-api rejouer-suppressions <instant>` : après une restauration, refait les suppressions postérieures (R-RG22) ;
//! * `ent-api comptes-inactifs <compter|prevenir|anonymiser>` : comptes sans rattachement (RGP-175).

use chrono::Utc;
use ent_db::conservation_suppression_ent::SuppresseurEnt;
use ent_db::PgEnt;
use std::io::Write;
use uuid::Uuid;

/// Connexion d'administration (propriétaire des tables). Jamais affichée.
const VARIABLE_ADMIN: &str = "ENT_ADMIN_DATABASE_URL";

const AIDE_SUPPRESSION: &str = "\
ent-api supprimer-etablissement <uuid> [--executer --nom \"<nom exact>\"] [--attestation <fichier>]
  Supprime les données d'un établissement en fin de contrat. Connexion : ENT_ADMIN_DATABASE_URL (rôle propriétaire
  des tables). Sans --executer : essai à blanc (lignes par table), rien n'est écrit.
  --executer exige --nom, et une fin de contrat approuvée par deux personnes, export vérifié, date atteinte,
  archives remises, aucun gel ni demande ouverte. L'attestation est écrite dans le fichier (nouveau) et affichée.
Code de sortie : 0 succès ; 1 erreur ; 2 essai à blanc.
";

const AIDE_COMPTES: &str = "\
ent-api comptes-inactifs <compter|prevenir|anonymiser> [--executer]
  Comptes sans aucun rattachement et sans connexion depuis 36 mois (ENT_DATABASE_URL ; messagerie pour prevenir).
  prevenir et anonymiser n'agissent qu'avec --executer (500 comptes au plus par passage). Anonymiser ne touche que
  les comptes prévenus depuis 30 jours au moins. Sorties : des nombres seulement.
";

fn erreur(commande: &str, msg: &str) -> i32 {
    eprintln!("{commande} : {msg}");
    1
}

pub async fn lancer_suppression(args: &[String]) -> i32 {
    const C: &str = "supprimer-etablissement";
    if matches!(
        args.first().map(String::as_str),
        None | Some("--aide" | "--help" | "-h")
    ) {
        print!("{AIDE_SUPPRESSION}");
        return 0;
    }
    let Some(etab) = args.first().and_then(|v| Uuid::parse_str(v).ok()) else {
        return erreur(C, "UUID d'établissement invalide");
    };
    let (mut executer, mut nom, mut fichier) = (false, None, None);
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--executer" => executer = true,
            "--nom" => nom = it.next().cloned(),
            "--attestation" => fichier = it.next().cloned(),
            _ => return erreur(C, "option inconnue (voir --aide)"),
        }
    }
    let Ok(url) = std::env::var(VARIABLE_ADMIN) else {
        return erreur(C, "ENT_ADMIN_DATABASE_URL requis");
    };
    let Ok(ent) = PgEnt::connect(&url).await else {
        return erreur(C, "connexion d'administration impossible");
    };
    let suppresseur = SuppresseurEnt::new(&ent);
    let nom_reel = match suppresseur.nom_etablissement(etab).await {
        Ok(Some(n)) => n,
        Ok(None) => return erreur(C, "établissement inconnu"),
        Err(e) => return erreur(C, &e),
    };
    let lignes = match suppresseur.essai_a_blanc(etab).await {
        Ok(l) => l,
        Err(e) => return erreur(C, &e),
    };
    println!("Établissement : {nom_reel} ({etab})");
    for (table, n) in &lignes {
        println!("  {table}\t{n}");
    }
    println!(
        "Total : {} ligne(s) dans {} table(s).",
        lignes.values().sum::<i64>(),
        lignes.len()
    );
    if !executer {
        println!("Essai à blanc : rien n'a été écrit. Pour supprimer : --executer --nom \"<nom exact>\".");
        return 2;
    }
    if nom.as_deref() != Some(nom_reel.as_str()) {
        return erreur(
            C,
            "--nom ne correspond pas exactement au nom de l'établissement : rien n'est supprimé",
        );
    }
    let jour = match ent.aujourdhui_etablissement(etab).await {
        Ok(j) => j,
        Err(e) => return erreur(C, &e.to_string()),
    };
    // Le fichier est ouvert AVANT : une attestation ne doit pas se perdre faute de pouvoir l'écrire.
    let chemin = fichier.unwrap_or_else(|| format!("attestation-{etab}.txt"));
    let Ok(mut sortie) = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&chemin)
    else {
        return erreur(
            C,
            "le fichier d'attestation existe déjà ou ne peut pas être créé : rien n'est supprimé",
        );
    };
    let attestation = match ent
        .conservation_supprimer_etablissement(etab, jour, &suppresseur)
        .await
    {
        Ok(a) => a,
        Err(e) => {
            drop(sortie);
            let _ = std::fs::remove_file(&chemin);
            let detail = suppresseur
                .derniere_erreur()
                .map(|d| format!(" [{d}]"))
                .unwrap_or_default();
            return erreur(C, &format!("{e}{detail}"));
        }
    };
    let bilan = suppresseur.bilan();
    let donnees =
        serde_json::json!({ "attestation": attestation, "nom": nom_reel, "bilan": bilan });
    let texte = format!(
        "ATTESTATION DE SUPPRESSION\n\n\
Établissement : {nom_reel} ({etab})\n\
Contrat terminé le : {termine}\n\
Données supprimées de la production le : {le}\n\
Export final vérifié : {export}\n\
Archives remises à : {remises}\n\
Approbations : {appr} personnes distinctes\n\
Lignes supprimées : {total} ({tables} tables) ; fichiers supprimés : {objets}, en échec : {echecs}\n\n\
{mention}\n\nDONNÉES\n{json}\n",
        termine = attestation.contrat_termine_le,
        le = attestation.supprimee_le.to_rfc3339(),
        export = attestation.export_reference,
        remises = attestation.archives_remises_a.as_deref().unwrap_or("-"),
        appr = attestation.approbations,
        total = bilan.lignes.values().sum::<i64>(),
        tables = bilan.lignes.len(),
        objets = bilan.objets_supprimes,
        echecs = bilan.objets_en_echec,
        mention = attestation.mention_sauvegardes,
        json = serde_json::to_string_pretty(&donnees).unwrap_or_default(),
    );
    println!("{texte}");
    if sortie
        .write_all(texte.as_bytes())
        .and_then(|()| sortie.sync_all())
        .is_err()
    {
        return erreur(C, "suppression faite, mais l'attestation n'a pas pu être écrite : conservez la sortie ci-dessus");
    }
    if bilan.objets_en_echec > 0 {
        eprintln!("{C} : des fichiers restent dans le stockage sous le préfixe {etab}/ : à purger à la main");
    }
    0
}

pub async fn lancer_comptes(args: &[String]) -> i32 {
    const C: &str = "comptes-inactifs";
    let geste = args.first().map(String::as_str).unwrap_or("--aide");
    if matches!(geste, "--aide" | "--help" | "-h") {
        print!("{AIDE_COMPTES}");
        return 0;
    }
    let executer = match args.get(1).map(String::as_str) {
        None => false,
        Some("--executer") if args.len() == 2 => true,
        _ => return erreur(C, "option inconnue (voir --aide)"),
    };
    if !matches!(geste, "compter" | "prevenir" | "anonymiser") {
        return erreur(C, "commande inconnue (voir --aide)");
    }
    let Ok(url) = std::env::var("ENT_DATABASE_URL") else {
        return erreur(C, "ENT_DATABASE_URL requis");
    };
    let Ok(ent) = PgEnt::connect(&url).await else {
        return erreur(C, "connexion impossible");
    };
    let maintenant = Utc::now();
    let fait = match (geste, executer) {
        ("prevenir", true) => ent.comptes_inactifs_prevenir(maintenant).await,
        ("anonymiser", true) => ent.comptes_inactifs_anonymiser(maintenant).await,
        _ => ent.comptes_inactifs_etat(maintenant).await,
    };
    match fait {
        Ok(e) => {
            println!(
                "Inactifs depuis {} mois — à prévenir : {} ; prévenus : {} ; à anonymiser : {} ; anonymisés : {}",
                e.mois, e.a_prevenir, e.prevenus, e.a_anonymiser, e.anonymises
            );
            if geste != "compter" && !executer {
                println!("Rien n'a été fait : ajoutez --executer.");
            }
            0
        }
        Err(e) => erreur(C, &e.to_string()),
    }
}

const AIDE_REJEU: &str = "\
ent-api rejouer-suppressions <instant RFC 3339 de la sauvegarde> [--executer]
  À lancer sur une base restaurée, AVANT de rouvrir le service. Refait les suppressions et effacements postérieurs à la
  sauvegarde, d'après le registre gardé dans le stockage. Connexion : ENT_ADMIN_DATABASE_URL (administration) et le stockage
  habituel. Sans --executer : compte seulement.
Code de sortie : 0 succès ; 1 erreur, ne pas rouvrir ; 2 essai à blanc.
";

pub async fn lancer_rejeu(args: &[String]) -> i32 {
    const C: &str = "rejouer-suppressions";
    let Some(depuis) = args
        .first()
        .and_then(|a| chrono::DateTime::parse_from_rfc3339(a).ok())
    else {
        print!("{AIDE_REJEU}");
        return i32::from(!matches!(
            args.first().map(String::as_str),
            Some("--aide" | "-h")
        ));
    };
    let executer = match args.get(1).map(String::as_str) {
        None => false,
        Some("--executer") if args.len() == 2 => true,
        _ => return erreur(C, "option inconnue (voir --aide)"),
    };
    let Ok(url) = std::env::var(VARIABLE_ADMIN) else {
        return erreur(C, "ENT_ADMIN_DATABASE_URL requis");
    };
    let Ok(ent) = PgEnt::connect(&url).await else {
        return erreur(C, "connexion d'administration impossible");
    };
    let etablissements = match ent.conservation_etablissements().await {
        Ok(v) => v,
        Err(e) => return erreur(C, &e.to_string()),
    };
    for (id, nom) in etablissements {
        match ent
            .conservation_rejouer_registre(id, depuis.with_timezone(&Utc), executer)
            .await
        {
            Ok(b) => println!(
                "{nom} ({id}) : {} lot(s), {} dossier(s), {} effacement(s)",
                b.lots, b.dossiers, b.effacements
            ),
            Err(e) => {
                return erreur(
                    C,
                    &format!("{nom} ({id}) : {e}. Ne pas rouvrir le service."),
                )
            }
        }
    }
    if executer {
        0
    } else {
        println!("Essai à blanc : rien n'a été refait. Pour le faire : --executer.");
        2
    }
}
