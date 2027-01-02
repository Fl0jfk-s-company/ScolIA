//! Hébergement et réglages de l'internat (socle 41, lot I1) : zones (ailes), chambres, lits
//! neutralisés, réglages de l'établissement.
//!
//! Routes d'`ent-api/src/internat.rs`. Le serveur décide des droits et des règles (jamais de
//! chambre mixte, fermeture d'une zone et relogement des occupants). Aucune donnée de santé, aucun
//! nom d'élève dans les notes d'entretien (R-IT6, R-IT32).

use ent_types::internat::{ChambreEtendueDto, LitDto, ZoneDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette,
    Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele_commun::{libelle_public, use_est_direction, ErreurChamp};
use super::modele_hebergement::{
    chambres_de, composer_chambre, composer_fermeture_zone, composer_neutralisation,
    composer_reglages, composer_reouverture_zone, composer_zone, libelle_etat_chambre,
    libelle_motif_lit, texte_zone_fermee, zone_fermee, SaisieChambre, SaisieReglages, MAJEUR_INFO,
    MOTIFS_LIT, PUBLICS_CHAMBRE, PUBLICS_ZONE,
};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

fn options(liste: &[(&str, &str)], premier: &str) -> Vec<(String, String)> {
    std::iter::once((String::new(), premier.to_string()))
        .chain(liste.iter().map(|(c, l)| (c.to_string(), l.to_string())))
        .collect()
}

fn erreur_de(erreurs: RwSignal<Vec<ErreurChamp>>, champ: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| c == champ).map(|(_, m)| m.clone()))
    })
}

#[component]
pub fn PageInternatHebergement() -> impl IntoView {
    let zones = LocalResource::new(|| async { session::client().zones_internat().await });
    let chambres = LocalResource::new(|| async { session::client().chambres_internat().await });
    let recharger = Callback::new(move |_| {
        zones.refetch();
        chambres.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);
    let lits_de = RwSignal::new(None::<ChambreEtendueDto>);

    view! {
        <Title text="Hébergement de l'internat"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Zones, chambres et réglages".to_string()
            sous_titre="Ailes, chambres, lits neutralisés et règles de l'établissement. Une chambre est pour les filles ou pour les garçons, jamais mixte.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <p><a href=navigation::INTERNAT>"La nuit"</a></p>
        <Reglages/>
        <section class="ra-section" aria-labelledby="heb-zones">
            <h2 id="heb-zones" class="vs-section-titre">"Zones"</h2>
            {move || match zones.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des zones…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| zones.refetch())/> }.into_any(),
                Some(Ok(z)) => view! { <SectionZones zones=z ecriture=ecriture/> }.into_any(),
            }}
        </section>
        <section class="ra-section" aria-labelledby="heb-chambres">
            <h2 id="heb-chambres" class="vs-section-titre">"Chambres"</h2>
            {move || match (zones.get(), chambres.get()) {
                (Some(Ok(z)), Some(Ok(c))) => view! { <SectionChambres zones=z chambres=c ecriture=ecriture lits_de=lits_de/> }.into_any(),
                (Some(Err(e)), _) | (_, Some(Err(e))) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                _ => view! { <Squelette lignes=4 libelle="Chargement des chambres…"/> }.into_any(),
            }}
        </section>
        {move || lits_de.get().map(|c| view! { <PanneauLits chambre=c/> })}
    }
}

// ---------------------------------------------------------------------------
// Réglages
// ---------------------------------------------------------------------------

