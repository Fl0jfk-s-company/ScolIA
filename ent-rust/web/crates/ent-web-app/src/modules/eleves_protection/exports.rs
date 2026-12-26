//! Exports nominatifs : liste des élèves, responsables, étiquettes d'adresses.

use ent_web_api::{chemin_export, ApiError};
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, LienBouton, Selection, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;

#[component]
pub fn PageExportsEleves() -> impl IntoView {
    let moteur = use_droits_moteur();
    let eleves = Signal::derive(move || moteur.get().a("eleves.exporter"));
    let responsables = Signal::derive(move || moteur.get().a("dossier_admin.exporter"));
    let sensibles =
        Signal::derive(move || moteur.get().a_etablissement("eleves.confidentiel.gerer"));
    let classe = RwSignal::new(String::new());
    let statut = RwSignal::new("actif".to_string());
    let proteges = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ()));
    let telecharger = move |liste_responsables: bool, etiquettes: bool, nom: &'static str| {
        let chemin = chemin_export(
            liste_responsables,
            &classe.get_untracked(),
            &statut.get_untracked(),
            proteges.get_untracked(),
            etiquettes,
        );
        ecriture.lancer(async move {
            let octets = session::client().telecharger_export(&chemin).await?;
            enregistrer_telechargement(nom, "text/csv;charset=utf-8", &octets)
                .map_err(ApiError::Invalide)?;
            Ok("Export téléchargé.".to_string())
        });
    };
    view! {
        <Title text="Exports des élèves"/>
        <EnTetePage
            surtitre="Établissement".to_string()
            titre="Exports des élèves".to_string()
            sous_titre="Fichiers CSV confidentiels, inscrits au journal. Les colonnes suivent vos droits ; les élèves protégés sont écartés.".to_string()
        >
            <LienBouton href=navigation::ELEVES variante=Variante::Secondaire>"Liste des élèves"</LienBouton>
        </EnTetePage>
        {move || (!eleves.get() && !responsables.get()).then(|| view! { <AccesRefuse/> })}
        <section class="classe-section" aria-label="Choix des élèves">
            <RetourEcriture ecriture=ecriture/>
            <div class="pile">
                <ChampTexte id="ex-classe" libelle="Classe (vide : toutes)" valeur=classe autocomplete="off"/>
                <Selection id="ex-statut" libelle="Statut" valeur=statut options=vec![
                    ("actif".to_string(), "Scolarisés".to_string()),
                    ("preinscrit".to_string(), "Préinscrits".to_string()),
                    ("sorti".to_string(), "Sortis".to_string()),
                    ("tous".to_string(), "Tous".to_string()),
                ]/>
                {move || sensibles.get().then(|| view! {
                    <Case id="ex-proteges" libelle="Inclure les élèves protégés (signalés, adresses masquées)" coche=proteges/>
                })}
            </div>
            <div class="ui-actions">
                {move || eleves.get().then(|| view! {
                    <Bouton on_click=Callback::new(move |_| telecharger(false, false, "eleves.csv"))>
                        "Liste des élèves"
                    </Bouton>
                })}
                {move || responsables.get().then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| telecharger(true, false, "responsables.csv"))>
                        "Liste des responsables"
                    </Bouton>
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| telecharger(true, true, "etiquettes.csv"))>
                        "Étiquettes d'adresses"
                    </Bouton>
                })}
            </div>
        </section>
    }
}
