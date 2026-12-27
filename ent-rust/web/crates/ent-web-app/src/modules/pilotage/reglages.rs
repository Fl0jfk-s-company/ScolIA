//! Réglages du pilotage (droit `pilotage.parametrer`) : masquer un indicateur, relever son seuil de diffusion, composer le tableau de
//! chaque profil. Le serveur décide de ce qui est permis ; l'écran ne fait que proposer.

use ent_types::pilotage::{
    DefinirModeleBody, ModeleDto, ParametrerIndicateurBody, ReglageIndicateurDto,
};
use ent_web_ui::{Badge, Bouton, Case, ChampTexte, Confirmation, Selection, Squelette, Variante};
use leptos::prelude::*;

use super::modele::{composer_modele, libelle_affiche, lire_seuil, ChoixTuile, LARGEURS, PROFILS};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn Reglages(
    /// Appelé après chaque réglage : le catalogue et le tableau affichés se relisent.
    apres: Callback<()>,
) -> impl IntoView {
    let version = RwSignal::new(0u32);
    // Tenu ici : la liste se relit après chaque réglage, le profil choisi ne doit pas revenir à « Direction ».
    let profil = RwSignal::new("direction".to_string());
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        version.update(|v| *v += 1);
        apres.run(());
    }));
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().pil_parametrage().await }
    });
    view! {
        <details class="pil-reglages">
            <summary>"Réglages du pilotage"</summary>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <Indicateurs indicateurs=l.clone() ecriture=ecriture/>
                    <Modeles indicateurs=l ecriture=ecriture version=version profil=profil/>
                }.into_any(),
            }}
        </details>
    }
}

