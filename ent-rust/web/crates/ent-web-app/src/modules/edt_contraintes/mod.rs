//! `/web/edt/contraintes` : contraintes d'emploi du temps d'une année (socle 10, lot T6). Le
//! serveur (`edt.gerer`) contrôle les droits et la cohérence de chaque contrainte.

pub mod modele;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Selection, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::edt_atelier::modele::{annee_par_defaut, JOURS};
use crate::noyau::coquille::use_droits;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    a_une_plage, a_une_salle, a_une_valeur, corps, detail, toujours_dure, Saisie, NATURES,
};

#[component]
pub fn PageContraintesEdt() -> impl IntoView {
    let droits = use_droits();
    let ctx = session::use_session();
    view! {
        <Title text="Contraintes d'emploi du temps"/>
        <EnTetePage
            surtitre="Emploi du temps".to_string()
            titre="Contraintes".to_string()
            sous_titre="Ce que l'emploi du temps doit respecter : plages sans cours, réunions, salles, pauses et trajets. Un souhait n'est pas bloquant.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !droits.get().personnel => view! { <AccesRefuse message="Cette page est réservée au personnel."/> }.into_any(),
            Some(Ok(_)) => view! { <Annees/> }.into_any(),
        }}
    }
}

#[component]
fn Annees() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        {move || match annees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune année" message="Créez une année scolaire avant de saisir des contraintes."/> }.into_any(),
            Some(Ok(l)) => view! { <ChoixAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn ChoixAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let annee = RwSignal::new(annee_par_defaut(&annees));
    let options = annees
        .iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect::<Vec<_>>();
    view! {
        <Selection id="ctr-annee" libelle="Année" valeur=annee options=options/>
        {move || Uuid::parse_str(&annee.get()).ok().map(|id| view! { <Annee annee=id/> })}
    }
}

/// Listes de choix : (identifiant, nom).
#[derive(Clone)]
struct Cibles {
    classes: Vec<(Uuid, String)>,
    salles: Vec<(Uuid, String)>,
    sites: Vec<(Uuid, String)>,
}

#[component]
fn Annee(annee: Uuid) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let mut classes: Vec<(Uuid, String)> = c
            .cours_structure(Some(annee), false, false)
            .await?
            .into_iter()
            .filter_map(|x| x.classe_id.map(|id| (id, x.cible_code)))
            .collect();
        classes.sort_by(|a, b| a.1.cmp(&b.1));
        classes.dedup();
        let cibles = Cibles {
            classes,
            salles: c
                .salles()
                .await?
                .into_iter()
                .map(|s| (s.id, s.libelle))
                .collect(),
            sites: c
                .sites()
                .await?
                .into_iter()
                .map(|s| (s.id, s.libelle))
                .collect(),
        };
        Ok::<_, ent_web_api::ApiError>((c.contraintes_edt(annee).await?, cibles))
    });
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((liste, cibles))) => {
                let noms: Vec<(Uuid, String)> = cibles.classes.iter().chain(&cibles.salles).chain(&cibles.sites).cloned().collect();
                view! {
                    <Liste liste=liste noms=noms maj=Callback::new(move |_| donnees.refetch())/>
                    <Ajout annee=annee cibles=cibles maj=Callback::new(move |_| donnees.refetch())/>
                }.into_any()
            }
        }}
    }
}