#[component]
fn Reglages() -> impl IntoView {
    let direction = use_est_direction();
    let parametres = LocalResource::new(|| async { session::client().parametres_internat().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| parametres.refetch()));
    let (annonce, appel, retard, vendredi, bilan, majeur) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let familles_absence = RwSignal::new(true);
    let recap_hebdo = RwSignal::new(true);
    let (voisins, telephones, honorabilite, impression) = (
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    // Remplit le formulaire à l'arrivée des réglages.
    Effect::new(move |_| {
        if let Some(Ok(p)) = parametres.get() {
            let s = SaisieReglages::depuis(&p);
            annonce.set(s.annonce);
            appel.set(s.appel);
            retard.set(s.retard);
            vendredi.set(s.vendredi);
            bilan.set(s.jour_bilan);
            majeur.set(s.majeur);
            voisins.set(s.voisins);
            telephones.set(s.telephones);
            honorabilite.set(s.honorabilite);
            impression.set(s.impression);
            familles_absence.set(s.familles_absence);
            recap_hebdo.set(s.recap_hebdo);
        }
    });
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = SaisieReglages {
            annonce: annonce.get_untracked(),
            appel: appel.get_untracked(),
            retard: retard.get_untracked(),
            vendredi: vendredi.get_untracked(),
            jour_bilan: bilan.get_untracked(),
            voisins: voisins.get_untracked(),
            telephones: telephones.get_untracked(),
            honorabilite: honorabilite.get_untracked(),
            impression: impression.get_untracked(),
            majeur: majeur.get_untracked(),
            familles_absence: familles_absence.get_untracked(),
            recap_hebdo: recap_hebdo.get_untracked(),
        };
        match composer_reglages(&s) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    session::client()
                        .modifier_parametres_internat(&corps)
                        .await?;
                    Ok("Réglages enregistrés.".to_string())
                });
            }
        }
    };
    let majeurs = options(&MAJEUR_INFO, "— choisir —");
    view! {
        <section class="ra-section" aria-labelledby="heb-reglages">
            <h2 id="heb-reglages" class="vs-section-titre">"Réglages de l'établissement"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match parametres.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| parametres.refetch())/> }.into_any(),
                Some(Ok(_)) => {
                    let majeurs = majeurs.clone();
                    let modifiable = direction.get();
                    view! {
                        <form class="ra-formulaire" on:submit=envoyer novalidate aria-label="Réglages de l'internat">
                            <ChampTexte id="par-annonce" libelle="Heure limite d'annonce d'une absence" valeur=annonce genre="time" erreur=erreur_de(erreurs, "par-annonce")/>
                            <ChampTexte id="par-appel" libelle="Heure limite de l'appel du soir" valeur=appel genre="time" erreur=erreur_de(erreurs, "par-appel")/>
                            <ChampTexte id="par-retard" libelle="Seuil de retard (minutes)" valeur=retard genre="number" erreur=erreur_de(erreurs, "par-retard")/>
                            <ChampTexte id="par-vendredi" libelle="Heure de récupération du vendredi" valeur=vendredi genre="time" erreur=erreur_de(erreurs, "par-vendredi")/>
                            <ChampTexte id="par-bilan" libelle="Jour du bilan (1 lundi … 7 dimanche)" valeur=bilan genre="number" erreur=erreur_de(erreurs, "par-bilan")/>
                            <Selection id="par-majeur" libelle="Informer les parents d'un élève majeur" valeur=majeur options=majeurs erreur=erreur_de(erreurs, "par-majeur")/>
                            <Case id="par-voisins" libelle="Les familles voient les voisins de chambre" coche=voisins/>
                            <Case id="par-telephones" libelle="Dépôt des téléphones le soir" coche=telephones/>
                            <Case id="par-honorabilite" libelle="Contrôle d'honorabilité des surveillants" coche=honorabilite/>
                            <Case id="par-impression" libelle="Impression de la liste des présents" coche=impression/>
                            <Case id="par-familles-absence" libelle="Prévenir les familles d'une absence constatée la nuit" coche=familles_absence/>
                            <Case id="par-recap" libelle="Envoyer chaque semaine aux familles les sorties à venir (jour du bilan)" coche=recap_hebdo/>
                            {modifiable.then(|| view! { <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer les réglages"</Bouton> })}
                        </form>
                    }.into_any()
                }
            }}
        </section>
    }
}

// ---------------------------------------------------------------------------
// Zones
// ---------------------------------------------------------------------------

