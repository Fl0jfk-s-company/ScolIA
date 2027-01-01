//! Calendrier de l'année (socle 5, lot S3) : `/web/referentiel/calendrier-annee`. Événements (vacances, fériés, ponts,
//! journées pédagogiques, rattrapages…), adoption du calendrier officiel et fermetures exceptionnelles, chacune en deux
//! temps (aperçu, puis confirmation). Routes `/structure/calendrier/*` et `/structure/fermetures/*` d'`ent-api` : droits
//! (`referentiel.lire` / `referentiel.gerer` ; fermetures réservées à la direction et à l'administrateur), effets,
//! chevauchements et messages aux services sont décidés par le serveur. La modification d'un événement et la levée
//! programmée d'une fermeture conditionnelle restent à écrire (annuler puis recréer suffit en attendant).

mod import_ics;
pub mod modele;

use ent_types::referentiel_admin::AnneeStatutDto;
use ent_types::structure_calendrier::{
    AdoptionDto, ApercuFermetureDto, EvenementCalendrierDto, HistoriqueFermetureDto,
    RapportAdoptionDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EtatVide, Niveau, Selection, Squelette,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use crate::modules::referentiel_admin::EnTeteReferentiel;
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{message_echec, Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use modele::{
    cibles_choisies, composer_evenement, composer_fermeture, composer_levee, composer_motif,
    composer_prolongation, date_courte, differences_a_accepter, est_annule,
    est_fermeture_exceptionnelle, etat_evenement, filtrer_evenements, libelle_effet,
    libelle_periode, libelle_portee, libelle_publication, libelle_service, libelle_type,
    message_fermeture, phrases_adoption, phrases_apercu_fermeture, resume_evenements, ErreurChamp,
    DIFFUSION_INITIALE, EFFETS, JOURS_REFERENCE, SERVICES_FERMETURE, TYPES,
};

pub const ADRESSE: &str = "/web/referentiel/calendrier-annee";

fn peut_gerer() -> Signal<bool> {
    let moteur = use_droits_moteur();
    Signal::derive(move || moteur.get().peut_gerer_referentiel())
}

/// Les fermetures exceptionnelles exigent en plus le rôle Direction ou Admin (le serveur le vérifie).
fn peut_fermer() -> Signal<bool> {
    let gerer = peut_gerer();
    let droits = use_droits();
    Signal::derive(move || gerer.get() && droits.get().gerer_roles)
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| *c == champ).map(|(_, m)| m.clone()))
    })
}

/// Referme la boîte une fois l'écriture réussie ; elle reste ouverte (erreur visible) sinon.
fn fermer_apres_succes(ouvert: RwSignal<bool>, envoye: RwSignal<bool>, ecriture: Ecriture) {
    Effect::new(move |_| {
        if envoye.get() && !ecriture.en_cours.get() && ecriture.erreur.get().is_none() {
            envoye.set(false);
            ouvert.set(false);
        }
    });
}

fn options(liste: &[(&str, &str)], vide: Option<&str>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    if let Some(l) = vide {
        v.push((String::new(), l.to_string()));
    }
    v.extend(liste.iter().map(|(c, l)| (c.to_string(), l.to_string())));
    v
}

#[component]
pub fn PageCalendrierAnnee() -> impl IntoView {
    let annees = LocalResource::new(|| async { session::client().annees_statut().await });
    view! {
        <Title text="Calendrier de l'année"/>
        <EnTeteReferentiel
            titre="Calendrier de l'année"
            sous_titre="Vacances, jours fériés, ponts, journées pédagogiques, rattrapages et fermetures exceptionnelles."
            courant=ADRESSE
        />
        {move || match annees.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des années…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annees.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune année" message="Aucune année scolaire n'est déclarée : le calendrier se rattache à une année."/>
            }.into_any(),
            Some(Ok(l)) => view! { <CalendrierAnnee annees=l/> }.into_any(),
        }}
    }
}

