//! Annexe des comptes annuels, contributions volontaires en nature, affectation du résultat et paquet de publication (socle 48, lot
//! CG13b). L'écran n'ajoute aucune règle : tableaux, droits, total à affecter et figeage sont ceux du serveur.

use ent_types::comptabilite::{
    AffecterResultatBody, AnnexeDto, ContributionVolontaireBody, LigneAffectationBody,
    TexteAnnexeBody, TexteAnnexeDto, VariationCompteDto,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros, lien_telechargement};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub fn libelle_rubrique(r: &str) -> &'static str {
    match r {
        "regles_methodes" => "Règles et méthodes comptables",
        "faits_marquants" => "Faits marquants de l'exercice",
        "engagements_hors_bilan" => "Engagements hors bilan",
        "effectif" => "Effectif",
        "remunerations" => "Rémunération des dirigeants",
        _ => "Texte de l'annexe",
    }
}

pub fn ligne_variation(v: &VariationCompteDto) -> String {
    format!(
        "{} {} : {} à l'ouverture, +{}, −{}, {} à la clôture",
        v.compte_numero,
        v.compte_libelle,
        euros(v.ouverture_centimes),
        euros(v.augmentations_centimes),
        euros(v.diminutions_centimes),
        euros(v.cloture_centimes)
    )
}

/// Affectation saisie : une ligne par compte, `compte;montant`.
pub fn composer_affectation(
    organe: &str,
    date: &str,
    reference: &str,
    texte: &str,
) -> Result<AffecterResultatBody, String> {
    let date_deliberation = chrono::NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de la délibération obligatoire.".to_string())?;
    let (organe, reference) = (organe.trim(), reference.trim());
    if organe.is_empty() || reference.is_empty() {
        return Err("Organe et référence du procès-verbal obligatoires.".into());
    }
    let mut lignes = Vec::new();
    for (i, l) in texte.lines().filter(|l| !l.trim().is_empty()).enumerate() {
        let (compte, montant) = l
            .split_once(';')
            .ok_or_else(|| format!("Ligne {} : format « compte;montant » attendu.", i + 1))?;
        lignes.push(LigneAffectationBody {
            compte_numero: compte.trim().to_string(),
            montant_centimes: centimes_depuis_saisie(montant)
                .map_err(|_| format!("Ligne {} : montant invalide.", i + 1))?,
        });
    }
    if lignes.is_empty() {
        return Err("Indiquez au moins un compte et un montant.".into());
    }
    Ok(AffecterResultatBody {
        organe: organe.to_string(),
        date_deliberation,
        reference: reference.to_string(),
        lignes,
    })
}

/// Proposition par défaut : tout en report à nouveau, créditeur pour un excédent, débiteur pour un déficit.
pub fn affectation_proposee(resultat: i64) -> String {
    if resultat == 0 {
        return String::new();
    }
    let compte = if resultat > 0 { "110000" } else { "119000" };
    let c = resultat.unsigned_abs();
    format!("{compte};{},{:02}", c / 100, c % 100)
}

