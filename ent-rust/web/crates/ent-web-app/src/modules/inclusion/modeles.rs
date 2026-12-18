//! Modèles de documents traduits (socle 35, W1) : `/web/inclusion/modeles-traduits`. Lecture : direction, référent et
//! coordonnateur UPE2A ; création : direction et référent seulement (le serveur renvoie 403 aux autres, l'écran
//! masque le formulaire sans s'y fier). La liste est chargée **une fois** : chaque lecture est tracée côté serveur,
//! les filtres sont locaux et il n'y a aucun rafraîchissement automatique. Texte toujours échappé (jamais de HTML).

use ent_types::inclusion::{ModeleTraduitDto, NouveauModeleTraduitDto};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, EnTetePage, EtatVide, Niveau, Selection, Squelette, Variante,
};
use ent_web_ui::{ChampTexte, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modeles_modele::{
    compteur, documents, filtrer, langues_presentes, libelle_document, resultat_incertain,
    sens_texte, verifier_creation,
};
use crate::composants_metier::confirmation_detaillee::ConfirmationDetaillee;
use crate::noyau::acces_inclusion::AccesInclusion;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageModelesTraduits() -> impl IntoView {
    let acces = LocalResource::new(|| async { session::client().inclusion_mes_acces().await });
    view! {
        <Title text="Modèles de documents traduits"/>
        <EnTetePage
            surtitre="Inclusion".to_string()
            titre="Modèles de documents traduits".to_string()
            sous_titre="Textes validés dans la langue des familles.".to_string()
        />
        {move || match acces.get() {
            None => view! { <Squelette lignes=3 libelle="Vérification de vos accès…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| acces.refetch())/> }.into_any(),
            Some(Ok(dto)) => {
                let a = AccesInclusion::new(dto);
                if a.gere() || a.coordonnateur_upe2a() {
                    view! { <Contenu peut_creer=a.gere()/> }.into_any()
                } else {
                    view! { <AccesRefuse message="Les modèles traduits sont réservés à la direction, aux référents de l'inclusion et au coordonnateur UPE2A."/> }.into_any()
                }
            }
        }}
    }
}

#[component]
fn Contenu(peut_creer: bool) -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().inclusion_modeles_traduits().await });
    view! {
        <Alerte
            niveau=Niveau::Info
            titre="Ces modèles ne sont utilisés pour l'instant que dans la convocation aux réunions, pour la famille et l'élève qui demandent cette langue. Les autres documents partent dans la langue de l'établissement."
        />
        {peut_creer.then(|| view! { <Formulaire liste=liste/> })}
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des modèles…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(modeles)) => view! { <Tableau modeles=modeles/> }.into_any(),
        }}
    }
}