#[component]
fn CalendrierAnnee(annees: Vec<AnneeStatutDto>) -> impl IntoView {
    let defaut = annees
        .iter()
        .find(|a| a.courante)
        .or_else(|| annees.first())
        .map(|a| a.id.to_string())
        .unwrap_or_default();
    let annee = RwSignal::new(defaut);
    let options_annees: Vec<(String, String)> = annees
        .iter()
        .map(|a| {
            let suffixe = if a.courante { " (courante)" } else { "" };
            (a.id.to_string(), format!("{}{}", a.libelle, suffixe))
        })
        .collect();
    let (texte, type_filtre, annules) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(false),
    );
    let ressource = LocalResource::new(move || {
        let id = annee.get().parse::<Uuid>().ok();
        let a = annules.get();
        async move {
            match id {
                Some(id) => Some(session::client().evenements_calendrier(id, a).await),
                None => None,
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| ressource.refetch()));
    let cible = RwSignal::new(None::<EvenementCalendrierDto>);
    let (creer, annuler, adopter, fermeture, prolonger, lever, historique) = (
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    let gerer = peut_gerer();
    let fermer = peut_fermer();
    let types_filtre = options(&TYPES, Some("Tous les types"));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <div class="ra-formulaire mo-filtres">
            <Selection id="cal-annee" libelle="Année scolaire" valeur=annee options=options_annees/>
            <Selection id="cal-type" libelle="Type" valeur=type_filtre options=types_filtre/>
            <ChampTexte id="cal-recherche" libelle="Rechercher (libellé)" valeur=texte genre="search"/>
            <Case id="cal-annules" libelle="Afficher aussi les événements annulés" coche=annules/>
        </div>
        {move || gerer.get().then(|| view! {
            <div class="ra-actions">
                <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| creer.set(true))>"Ajouter un événement"</Bouton>
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| adopter.set(true))>"Adopter le calendrier officiel"</Bouton>
                {move || fermer.get().then(|| view! {
                    <Bouton variante=Variante::Danger on_click=Callback::new(move |_| fermeture.set(true))>"Déclarer une fermeture exceptionnelle"</Bouton>
                })}
            </div>
        })}
        {move || gerer.get().then(|| view! { <import_ics::ImportIcs annee=annee ecriture=ecriture/> })}
        {move || match ressource.get().flatten() {
            None => view! { <Squelette lignes=5 libelle="Chargement du calendrier…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ressource.refetch())/>
            }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucun événement" message="Le calendrier de cette année est vide."/>
            }.into_any(),
            Some(Ok(l)) => {
                let total = l.len();
                let vus = filtrer_evenements(&l, &texte.get(), &type_filtre.get());
                let resume = resume_evenements(vus.len(), total);
                view! {
                    <p class="texte-attenue" role="status">{resume}</p>
                    <TableauEvenements evenements=vus cible=cible ecriture=ecriture
                        annuler=annuler prolonger=prolonger lever=lever historique=historique/>
                }.into_any()
            }
        }}
        {move || gerer.get().then(|| view! {
            <DialogueEvenement ouvert=creer annee=annee ecriture=ecriture/>
            <DialogueAnnuler ouvert=annuler cible=cible ecriture=ecriture/>
            <DialogueAdoption ouvert=adopter annee=annee ecriture=ecriture/>
        })}
        {move || fermer.get().then(|| view! {
            <DialogueFermeture ouvert=fermeture ecriture=ecriture/>
            <DialogueProlonger ouvert=prolonger cible=cible ecriture=ecriture/>
            <DialogueLever ouvert=lever cible=cible ecriture=ecriture/>
            <DialogueHistorique ouvert=historique cible=cible/>
        })}
    }
}

