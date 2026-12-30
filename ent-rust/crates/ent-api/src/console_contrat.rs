//! `ent-api plateforme-contrat …` : console de l'opérateur pour la vie du contrat, les factures de l'abonnement et les mesures
//! d'hébergement attestées (socle 28, MS2, MS12, MS13). Accès direct à la base (`ENT_DATABASE_URL`), aucune route HTTP.
//!
//! Ce qui coupe un accès ou engage un montant montre d'abord ce qui sera fait et n'agit qu'avec `--confirmer <slug>`.

use chrono::NaiveDate;
use ent_db::contrat::{Editeur, ModifierContrat};
use std::collections::HashMap;
use uuid::Uuid;

pub const AIDE: &str = "\
ent-api plateforme-contrat <commande> <etablissement-uuid> [options]
  Console de l'opérateur ScolIA (ENT_DATABASE_URL). Aucune route HTTP.

  voir       <etab>
  modifier   <etab> [--etat=pilote|essai|actif] [--offre=<code>] [--debut=AAAA-MM-JJ] [--fin=AAAA-MM-JJ]
             [--prix=<euros hors taxes par période>] [--periodicite=mensuelle|trimestrielle|annuelle]
             [--preavis-jours=<n>] [--tva=<pour cent>] [--facturation-nom=<t>] [--facturation-adresse=<t>]
             [--facturation-courriel=<adresse>] [--sous-traitance=absent|en_cours|signe]
             [--sous-traitance-document=<uuid>]
  preavis    <etab> --le=AAAA-MM-JJ --confirmer=<slug>     fixe la fin au terme du préavis
  suspendre  <etab> --motif=<texte> --confirmer=<slug>     lecture seule pour tout l'établissement
  reactiver  <etab>
  terminer   <etab> --le=AAAA-MM-JJ --confirmer=<slug>     ferme l'ENT aux personnels et aux familles, n'efface rien
  organisme  <etab> --avec=<etablissement-uuid>            même organisme de gestion, aucune donnée partagée
  attester   <etab> --point=hebergement|restauration --preuve=<texte>
  facturer   <etab>                                        émet la facture de la prochaine période si elle a commencé
  avoir      <etab> --facture=SCO-AAAA-NNNN --confirmer=<slug>
  payee      <etab> --facture=SCO-AAAA-NNNN --le=AAAA-MM-JJ
  relancer   <etab>                                        factures en retard (trois rappels au plus, à quinze jours)
  Pour « facturer » : ENT_EDITEUR_NOM, ENT_EDITEUR_ADRESSE, ENT_EDITEUR_SIRET, ENT_EDITEUR_TVA (facultatif).
Code de sortie : 0 succès ; 1 erreur ; 2 confirmation attendue.
";

pub(crate) type Options = HashMap<String, String>;

pub(crate) fn options(args: &[String]) -> Result<Options, String> {
    let mut o = Options::new();
    for a in args {
        let (c, v) = a
            .strip_prefix("--")
            .and_then(|x| x.split_once('='))
            .ok_or_else(|| format!("option mal écrite : {a} (attendu --nom=valeur)"))?;
        if v.trim().is_empty() || o.insert(c.to_string(), v.trim().to_string()).is_some() {
            return Err(format!("option vide ou en double : --{c}"));
        }
    }
    Ok(o)
}

/// Options acceptées par commande : une faute de frappe est refusée, jamais ignorée.
fn permises(commande: &str) -> Option<&'static [&'static str]> {
    Some(match commande {
        "voir" | "reactiver" | "facturer" | "relancer" => &[],
        "modifier" => &[
            "etat",
            "offre",
            "debut",
            "fin",
            "prix",
            "periodicite",
            "preavis-jours",
            "tva",
            "facturation-nom",
            "facturation-adresse",
            "facturation-courriel",
            "sous-traitance",
            "sous-traitance-document",
        ],
        "preavis" | "terminer" => &["le", "confirmer"],
        "suspendre" => &["motif", "confirmer"],
        "organisme" => &["avec"],
        "attester" => &["point", "preuve"],
        "avoir" => &["facture", "confirmer"],
        "payee" => &["facture", "le"],
        _ => return None,
    })
}