#[component]
pub fn Annexe(exercice: RwSignal<String>, rev: RwSignal<u32>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let annexe = LocalResource::new(move || {
        let (ex, _) = (exercice.get(), rev.get());
        async move {
            match Uuid::parse_str(&ex) {
                Ok(id) => session::client().cg_annexe(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    view! {
        {move || moteur.get().a("comptabilite.lire").then(|| view! {
            <section aria-labelledby="cg-annexe">
                <h2 id="cg-annexe" class="vs-section-titre">"Annexe, affectation du résultat et publication"</h2>
                <p class="texte-attenue">"Les tableaux se calculent des écritures validées. Les textes reprennent ceux de l'exercice précédent tant qu'ils ne sont pas enregistrés."</p>
                {move || match annexe.get() {
                    None => view! { <Squelette lignes=3 libelle="Chargement de l'annexe…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annexe.refetch())/> }.into_any(),
                    Some(Ok(None)) => view! { <p class="texte-attenue">"Choisissez un exercice."</p> }.into_any(),
                    Some(Ok(Some(a))) => view! { <Contenu a=a ecriture=ecriture/> }.into_any(),
                }}
                {move || moteur.get().a("comptabilite.saisir").then(|| view! { <Contribution ecriture=ecriture/> })}
            </section>
        })}
    }
}

#[component]
fn Contenu(a: AnnexeDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let exercice = a.exercice_id;
    let resultat = a.resultat_centimes;
    let tableaux = [
        ("Immobilisations", a.immobilisations),
        ("Amortissements et dépréciations", a.amortissements),
        ("Variation des fonds propres", a.fonds_propres),
        ("Provisions", a.provisions),
        ("Fonds dédiés", a.fonds_dedies),
        (
            "Contributions volontaires en nature",
            a.contributions_volontaires,
        ),
    ];
    let echeances = a.echeances;
    let affectation = a.affectation;
    let obligatoire = a.publication_obligatoire;
    let subventions = a.subventions_centimes;
    let saisir = moteur.get_untracked().a("comptabilite.saisir");
    view! {
        {tableaux.into_iter().filter(|(_, l)| !l.is_empty()).map(|(titre, lignes)| view! {
            <details>
                <summary>{titre}</summary>
                <ul class="voy-liste voy-liste--simple">
                    {lignes.iter().map(|l| view! { <li class="voy-ligne">{ligne_variation(l)}</li> }).collect_view()}
                </ul>
            </details>
        }).collect_view()}
        {(!echeances.is_empty()).then(|| view! {
            <details>
                <summary>"Créances et dettes par échéance"</summary>
                <ul class="voy-liste voy-liste--simple">
                    {echeances.iter().map(|e| {
                        let sens = if e.sens == "creance" { "créance" } else { "dette" };
                        view! { <li class="voy-ligne">{format!("{} {}, {sens} : {} à un an au plus, {} au-delà", e.compte_numero, e.compte_libelle, euros(e.a_un_an_centimes), euros(e.au_dela_centimes))}</li> }
                    }).collect_view()}
                </ul>
            </details>
        })}
        <h3>"Textes de l'annexe"</h3>
        {a.textes.into_iter().map(|t| view! { <Texte exercice=exercice texte=t saisir=saisir ecriture=ecriture/> }).collect_view()}
        <h3>"Affectation du résultat"</h3>
        {match affectation {
            Some(f) => view! {
                <p>{format!("Affecté par {} le {} ({}), écriture {}.", f.organe, f.date_deliberation.format("%d/%m/%Y"), f.reference, if f.etat == "validee" { "validée" } else { "en brouillard" })}</p>
            }.into_any(),
            None => view! {
                <p>{format!("Résultat de l'exercice : {} {}.", if resultat >= 0 { "excédent de" } else { "déficit de" }, euros(resultat.abs()))}</p>
                {(resultat != 0 && moteur.get_untracked().a("comptabilite.parametrer")).then(|| view! { <Affecter exercice=exercice resultat=resultat ecriture=ecriture/> })}
            }.into_any(),
        }}
        <h3>"Publication"</h3>
        <p>{if obligatoire {
            format!("Subventions de l'exercice : {}. Le seuil légal est atteint : commissaire aux comptes et publication des comptes.", euros(subventions))
        } else {
            format!("Subventions de l'exercice : {}, sous le seuil légal de publication.", euros(subventions))
        }}</p>
        {moteur.get_untracked().a("comptabilite.exporter").then(|| view! { <Publication exercice=exercice ecriture=ecriture/> })}
    }
}

#[component]
fn Texte(exercice: Uuid, texte: TexteAnnexeDto, saisir: bool, ecriture: Ecriture) -> impl IntoView {
    let id = format!("cg-annexe-{}", texte.rubrique);
    let valeur = RwSignal::new(texte.texte);
    let rubrique = texte.rubrique;
    let titre = libelle_rubrique(&rubrique);
    let repris = texte.repris;
    view! {
        <ZoneTexte id=id libelle=titre valeur=valeur/>
        {repris.then(|| view! { <p class="texte-attenue">"Repris de l'exercice précédent : enregistrez-le pour le confirmer."</p> })}
        {saisir.then(|| view! {
            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let b = TexteAnnexeBody { rubrique: rubrique.clone(), texte: valeur.get_untracked() };
                ecriture.lancer(async move {
                    session::client().cg_ecrire_annexe(exercice, &b).await?;
                    Ok("Texte de l'annexe enregistré.".to_string())
                })
            })>"Enregistrer"</Bouton>
        })}
    }
}

#[component]
fn Affecter(exercice: Uuid, resultat: i64, ecriture: Ecriture) -> impl IntoView {
    let organe = RwSignal::new("Assemblée générale".to_string());
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let lignes = RwSignal::new(affectation_proposee(resultat));
    let erreur = RwSignal::new(None::<String>);
    view! {
        <ChampTexte id="cg-aff-organe" libelle="Organe qui a délibéré" valeur=organe/>
        <ChampTexte id="cg-aff-date" libelle="Date de la délibération" valeur=date genre="date"/>
        <ChampTexte id="cg-aff-ref" libelle="Référence du procès-verbal" valeur=reference/>
        <ZoneTexte id="cg-aff-lignes" libelle="Répartition, une ligne par compte : compte;montant" valeur=lignes/>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            match composer_affectation(&organe.get_untracked(), &date.get_untracked(), &reference.get_untracked(), &lignes.get_untracked()) {
                Err(m) => erreur.set(Some(m)),
                Ok(b) => {
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().cg_affecter_resultat(exercice, &b).await?;
                        Ok("Résultat affecté : l'écriture est en brouillard, à valider.".to_string())
                    })
                }
            }
        })>"Affecter le résultat"</Bouton>
    }
}