#[component]
fn TableauEvenements(
    evenements: Vec<EvenementCalendrierDto>,
    cible: RwSignal<Option<EvenementCalendrierDto>>,
    ecriture: Ecriture,
    annuler: RwSignal<bool>,
    prolonger: RwSignal<bool>,
    lever: RwSignal<bool>,
    historique: RwSignal<bool>,
) -> impl IntoView {
    let gerer = peut_gerer();
    let fermer = peut_fermer();
    if evenements.is_empty() {
        return view! { <EtatVide titre="Aucun résultat" message="Aucun événement ne correspond à la recherche."/> }.into_any();
    }
    view! {
        <div class="ra-tableau-conteneur">
            <table class="ra-tableau">
                <caption class="ui-sr">"Événements du calendrier"</caption>
                <thead>
                    <tr>
                        <th scope="col">"Dates"</th>
                        <th scope="col">"Événement"</th>
                        <th scope="col">"Effet"</th>
                        <th scope="col">"Publication"</th>
                        <th scope="col"><span class="ui-sr">"Actions"</span></th>
                    </tr>
                </thead>
                <tbody>
                    {evenements.into_iter().map(|e| {
                        let etat = etat_evenement(&e);
                        let annule = est_annule(&e);
                        let fe = est_fermeture_exceptionnelle(&e);
                        let nom = e.libelle.clone();
                        let (e1, e2, e3, e4, e5) = (e.clone(), e.clone(), e.clone(), e.clone(), e.clone());
                        let (l1, l2, l3, l4, l5) = (
                            format!("Annuler {nom}"),
                            format!("Rétablir {nom}"),
                            format!("Modifier la fin de {nom}"),
                            format!("Lever la fermeture {nom}"),
                            format!("Historique de {nom}"),
                        );
                        view! {
                            <tr>
                                <td>{libelle_periode(&e)}</td>
                                <th scope="row">
                                    {e.libelle.clone()}
                                    <span class="texte-attenue">{format!(" — {} · {}", libelle_type(&e.type_evenement), libelle_portee(&e))}</span>
                                    {etat.map(|(l, t)| view! { <Badge libelle=l ton=t/> })}
                                </th>
                                <td>{libelle_effet(&e.effet)}</td>
                                <td>{libelle_publication(&e)}</td>
                                <td>
                                    {move || gerer.get().then(|| {
                                        let (e1, e2, l1, l2) = (e1.clone(), e2.clone(), l1.clone(), l2.clone());
                                        view! {
                                            {(!annule).then(|| view! {
                                                <Bouton variante=Variante::Discret libelle_accessible=l1
                                                    on_click=Callback::new(move |_| { cible.set(Some(e1.clone())); annuler.set(true); })>"Annuler"</Bouton>
                                            })}
                                            {annule.then(|| view! {
                                                <Bouton variante=Variante::Discret libelle_accessible=l2
                                                    on_click=Callback::new(move |_| {
                                                        let id = e2.id;
                                                        ecriture.lancer(async move {
                                                            session::client().retablir_evenement_calendrier(id).await?;
                                                            Ok("Événement rétabli.".to_string())
                                                        });
                                                    })>"Rétablir"</Bouton>
                                            })}
                                        }
                                    })}
                                    {move || (fermer.get() && fe).then(|| {
                                        let (e3, e4, e5) = (e3.clone(), e4.clone(), e5.clone());
                                        let (l3, l4, l5) = (l3.clone(), l4.clone(), l5.clone());
                                        view! {
                                            {(!annule).then(|| view! {
                                                <Bouton variante=Variante::Discret libelle_accessible=l3
                                                    on_click=Callback::new(move |_| { cible.set(Some(e3.clone())); prolonger.set(true); })>"Prolonger ou raccourcir"</Bouton>
                                                <Bouton variante=Variante::Discret libelle_accessible=l4
                                                    on_click=Callback::new(move |_| { cible.set(Some(e4.clone())); lever.set(true); })>"Lever"</Bouton>
                                            })}
                                            <Bouton variante=Variante::Discret libelle_accessible=l5
                                                on_click=Callback::new(move |_| { cible.set(Some(e5.clone())); historique.set(true); })>"Historique"</Bouton>
                                        }
                                    })}
                                </td>
                            </tr>
                        }
                    }).collect_view()}
                </tbody>
            </table>
        </div>
    }.into_any()
}