pub(crate) fn date(o: &Options, c: &str) -> Result<Option<NaiveDate>, String> {
    o.get(c)
        .map(|v| {
            NaiveDate::parse_from_str(v, "%Y-%m-%d")
                .map_err(|_| format!("--{c} : date AAAA-MM-JJ attendue"))
        })
        .transpose()
}

pub(crate) fn exige<'a>(o: &'a Options, c: &str) -> Result<&'a str, String> {
    o.get(c)
        .map(String::as_str)
        .ok_or_else(|| format!("--{c} requis"))
}

/// « 1 200,50 » ou « 1200.5 » en centimes : deux décimales au plus, jamais de flottant.
fn centimes(v: &str) -> Result<i64, String> {
    let v = v.replace([' ', '\u{202f}', '\u{a0}'], "").replace(',', ".");
    let (e, d) = v.split_once('.').unwrap_or((&v, ""));
    let chiffres = |x: &str| x.bytes().all(|b| b.is_ascii_digit());
    if e.is_empty() || e.len() > 9 || d.len() > 2 || !chiffres(e) || !chiffres(d) {
        return Err(format!("montant illisible : {v}"));
    }
    let entier: i64 = e.parse().map_err(|_| "montant illisible")?;
    let cent: i64 = format!("{d:0<2}")
        .parse()
        .map_err(|_| "montant illisible")?;
    Ok(entier * 100 + cent)
}

fn choix(o: &Options, c: &str, permis: &[&str]) -> Result<Option<String>, String> {
    match o.get(c) {
        Some(v) if !permis.contains(&v.as_str()) => Err(format!("--{c} : {}", permis.join(", "))),
        v => Ok(v.cloned()),
    }
}

fn modification(o: &Options) -> Result<ModifierContrat, String> {
    Ok(ModifierContrat {
        etat: choix(o, "etat", &["pilote", "essai", "actif"])?,
        offre: o.get("offre").cloned(),
        debut_le: date(o, "debut")?,
        fin_le: date(o, "fin")?,
        prix_centimes: o.get("prix").map(|v| centimes(v)).transpose()?,
        periodicite: choix(
            o,
            "periodicite",
            &["mensuelle", "trimestrielle", "annuelle"],
        )?,
        preavis_jours: o
            .get("preavis-jours")
            .map(|v| {
                v.parse()
                    .ok()
                    .filter(|n| (0..=730).contains(n))
                    .ok_or("--preavis-jours : 0 à 730")
            })
            .transpose()?,
        tva_centiemes: o
            .get("tva")
            .map(|v| {
                centimes(v).and_then(|c| {
                    i32::try_from(c)
                        .ok()
                        .filter(|c| *c <= 10_000)
                        .ok_or("--tva : 0 à 100".into())
                })
            })
            .transpose()?,
        facturation_nom: o.get("facturation-nom").cloned(),
        facturation_adresse: o.get("facturation-adresse").cloned(),
        facturation_courriel: o.get("facturation-courriel").cloned(),
        sous_traitance: choix(o, "sous-traitance", &["absent", "en_cours", "signe"])?,
        sous_traitance_document: o
            .get("sous-traitance-document")
            .map(|v| {
                Uuid::parse_str(v).map_err(|_| "--sous-traitance-document : identifiant illisible")
            })
            .transpose()?,
    })
}