#[component]
fn Liste(
    liste: Vec<ent_types::edt_t6::ContrainteEdtDto>,
    noms: Vec<(Uuid, String)>,
    maj: Callback<()>,
) -> impl IntoView {
    let ecr = Ecriture::nouveau(Callback::new(move |_| maj.run(())));
    if liste.is_empty() {
        return view! { <EtatVide titre="Aucune contrainte" message="Sans contrainte, seuls les chevauchements sont contrôlés."/> }.into_any();
    }
    view! {
        <RetourEcriture ecriture=ecr/>
        <ul class="ui-liste">
            {liste.into_iter().map(|c| {
                let d = detail(&c, &noms);
                let id = c.id;
                view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{c.libelle}</span>
                            <span class="ui-liste__detail">{d}</span>
                        </div>
                        <Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| ecr.lancer(async move {
                            session::client().retirer_contrainte_edt(id).await?;
                            Ok("Contrainte retirée (elle reste dans l'historique).".to_string())
                        }))>"Retirer"</Bouton>
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

fn avec_choix_vide(vide: &str, l: &[(Uuid, String)]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), vide.to_string())];
    v.extend(l.iter().map(|(i, n)| (i.to_string(), n.clone())));
    v
}

#[component]
fn Ajout(annee: Uuid, cibles: Cibles, maj: Callback<()>) -> impl IntoView {
    let nature = RwSignal::new("plage_interdite".to_string());
    let [libelle, classe, salle, site, site2, debut, fin, valeur] =
        [(); 8].map(|()| RwSignal::new(String::new()));
    let jour = RwSignal::new(String::new());
    let souple = RwSignal::new(false);
    let ecr = Ecriture::nouveau(Callback::new(move |_| maj.run(())));
    let ajouter = move |_| {
        let s = Saisie {
            nature: nature.get_untracked(),
            libelle: libelle.get_untracked(),
            classe: classe.get_untracked(),
            salle: salle.get_untracked(),
            site: site.get_untracked(),
            site2: site2.get_untracked(),
            jour: jour.get_untracked(),
            debut: debut.get_untracked(),
            fin: fin.get_untracked(),
            valeur: valeur.get_untracked(),
            souple: souple.get_untracked(),
        };
        let b = corps(annee, &s);
        ecr.lancer(async move {
            session::client().creer_contrainte_edt(&b).await?;
            libelle.set(String::new());
            Ok("Contrainte ajoutée.".to_string())
        });
    };
    let options_nature = NATURES
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect::<Vec<_>>();
    let mut options_jour = vec![(String::new(), "Tous les jours".to_string())];
    options_jour.extend(
        JOURS
            .iter()
            .enumerate()
            .map(|(i, j)| ((i + 1).to_string(), (*j).to_string())),
    );
    let classes = StoredValue::new(avec_choix_vide("Tout l'établissement", &cibles.classes));
    let salles = StoredValue::new(avec_choix_vide("Choisir une salle", &cibles.salles));
    let sites = StoredValue::new(avec_choix_vide("Choisir un site", &cibles.sites));
    let options_jour = StoredValue::new(options_jour);
    view! {
        <RetourEcriture ecriture=ecr/>
        <section class="classe-section">
            <h2>"Ajouter une contrainte"</h2>
            <Selection id="ctr-nature" libelle="Nature" valeur=nature options=options_nature/>
            <ChampTexte id="ctr-libelle" libelle="Intitulé" valeur=libelle/>
            {move || {
                let n = nature.get();
                view! {
                    {a_une_salle(&n).then(|| view! { <Selection id="ctr-salle" libelle="Salle" valeur=salle options=salles.get_value()/> })}
                    {(!a_une_salle(&n) && n != "deplacement_sites").then(|| view! { <Selection id="ctr-classe" libelle="Pour qui" valeur=classe options=classes.get_value()/> })}
                    {(n == "deplacement_sites").then(|| view! {
                        <Selection id="ctr-site" libelle="Premier site" valeur=site options=sites.get_value()/>
                        <Selection id="ctr-site2" libelle="Second site" valeur=site2 options=sites.get_value()/>
                    })}
                    {a_une_plage(&n).then(|| view! {
                        <Selection id="ctr-jour" libelle="Jour" valeur=jour options=options_jour.get_value()/>
                        <ChampTexte id="ctr-debut" libelle="De" genre="time" valeur=debut/>
                        <ChampTexte id="ctr-fin" libelle="À" genre="time" valeur=fin/>
                    })}
                    {a_une_valeur(&n).then(|| view! { <ChampTexte id="ctr-valeur" libelle="Valeur" genre="number" valeur=valeur/> })}
                    {(!toujours_dure(&n)).then(|| view! { <Case id="ctr-souple" libelle="Simple souhait (non bloquant)".to_string() coche=souple/> })}
                }
            }}
            <Bouton en_cours=ecr.en_cours on_click=Callback::new(ajouter)>"Ajouter"</Bouton>
        </section>
    }
}