#[component]
fn DialogueEvenement(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (type_ev, libelle, du, au, effet, jour_ref, motif) = (
        RwSignal::new("vacances".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (du_demi, au_demi) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let (familles, personnels) = (
        RwSignal::new(DIFFUSION_INITIALE.0),
        RwSignal::new(DIFFUSION_INITIALE.1),
    );
    annonces_exclusives(familles, personnels);
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    // Rien de coché : tout l'établissement.
    let niveaux_choisis = RwSignal::new(Vec::<Uuid>::new());
    let classes_choisies = RwSignal::new(Vec::<Uuid>::new());
    let publics = LocalResource::new(move || {
        let a = annee.get().parse::<Uuid>().ok();
        let visible = ouvert.get();
        async move {
            let (Some(a), true) = (a, visible) else {
                return None;
            };
            let client = session::client();
            let niveaux = client.niveaux().await;
            let classes = client
                .classes_annee(a, crate::noyau::temps::aujourdhui())
                .await;
            Some(niveaux.and_then(|n| classes.map(|c| (n, c))))
        }
    });
    // Une classe appartient à une année : le choix ne survit pas au changement d'année.
    Effect::new(move |_| {
        annee.track();
        classes_choisies.set(Vec::new());
    });
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            erreurs.set(Vec::new());
            niveaux_choisis.set(Vec::new());
            classes_choisies.set(Vec::new());
            for s in [libelle, du, au, effet, jour_ref, motif, du_demi, au_demi] {
                s.set(String::new());
            }
            type_ev.set("vacances".into());
            familles.set(DIFFUSION_INITIALE.0);
            personnels.set(DIFFUSION_INITIALE.1);
        }
    });
    let enregistrer = move |_| {
        let Ok(a) = annee.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez l'année scolaire.");
            return;
        };
        match composer_evenement(
            a,
            &type_ev.get_untracked(),
            &libelle.get_untracked(),
            &du.get_untracked(),
            &au.get_untracked(),
            &du_demi.get_untracked(),
            &au_demi.get_untracked(),
            &effet.get_untracked(),
            &jour_ref.get_untracked(),
            familles.get_untracked(),
            personnels.get_untracked(),
            &motif.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(mut s) => {
                s.cibles = cibles_choisies(
                    &niveaux_choisis.get_untracked(),
                    &classes_choisies.get_untracked(),
                );
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    let r = session::client().creer_evenement_calendrier(&s).await?;
                    let n = r.chevauchements.len();
                    Ok(if n == 0 {
                        "Événement ajouté.".to_string()
                    } else {
                        format!(
                            "Événement ajouté. {n} autre{} événement{} se chevauche{}.",
                            if n > 1 { "s" } else { "" },
                            if n > 1 { "s" } else { "" },
                            if n > 1 { "nt" } else { "" }
                        )
                    })
                });
            }
        }
    };
    let types: Vec<(String, String)> = TYPES
        .iter()
        .filter(|(c, _)| *c != "fermeture_exceptionnelle")
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let effets = options(&EFFETS, Some("Effet habituel du type"));
    let jours = options(&JOURS_REFERENCE, Some("Choisir un jour"));
    let demi_du = vec![
        (String::new(), "Journée entière".to_string()),
        (
            "apres_midi".to_string(),
            "À partir de l'après-midi".to_string(),
        ),
    ];
    let demi_au = vec![
        (String::new(), "Journée entière".to_string()),
        (
            "matin".to_string(),
            "Jusqu'à la fin de la matinée".to_string(),
        ),
    ];
    view! {
        <Dialogue ouvert=ouvert titre="Ajouter un événement" id="dlg-calendrier-evenement">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <Selection id="ev-type" libelle="Type" valeur=type_ev options=types erreur=erreur_de(erreurs, "ev-type")/>
                <ChampTexte id="ev-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "ev-libelle")/>
                <ChampTexte id="ev-du" libelle="Du" valeur=du genre="date" requis=true erreur=erreur_de(erreurs, "ev-du")/>
                <Selection id="ev-du-demi" libelle="Premier jour" valeur=du_demi options=demi_du/>
                <ChampTexte id="ev-au" libelle="Au (jour inclus)" valeur=au genre="date" requis=true erreur=erreur_de(erreurs, "ev-au")/>
                <Selection id="ev-au-demi" libelle="Dernier jour" valeur=au_demi options=demi_au/>
                <Selection id="ev-effet" libelle="Effet" valeur=effet options=effets erreur=erreur_de(erreurs, "ev-effet")/>
                {move || (type_ev.get() == "rattrapage").then(|| view! {
                    <Selection id="ev-jour-ref" libelle="Emploi du temps suivi" valeur=jour_ref options=jours.clone()
                        aide="La journée de rattrapage suit l'emploi du temps de ce jour de la semaine." erreur=erreur_de(erreurs, "ev-jour-ref")/>
                })}
                <fieldset class="ra-cibles">
                    <legend>"Concerne (rien de coché : tout l'établissement)"</legend>
                    {move || match publics.get().flatten() {
                        None => view! { <p class="texte-attenue">"Chargement des niveaux et des classes…"</p> }.into_any(),
                        Some(Err(e)) => view! { <Alerte niveau=Niveau::Erreur titre=message_echec(e)/> }.into_any(),
                        Some(Ok((niveaux, classes))) => view! {
                            {niveaux.into_iter().map(|n| view! {
                                <CaseCible id=n.id libelle=format!("Niveau {}", n.libelle) choisis=niveaux_choisis/>
                            }).collect_view()}
                            {classes.into_iter().map(|c| view! {
                                <CaseCible id=c.id libelle=format!("Classe {}", c.libelle) choisis=classes_choisies/>
                            }).collect_view()}
                        }.into_any(),
                    }}
                </fieldset>
                <Case id="ev-familles" libelle="Annoncer aux familles et aux personnels" coche=familles/>
                <Case id="ev-personnels" libelle="Annoncer aux personnels seulement" coche=personnels/>
                <ZoneTexte id="ev-motif" libelle="Motif (facultatif)" valeur=motif/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(enregistrer)>"Ajouter"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Cocher l'une des deux annonces décoche l'autre (R-S19).
fn annonces_exclusives(familles: RwSignal<bool>, personnels: RwSignal<bool>) {
    Effect::new(move |_| {
        if familles.get() {
            personnels.set(false);
        }
    });
    Effect::new(move |_| {
        if personnels.get() {
            familles.set(false);
        }
    });
}

/// Une case d'une liste de cibles.
#[component]
fn CaseCible(id: Uuid, libelle: String, choisis: RwSignal<Vec<Uuid>>) -> impl IntoView {
    let ident = format!("ev-cible-{id}");
    let pour = ident.clone();
    view! {
        <label class="ui-case" for=pour>
            <input id=ident type="checkbox"
                prop:checked=move || choisis.with(|l| l.contains(&id))
                on:change=move |ev| {
                    let coche = event_target_checked(&ev);
                    choisis.update(|l| {
                        l.retain(|x| *x != id);
                        if coche {
                            l.push(id);
                        }
                    });
                }/>
            <span>{libelle}</span>
        </label>
    }
}

#[component]
fn DialogueAnnuler(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<EvenementCalendrierDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            motif.set(String::new());
            erreurs.set(Vec::new());
        }
    });
    let valider = move |_| {
        let Some(e) = cible.get_untracked() else {
            return;
        };
        match composer_motif(&motif.get_untracked(), "ea-motif") {
            Err(x) => erreurs.set(x),
            Ok(m) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client()
                        .annuler_evenement_calendrier(e.id, &m)
                        .await?;
                    Ok("Événement annulé.".to_string())
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Annuler un événement" id="dlg-calendrier-annuler">
            <p>{move || cible.get().map(|e| format!("{} — {}", e.libelle, libelle_periode(&e))).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ZoneTexte id="ea-motif" libelle="Motif" valeur=motif requis=true erreur=erreur_de(erreurs, "ea-motif")
                    aide="L'événement reste dans l'historique et peut être rétabli."/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Annuler l'événement"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

/// Adoption du calendrier officiel en deux temps : aperçu (rien n'est écrit), puis adoption. Des différences avec des
/// dates déjà saisies ne s'écrasent que si on les accepte.
#[component]
fn DialogueAdoption(
    ouvert: RwSignal<bool>,
    annee: RwSignal<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    let rapport = RwSignal::new(None::<RapportAdoptionDto>);
    let accepter = RwSignal::new(false);
    let verification = RwSignal::new(false);
    let echec = RwSignal::new(None::<String>);
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        let _ = annee.get();
        rapport.set(None);
        echec.set(None);
    });
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            rapport.set(None);
            accepter.set(false);
            echec.set(None);
        }
    });
    let voir = move |_| {
        let Ok(a) = annee.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez l'année scolaire.");
            return;
        };
        echec.set(None);
        verification.set(true);
        spawn_local(async move {
            let corps = AdoptionDto {
                annee_id: a,
                apercu: true,
                accepter_differences: false,
            };
            match session::client().adopter_calendrier_officiel(&corps).await {
                // Ignoré si l'année a changé ou la boîte a été fermée pendant l'appel.
                Ok(r)
                    if ouvert.get_untracked()
                        && annee.get_untracked().parse::<Uuid>().ok() == Some(a) =>
                {
                    rapport.set(Some(r))
                }
                Ok(_) => {}
                Err(e) => echec.set(Some(message_echec(e))),
            }
            verification.set(false);
        });
    };
    let adopter = move |_| {
        let Ok(a) = annee.get_untracked().parse::<Uuid>() else {
            ecriture.manque("Choisissez l'année scolaire.");
            return;
        };
        let Some(r) = rapport.get_untracked() else {
            return;
        };
        if differences_a_accepter(&r) && !accepter.get_untracked() {
            echec.set(Some(
                "Cochez l'acceptation des différences pour les remplacer.".to_string(),
            ));
            return;
        }
        let accepte = accepter.get_untracked();
        envoye.set(true);
        ecriture.lancer(async move {
            let corps = AdoptionDto {
                annee_id: a,
                apercu: false,
                accepter_differences: accepte,
            };
            session::client()
                .adopter_calendrier_officiel(&corps)
                .await?;
            Ok("Calendrier officiel adopté.".to_string())
        });
    };
    let peut_adopter = Signal::derive(move || rapport.get().is_some_and(|r| r.officiel_disponible));
    view! {
        <Dialogue ouvert=ouvert titre="Adopter le calendrier officiel" id="dlg-calendrier-adoption">
            <p class="texte-attenue">"Le calendrier officiel des vacances et les jours fériés sont ajoutés à l'année choisie. Rien n'est écrit avant votre confirmation."</p>
            {move || echec.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                <Alerte niveau=Niveau::Erreur titre=m/>
            })}
            {move || rapport.get().map(|r| {
                let lignes = phrases_adoption(&r);
                let a_accepter = differences_a_accepter(&r);
                view! {
                    <Alerte niveau=Niveau::Info titre="Ce que l'adoption change".to_string()>
                        <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                    </Alerte>
                    {a_accepter.then(|| view! {
                        <Case id="ad-differences" libelle="J'accepte de remplacer les dates déjà saisies par les dates officielles" coche=accepter/>
                    })}
                }
            })}
            <div class="ra-actions">
                <Bouton variante=Variante::Secondaire en_cours=verification on_click=Callback::new(voir)>"Voir ce que cela change"</Bouton>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(adopter)
                    desactive=Signal::derive(move || !peut_adopter.get())>"Adopter"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}

