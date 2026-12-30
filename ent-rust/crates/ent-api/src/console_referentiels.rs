//! Console de l'opérateur : chargement des référentiels officiels téléchargés (aucun accès réseau ici).

const AIDE: &str = "\
ent-api referentiels <type> <fichier> --version=<millésime> [--source=<origine>]
  Outil de l'opérateur ScolIA (accès direct à la base, ENT_DATABASE_URL). Fichiers téléchargés à la main :
    communes     v_commune_AAAA.csv (INSEE, code officiel géographique)
    pays         v_pays_territoire_AAAA.csv (INSEE)
    adresses     adresses-XX.csv, un département à la fois, décompressé (base adresse nationale)
    calendrier   Zone-A.ics, Zone-B.ics… (calendrier scolaire) ; ajouter --zone=a --annee=2026-2027
";

pub async fn lancer(args: &[String]) -> i32 {
    let options: Vec<&String> = args.iter().filter(|a| a.starts_with("--")).collect();
    let libres: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    let option = |nom: &str| {
        options
            .iter()
            .find_map(|o| o.strip_prefix(&format!("--{nom}=")))
            .map(str::to_string)
    };
    let (Some(nature), Some(chemin), Some(version)) =
        (libres.first(), libres.get(1), option("version"))
    else {
        print!("{AIDE}");
        return if options.iter().any(|o| *o == "--aide" || *o == "--help") {
            0
        } else {
            2
        };
    };
    let source = option("source").unwrap_or_else(|| "fichier officiel".into());
    let fichier = match std::fs::read_to_string(chemin) {
        Ok(f) => f,
        Err(e) => return echec(&format!("lecture de {chemin} : {e}")),
    };
    let Ok(url) = std::env::var("ENT_DATABASE_URL") else {
        return echec("ENT_DATABASE_URL requis");
    };
    let ent = match ent_db::PgEnt::connect(&url).await {
        Ok(e) => e,
        Err(e) => return echec(&format!("connexion : {e}")),
    };
    let resultat = match nature.as_str() {
        "communes" => {
            ent.referentiel_communes_charger(&fichier, &version, &source)
                .await
        }
        "pays" => {
            ent.referentiel_pays_charger(&fichier, &version, &source)
                .await
        }
        "adresses" => {
            ent.referentiel_adresses_charger(&fichier, &version, &source)
                .await
        }
        "calendrier" => {
            let (Some(zone), Some(annee)) = (option("zone"), option("annee")) else {
                return echec("calendrier : --zone= et --annee= sont obligatoires");
            };
            let lignes = ent_db::calendrier_ics::lignes_officielles(
                &fichier, &zone, &annee, &source, &version,
            );
            ent.calendrier_officiel_referencer(&lignes).await
        }
        autre => return echec(&format!("type inconnu : {autre}")),
    };
    match resultat {
        Ok(n) => {
            println!("{n} ligne(s) chargée(s).");
            0
        }
        Err(e) => echec(&e.to_string()),
    }
}

fn echec(m: &str) -> i32 {
    eprintln!("erreur : {m}");
    1
}
