//! Abonnements à l'emploi du temps dans un agenda (socle 10, T9, EDT-116) : créer un lien secret, le copier une seule fois,
//! révoquer. Routes `/edt/abonnements…`. Le serveur décide des droits ; le lien n'est jamais redonné après sa création.
//! Rappel affiché : un agenda se rafraîchit avec retard, il ne remplace pas les notifications de dernière minute.

use ent_web_api::{AbonnementApi, Enfant};
use ent_web_ui::{Alerte, Bouton, EnTetePage, EtatVide, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::choix_enfant::{enfant_choisi, nom_enfant, ChoixEnfant};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Adresse complète à donner à l'agenda (le serveur ne renvoie qu'un chemin relatif).
pub fn adresse_complete(origine: &str, chemin: &str) -> String {
    format!("{}{}", origine.trim_end_matches('/'), chemin)
}

/// Élève dont l'emploi du temps est visé par un nouveau lien. Un responsable (`enfants` présent) s'abonne à l'enfant choisi, à
/// défaut au premier ; sans enfant, il n'a rien à créer. Les autres comptes visent leur propre emploi du temps (`mon_eleve` :
/// la fiche d'un élève, `None` pour un personnel).
pub fn eleve_a_abonner(
    enfants: Option<&[Enfant]>,
    choisi: &str,
    mon_eleve: Option<Uuid>,
) -> Result<Option<Uuid>, &'static str> {
    match enfants {
        None => Ok(mon_eleve),
        Some(l) => enfant_choisi(l, choisi.parse().ok()).map(Some).ok_or(
            "Aucun enfant n'est lié à votre compte. Contactez le secrétariat de l'établissement.",
        ),
    }
}

/// Titre d'un abonnement ; le nom de l'enfant quand il est connu.
pub fn titre_abonnement(cible: &str, eleve: Option<Uuid>, enfants: &[Enfant]) -> String {
    if cible != "eleve" {
        return "Mon emploi du temps".to_string();
    }
    match enfants.iter().find(|e| Some(e.id) == eleve) {
        Some(e) => format!("Emploi du temps de {}", nom_enfant(e)),
        None => "Emploi du temps d'un élève".to_string(),
    }
}

#[component]
pub fn PageAbonnementsEdt() -> impl IntoView {
    let ctx = session::use_session();
    let droits = use_droits();
    view! {
        <Title text="Mon emploi du temps dans mon agenda"/>
        <EnTetePage
            titre="Mon emploi du temps dans mon agenda".to_string()
            sous_titre="Un lien secret à ajouter à Apple Calendrier, Google Agenda ou Outlook.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if droits.get().portail_famille => view! { <AbonnementsFamille/> }.into_any(),
            Some(Ok(moi)) => view! { <Abonnements eleve=moi.eleve_id enfants=None/> }.into_any(),
        }}
    }
}

/// Un responsable n'a pas de fiche élève : ses enfants viennent de son portail.
#[component]
fn AbonnementsFamille() -> impl IntoView {
    let enfants = LocalResource::new(|| async { session::client().enfants_famille().await });
    view! {
        {move || match enfants.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement de vos enfants…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| enfants.refetch())/> }.into_any(),
            Some(Ok(l)) => view! { <Abonnements eleve=None enfants=Some(l)/> }.into_any(),
        }}
    }
}