/// Fermeture exceptionnelle en deux temps : aperçu des services et jours touchés, puis déclaration. Toute modification
/// du formulaire invalide l'aperçu.
#[component]
fn DialogueFermeture(ouvert: RwSignal<bool>, ecriture: Ecriture) -> impl IntoView {
    let (libelle, du, au, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (du_demi, au_demi) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let (internes, familles, personnels) = (
        RwSignal::new(false),
        RwSignal::new(DIFFUSION_INITIALE.0),
        RwSignal::new(DIFFUSION_INITIALE.1),
    );
    annonces_exclusives(familles, personnels);
    let services: Vec<(&'static str, &'static str, RwSignal<bool>)> = SERVICES_FERMETURE
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let services_vue = services.clone();
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let apercu = RwSignal::new(None::<ApercuFermetureDto>);
    let verification = RwSignal::new(false);
    let echec = RwSignal::new(None::<String>);
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    let lire = {
        let services = services.clone();
        move |apercu: bool| {
            let choisis: Vec<String> = services
                .iter()
                .filter(|(_, _, c)| c.get_untracked())
                .map(|(c, _, _)| c.to_string())
                .collect();
            composer_fermeture(
                &libelle.get_untracked(),
                &du.get_untracked(),
                &au.get_untracked(),
                &du_demi.get_untracked(),
                &au_demi.get_untracked(),
                &choisis,
                internes.get_untracked(),
                &motif.get_untracked(),
                familles.get_untracked(),
                personnels.get_untracked(),
                apercu,
            )
        }
    };
    {
        let services = services.clone();
        Effect::new(move |_| {
            let _ = (
                libelle.get(),
                du.get(),
                au.get(),
                motif.get(),
                du_demi.get(),
                au_demi.get(),
            );
            let _ = (internes.get(), familles.get(), personnels.get());
            for (_, _, c) in &services {
                let _ = c.get();
            }
            apercu.set(None);
            echec.set(None);
        });
    }
    {
        let services = services.clone();
        Effect::new(move |_| {
            if !ouvert.get() {
                envoye.set(false);
                erreurs.set(Vec::new());
                for s in [libelle, du, au, motif, du_demi, au_demi] {
                    s.set(String::new());
                }
                internes.set(false);
                familles.set(DIFFUSION_INITIALE.0);
                personnels.set(DIFFUSION_INITIALE.1);
                for (_, _, c) in &services {
                    c.set(false);
                }
            }
        });
    }
    let voir = {
        let lire = lire.clone();
        move |_| match lire(true) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                echec.set(None);
                verification.set(true);
                let lire = lire.clone();
                spawn_local(async move {
                    match session::client().declarer_fermeture(&corps).await {
                        // Ignoré si le formulaire a changé ou la boîte a été fermée pendant l'appel.
                        Ok(r)
                            if ouvert.get_untracked()
                                && lire(true).ok().as_ref() == Some(&corps) =>
                        {
                            apercu.set(Some(r.apercu))
                        }
                        Ok(_) => {}
                        Err(e) => echec.set(Some(message_echec(e))),
                    }
                    verification.set(false);
                });
            }
        }
    };
    let declarer = move |_| {
        if apercu.get_untracked().is_none() {
            return;
        }
        match lire(false) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                envoye.set(true);
                ecriture.lancer(async move {
                    let r = session::client().declarer_fermeture(&corps).await?;
                    Ok(message_fermeture(r.ecrit).to_string())
                });
            }
        }
    };
    let demi_du = vec![
        (String::new(), "Journée entière".to_string()),
        (
            "apres_midi".to_string(),
            "À partir de l'après-midi".to_string(),
        ),
    ];
    let demi_au = vec![
        (String::new(), "Journée entière".to_string()),
        (
            "matin".to_string(),
            "Jusqu'à la fin de la matinée".to_string(),
        ),
    ];
    view! {
        <Dialogue ouvert=ouvert titre="Déclarer une fermeture exceptionnelle" id="dlg-calendrier-fermeture">
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="fe-libelle" libelle="Libellé (facultatif)" valeur=libelle/>
                <ChampTexte id="fe-du" libelle="Du" valeur=du genre="date" requis=true erreur=erreur_de(erreurs, "fe-du")/>
                <Selection id="fe-du-demi" libelle="Premier jour" valeur=du_demi options=demi_du/>
                <ChampTexte id="fe-au" libelle="Au (jour inclus)" valeur=au genre="date" requis=true erreur=erreur_de(erreurs, "fe-au")/>
                <Selection id="fe-au-demi" libelle="Dernier jour" valeur=au_demi options=demi_au/>
                <fieldset>
                    <legend>"Services touchés"</legend>
                    <p class="texte-attenue">"Aucun coché : tous les services, sauf la restauration et l'internat si des internes sont présents."</p>
                    {services_vue.into_iter().map(|(c, l, s)| view! {
                        <Case id=format!("fe-service-{c}") libelle=l coche=s/>
                    }).collect_view()}
                    {move || erreur_de(erreurs, "fe-services").get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                </fieldset>
                <Case id="fe-internes" libelle="Des internes sont présents" coche=internes/>
                <ZoneTexte id="fe-motif" libelle="Motif" valeur=motif requis=true erreur=erreur_de(erreurs, "fe-motif")/>
                <Case id="fe-familles" libelle="Prévenir les familles et les personnels" coche=familles/>
                <Case id="fe-personnels" libelle="Prévenir les personnels seulement" coche=personnels/>
                {move || echec.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                {move || apercu.get().map(|a| view! {
                    <Alerte niveau=Niveau::Avertissement titre="Ce que la fermeture touche".to_string()>
                        <ul>{phrases_apercu_fermeture(&a).into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul>
                    </Alerte>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Secondaire en_cours=verification on_click=Callback::new(voir)>"Voir ce que cela change"</Bouton>
                    <Bouton variante=Variante::Danger en_cours=ecriture.en_cours on_click=Callback::new(declarer)
                        desactive=Signal::derive(move || apercu.get().is_none())>"Déclarer la fermeture"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueProlonger(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<EvenementCalendrierDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (au, motif) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if ouvert.get() {
            if let Some(e) = cible.get_untracked() {
                au.set(e.au.format("%Y-%m-%d").to_string());
            }
        } else {
            envoye.set(false);
            motif.set(String::new());
            erreurs.set(Vec::new());
        }
    });
    let valider = move |_| {
        let Some(e) = cible.get_untracked() else {
            return;
        };
        match composer_prolongation(&e, &au.get_untracked(), &motif.get_untracked()) {
            Err(x) => erreurs.set(x),
            Ok(m) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client().modifier_fermeture(e.id, &m).await?;
                    Ok("Fermeture modifiée : les services concernés sont prévenus.".to_string())
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Prolonger ou raccourcir une fermeture" id="dlg-calendrier-prolonger">
            <p>{move || cible.get().map(|e| format!("{} — {}", e.libelle, libelle_periode(&e))).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="fp-au" libelle="Nouvelle dernière date" valeur=au genre="date" requis=true erreur=erreur_de(erreurs, "fp-au")/>
                <ZoneTexte id="fp-motif" libelle="Motif" valeur=motif requis=true erreur=erreur_de(erreurs, "fp-motif")/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Enregistrer"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueLever(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<EvenementCalendrierDto>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let (motif, date) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let envoye = RwSignal::new(false);
    fermer_apres_succes(ouvert, envoye, ecriture);
    Effect::new(move |_| {
        if !ouvert.get() {
            envoye.set(false);
            motif.set(String::new());
            date.set(String::new());
            erreurs.set(Vec::new());
        }
    });
    let valider = move |_| {
        let Some(e) = cible.get_untracked() else {
            return;
        };
        match composer_levee(&motif.get_untracked(), &date.get_untracked()) {
            Err(x) => erreurs.set(x),
            Ok(l) => {
                erreurs.set(Vec::new());
                envoye.set(true);
                ecriture.lancer(async move {
                    session::client().lever_fermeture(e.id, &l).await?;
                    Ok("Fermeture levée : les services concernés sont prévenus.".to_string())
                });
            }
        }
    };
    view! {
        <Dialogue ouvert=ouvert titre="Lever une fermeture" id="dlg-calendrier-lever">
            <p>{move || cible.get().map(|e| format!("{} — {}", e.libelle, libelle_periode(&e))).unwrap_or_default()}</p>
            <form class="ra-formulaire" on:submit=move |ev: leptos::ev::SubmitEvent| ev.prevent_default() novalidate>
                <ChampTexte id="fl-date" libelle="À partir du (facultatif)" valeur=date genre="date" erreur=erreur_de(erreurs, "fl-date")
                    aide="Sans date, la fermeture est levée aujourd'hui."/>
                <ZoneTexte id="fl-motif" libelle="Motif" valeur=motif requis=true erreur=erreur_de(erreurs, "fl-motif")/>
                {move || (envoye.get() && !ecriture.en_cours.get()).then(|| ecriture.erreur.get()).flatten().map(|m| view! {
                    <Alerte niveau=Niveau::Erreur titre=m/>
                })}
                <div class="ra-actions">
                    <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=Callback::new(valider)>"Lever la fermeture"</Bouton>
                    <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
                </div>
            </form>
        </Dialogue>
    }
}

#[component]
fn DialogueHistorique(
    ouvert: RwSignal<bool>,
    cible: RwSignal<Option<EvenementCalendrierDto>>,
) -> impl IntoView {
    let historique = LocalResource::new(move || {
        let c = cible.get();
        let o = ouvert.get();
        async move {
            match (o, c) {
                (true, Some(c)) => Some(session::client().historique_fermeture(c.id).await),
                _ => None,
            }
        }
    });
    view! {
        <Dialogue ouvert=ouvert titre="Historique de la fermeture" id="dlg-calendrier-historique">
            <p>{move || cible.get().map(|e| e.libelle).unwrap_or_default()}</p>
            {move || match historique.get().flatten() {
                None => view! { <Squelette lignes=3 libelle="Chargement de l'historique…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| historique.refetch())/>
                }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! {
                    <EtatVide titre="Aucun changement" message="Cette fermeture n'a pas d'historique."/>
                }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().map(|h: HistoriqueFermetureDto| {
                            let services: Vec<&str> = h.services_touches.iter().map(|s| libelle_service(s)).collect();
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__titre">{format!("{} — {}", h.le.format("%d/%m/%Y %H:%M"), h.changement)}</span>
                                    <span class="texte-attenue">
                                        {format!(" du {} au {}", date_courte(h.du), date_courte(h.au))}
                                        {(!services.is_empty()).then(|| format!(" · {}", services.join(", ")))}
                                    </span>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <div class="ra-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}