fn editeur() -> Result<Editeur, String> {
    let lire = |c: &str| {
        std::env::var(c)
            .ok()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
    };
    let siret = lire("ENT_EDITEUR_SIRET")
        .ok_or("ENT_EDITEUR_SIRET requis")?
        .replace(' ', "");
    if siret.len() != 14 || !siret.bytes().all(|b| b.is_ascii_digit()) {
        return Err("ENT_EDITEUR_SIRET : quatorze chiffres".into());
    }
    Ok(Editeur {
        nom: lire("ENT_EDITEUR_NOM").ok_or("ENT_EDITEUR_NOM requis")?,
        adresse: lire("ENT_EDITEUR_ADRESSE").ok_or("ENT_EDITEUR_ADRESSE requis")?,
        siret,
        tva: lire("ENT_EDITEUR_TVA"),
    })
}

pub async fn lancer(args: &[String]) -> i32 {
    let commande = args.first().map(String::as_str).unwrap_or("--aide");
    if matches!(commande, "--aide" | "--help" | "-h") {
        print!("{AIDE}");
        return 0;
    }
    match executer(commande, args).await {
        Ok(Some(texte)) => {
            println!("{texte}");
            0
        }
        Ok(None) => 2,
        Err(e) => {
            eprintln!("Erreur : {e}");
            1
        }
    }
}

