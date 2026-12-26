//! Import de la liste du personnel (tableau collé depuis un tableur) : `/web/personnels/import`. Aperçu
//! d'abord, création ensuite ; le serveur décide de tout (droits, ressemblances, doublons).

use chrono::NaiveDate;
use ent_types::personnels::{ImportPersonnelBody, ResultatImportPersonnelDto};
use ent_web_ui::{Bouton, ChampTexte, EnTetePage, Selection, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::personnels_arrivee::modele::{options_employeurs, options_natures};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

fn libelle_statut(s: &str) -> &'static str {
    match s {
        "a_creer" => "Sera créé",
        "cree" => "Créé",
        "deja_present" => "Déjà présent",
        "a_verifier" => "À vérifier",
        "a_completer" => "Adresse à ajouter",
        "complete" => "Fiche complétée",
        _ => "Erreur",
    }
}

#[component]
pub fn PageImportPersonnel() -> impl IntoView {
    let contenu = RwSignal::new(String::new());
    let du = RwSignal::new(String::new());
    let nature = RwSignal::new(String::new());
    let employeur = RwSignal::new(String::new());
    let resultat = RwSignal::new(None::<ResultatImportPersonnelDto>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    // Toute modification du tableau ou des choix efface l'aperçu : on ne crée que ce qui a été montré.
    Effect::new(move |_| {
        contenu.track();
        du.track();
        nature.track();
        employeur.track();
        resultat.set(None);
    });
    let lancer = move |appliquer: bool| {
        let corps = ImportPersonnelBody {
            contenu: contenu.get_untracked(),
            appliquer,
            du: NaiveDate::parse_from_str(&du.get_untracked(), "%Y-%m-%d").ok(),
            nature: Some(nature.get_untracked()).filter(|v| !v.is_empty()),
            employeur_type: Some(employeur.get_untracked()).filter(|v| !v.is_empty()),
        };
        ecriture.lancer(async move {
            let r = session::client().importer_personnel(&corps).await?;
            let message = if r.applique {
                format!(
                    "{} agent(s) créé(s), {} fiche(s) complétée(s).",
                    r.crees, r.completes
                )
            } else {
                "Aperçu prêt : rien n'a encore été créé.".to_string()
            };
            resultat.set(Some(r));
            Ok(message)
        });
    };
    let mut natures = vec![(String::new(), "Sans engagement pour l'instant".to_string())];
    natures.extend(options_natures());
    let mut employeurs = vec![(String::new(), "Choisir".to_string())];
    employeurs.extend(options_employeurs());
    view! {
        <Title text="Importer le personnel"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Importer une liste".to_string()
            sous_titre="Copiez votre tableau avec sa ligne de titres (Nom, Prénom, Courriel, Fonction, Matricule, Téléphone) et collez-le ici.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section">
            <ZoneTexte id="imp-contenu" libelle="Tableau" valeur=contenu/>
            <Selection id="imp-nature" libelle="Nature de l'engagement (sans elle, les agents restent « prévus » et absents de l'annuaire)" valeur=nature options=natures/>
            <Selection id="imp-employeur" libelle="Employeur" valeur=employeur options=employeurs/>
            <ChampTexte id="imp-du" libelle="À partir du (aujourd'hui par défaut)" genre="date" valeur=du/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(false))>"Voir l'aperçu"</Bouton>
            {move || resultat.get().filter(|r| !r.applique && r.crees + r.completes > 0).map(|r| view! {
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| lancer(true))>
                    {match (r.crees, r.completes) {
                        (c, 0) => format!("Créer {c} agent(s)"),
                        (0, m) => format!("Compléter {m} fiche(s)"),
                        (c, m) => format!("Créer {c} agent(s) et compléter {m} fiche(s)"),
                    }}
                </Bouton>
            })}
        </section>
        {move || resultat.get().map(|r| view! {
            <section class="classe-section" aria-labelledby="imp-resultat">
                <h2 id="imp-resultat">"Résultat ligne par ligne"</h2>
                <p class="texte-attenue">
                    {format!("{} à créer ou créés, {} fiches à compléter ou complétées, {} déjà présents, {} à vérifier, {} en erreur.", r.crees, r.completes, r.deja_presents, r.a_verifier, r.erreurs)}
                </p>
                <ul class="ui-liste">
                    {r.lignes.into_iter().map(|l| view! {
                        <li class="ui-liste__element">
                            <div class="ui-liste__principal">
                                <span class="ui-liste__titre">{format!("Ligne {} : {} {}", l.ligne, l.prenom, l.nom)}</span>
                                <span class="ui-liste__detail">{format!("{} {}", libelle_statut(&l.statut), l.detail)}</span>
                            </div>
                        </li>
                    }).collect_view()}
                </ul>
            </section>
        })}
    }
}
