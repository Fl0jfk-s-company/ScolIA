//! Aperçu du solde de sortie d'un élève (socle 24, F16) : `/web/comptabilite/solde-sortie`. La comptabilité choisit un
//! élève et une date de départ et voit, sans rien écrire, les avoirs que la sortie proposerait et les prélèvements encore à
//! venir. L'enregistrement de la sortie reste dans le dossier de l'élève ; le serveur calcule, l'écran affiche.
//!
//! Routes d'`ent-api` : `GET /scolarite/eleves/{id}/sortie/apercu?date=`, `POST` et `DELETE …/sortie/arret-prelevements`.

pub mod modele;

use ent_web_api::types_finances::ApercuSortieDto;
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use ent_web_ui::Confirmation;
use modele::{
    lire_date, phrase_arret, phrase_prelevements, phrase_solde, phrase_synthese, restes_par_foyer,
};

pub const ADRESSE_SOLDE_SORTIE: &str = "/web/comptabilite/solde-sortie";

#[component]
pub fn PageSoldeSortie() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Solde de sortie"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Solde de sortie d'un élève".to_string()
            sous_titre="Ce qu'un départ à une date donnée rendrait à la famille, avant de l'enregistrer.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Apercu/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

/// Relevé de sortie imprimable et échéancier du solde restant, foyer par foyer.
#[component]
fn Releve(apercu: ApercuSortieDto, nom: String, gere: bool, ecriture: Ecriture) -> impl IntoView {
    let foyers = restes_par_foyer(&apercu.releve);
    let titre = format!(
        "Relevé de sortie de {nom} au {}",
        apercu.date_sortie.format("%d/%m/%Y")
    );
    view! {
        <section class="pile carte impression" aria-label=titre.clone()>
            <h3 class="vs-section-titre">{titre.clone()}</h3>
            <table>
                <caption class="ui-sr">"Factures de l'élève et reste dû"</caption>
                <thead><tr><th scope="col">"Facture"</th><th scope="col">"Objet"</th><th scope="col">"Montant"</th><th scope="col">"Réglé ou avoir"</th><th scope="col">"Reste dû"</th></tr></thead>
                <tbody>
                    {apercu.releve.iter().map(|l| view! {
                        <tr>
                            <td>{l.numero.clone()}{l.emise_le.map(|d| format!(" du {}", d.format("%d/%m/%Y")))}</td>
                            <td>{l.libelle.clone()}{l.partagee.then_some(" (facture partagée avec la fratrie)")}</td>
                            <td>{euros(l.total_centimes)}</td>
                            <td>{euros(l.regle_centimes)}</td>
                            <td>{euros(l.reste_centimes)}</td>
                        </tr>
                    }).collect_view()}
                </tbody>
            </table>
            <p>{phrase_solde(&apercu)}</p>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer le relevé"</Bouton>
        </section>
        {gere.then(|| foyers.into_iter().map(|(foyer, libelle, reste)| view! {
            <Echeancier foyer=foyer libelle=libelle reste=reste ecriture=ecriture/>
        }).collect_view())}
    }
}