#[component]
fn SectionZones(zones: Vec<ZoneDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let jour = aujourdhui();
    let (batiment, code, libelle, public) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (fermer_du, fermer_au) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    // Les bâtiments connus sont ceux des zones existantes : la création d'un bâtiment relève de l'administration.
    let mut batiments: Vec<(String, String)> = Vec::new();
    for z in &zones {
        let id = z.batiment_id.to_string();
        if !batiments.iter().any(|(b, _)| *b == id) {
            batiments.push((id, format!("Bâtiment de « {} »", z.libelle)));
        }
    }
    let batiments_options: Vec<(String, String)> =
        std::iter::once((String::new(), "— choisir —".to_string()))
            .chain(batiments)
            .collect();
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        match composer_zone(
            &batiment.get_untracked(),
            &code.get_untracked(),
            &libelle.get_untracked(),
            &public.get_untracked(),
        ) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    session::client().creer_zone_internat(&corps).await?;
                    code.try_set(String::new());
                    libelle.try_set(String::new());
                    Ok("Zone créée.".to_string())
                });
            }
        }
    };
    view! {
        {if zones.is_empty() {
            view! { <EtatVide titre="Aucune zone" message="Aucune zone n'est définie : les chambres restent sans zone."/> }.into_any()
        } else {
            view! {
                <ul class="jvs-liste">
                    {zones.iter().map(|z| {
                        let id = z.id;
                        let fermee = zone_fermee(z, jour);
                        let texte = texte_zone_fermee(z);
                        let titre = format!("{} ({})", z.libelle, libelle_public(Some(&z.public)));
                        view! {
                            <li class="jvs-ligne">
                                <strong>{titre.clone()}</strong>
                                {texte.map(|t| view! { <Badge libelle=t ton=if fermee { TonEtat::Mal } else { TonEtat::Avertissement }/> })}
                                {move || moteur.get().peut_gerer_internat().then(|| {
                                    let titre = titre.clone();
                                    view! {
                                        <div class="ra-actions">
                                            {if fermee {
                                                view! {
                                                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                                                        libelle_accessible=format!("Rouvrir la zone {titre}")
                                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                            session::client().modifier_zone_internat(id, &composer_reouverture_zone()).await?;
                                                            Ok("Zone rouverte.".to_string())
                                                        }))>
                                                        "Rouvrir"
                                                    </Bouton>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                                        libelle_accessible=format!("Fermer la zone {titre} aux dates saisies")
                                                        on_click=Callback::new(move |_| {
                                                            match composer_fermeture_zone(&fermer_du.get_untracked(), &fermer_au.get_untracked()) {
                                                                Err(e) => erreurs.set(e),
                                                                Ok(corps) => {
                                                                    erreurs.set(Vec::new());
                                                                    ecriture.lancer(async move {
                                                                        let r = session::client().modifier_zone_internat(id, &corps).await?;
                                                                        Ok(if r.occupants_a_reloger > 0 {
                                                                            format!("Zone fermée : {} occupant(s) à reloger.", r.occupants_a_reloger)
                                                                        } else {
                                                                            "Zone fermée : aucun occupant à reloger.".to_string()
                                                                        })
                                                                    });
                                                                }
                                                            }
                                                        })>
                                                        "Fermer"
                                                    </Bouton>
                                                }.into_any()
                                            }}
                                        </div>
                                    }
                                })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
                {move || moteur.get().peut_gerer_internat().then(|| view! {
                    <div class="jvs-barre">
                        <ChampTexte id="zon-du" libelle="Fermeture : premier jour" valeur=fermer_du genre="date" erreur=erreur_de(erreurs, "zon-du")/>
                        <ChampTexte id="zon-au" libelle="Dernier jour (vide : jusqu'à nouvel ordre)" valeur=fermer_au genre="date" erreur=erreur_de(erreurs, "zon-au")/>
                    </div>
                })}
            }.into_any()
        }}
        {move || moteur.get().peut_gerer_internat().then(|| {
            let batiments_options = batiments_options.clone();
            view! {
                <h3 class="vs-section-titre">"Créer une zone"</h3>
                <form class="ra-formulaire" on:submit=creer novalidate aria-label="Créer une zone">
                    <Selection id="zon-batiment" libelle="Bâtiment" valeur=batiment options=batiments_options requis=true erreur=erreur_de(erreurs, "zon-batiment")/>
                    <ChampTexte id="zon-code" libelle="Code" valeur=code requis=true erreur=erreur_de(erreurs, "zon-code")/>
                    <ChampTexte id="zon-libelle" libelle="Libellé" valeur=libelle requis=true erreur=erreur_de(erreurs, "zon-libelle")/>
                    <Selection id="zon-public" libelle="Public" valeur=public options=options(&PUBLICS_ZONE, "— choisir —") requis=true erreur=erreur_de(erreurs, "zon-public")/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Créer la zone"</Bouton>
                </form>
            }
        })}
    }
}

// ---------------------------------------------------------------------------
// Chambres et lits
// ---------------------------------------------------------------------------

/// INT-104/105 : corriger une chambre, la fermer ou la retirer. Le serveur refuse ce que ses occupants interdisent.
#[component]
fn ModifierChambre(chambre: ChambreEtendueDto, ecriture: Ecriture) -> impl IntoView {
    let id = chambre.id;
    let code = RwSignal::new(chambre.code.clone());
    let capacite = RwSignal::new(chambre.capacite.to_string());
    let etat = RwSignal::new(chambre.etat.clone());
    let pmr = RwSignal::new(chambre.accessible_pmr);
    let notes = RwSignal::new(chambre.notes_entretien.clone().unwrap_or_default());
    let erreur = RwSignal::new(None::<String>);
    let etats: Vec<(String, String)> = ["active", "fermee", "retiree"]
        .iter()
        .map(|e| (e.to_string(), libelle_etat_chambre(e).to_string()))
        .collect();
    view! {
        <details>
            <summary>{format!("Modifier la chambre {}", chambre.code)}</summary>
            <ChampTexte id=format!("heb-mc-code-{id}") libelle="Numéro" valeur=code/>
            <ChampTexte id=format!("heb-mc-cap-{id}") libelle="Nombre de lits" valeur=capacite inputmode="numeric"/>
            <Selection id=format!("heb-mc-etat-{id}") libelle="État" valeur=etat options=etats/>
            <Case id=format!("heb-mc-pmr-{id}") libelle="Accessible aux personnes à mobilité réduite" coche=pmr/>
            <ChampTexte id=format!("heb-mc-notes-{id}") libelle="Notes d'entretien (sans nom d'élève)" valeur=notes/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let Ok(n) = capacite.get_untracked().trim().parse::<i16>() else {
                    erreur.set(Some("Nombre de lits : un nombre entier.".to_string()));
                    return;
                };
                erreur.set(None);
                let corps = ent_types::internat::ChambreModifDto {
                    code: Some(code.get_untracked().trim().to_string()),
                    capacite: Some(n),
                    etat: Some(etat.get_untracked()),
                    accessible_pmr: Some(pmr.get_untracked()),
                    notes_entretien: Some(notes.get_untracked()),
                    ..Default::default()
                };
                ecriture.lancer(async move {
                    session::client().modifier_chambre_internat(id, &corps).await?;
                    Ok("Chambre modifiée.".to_string())
                });
            })>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn SectionChambres(
    zones: Vec<ZoneDto>,
    chambres: Vec<ChambreEtendueDto>,
    ecriture: Ecriture,
    lits_de: RwSignal<Option<ChambreEtendueDto>>,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let groupes: Vec<(String, Vec<ChambreEtendueDto>)> = zones
        .iter()
        .map(|z| (z.libelle.clone(), chambres_de(&chambres, Some(z.id))))
        .chain(std::iter::once((
            "Sans zone".to_string(),
            chambres_de(&chambres, None),
        )))
        .filter(|(_, c)| !c.is_empty())
        .collect();
    let zone_options: Vec<(String, String)> =
        std::iter::once((String::new(), "— sans zone —".to_string()))
            .chain(zones.iter().map(|z| (z.id.to_string(), z.libelle.clone())))
            .collect();
    let (batiment, etage, code, capacite, public, zone, notes) = (
        RwSignal::new(String::new()),
        RwSignal::new("0".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new("2".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let (pmr, douche, lavabo, bureau) = (
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
        RwSignal::new(false),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let creer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let s = SaisieChambre {
            batiment: batiment.get_untracked(),
            etage: etage.get_untracked(),
            code: code.get_untracked(),
            capacite: capacite.get_untracked(),
            public: public.get_untracked(),
            zone: zone.get_untracked(),
            pmr: pmr.get_untracked(),
            douche: douche.get_untracked(),
            lavabo: lavabo.get_untracked(),
            bureau: bureau.get_untracked(),
            notes: notes.get_untracked(),
        };
        match composer_chambre(&s) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    session::client().creer_chambre_internat(&corps).await?;
                    code.try_set(String::new());
                    notes.try_set(String::new());
                    Ok("Chambre créée.".to_string())
                });
            }
        }
    };
    view! {
        {if groupes.is_empty() {
            view! { <EtatVide titre="Aucune chambre" message="Aucune chambre n'est encore créée."/> }.into_any()
        } else {
            groupes.into_iter().map(|(titre, liste)| view! {
                <h3 class="vs-section-titre">{titre}</h3>
                <ul class="jvs-liste">
                    {liste.into_iter().map(|c| {
                        let (pour_lits, pour_modifier) = (c.clone(), c.clone());
                        let nom = format!("{} · étage {} · {}", c.batiment, c.etage, c.code);
                        view! {
                            <li class="jvs-ligne">
                                <strong>{nom.clone()}</strong>
                                <span>{format!("{} lit(s) · {}", c.capacite, libelle_public(c.public.as_deref()))}</span>
                                {c.accessible_pmr.then(|| view! { <Badge libelle="Accessible PMR" ton=TonEtat::Info/> })}
                                {(c.etat != "active").then(|| view! { <Badge libelle=libelle_etat_chambre(&c.etat) ton=TonEtat::Avertissement/> })}
                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte libelle_accessible=format!("Voir les lits de la chambre {nom}")
                                    on_click=Callback::new(move |_| lits_de.set(Some(pour_lits.clone())))>
                                    "Lits"
                                </Bouton>
                                {move || moteur.get().peut_gerer_internat().then(|| view! { <ModifierChambre chambre=pour_modifier.clone() ecriture=ecriture/> })}
                            </li>
                        }
                    }).collect_view()}
                </ul>
            }).collect_view().into_any()
        }}
        {move || moteur.get().peut_gerer_internat().then(|| {
            let zone_options = zone_options.clone();
            view! {
                <h3 class="vs-section-titre">"Créer une chambre"</h3>
                <Alerte niveau=Niveau::Info titre="Les notes d'entretien ne nomment aucun élève et ne contiennent aucune information de santé.".to_string()/>
                <form class="ra-formulaire" on:submit=creer novalidate aria-label="Créer une chambre">
                    <ChampTexte id="cha-batiment" libelle="Bâtiment" valeur=batiment requis=true erreur=erreur_de(erreurs, "cha-batiment")/>
                    <ChampTexte id="cha-etage" libelle="Étage" valeur=etage genre="number" erreur=erreur_de(erreurs, "cha-etage")/>
                    <ChampTexte id="cha-code" libelle="Code de la chambre" valeur=code requis=true erreur=erreur_de(erreurs, "cha-code")/>
                    <ChampTexte id="cha-capacite" libelle="Nombre de lits (1 à 8)" valeur=capacite genre="number" requis=true erreur=erreur_de(erreurs, "cha-capacite")/>
                    <Selection id="cha-public" libelle="Public" valeur=public options=options(&PUBLICS_CHAMBRE, "— choisir —") requis=true erreur=erreur_de(erreurs, "cha-public")/>
                    <Selection id="cha-zone" libelle="Zone" valeur=zone options=zone_options/>
                    <Case id="cha-pmr" libelle="Accessible aux personnes à mobilité réduite" coche=pmr/>
                    <Case id="cha-douche" libelle="Douche" coche=douche/>
                    <Case id="cha-lavabo" libelle="Lavabo" coche=lavabo/>
                    <Case id="cha-bureau" libelle="Bureau" coche=bureau/>
                    <ZoneTexte id="cha-notes" libelle="Notes d'entretien (facultatif)" valeur=notes erreur=erreur_de(erreurs, "cha-notes")/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Créer la chambre"</Bouton>
                </form>
            }
        })}
    }
}