#[component]
fn Tableau(modeles: Vec<ModeleTraduitDto>) -> impl IntoView {
    let document = RwSignal::new(String::new());
    let langue = RwSignal::new(String::new());
    let langues = langues_presentes(&modeles);
    let modeles = StoredValue::new(modeles);
    let mut opts_doc = vec![(String::new(), "Tous les documents".to_string())];
    opts_doc.extend(documents());
    let mut opts_langue = vec![(String::new(), "Toutes les langues".to_string())];
    opts_langue.extend(langues.into_iter().map(|l| (l.clone(), l)));
    view! {
        <section aria-labelledby="inc-mt-liste">
            <h2 id="inc-mt-liste" class="vs-section-titre">"Modèles validés"</h2>
            <div class="inc-filtres">
                <Selection id="inc-mt-f-doc" libelle="Document" valeur=document options=opts_doc/>
                <Selection id="inc-mt-f-langue" libelle="Langue" valeur=langue options=opts_langue/>
            </div>
            {move || {
                let gardes: Vec<ModeleTraduitDto> = modeles.with_value(|m| {
                    filtrer(m, &document.get(), &langue.get()).into_iter().cloned().collect()
                });
                if gardes.is_empty() {
                    view! { <EtatVide titre="Aucun modèle" message="Aucun modèle ne correspond. Un modèle se crée avec le formulaire ci-dessus."/> }.into_any()
                } else {
                    view! {
                        <table class="inc-tableau">
                            <caption class="ui-sr">"Dernière version de chaque modèle, par document et par langue"</caption>
                            <thead>
                                <tr>
                                    <th scope="col">"Document"</th>
                                    <th scope="col">"Langue"</th>
                                    <th scope="col">"Version"</th>
                                    <th scope="col">"Validé le"</th>
                                    <th scope="col">"Texte"</th>
                                </tr>
                            </thead>
                            <tbody>
                                {gardes.into_iter().map(|m| {
                                    let sens = sens_texte(&m.langue);
                                    view! {
                                        <tr>
                                            <th scope="row">{libelle_document(&m.code)}</th>
                                            <td>{m.langue.clone()}</td>
                                            <td>{m.version}</td>
                                            <td>{date_heure_paris(m.valide_le)}</td>
                                            <td lang=m.langue.clone() dir=sens><div class="inc-texte">{m.texte.clone()}</div></td>
                                        </tr>
                                    }
                                }).collect_view()}
                            </tbody>
                        </table>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Formulaire(
    liste: LocalResource<Result<Vec<ModeleTraduitDto>, ent_web_api::ApiError>>,
) -> impl IntoView {
    let code = RwSignal::new(String::new());
    let langue = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let err_doc = RwSignal::new(None::<String>);
    let err_langue = RwSignal::new(None::<String>);
    let err_texte = RwSignal::new(None::<String>);
    let confirmer = RwSignal::new(false);
    let a_envoyer = RwSignal::new(None::<NouveauModeleTraduitDto>);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        // Après un succès : liste rechargée, formulaire vidé (la version est inaltérable).
        texte.set(String::new());
        liste.refetch();
    }));
    let mut options = vec![(String::new(), "Choisir…".to_string())];
    options.extend(documents());
    let verifier = move |_| match verifier_creation(
        &code.get_untracked(),
        &langue.get_untracked(),
        &texte.get_untracked(),
    ) {
        Ok(n) => {
            err_doc.set(None);
            err_langue.set(None);
            err_texte.set(None);
            a_envoyer.set(Some(n));
            confirmer.set(true);
        }
        Err(e) => {
            err_doc.set(e.document);
            err_langue.set(e.langue);
            err_texte.set(e.texte);
        }
    };
    let incertain = RwSignal::new(false);
    let envoyer = Callback::new(move |_| {
        let Some(n) = a_envoyer.get_untracked() else {
            return;
        };
        incertain.set(false);
        ecriture.lancer(async move {
            match session::client().inclusion_creer_modele_traduit(&n).await {
                Ok(m) => Ok(format!(
                    "Version {} créée ({}, {}).",
                    m.version,
                    libelle_document(&m.code),
                    m.langue
                )),
                Err(e) => {
                    // La version a pu être créée malgré l'erreur : on recharge la liste avant tout nouvel essai.
                    if resultat_incertain(&e) {
                        incertain.set(true);
                        liste.refetch();
                    }
                    Err(e)
                }
            }
        });
    });
    view! {
        <section aria-labelledby="inc-mt-creer">
            <h2 id="inc-mt-creer" class="vs-section-titre">"Valider un nouveau modèle"</h2>
            <p class="texte-attenue">
                "Un texte validé ne peut plus être modifié : une correction crée une nouvelle version. Écrivez un texte générique, "
                <strong>"sans aucune donnée d'élève"</strong>
                ". Seul le texte français fait foi ; aucune traduction automatique n'est faite."
            </p>
            <RetourEcriture ecriture=ecriture/>
            {move || incertain.get().then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="La version a peut-être été créée malgré l'erreur : vérifiez la liste ci-dessous avant de réessayer."/>
            })}
            <Selection id="inc-mt-doc" libelle="Document" valeur=code options=options requis=true erreur=err_doc/>
            <ChampTexte
                id="inc-mt-langue"
                libelle="Langue (code de 2 ou 3 lettres)"
                valeur=langue
                aide="Par exemple ar, uk, ro. En minuscules, sans espace."
                erreur=err_langue
                requis=true
            />
            <ZoneTexte
                id="inc-mt-texte"
                libelle="Texte du modèle"
                valeur=texte
                aide="Jusqu'à 8000 caractères."
                erreur=err_texte
                requis=true
            />
            <p class="texte-attenue" aria-live="polite">{move || compteur(&texte.get())}</p>
            <Bouton variante=Variante::Primaire desactive=Signal::derive(move || ecriture.en_cours.get()) on_click=Callback::new(verifier)>
                "Valider le modèle"
            </Bouton>
            <ConfirmationDetaillee
                ouvert=confirmer
                id="inc-mt-confirmer"
                titre="Valider ce modèle ?"
                message=Signal::derive(move || {
                    a_envoyer.get().map(|n| format!(
                        "Le texte en « {} » pour « {} » sera validé et ne pourra plus être modifié ; une correction créera une nouvelle version.",
                        n.langue, libelle_document(&n.code)
                    )).unwrap_or_default()
                })
                libelle_confirmer="Valider"
                on_confirmer=envoyer
            />
        </section>
    }
}