#[component]
fn Echeancier(foyer: Uuid, libelle: String, reste: i64, ecriture: Ecriture) -> impl IntoView {
    let nb = RwSignal::new("3".to_string());
    let premiere = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let proposer = move || {
        let Some(n) = nb
            .get_untracked()
            .trim()
            .parse::<i32>()
            .ok()
            .filter(|n| (2..=36).contains(n))
        else {
            return erreur.set(Some("Un échéancier compte de 2 à 36 mensualités.".into()));
        };
        let d = match lire_date(&premiere.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        erreur.set(None);
        ecriture.lancer(async move {
            let p = session::client()
                .plan_proposer(foyer, n, &d.to_string())
                .await?;
            Ok(format!(
                "Échéancier n° {} proposé à la famille pour {} : il s'active à sa signature.",
                p.numero,
                euros(p.total_centimes)
            ))
        });
    };
    view! {
        <details>
            <summary>{format!("Proposer un échéancier à {libelle} ({} restent dus sur ces factures)", euros(reste))}</summary>
            <div class="pile">
                <p class="texte-attenue">"L'échéancier porte sur tout ce que le foyer doit. Enregistrez d'abord la sortie et validez ses avoirs : le montant sera alors le bon."</p>
                <ChampTexte id=format!("sortie-nb-{foyer}") libelle="Nombre de mensualités".to_string() valeur=nb requis=true/>
                <ChampTexte id=format!("sortie-prem-{foyer}") libelle="Première mensualité (AAAA-MM-JJ)".to_string() valeur=premiere requis=true/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                    on_click=Callback::new(move |_| proposer())>"Proposer l'échéancier"</Bouton>
            </div>
        </details>
    }
}

#[cfg(feature = "hydrate")]
fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
fn imprimer() {}

#[component]
fn Apercu() -> impl IntoView {
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let date = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let resultat = RwSignal::new(None::<Result<ApercuSortieDto, ent_web_api::ApiError>>);
    // L'élève et la date de l'aperçu affiché : l'arrêt porte sur eux, jamais sur ce qui serait choisi ensuite.
    let affiche = RwSignal::new(None::<(Uuid, String, chrono::NaiveDate)>);
    let oublier = move || {
        resultat.set(None);
        affiche.set(None);
    };
    let en_cours = RwSignal::new(false);
    let calculer = move || {
        erreur.set(None);
        let Some((id, nom)) = eleve.get_untracked() else {
            return erreur.set(Some("Choisissez l'élève.".into()));
        };
        let d = match lire_date(&date.get_untracked()) {
            Ok(d) => d,
            Err(m) => return erreur.set(Some(m)),
        };
        en_cours.set(true);
        leptos::task::spawn_local(async move {
            let r = session::client().apercu_sortie(id, d).await;
            // Un autre élève ou une autre date choisis pendant le calcul : ce résultat n'est plus le leur.
            if eleve.try_get_untracked().flatten().map(|e| e.0) == Some(id)
                && date.try_get_untracked().and_then(|v| lire_date(&v).ok()) == Some(d)
            {
                affiche.try_set(r.is_ok().then_some((id, nom, d)));
                resultat.try_set(Some(r));
            }
            en_cours.try_set(false);
        });
    };
    let confirmer = RwSignal::new(false);
    // Après l'arrêt, l'aperçu est recalculé : il montre ce qui reste.
    let ecriture = Ecriture::nouveau(Callback::new(move |_| calculer()));
    let arreter = Callback::new(move |_| {
        let Some((id, _, d)) = affiche.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            let r = session::client().arreter_prelevements_depart(id, d).await?;
            Ok(phrase_arret(&r))
        });
    });
    let reprise = RwSignal::new(false);
    let reprendre = Callback::new(move |_| {
        let Some((id, _, _)) = affiche.get_untracked() else {
            return;
        };
        ecriture.lancer(async move {
            session::client().reprendre_prelevements_depart(id).await?;
            Ok(
                "Arrêt levé : les prochains lots reprendront les échéances de cet élève."
                    .to_string(),
            )
        });
    });
    // Changer la date efface l'aperçu, qui ne la concerne plus.
    Effect::new(move |_| {
        let saisie = lire_date(&date.get()).ok();
        if affiche
            .get_untracked()
            .is_some_and(|(_, _, d)| Some(d) != saisie)
        {
            oublier();
        }
    });
    let moteur = use_droits_moteur();
    view! {
        <section class="fgc-section" aria-labelledby="sortie-titre">
            <h2 id="sortie-titre" class="vs-section-titre">"Élève et date de départ"</h2>
            <RechercheEleve id="sortie-eleve" libelle="Rechercher l'élève"
                on_choisir=Callback::new(move |e: (Uuid, String)| { eleve.set(Some(e)); oublier(); })/>
            {move || eleve.get().map(|(_, nom)| view! { <p>{format!("Élève : {nom}")}</p> })}
            <form on:submit=move |ev| { ev.prevent_default(); calculer(); }>
                <ChampTexte id="sortie-date" libelle="Date de sortie" valeur=date requis=true aide="AAAA-MM-JJ"/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <Bouton variante=Variante::Primaire soumettre=true en_cours=en_cours>"Voir l'aperçu"</Bouton>
            </form>
            <Confirmation ouvert=confirmer id="sortie-arret" titre="Arrêter les prélèvements ?"
                message="Les prélèvements de l'élève affiché seront arrêtés dès la date de sortie : ceux déjà préparés sont annulés et les prochains lots ne reprennent plus ses échéances, jusqu'à l'émission de l'avoir de sortie. Ce qui est parti à la banque ou porté par une facture partagée n'est jamais modifié."
                libelle_confirmer="Arrêter les prélèvements" on_confirmer=arreter/>
            <Confirmation ouvert=reprise id="sortie-reprise" titre="Reprendre les prélèvements ?"
                message="Les prochains lots reprendront les échéances restantes de l'élève affiché, pour ce qui reste dû."
                libelle_confirmer="Reprendre les prélèvements" on_confirmer=reprendre/>
            <RetourEcriture ecriture=ecriture/>
            {move || match resultat.get() {
                None => ().into_any(),
                Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=e.to_string()/> }.into_any(),
                Some(Ok(a)) => {
                    let prelev = phrase_prelevements(&a);
                    let gere = moteur.get().peut_gerer_facturation();
                    let a_arreter = gere && a.prelevements_a_venir + a.echeances_a_venir > 0;
                    let a_reprendre = gere && a.echeances_arretees > 0;
                    let titre = affiche.get().map(|(_, nom, d)| format!("Aperçu : {nom}, sortie le {}", d.format("%d/%m/%Y")));
                    view! {
                        <h3 class="vs-section-titre">{titre}</h3>
                        <p>{phrase_synthese(&a)}</p>
                        <ul>{a.avoirs.iter().map(|l| view! { <li>{format!("{} · {}", l.libelle, euros(l.credit_centimes))}</li> }).collect_view()}</ul>
                        {prelev.map(|p| view! { <Alerte niveau=Niveau::Avertissement titre=p/> })}
                        {(!a.releve.is_empty()).then(|| view! {
                            <Releve apercu=a.clone() nom=affiche.get().map(|(_, n, _)| n).unwrap_or_default() gere=gere ecriture=ecriture/>
                        })}
                        {a_arreter.then(|| view! {
                            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| confirmer.set(true))>"Arrêter ces prélèvements"</Bouton>
                        })}
                        {a_reprendre.then(|| view! {
                            <Bouton variante=Variante::Discret en_cours=ecriture.en_cours
                                on_click=Callback::new(move |_| reprise.set(true))>"Reprendre les prélèvements"</Bouton>
                        })}
                        <p class="texte-attenue">"Estimation : les avoirs réels sont proposés en brouillon à l'enregistrement de la sortie et validés par la comptabilité."</p>
                    }.into_any()
                }
            }}
        </section>
    }
}
