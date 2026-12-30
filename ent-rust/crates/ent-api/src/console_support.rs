//! Console de l'opérateur pour le support et l'état du service (socle 28, MS8 et MS9). Accès direct à la base
//! (`ENT_DATABASE_URL`), aucune route HTTP : personne ne peut atteindre ces gestes depuis l'ENT.
//!
//! `plateforme-support` : habiliter une personne, répondre, demander un accès, lire dans ses bornes, intervenir en urgence.
//! `plateforme-service` : incidents, maintenances, exercices, page d'état publique, surveillance.

use crate::console_contrat::{date, exige, options, Options};
use chrono::NaiveDateTime;
use ent_db::support_editeur::{DemanderAcces, VueSupport};
use ent_types::support_editeur::{libelle_domaine_support, libelle_etat_demande, libelle_gravite};
use uuid::Uuid;

pub const AIDE_SUPPORT: &str = "\
ent-api plateforme-support <commande> [options]
  Support de l'éditeur (ENT_DATABASE_URL). Aucune route HTTP. Rien ne s'ouvre sans l'accord de la direction.
  Habiliter ou retirer une personne : plateforme-domaine operateur-ajouter, operateur-desactiver.

  equipe
  nommer        --qui=<uuid> --nom=<t>                                      nom montré aux établissements
  file          --etab=<uuid>
  repondre      --etab=<uuid> --demande=<n> --qui=<uuid> --texte=<t> [--etat=prise|attente|resolue]
  demander      --etab=<uuid> --demande=<n> --qui=<uuid> --motif=<t> --domaines=comptes,structure,absences,notes,facturation
                [--minutes=60] [--noms=oui] [--eleve=<uuid> | --classe=<uuid>]
  lire          --etab=<uuid> --acces=<uuid> --qui=<uuid> --domaine=<d>      borné à l'accès accordé, tracé, visible des familles
  urgence       --etab=<uuid> --qui=<uuid> --motif=<t>                      files et compteurs seulement ; la direction est prévenue
Code de sortie : 0 succès ; 1 erreur.
";

pub const AIDE_SERVICE: &str = "\
ent-api plateforme-service <commande> [options]
  État du service (ENT_DATABASE_URL). Aucune route HTTP. Les textes sont publics : aucun nom, aucun établissement.

  surveiller
  incident      --titre=<t> --composant=web|mobile|avis_absence|courriels|sms|documents|sauvegardes
                --gravite=panne|degrade|information --texte=<t> [--etabs=<uuid>,<uuid>]
  point         --incident=<uuid> --texte=<t>
  clore         --incident=<uuid> --compte-rendu=<t> [--donnees-touchees=oui]
  maintenance   --description=<t> --debut=AAAA-MM-JJTHH:MM --fin=AAAA-MM-JJTHH:MM [--forcer=oui]     heure de Paris
  annuler       --maintenance=<uuid>
  exercice      --qui=<uuid> --le=AAAA-MM-JJ --nature=restauration|bascule|papier --reussi=oui|non --minutes=<n> --constat=<t>
  page                                                                       page d'état publique, sur la sortie standard
Code de sortie : 0 succès ; 1 erreur ; 2 quelque chose est à regarder (surveiller).
";

fn permises_support(c: &str) -> Option<&'static [&'static str]> {
    Some(match c {
        "equipe" => &[],
        "nommer" => &["qui", "nom"],
        "file" => &["etab"],
        "repondre" => &["etab", "demande", "qui", "texte", "etat"],
        "demander" => &[
            "etab", "demande", "qui", "motif", "domaines", "minutes", "noms", "eleve", "classe",
        ],
        "lire" => &["etab", "acces", "qui", "domaine"],
        "urgence" => &["etab", "qui", "motif"],
        _ => return None,
    })
}

fn permises_service(c: &str) -> Option<&'static [&'static str]> {
    Some(match c {
        "surveiller" | "page" => &[],
        "incident" => &["titre", "composant", "gravite", "texte", "etabs"],
        "point" => &["incident", "texte"],
        "clore" => &["incident", "compte-rendu", "donnees-touchees"],
        "maintenance" => &["description", "debut", "fin", "forcer"],
        "annuler" => &["maintenance"],
        "exercice" => &["qui", "le", "nature", "reussi", "minutes", "constat"],
        _ => return None,
    })
}