async fn executer(commande: &str, args: &[String]) -> Result<Option<String>, String> {
    let permis = permises(commande)
        .ok_or_else(|| format!("commande inconnue : {commande} (voir --aide)"))?;
    let etab = args
        .get(1)
        .and_then(|v| Uuid::parse_str(v).ok())
        .ok_or("identifiant d'établissement attendu")?;
    let o = options(&args[2..])?;
    if let Some(c) = o.keys().find(|c| !permis.contains(&c.as_str())) {
        return Err(format!("option inconnue pour {commande} : --{c}"));
    }
    let url = std::env::var("ENT_DATABASE_URL").map_err(|_| "ENT_DATABASE_URL requis")?;
    let ent = ent_db::PgEnt::connect(&url)
        .await
        .map_err(|e| format!("connexion : {e}"))?;
    let t = |e: ent_db::EntDbError| e.to_string();
    if permis.contains(&"confirmer") {
        let slug = ent.slug_etablissement(etab).await.map_err(t)?;
        if o.get("confirmer").map(String::as_str) != Some(slug.as_str()) {
            println!("{commande} sur l'établissement « {slug} ». Rien n'est fait : ajoutez --confirmer={slug} pour continuer.");
            return Ok(None);
        }
    }
    let jour = ent.jour_etablissement(etab).await.map_err(t)?;
    let texte = match commande {
        "voir" => {
            let c = ent.contrat_vue(etab).await.map_err(t)?;
            let mut l = vec![format!(
                "État : {}{}\nOffre : {}\nDébut : {}   Fin : {}   Préavis : {} jours\nPrix : {} par période {}\nSous-traitance : {}",
                c.etat,
                c.suspendu_motif.map(|m| format!(" ({m})")).unwrap_or_default(),
                c.offre.as_deref().unwrap_or("aucune"),
                c.debut_le.map_or("non fixé".into(), |d| d.to_string()),
                c.fin_le.map_or("non fixée".into(), |d| d.to_string()),
                c.preavis_jours,
                c.prix_centimes.map_or("non fixé".into(), ent_db::contrat::euros),
                c.periodicite.as_deref().unwrap_or("non fixée"),
                c.sous_traitance,
            )];
            for f in c.factures {
                let etat = if f.avoir {
                    "avoir".to_string()
                } else if f.annulee {
                    "annulée".into()
                } else {
                    f.payee_le
                        .map_or(format!("à payer avant le {}", f.echeance_le), |d| {
                            format!("payée le {d}")
                        })
                };
                l.push(format!(
                    "{}\t{}\t{}\t{etat}",
                    f.numero,
                    f.emise_le,
                    ent_db::contrat::euros(f.ttc_centimes)
                ));
            }
            l.join("\n")
        }
        "modifier" => {
            if o.is_empty() {
                return Err("rien à modifier".into());
            }
            ent.plateforme_contrat_modifier(etab, &modification(&o)?)
                .await
                .map_err(t)?;
            "Contrat enregistré.".into()
        }
        "preavis" => {
            let le = date(&o, "le")?.ok_or("--le requis")?;
            ent.plateforme_contrat_preavis(etab, le).await.map_err(t)?;
            "Préavis enregistré.".into()
        }
        "suspendre" => {
            ent.plateforme_contrat_suspendre(etab, exige(&o, "motif")?)
                .await
                .map_err(t)?;
            "Contrat suspendu : lecture seule dans les dix secondes.".into()
        }
        "reactiver" => {
            ent.plateforme_contrat_reactiver(etab).await.map_err(t)?;
            "Contrat réactivé.".into()
        }
        "terminer" => {
            let le = date(&o, "le")?.ok_or("--le requis")?;
            ent.plateforme_contrat_terminer(etab, le).await.map_err(t)?;
            "Contrat terminé. Les données restent : l'effacement a son propre circuit.".into()
        }
        "organisme" => {
            let avec = Uuid::parse_str(exige(&o, "avec")?)
                .map_err(|_| "--avec : identifiant illisible")?;
            let id = ent.plateforme_organisme_lier(etab, avec).await.map_err(t)?;
            format!("Établissements rattachés à l'organisme {id}.")
        }
        "attester" => {
            ent.plateforme_attester(etab, exige(&o, "point")?, exige(&o, "preuve")?)
                .await
                .map_err(t)?;
            "Point attesté.".into()
        }
        "facturer" => match ent
            .plateforme_facturer(etab, jour, &editeur()?)
            .await
            .map_err(t)?
        {
            Some(n) => format!("Facture {n} émise."),
            None => "Rien à facturer aujourd'hui.".into(),
        },
        "avoir" => {
            let n = ent
                .plateforme_facture_avoir(etab, exige(&o, "facture")?, jour)
                .await
                .map_err(t)?;
            format!("Avoir {n} émis.")
        }
        "payee" => {
            let le = date(&o, "le")?.ok_or("--le requis")?;
            ent.plateforme_facture_payee(etab, exige(&o, "facture")?, le)
                .await
                .map_err(t)?;
            "Paiement noté.".into()
        }
        _ => {
            let n = ent
                .plateforme_factures_relancer(etab, jour)
                .await
                .map_err(t)?;
            format!("{n} rappel(s) envoyé(s).")
        }
    };
    Ok(Some(texte))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(l: &[&str]) -> Vec<String> {
        l.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn montants_sans_arrondi_cache() {
        assert_eq!(centimes("1 200,50"), Ok(120_050));
        assert_eq!(centimes("1200.5"), Ok(120_050));
        assert_eq!(centimes("0"), Ok(0));
        for x in ["", "-5", "1,234", "abc", "1e3", ","] {
            assert!(centimes(x).is_err(), "{x}");
        }
    }

    #[test]
    fn options_strictes() {
        assert!(options(&a(&["--etat=actif", "--prix=900"])).is_ok());
        assert!(options(&a(&["--etat"])).is_err());
        assert!(options(&a(&["--etat=actif", "--etat=essai"])).is_err());
        assert!(modification(&options(&a(&["--etat=termine"])).unwrap()).is_err());
        let m = modification(&options(&a(&["--tva=20", "--prix=1200"])).unwrap()).unwrap();
        assert_eq!(
            (m.tva_centiemes, m.prix_centimes),
            (Some(2000), Some(120_000))
        );
        assert!(modification(&options(&a(&["--tva=101"])).unwrap()).is_err());
    }

    #[test]
    fn toute_commande_de_l_aide_est_connue() {
        for l in AIDE
            .lines()
            .filter(|l| l.starts_with("  ") && l.contains("<etab>"))
        {
            let c = l.split_whitespace().next().unwrap();
            assert!(permises(c).is_some(), "{c}");
        }
    }
}