#[component]
fn Abonnements(eleve: Option<Uuid>, enfants: Option<Vec<Enfant>>) -> impl IntoView {
    let choisi = RwSignal::new(
        enfants
            .as_deref()
            .and_then(|l| enfant_choisi(l, None))
            .map(|i| i.to_string())
            .unwrap_or_default(),
    );
    let a_choisir = enfants.clone().unwrap_or_default();
    let enfants = StoredValue::new(enfants);
    let liste = LocalResource::new(|| async { session::client().edt_abonnements().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    // Le lien n'est montré qu'une fois : il vit seulement dans ce signal, jamais stocké.
    let lien = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let creer = Callback::new(move |_| {
        erreur.set(None);
        let vise =
            enfants.with_value(|l| eleve_a_abonner(l.as_deref(), &choisi.get_untracked(), eleve));
        let eleve = match vise {
            Ok(e) => e,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        leptos::task::spawn_local(async move {
            match session::client().edt_creer_abonnement(eleve).await {
                Ok(c) => {
                    let origine = web_sys_origine();
                    lien.set(Some(adresse_complete(&origine, &c.chemin)));
                    liste.refetch();
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
        {move || lien.get().map(|l| view! {
            <Alerte niveau=Niveau::Succes titre="Votre lien est créé. Copiez-le maintenant : il ne sera plus affiché.".to_string()>
                <p><input class="edtd-lien" type="text" readonly=true aria-label="Lien d'abonnement" prop:value=l/></p>
            </Alerte>
        })}
        <p class="texte-attenue">
            "Le lien donne accès à l'emploi du temps sans mot de passe : ne le partagez pas. Vous pouvez le révoquer à tout moment. "
            "Un agenda se met à jour avec du retard : pour un changement de dernière minute, fiez-vous aux notifications."
        </p>
        <ChoixEnfant enfants=a_choisir choisi=choisi/>
        <Bouton on_click=creer>"Créer un lien d'abonnement"</Bouton>
        {move || match liste.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement de vos abonnements…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun abonnement" message="Créez un lien pour l'ajouter à votre agenda."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="edtd-liste">
                    {l.into_iter().map(|a| {
                        let titre = enfants.with_value(|e| titre_abonnement(&a.cible, a.eleve_id, e.as_deref().unwrap_or_default()));
                        view! { <LigneAbonnement titre=titre abonnement=a ecriture=ecriture/> }
                    }).collect_view()}
                </ul>
            }
            .into_any(),
        }}
    }
}

#[component]
fn LigneAbonnement(titre: String, abonnement: AbonnementApi, ecriture: Ecriture) -> impl IntoView {
    let id = abonnement.id;
    view! {
        <li class="edtd-carte">
            <p class="edtd-carte__titre">{titre}</p>
            <p class="texte-attenue">{format!("Créé le {} · expire le {}", abonnement.cree_le.format("%d/%m/%Y"), abonnement.expire_le.format("%d/%m/%Y"))}</p>
            {abonnement.dernier_acces_le.map(|d| view! { <p class="texte-attenue">{format!("Dernière lecture : {}", d.format("%d/%m/%Y"))}</p> })}
            <Bouton
                variante=Variante::Danger
                en_cours=ecriture.en_cours
                on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().edt_revoquer_abonnement(id).await?;
                        Ok("Lien révoqué : l'agenda ne recevra plus rien.".to_string())
                    });
                })
            >
                "Révoquer"
            </Bouton>
        </li>
    }
}

/// Origine de la page (`https://…`), lue dans le navigateur au clic (jamais pendant le rendu serveur).
fn web_sys_origine() -> String {
    window().location().origin().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enfant(id: u128, prenom: &str) -> Enfant {
        Enfant {
            id: Uuid::from_u128(id),
            nom: "Weasley".into(),
            prenom: prenom.into(),
            classe: None,
            status: "actif".into(),
            lien: "parent".into(),
            peut_voir_notes: true,
            peut_voir_vs: true,
            peut_justifier_absence: true,
            peut_autoriser_sorties: false,
            rubriques: vec![],
        }
    }

    #[test]
    fn un_responsable_vise_toujours_un_enfant() {
        let (ron, ginny) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let l = [enfant(1, "Ron"), enfant(2, "Ginny")];
        // Le compte d'un responsable n'a pas de fiche élève : jamais « aucun élève » (refusé par le serveur).
        assert_eq!(eleve_a_abonner(Some(&l), "", None), Ok(Some(ron)));
        assert_eq!(
            eleve_a_abonner(Some(&l), &ginny.to_string(), None),
            Ok(Some(ginny))
        );
        assert!(eleve_a_abonner(Some(&[]), "", None).is_err());
        // Un élève vise sa fiche, un personnel son propre emploi du temps.
        assert_eq!(eleve_a_abonner(None, "", Some(ron)), Ok(Some(ron)));
        assert_eq!(eleve_a_abonner(None, "", None), Ok(None));
        assert_eq!(
            titre_abonnement("eleve", Some(ginny), &l),
            "Emploi du temps de Ginny Weasley"
        );
        assert_eq!(
            titre_abonnement("eleve", Some(ginny), &[]),
            "Emploi du temps d'un élève"
        );
        assert_eq!(titre_abonnement("moi", None, &l), "Mon emploi du temps");
    }

    #[test]
    fn adresse_sans_double_barre() {
        assert_eq!(
            adresse_complete("https://ent.example/", "/edt/abonnements/flux/x.ics"),
            "https://ent.example/edt/abonnements/flux/x.ics"
        );
        assert_eq!(
            adresse_complete("", "/edt/abonnements/flux/x.ics"),
            "/edt/abonnements/flux/x.ics"
        );
    }
}