fn id(o: &Options, c: &str) -> Result<Uuid, String> {
    Uuid::parse_str(exige(o, c)?).map_err(|_| format!("--{c} : identifiant illisible"))
}

fn id_facultatif(o: &Options, c: &str) -> Result<Option<Uuid>, String> {
    o.contains_key(c).then(|| id(o, c)).transpose()
}

/// Absent : non. Seuls « oui » et « non » sont compris : une faute ne passe jamais pour un accord.
fn oui(o: &Options, c: &str) -> Result<bool, String> {
    match o.get(c).map(String::as_str) {
        None | Some("non") => Ok(false),
        Some("oui") => Ok(true),
        Some(_) => Err(format!("--{c} : oui ou non")),
    }
}

fn instant(o: &Options, c: &str) -> Result<NaiveDateTime, String> {
    NaiveDateTime::parse_from_str(exige(o, c)?, "%Y-%m-%dT%H:%M")
        .map_err(|_| format!("--{c} : AAAA-MM-JJTHH:MM attendu"))
}

fn nombre<T: std::str::FromStr>(o: &Options, c: &str) -> Result<T, String> {
    exige(o, c)?
        .parse()
        .map_err(|_| format!("--{c} : nombre attendu"))
}

fn tableau(v: VueSupport) -> String {
    let mut l = vec![v.titres.join("\t")];
    l.extend(v.lignes.into_iter().map(|x| x.join("\t")));
    l.join("\n")
}

async fn preparer(
    args: &[String],
    permises: fn(&str) -> Option<&'static [&'static str]>,
) -> Result<(ent_db::PgEnt, String, Options), String> {
    let commande = args.first().cloned().unwrap_or_default();
    let permis = permises(&commande)
        .ok_or_else(|| format!("commande inconnue : {commande} (voir --aide)"))?;
    let o = options(&args[1..])?;
    if let Some(c) = o.keys().find(|c| !permis.contains(&c.as_str())) {
        return Err(format!("option inconnue pour {commande} : --{c}"));
    }
    let url = std::env::var("ENT_DATABASE_URL").map_err(|_| "ENT_DATABASE_URL requis")?;
    let ent = ent_db::PgEnt::connect(&url)
        .await
        .map_err(|e| format!("connexion : {e}"))?;
    Ok((ent, commande, o))
}

fn aide_demandee(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        None | Some("--aide" | "--help" | "-h")
    )
}

fn finir(r: Result<(String, i32), String>) -> i32 {
    match r {
        Ok((texte, code)) => {
            println!("{texte}");
            code
        }
        Err(e) => {
            eprintln!("Erreur : {e}");
            1
        }
    }
}

pub async fn lancer_support(args: &[String]) -> i32 {
    if aide_demandee(args) {
        print!("{AIDE_SUPPORT}");
        return 0;
    }
    finir(executer_support(args).await)
}

pub async fn lancer_service(args: &[String]) -> i32 {
    if aide_demandee(args) {
        print!("{AIDE_SERVICE}");
        return 0;
    }
    finir(executer_service(args).await)
}

