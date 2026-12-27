//! **Consommations à facturer** (socle 24, lot F6) : `/web/comptabilite/consommations`. Une consommation qui ne vient d'aucun
//! module (sortie, activité hors forfait, repas exceptionnel) s'ajoute à la facturation du foyer payeur de l'élève.
//! Route d'`ent-api` : `POST /finances/consommations` ; le serveur décide du droit, du foyer payeur et de la répartition.
//! Une même saisie rejouée (double clic, nouvel essai) ne crée rien de plus : la clé de source reste la même jusqu'au succès,
//! **tant que la saisie ne change pas** (sinon une autre consommation serait prise pour la précédente et perdue). La clé ne
//! survit pas au rechargement de la page : le serveur ne peut pas reconnaître une saisie refaite ensuite.

pub mod modele;

use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, Confirmation, EnTetePage, Niveau, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::cle_envoi::CleEnvoi;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{composer_consommation, est_doublon_probable, phrase_deja, phrase_resultat};

pub const ADRESSE_CONSOMMATIONS: &str = "/web/comptabilite/consommations";

#[component]
pub fn PageConsommations() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Consommations à facturer"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Consommations à facturer".to_string()
            sous_titre="Ajouter à la facturation d'une famille une sortie, une activité ou un repas qui ne vient d'aucun autre module.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_gerer_facturation() => view! { <AccesRefuse message="Cette page est réservée à la gestion de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Formulaire/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

/// L'élève et les six champs du formulaire.
type Saisie = (Option<Uuid>, [String; 6]);