#[component]
fn Indicateurs(indicateurs: Vec<ReglageIndicateurDto>, ecriture: Ecriture) -> impl IntoView {
    view! {
        <h3>"Indicateurs diffusés et seuils"</h3>
        <p class="texte-attenue">"Le seuil est le nombre minimal de personnes pour qu'une cellule s'affiche. Il se relève, jamais sous la valeur de départ."</p>
        <ul class="voy-liste voy-liste--simple">
            {indicateurs.into_iter().map(|i| {
                let seuil = RwSignal::new(i.k.to_string());
                let erreur = RwSignal::new(None::<String>);
                let (code, code_bis) = (i.code.clone(), i.code.clone());
                let (k, k_defaut, masque) = (i.k, i.k_defaut, i.masque);
                let enregistrer = move |_| match lire_seuil(&seuil.get_untracked(), k_defaut) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(nouveau) => {
                        erreur.set(None);
                        let c = code.clone();
                        ecriture.lancer(async move {
                            session::client().pil_parametrer(&c, &ParametrerIndicateurBody { masque, k: nouveau }).await?;
                            Ok("Seuil enregistré.".to_string())
                        });
                    }
                };
                let basculer = move |_| {
                    let c = code_bis.clone();
                    ecriture.lancer(async move {
                        let k = (k > k_defaut).then_some(k);
                        session::client().pil_parametrer(&c, &ParametrerIndicateurBody { masque: !masque, k }).await?;
                        Ok(if masque { "Indicateur rétabli." } else { "Indicateur masqué." }.to_string())
                    });
                };
                view! {
                    <li class="pil-indicateur">
                        <span>{libelle_affiche(&i.libelle)}</span>
                        {masque.then(|| view! { <Badge libelle="Masqué"/> })}
                        <ChampTexte id=format!("pil-k-{}", i.code) libelle=format!("Seuil : {}", libelle_affiche(&i.libelle)) valeur=seuil genre="number"/>
                        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
                        <Bouton variante=Variante::Discret on_click=Callback::new(enregistrer)>"Enregistrer le seuil"</Bouton>
                        <Bouton variante=Variante::Secondaire on_click=Callback::new(basculer)>{if masque { "Rétablir" } else { "Masquer" }}</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn Modeles(
    indicateurs: Vec<ReglageIndicateurDto>,
    ecriture: Ecriture,
    version: RwSignal<u32>,
    profil: RwSignal<String>,
) -> impl IntoView {
    let modele = LocalResource::new(move || {
        let _ = version.get();
        let p = profil.get();
        async move { session::client().pil_modele(&p).await }
    });
    view! {
        <h3>"Tableau de chaque profil"</h3>
        <Selection id="pil-modele-profil" libelle="Profil à composer" valeur=profil options=PROFILS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
        {move || match modele.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement du tableau…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| modele.refetch())/> }.into_any(),
            Some(Ok(m)) => view! { <Composition modele=m indicateurs=indicateurs.clone() ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Composition(
    modele: ModeleDto,
    indicateurs: Vec<ReglageIndicateurDto>,
    ecriture: Ecriture,
) -> impl IntoView {
    let lignes: Vec<(String, String, RwSignal<bool>, RwSignal<String>)> = indicateurs
        .into_iter()
        .filter(|i| !i.masque)
        .map(|i| {
            let tuile = modele.tuiles.iter().find(|t| t.code == i.code);
            (
                i.code,
                libelle_affiche(&i.libelle),
                RwSignal::new(tuile.is_some()),
                RwSignal::new(tuile.map_or(4, |t| t.largeur).to_string()),
            )
        })
        .collect();
    let choix = StoredValue::new(
        lignes
            .iter()
            .map(|(c, _, coche, largeur)| (c.clone(), *coche, *largeur))
            .collect::<Vec<_>>(),
    );
    let existant = StoredValue::new(modele.tuiles.clone());
    let erreur = RwSignal::new(None::<String>);
    let (profil, profil_bis) = (modele.profil.clone(), modele.profil.clone());
    let enregistrer = move |_| {
        let saisie: Vec<ChoixTuile> = choix.with_value(|l| {
            l.iter()
                .map(|(code, coche, largeur)| ChoixTuile {
                    code: code.clone(),
                    retenu: coche.get_untracked(),
                    largeur: largeur.get_untracked(),
                })
                .collect()
        });
        match existant.with_value(|e| composer_modele(e, &saisie)) {
            Err(m) => erreur.set(Some(m)),
            Ok(tuiles) => {
                erreur.set(None);
                let p = profil.clone();
                ecriture.lancer(async move {
                    session::client()
                        .pil_definir_modele(&p, &DefinirModeleBody { tuiles })
                        .await?;
                    Ok("Tableau du profil enregistré.".to_string())
                });
            }
        }
    };
    let confirmer = RwSignal::new(false);
    let reinitialiser = move || {
        let p = profil_bis.clone();
        ecriture.lancer(async move {
            session::client().pil_reinitialiser_modele(&p).await?;
            Ok("Tableau par défaut rétabli.".to_string())
        });
    };
    let reinitialiser = StoredValue::new_local(reinitialiser);
    view! {
        <p>{if modele.modele_etablissement { "Ce profil a le tableau choisi par l'établissement." } else { "Ce profil a le tableau proposé par défaut." }}</p>
        <ul class="voy-liste voy-liste--simple">
            {lignes.into_iter().map(|(code, libelle, coche, largeur)| view! {
                <li class="pil-indicateur">
                    <Case id=format!("pil-tuile-{code}") libelle=libelle coche=coche/>
                    {move || coche.get().then(|| view! {
                        <Selection id=format!("pil-largeur-{code}") libelle="Largeur" valeur=largeur
                            options=LARGEURS.iter().map(|(v, l)| (v.to_string(), l.to_string())).collect()/>
                    })}
                </li>
            }).collect_view()}
        </ul>
        {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Enregistrer ce tableau"</Bouton>
        {modele.modele_etablissement.then(|| view! {
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(true))>"Revenir au tableau par défaut"</Bouton>
            <Confirmation ouvert=confirmer id="pil-reinit" titre="Revenir au tableau par défaut ?"
                message="La composition choisie pour ce profil sera effacée." libelle_confirmer="Revenir au défaut"
                on_confirmer=Callback::new(move |_| reinitialiser.with_value(|f| f()))/>
        })}
    }
}
