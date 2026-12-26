//! `ent-api imports-contacts` : vérification à lancer à la main. Liste les contacts sans autorité
//! parentale repris d'un fichier dont les rubriques sont restées ouvertes, et ne les ferme
//! qu'après confirmation au clavier.

use std::io::{BufRead, Write};

use uuid::Uuid;

const AIDE: &str = "\
ent-api imports-contacts <etablissement-uuid> <acteur-uuid> [--fermer]
  Liste (ENT_DATABASE_URL) les contacts créés par import, sans autorité parentale et sans aucun
  réglage, dont les rubriques sont restées ouvertes. L'acteur doit avoir le droit d'importer.
  --fermer   ferme les rubriques des liens listés, après confirmation du nombre au clavier.
Code de sortie : 0 succès ; 1 erreur ou abandon.
";

pub async fn lancer(args: &[String]) -> i32 {
    let fermer = args.get(2).map(String::as_str) == Some("--fermer");
    let attendu = if fermer { 3 } else { 2 };
    let (Some(etab), Some(acteur), true) = (
        args.first().and_then(|v| Uuid::parse_str(v).ok()),
        args.get(1).and_then(|v| Uuid::parse_str(v).ok()),
        args.len() == attendu,
    ) else {
        print!("{AIDE}");
        return 1;
    };
    match executer(etab, acteur, fermer).await {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("Erreur : {e}");
            1
        }
    }
}

async fn executer(etab: Uuid, acteur: Uuid, fermer: bool) -> Result<(), String> {
    let url = std::env::var("ENT_DATABASE_URL").map_err(|_| "ENT_DATABASE_URL requis")?;
    let ent = ent_db::PgEnt::connect(&url)
        .await
        .map_err(|e| format!("connexion : {e}"))?;
    let liste = ent
        .contacts_importes_ouverts(etab, acteur)
        .await
        .map_err(|e| e.to_string())?;
    if liste.is_empty() {
        println!("Aucun contact importé resté ouvert.");
        return Ok(());
    }
    for c in &liste {
        println!(
            "{}\télève : {}\tcontact : {} ({})",
            c.lien_id,
            c.eleve,
            c.contact,
            c.qualite.as_deref().unwrap_or("lien non précisé")
        );
    }
    println!("{} lien(s) aux rubriques ouvertes.", liste.len());
    if !fermer {
        println!("Rien n'a été modifié. Relancez avec --fermer pour les fermer.");
        return Ok(());
    }
    print!(
        "Pour fermer ces {} lien(s), tapez leur nombre : ",
        liste.len()
    );
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    let mut saisie = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut saisie)
        .map_err(|e| e.to_string())?;
    if saisie.trim() != liste.len().to_string() {
        return Err("confirmation non reçue : rien n'a été modifié".into());
    }
    let ids: Vec<Uuid> = liste.iter().map(|c| c.lien_id).collect();
    let n = ent
        .fermer_contacts_importes(etab, acteur, &ids)
        .await
        .map_err(|e| e.to_string())?;
    println!("{n} lien(s) fermé(s).");
    Ok(())
}