#[component]
fn PanneauLits(chambre: ChambreEtendueDto) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = chambre.id;
    let lits = LocalResource::new(move || async move { session::client().lits_internat(id).await });
    let ecriture_lits = Ecriture::nouveau(Callback::new(move |_| lits.refetch()));
    let (du, au, motif) = (
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<ErreurChamp>::new());
    let titre = format!("Lits de la chambre {}", chambre.code);
    let etiquette = titre.clone();
    view! {
        <section class="ra-section" aria-label=etiquette>
            <h2 class="vs-section-titre">{titre}</h2>
            <RetourEcriture ecriture=ecriture_lits/>
            {move || match lits.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des lits…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lits.refetch())/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|lit: LitDto| {
                            let lit_id = lit.id;
                            let neutralise = lit.neutralise_du.is_some();
                            let numero = lit.numero;
                            view! {
                                <li class="jvs-ligne">
                                    <strong>{format!("Lit {numero}")}</strong>
                                    {lit.neutralise_du.map(|d| view! {
                                        <Badge libelle=format!("Neutralisé depuis le {} ({})", d.format("%d/%m/%Y"), lit.motif_code.as_deref().map(libelle_motif_lit).unwrap_or_default()) ton=TonEtat::Avertissement/>
                                    })}
                                    {move || moteur.get().peut_gerer_internat().then(|| view! {
                                        {if neutralise {
                                            view! {
                                                <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture_lits.en_cours
                                                    libelle_accessible=format!("Rétablir le lit {numero}")
                                                    on_click=Callback::new(move |_| ecriture_lits.lancer(async move {
                                                        session::client().retablir_lit_internat(lit_id).await?;
                                                        Ok("Lit rétabli.".to_string())
                                                    }))>
                                                    "Rétablir"
                                                </Bouton>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture_lits.en_cours
                                                    libelle_accessible=format!("Neutraliser le lit {numero} avec les dates et le motif saisis")
                                                    on_click=Callback::new(move |_| {
                                                        match composer_neutralisation(&du.get_untracked(), &au.get_untracked(), &motif.get_untracked()) {
                                                            Err(e) => erreurs.set(e),
                                                            Ok(corps) => {
                                                                erreurs.set(Vec::new());
                                                                ecriture_lits.lancer(async move {
                                                                    session::client().neutraliser_lit_internat(lit_id, &corps).await?;
                                                                    Ok("Lit neutralisé.".to_string())
                                                                });
                                                            }
                                                        }
                                                    })>
                                                    "Neutraliser"
                                                </Bouton>
                                            }.into_any()
                                        }}
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || moteur.get().peut_gerer_internat().then(|| view! {
                <div class="jvs-barre">
                    <ChampTexte id="lit-du" libelle="Neutraliser du" valeur=du genre="date" erreur=erreur_de(erreurs, "lit-du")/>
                    <ChampTexte id="lit-au" libelle="Au (vide : jusqu'à nouvel ordre)" valeur=au genre="date" erreur=erreur_de(erreurs, "lit-au")/>
                    <Selection id="lit-motif" libelle="Motif" valeur=motif options=options(&MOTIFS_LIT, "— choisir —") erreur=erreur_de(erreurs, "lit-motif")/>
                </div>
            })}
        </section>
    }
}