async fn executer_support(args: &[String]) -> Result<(String, i32), String> {
    let (ent, commande, o) = preparer(args, permises_support).await?;
    let t = |e: ent_db::EntDbError| e.to_string();
    let texte = match commande.as_str() {
        "equipe" => {
            let l = ent.plateforme_operateurs().await.map_err(t)?;
            l.into_iter()
                .map(|(id, p)| format!("{id}\t{}\t{}\t{}", p.nom, p.fonction, p.confidentialite_le))
                .collect::<Vec<_>>()
                .join("\n")
        }
        "nommer" => {
            ent.plateforme_operateur_nommer(id(&o, "qui")?, exige(&o, "nom")?)
                .await
                .map_err(t)?;
            "Nom enregistré.".into()
        }
        "file" => {
            let v = ent
                .plateforme_support_file(id(&o, "etab")?)
                .await
                .map_err(t)?;
            let mut l = Vec::new();
            for d in v.demandes.iter().filter(|d| d.etat != "close") {
                let retard = if d.en_retard { "  EN RETARD" } else { "" };
                l.push(format!(
                    "n° {}\t{}\t{}\t{}{retard}",
                    d.numero,
                    libelle_etat_demande(&d.etat),
                    libelle_gravite(&d.gravite),
                    d.objet
                ));
                l.extend(d.messages.iter().map(|m| {
                    format!(
                        "    {} : {}",
                        if m.editeur {
                            m.auteur.as_str()
                        } else {
                            "Établissement"
                        },
                        m.texte
                    )
                }));
            }
            for a in v
                .autorisations
                .iter()
                .filter(|a| ["demandee", "accordee"].contains(&a.etat.as_str()))
            {
                let d: Vec<&str> = a
                    .domaines
                    .iter()
                    .map(|d| libelle_domaine_support(d))
                    .collect();
                l.push(format!(
                    "accès {}\tdemande n° {}\t{}\t{}",
                    a.id,
                    a.demande_numero,
                    a.etat,
                    d.join(", ")
                ));
            }
            l.join("\n")
        }
        "repondre" => {
            let etat = o.get("etat").map_or("prise", String::as_str);
            ent.plateforme_support_repondre(
                id(&o, "etab")?,
                nombre(&o, "demande")?,
                id(&o, "qui")?,
                exige(&o, "texte")?,
                etat,
            )
            .await
            .map_err(t)?;
            "Réponse envoyée.".into()
        }
        "demander" => {
            let b = DemanderAcces {
                motif: exige(&o, "motif")?.into(),
                domaines: exige(&o, "domaines")?
                    .split(',')
                    .map(|d| d.trim().to_string())
                    .collect(),
                duree_minutes: if o.contains_key("minutes") {
                    nombre(&o, "minutes")?
                } else {
                    60
                },
                noms_visibles: oui(&o, "noms")?,
                eleve: id_facultatif(&o, "eleve")?,
                classe: id_facultatif(&o, "classe")?,
            };
            let a = ent
                .plateforme_support_demander_acces(
                    id(&o, "etab")?,
                    nombre(&o, "demande")?,
                    id(&o, "qui")?,
                    &b,
                )
                .await
                .map_err(t)?;
            format!(
                "Accès demandé : {a}\nLa direction est prévenue. Rien ne s'ouvre avant son accord."
            )
        }
        "lire" => {
            let v = ent
                .plateforme_support_lire(
                    id(&o, "etab")?,
                    id(&o, "acces")?,
                    id(&o, "qui")?,
                    exige(&o, "domaine")?,
                )
                .await;
            tableau(v.map_err(|e| match e {
                ent_db::EntDbError::Forbidden => {
                    "aucun accès en cours pour vous sur ce domaine".to_string()
                }
                e => e.to_string(),
            })?)
        }
        _ => tableau(
            ent.plateforme_support_urgence(id(&o, "etab")?, id(&o, "qui")?, exige(&o, "motif")?)
                .await
                .map_err(t)?,
        ),
    };
    Ok((texte, 0))
}

