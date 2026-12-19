//! **Présents de la nuit** (socle 41, lot I6) : la liste produite en un geste pour la sécurité (qui est là, qui est à
//! chercher), par zone. Page `/web/internat/presents`.
//!
//! Route d'`ent-api` utilisée, inchangée : `GET /internat/securite/presents`. Les élèves protégés ne sont pas nommés
//! (retrouvés par leur lit) ; les élèves hors de la portée du demandeur ne sont que comptés. Une liste limitée à la portée
//! le dit : elle ne passe jamais pour la liste complète du bâtiment.

use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Statistique, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use super::modele_demandes::{
    libelle_etat_present, lieu_present, nom_eleve, ordonner_presents, quand, ton_etat_present,
};

#[component]
pub fn PagePresentsInternat() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().internat_presents().await }
    });
    view! {
        <Title text="Internat : présents de la nuit"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Présents de la nuit".to_string()
            sous_titre="Qui est là, qui est à chercher. La liste est horodatée : actualisez-la avant de vous y fier.".to_string()
        />
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| version.update(|v| *v += 1))>
            "Actualiser la liste"
        </Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la liste…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok(p)) => {
                let (presents, a_chercher, hors, inf, couverts) =
                    (p.presents, p.a_chercher, p.hors_internat, p.infirmerie, p.couverts);
                let restreinte = p.portee_restreinte;
                let hors_portee = p.hors_portee;
                let produite = quand(p.produite_le);
                let vide = p.zones.is_empty();
                view! {
                    <p class="texte-attenue">{format!("Liste produite le {produite}")}</p>
                    {restreinte.then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Liste limitée à votre périmètre">
                            {format!("Elle n'est pas la liste complète du bâtiment : {hors_portee} élève(s) hors de votre périmètre ne sont que comptés.")}
                        </Alerte>
                    })}
                    <div class="ui-grille-stats">
                        <Statistique libelle="Présents" valeur=Signal::derive(move || presents.to_string())/>
                        <Statistique libelle="À chercher" valeur=Signal::derive(move || a_chercher.to_string())/>
                        <Statistique libelle="Hors de l'internat" valeur=Signal::derive(move || hors.to_string())/>
                        <Statistique libelle="À l'infirmerie" valeur=Signal::derive(move || inf.to_string())/>
                        <Statistique libelle="Couverts" valeur=Signal::derive(move || couverts.to_string())/>
                    </div>
                    {vide.then(|| view! {
                        <EtatVide titre="Aucun interne attendu" message="Il n'y a personne sur cette liste pour cette nuit."/>
                    })}
                    {p.zones.into_iter().map(|z| {
                        let titre = match (&z.batiment_libelle, &z.zone_libelle) {
                            (Some(b), Some(zl)) => format!("{b}, {zl}"),
                            (Some(x), None) | (None, Some(x)) => x.clone(),
                            (None, None) => "Sans chambre".to_string(),
                        };
                        let etiquette = titre.clone();
                        let resume = format!(
                            "{} présents, {} à chercher",
                            z.presents, z.a_chercher
                        );
                        view! {
                            <section class="classe-section" aria-label=etiquette>
                                <h2>{titre}</h2>
                                <p class="texte-attenue">{resume}</p>
                                <ul class="ui-liste">
                                    {ordonner_presents(z.lignes).into_iter().map(|l| view! {
                                        <li class="ui-liste__element">
                                            <div class="ui-liste__principal">
                                                <span class="ui-liste__titre">{nom_eleve(&l.prenom, &l.nom, l.protege)}</span>
                                                <span class="ui-liste__detail">{lieu_present(&l)}</span>
                                                <span class="ui-liste__detail">
                                                    <Badge libelle=libelle_etat_present(&l.etat) ton=ton_etat_present(&l.etat)/>
                                                </span>
                                                {l.dernier_pointage_a.map(|t| view! {
                                                    <span class="ui-liste__detail">{format!("Dernier pointage : {}", quand(t))}</span>
                                                })}
                                            </div>
                                        </li>
                                    }).collect_view()}
                                </ul>
                            </section>
                        }
                    }).collect_view()}
                }.into_any()
            }
        }}
    }
}