#[component]
fn Formulaire() -> impl IntoView {
    let articles = LocalResource::new(|| async { session::client().articles_finances().await });
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let article = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let quantite = RwSignal::new("1".to_string());
    let prix = RwSignal::new(String::new());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let cle = CleEnvoi::nouvelle();
    // La saisie à laquelle la clé en cours est attachée.
    let saisie_de_la_cle = StoredValue::new(None::<Saisie>);
    let version = RwSignal::new(0u32);
    // Doublon probable : la saisie en attente et la fenêtre de confirmation.
    let a_confirmer = StoredValue::new(None::<ent_web_api::types_finances::ConsommationBody>);
    let confirmer = RwSignal::new(false);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        cle.renouveler();
        libelle.set(String::new());
        prix.set(String::new());
        quantite.set("1".into());
        version.update(|v| *v += 1);
    }));
    let deja = LocalResource::new(move || {
        let _ = version.get();
        let e = eleve.get().map(|e| e.0);
        async move {
            match e {
                Some(id) => session::client().consommations_eleve(id).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let envoyer = Callback::new(move |_| {
        let saisie: Saisie = (
            eleve.get_untracked().map(|e| e.0),
            [article, libelle, quantite, prix, debut, fin].map(|s| s.get_untracked()),
        );
        if saisie_de_la_cle.get_value().as_ref() != Some(&saisie) {
            cle.renouveler();
            saisie_de_la_cle.set_value(Some(saisie));
        }
        // Pas de hasard dans le navigateur : pas de clé sûre, donc pas d'envoi (une clé répétée ferait passer la saisie suivante
        // pour un renvoi).
        let Some(cle_sure) = cle.courante() else {
            return ecriture.erreur.set(Some(
                "Ce navigateur ne fournit pas de clé d'envoi sûre : rechargez la page ou changez de navigateur.".into(),
            ));
        };
        let source = format!("manuel:{cle_sure}");
        match composer_consommation(
            &source,
            eleve.get_untracked().map(|e| e.0),
            &article.get_untracked(),
            &libelle.get_untracked(),
            &quantite.get_untracked(),
            &prix.get_untracked(),
            &debut.get_untracked(),
            &fin.get_untracked(),
        ) {
            Err(m) => ecriture.erreur.set(Some(m)),
            Ok(b) => ecriture.lancer(async move {
                match session::client().facturer_consommation(&b, false).await {
                    Ok(r) => Ok(phrase_resultat(r.lignes_creees, r.lignes_deja_presentes)),
                    Err(ApiError::Conflit(m)) if est_doublon_probable(&m) => {
                        a_confirmer.set_value(Some(b));
                        confirmer.set(true);
                        Err(ApiError::Conflit(m))
                    }
                    Err(e) => Err(e),
                }
            }),
        }
    });
    let confirmee = Callback::new(move |_| {
        if let Some(b) = a_confirmer.get_value() {
            ecriture.lancer(async move {
                let r = session::client().facturer_consommation(&b, true).await?;
                Ok(phrase_resultat(r.lignes_creees, r.lignes_deja_presentes))
            });
        }
    });
    view! {
        <section class="pile carte" aria-labelledby="cons-nouveau">
            <h2 id="cons-nouveau" class="vs-section-titre">"Nouvelle consommation"</h2>
            <RechercheEleve
                id="cons-eleve"
                libelle="Rechercher l'élève"
                on_choisir=Callback::new(move |e: (Uuid, String)| eleve.set(Some(e)))
            />
            {move || eleve.get().map(|(_, nom)| view! { <p>"Élève choisi : "<strong>{nom}</strong></p> })}
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); envoyer.run(()); }>
                {move || match articles.get() {
                    None => view! { <Squelette lignes=1 libelle="Chargement des articles…"/> }.into_any(),
                    Some(Err(ApiError::Interdit(_))) => view! {
                        <Alerte niveau=Niveau::Info titre="Vous n'avez pas le droit de lire le catalogue des articles."/>
                    }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| articles.refetch())/> }.into_any(),
                    Some(Ok(l)) => {
                        let mut options = vec![(String::new(), "— choisir —".to_string())];
                        options.extend(l.into_iter().map(|a| (a.id.to_string(), format!("{} — {}", a.code, a.libelle))));
                        view! { <Selection id="cons-article" libelle="Article" valeur=article options=options requis=true/> }.into_any()
                    }
                }}
                <ChampTexte id="cons-libelle" libelle="Libellé sur la facture" valeur=libelle requis=true/>
                <ChampTexte id="cons-quantite" libelle="Quantité" valeur=quantite inputmode="numeric" requis=true/>
                <ChampTexte id="cons-prix" libelle="Prix unitaire (€)" valeur=prix inputmode="decimal" requis=true/>
                <ChampTexte id="cons-debut" libelle="Début de période (facultatif)" valeur=debut aide="AAAA-MM-JJ"/>
                <ChampTexte id="cons-fin" libelle="Fin de période (facultatif)" valeur=fin aide="AAAA-MM-JJ"/>
                <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Ajouter à la facturation"</Bouton>
            </form>
            <Confirmation ouvert=confirmer id="cons-doublon" titre="Facturer de nouveau ?"
                message="La même consommation (élève, article, libellé, montant, période) est déjà facturée. Deux achats identiques sont possibles : confirmez seulement s'il s'agit bien d'un second."
                libelle_confirmer="Facturer quand même" on_confirmer=confirmee/>
            <RetourEcriture ecriture=ecriture/>
            {move || eleve.get().map(|_| view! {
                <h3 class="vs-section-titre">"Déjà facturé à cet élève"</h3>
                {move || match deja.get() {
                    None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                    Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| deja.refetch())/> }.into_any(),
                    Some(Ok(None)) => ().into_any(),
                    Some(Ok(Some(l))) if l.is_empty() => view! { <p class="texte-attenue">"Aucune consommation saisie pour cet élève."</p> }.into_any(),
                    Some(Ok(Some(l))) => view! {
                        <ul>{l.iter().map(|c| view! { <li>{phrase_deja(c)}</li> }).collect_view()}</ul>
                    }.into_any(),
                }}
            })}
        </section>
    }
}