async fn executer_service(args: &[String]) -> Result<(String, i32), String> {
    let (ent, commande, o) = preparer(args, permises_service).await?;
    let t = |e: ent_db::EntDbError| e.to_string();
    let prevenus = |n: i64| format!("{n} courriel(s) envoyé(s) aux établissements.");
    let texte = match commande.as_str() {
        "surveiller" => {
            let l = ent.plateforme_surveiller().await.map_err(t)?;
            let alerte = l
                .iter()
                .any(|x| x.avis_non_partis > 0 || x.envois_en_retard > 0);
            let mut out = vec!["Établissement\tAvis d'absence du jour\tNon partis\tEnvois en retard\tEnvois en échec (24 h)\tComptes\tActivés\tAvec passkey".to_string()];
            out.extend(l.iter().map(|x| {
                let avis = format!(
                    "{}\t{}\t{}\t{}\t{}",
                    x.slug,
                    x.avis_du_jour,
                    x.avis_non_partis,
                    x.envois_en_retard,
                    x.envois_en_echec
                );
                format!("{avis}\t{}\t{}\t{}", x.comptes, x.actives, x.avec_passkey)
            }));
            return Ok((out.join("\n"), if alerte { 2 } else { 0 }));
        }
        "incident" => {
            let etabs = o
                .get("etabs")
                .map(|v| {
                    v.split(',')
                        .map(|x| {
                            Uuid::parse_str(x.trim())
                                .map_err(|_| "--etabs : identifiants illisibles".to_string())
                        })
                        .collect()
                })
                .transpose()?
                .unwrap_or_else(Vec::new);
            let (i, n) = ent
                .plateforme_incident_ouvrir(
                    exige(&o, "titre")?,
                    exige(&o, "composant")?,
                    exige(&o, "gravite")?,
                    exige(&o, "texte")?,
                    &etabs,
                )
                .await
                .map_err(t)?;
            format!("Incident ouvert : {i}\n{}", prevenus(n))
        }
        "point" => {
            ent.plateforme_incident_point(id(&o, "incident")?, exige(&o, "texte")?)
                .await
                .map_err(t)?;
            "Point ajouté.".into()
        }
        "clore" => {
            let n = ent
                .plateforme_incident_clore(
                    id(&o, "incident")?,
                    exige(&o, "compte-rendu")?,
                    oui(&o, "donnees-touchees")?,
                )
                .await
                .map_err(t)?;
            format!("Incident clos. {}", prevenus(n))
        }
        "maintenance" => {
            let (i, n) = ent
                .plateforme_maintenance_annoncer(
                    exige(&o, "description")?,
                    instant(&o, "debut")?,
                    instant(&o, "fin")?,
                    oui(&o, "forcer")?,
                )
                .await
                .map_err(t)?;
            format!("Maintenance annoncée : {i}\n{}", prevenus(n))
        }
        "annuler" => {
            ent.plateforme_maintenance_annuler(id(&o, "maintenance")?)
                .await
                .map_err(t)?;
            "Maintenance annulée.".into()
        }
        "exercice" => {
            exige(&o, "reussi")?;
            let le = date(&o, "le")?.ok_or("--le requis")?;
            let i = ent
                .plateforme_exercice_pra(
                    id(&o, "qui")?,
                    le,
                    exige(&o, "nature")?,
                    oui(&o, "reussi")?,
                    nombre(&o, "minutes")?,
                    exige(&o, "constat")?,
                )
                .await
                .map_err(t)?;
            format!("Exercice consigné : {i}")
        }
        _ => ent.plateforme_page_etat().await.map_err(t)?,
    };
    Ok((texte, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toute_commande_de_l_aide_est_connue_avec_ses_options() {
        for (aide, permises) in [
            (AIDE_SUPPORT, permises_support as fn(&str) -> _),
            (AIDE_SERVICE, permises_service),
        ] {
            let mut commande = "";
            for l in aide
                .lines()
                .skip_while(|l| !l.is_empty())
                .skip(1)
                .take_while(|l| !l.starts_with("Code"))
            {
                if l.starts_with("  ") && !l.starts_with("   ") {
                    commande = l.split_whitespace().next().unwrap();
                }
                let permis: &[&str] = permises(commande).unwrap_or_else(|| panic!("{commande}"));
                for x in l.split("--").skip(1) {
                    let nom = x.split('=').next().unwrap();
                    assert!(permis.contains(&nom), "{commande} : --{nom}");
                }
            }
        }
    }

    #[test]
    fn oui_ou_non_seulement() {
        let o = |v: &str| options(&[format!("--noms={v}")]).unwrap();
        assert_eq!(
            (oui(&o("oui"), "noms"), oui(&o("non"), "noms")),
            (Ok(true), Ok(false))
        );
        assert!(oui(&o("yes"), "noms").is_err());
        assert_eq!(oui(&Options::new(), "noms"), Ok(false));
    }
}