#[component]
fn Publication(exercice: Uuid, ecriture: Ecriture) -> impl IntoView {
    let lien = RwSignal::new(None::<(String, String)>);
    view! {
        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
            ecriture.lancer(async move {
                let p = session::client().cg_paquet_publication(exercice).await?;
                lien.set(Some((lien_telechargement(&p.contenu, "text/csv"), p.nom)));
                Ok("Paquet prêt. Joignez-y le rapport du commissaire aux comptes ; rien n'est déposé à votre place.".to_string())
            })
        })>"Préparer le paquet de publication"</Bouton>
        {move || lien.get().map(|(href, nom)| view! { <p><a href=href download=nom.clone()>{format!("Télécharger {nom}")}</a></p> })}
    }
}

#[component]
fn Contribution(ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("benevolat".to_string());
    let libelle = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let date = RwSignal::new(String::new());
    let piece = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    view! {
        <details>
            <summary>"Recenser une contribution volontaire en nature"</summary>
            <Selection id="cg-cvn-nature" libelle="Nature" valeur=nature options=vec![
                ("benevolat".to_string(), "Bénévolat".to_string()),
                ("mise_a_disposition".to_string(), "Mise à disposition de locaux ou de biens".to_string()),
                ("prestation".to_string(), "Prestation offerte".to_string()),
                ("don_en_nature".to_string(), "Don en nature".to_string()),
            ]/>
            <ChampTexte id="cg-cvn-libelle" libelle="Libellé" valeur=libelle/>
            <ChampTexte id="cg-cvn-montant" libelle="Valeur estimée (euros)" valeur=montant/>
            <ChampTexte id="cg-cvn-date" libelle="Date" valeur=date genre="date"/>
            <ChampTexte id="cg-cvn-piece" libelle="Pièce justificative" valeur=piece/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let jour = chrono::NaiveDate::parse_from_str(date.get_untracked().trim(), "%Y-%m-%d");
                match (jour, centimes_depuis_saisie(&montant.get_untracked())) {
                    (Err(_), _) => erreur.set(Some("Date obligatoire.".into())),
                    (_, Err(m)) => erreur.set(Some(m)),
                    (Ok(d), Ok(m)) => {
                        erreur.set(None);
                        let b = ContributionVolontaireBody { nature: nature.get_untracked(), libelle: libelle.get_untracked(), montant_centimes: m, date: d, piece_ref: piece.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().cg_recenser_contribution(&b).await?;
                            Ok("Contribution recensée en brouillard.".to_string())
                        })
                    }
                }
            })>"Recenser"</Bouton>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_affectation_se_compose_et_se_propose() {
        assert_eq!(affectation_proposee(11_700), "110000;117,00");
        assert_eq!(affectation_proposee(-5), "119000;0,05");
        let b =
            composer_affectation("AG", "2027-12-15", "PV", "110000;117,00\n106800;1\n").unwrap();
        assert_eq!((b.lignes.len(), b.lignes[0].montant_centimes), (2, 11_700));
        assert!(composer_affectation("AG", "2027-12-15", "PV", "110000 117").is_err());
        assert!(composer_affectation("AG", "", "PV", "110000;1").is_err());
    }
}
