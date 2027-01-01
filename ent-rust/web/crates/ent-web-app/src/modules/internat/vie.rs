//! Vie à l'internat (socle 41, lot I4) : liaison codée entre la nuit et le jour, événements de
//! nuit (déclaration, compléments, transmission à la discipline, demande d'intervention).
//!
//! Routes d'`ent-api/src/internat_vie.rs`. Le serveur refuse toute donnée de santé, masque le
//! texte libre à la vie scolaire de jour, décide des droits et ne rend qu'un accusé minimal d'un
//! événement hors périmètre. L'écran rappelle la règle ; il n'invente aucune permission.

use chrono::{Local, NaiveDate};
use ent_types::internat_vie::{EvenementDto, LiaisonCodeDto, LiaisonDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Niveau, Selection,
    Squelette, Taille, TonEtat, Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_commun::{nom_ligne, nuit_en_cours};
use super::modele_vie::{
    composer_complement, composer_evenement, composer_geste, composer_liaison, gestes_possibles,
    libelle_mesure, libelle_nature, libelle_niveau, libelle_role, peut_demander_intervention,
    peut_transmettre, ton_niveau, SaisieEvenement, MESURES, MOTIFS_MASQUAGE, NATURES_EVENEMENT,
    NIVEAUX, ROLES_PARTICIPANT,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

fn options(liste: &[(&str, &str)], premier: &str) -> Vec<(String, String)> {
    std::iter::once((String::new(), premier.to_string()))
        .chain(liste.iter().map(|(c, l)| (c.to_string(), l.to_string())))
        .collect()
}

fn erreur_de(
    erreurs: RwSignal<Vec<super::modele_commun::ErreurChamp>>,
    champ: &'static str,
) -> Signal<Option<String>> {
    Signal::derive(move || {
        erreurs.with(|e| e.iter().find(|(c, _)| c == champ).map(|(_, m)| m.clone()))
    })
}

#[component]
pub fn PageInternatVie() -> impl IntoView {
    // Posé dès la création : un `Effect` arriverait après le premier chargement et l'écran resterait sur une date vide.
    let nuit_texte = RwSignal::new(nuit_en_cours(Local::now().naive_local()).to_string());
    let nuit =
        Memo::new(move |_| NaiveDate::parse_from_str(nuit_texte.get().trim(), "%Y-%m-%d").ok());
    let liaison = LocalResource::new(move || {
        let n = nuit.get();
        async move {
            match n {
                Some(n) => session::client().liaison_nuit_internat(n).await.map(Some),
                None => Ok(None),
            }
        }
    });
    let evenements = LocalResource::new(move || {
        let n = nuit.get();
        async move {
            match n {
                Some(n) => session::client()
                    .evenements_nuit_internat(n)
                    .await
                    .map(Some),
                None => Ok(None),
            }
        }
    });
    let codes = LocalResource::new(|| async { session::client().codes_liaison_internat().await });
    let recharger = Callback::new(move |_| {
        liaison.refetch();
        evenements.refetch();
    });
    let ecriture = Ecriture::nouveau(recharger);

    view! {
        <Title text="Vie à l'internat"/>
        <EnTetePage
            surtitre="Internat".to_string()
            titre="Liaison et événements de nuit".to_string()
            sous_titre="Ce que la nuit transmet au jour, et les événements à déclarer. Aucune information de santé dans ces textes.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <div class="jvs-barre">
            <ChampTexte id="vie-nuit" libelle="Nuit (date du soir)" valeur=nuit_texte genre="date"/>
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| recharger.run(()))>"Actualiser"</Bouton>
            <LienBouton href=navigation::INTERNAT variante=Variante::Secondaire>"La nuit"</LienBouton>
        </div>
        <section class="ra-section" aria-labelledby="vie-liaison">
            <h2 id="vie-liaison" class="vs-section-titre">"Liaison nuit → jour"</h2>
            {move || match liaison.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement de la liaison…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liaison.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <EtatVide titre="Date invalide" message="Choisissez une nuit valide."/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Rien à signaler" message="Aucun fait de liaison pour cette nuit."/> }.into_any(),
                Some(Ok(Some(l))) => view! { <ListeLiaison faits=l ecriture=ecriture/> }.into_any(),
            }}
            {move || match codes.get() {
                Some(Ok(c)) => view! { <EcrireLiaison codes=c nuit=nuit ecriture=ecriture/> }.into_any(),
                _ => ().into_any(),
            }}
        </section>
        <section class="ra-section" aria-labelledby="vie-evenements">
            <h2 id="vie-evenements" class="vs-section-titre">"Événements de la nuit"</h2>
            {move || match evenements.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des événements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| evenements.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <EtatVide titre="Date invalide" message="Choisissez une nuit valide."/> }.into_any(),
                Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Nuit calme" message="Aucun événement déclaré pour cette nuit."/> }.into_any(),
                Some(Ok(Some(l))) => view! {
                    <ul class="jvs-liste">
                        {l.into_iter().map(|e| view! { <LigneEvenement evenement=e ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <DeclarerEvenement ecriture=ecriture/>
        </section>
    }
}

#[component]
fn ListeLiaison(faits: Vec<LiaisonDto>, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let motif = RwSignal::new(String::new());
    let erreurs = RwSignal::new(Vec::<super::modele_commun::ErreurChamp>::new());
    view! {
        {move || moteur.get().peut_gerer_internat().then(|| view! {
            <Selection id="liaison-motif" libelle="Motif de masquage (pour « Masquer » seulement)" valeur=motif
                options=options(&MOTIFS_MASQUAGE, "— motif —") erreur=erreur_de(erreurs, "liaison-motif")/>
        })}
        <ul class="jvs-liste">
            {faits.into_iter().map(|f| {
                let id = f.id;
                let nom = nom_ligne(&f.prenom, &f.nom, f.protege);
                let gestes = gestes_possibles(&f);
                view! {
                    <li class="jvs-ligne">
                        <strong>{nom.clone()}</strong>
                        <span>{f.libelle.clone()}</span>
                        {f.texte.clone().map(|t| view! { <span class="texte-attenue">{t}</span> })}
                        {f.pour_le_jour.then(|| view! { <Badge libelle="Pour le jour" ton=TonEtat::Info/> })}
                        {f.a_revoir.then(|| view! { <Badge libelle="À revoir" ton=TonEtat::Avertissement/> })}
                        {f.signale_pp.then(|| view! { <Badge libelle="Signalé au professeur principal" ton=TonEtat::Info/> })}
                        {f.masque.then(|| view! { <Badge libelle="Masqué" ton=TonEtat::Neutre/> })}
                        {move || moteur.get().peut_gerer_internat().then(|| {
                            let nom = nom.clone();
                            view! {
                                <div class="ra-actions">
                                    {gestes.iter().map(|(code, libelle)| {
                                        let (code, libelle) = (*code, *libelle);
                                        let nom = nom.clone();
                                        view! {
                                            <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                                libelle_accessible=format!("{libelle} : fait de {nom}")
                                                on_click=Callback::new(move |_| {
                                                    match composer_geste(code, &motif.get_untracked()) {
                                                        Err(e) => erreurs.set(e),
                                                        Ok(corps) => {
                                                            erreurs.set(Vec::new());
                                                            ecriture.lancer(async move {
                                                                session::client().geste_liaison_internat(id, &corps).await?;
                                                                Ok("Geste enregistré et tracé.".to_string())
                                                            });
                                                        }
                                                    }
                                                })>
                                                {libelle}
                                            </Bouton>
                                        }
                                    }).collect_view()}
                                </div>
                            }
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
}

#[component]
fn EcrireLiaison(
    codes: Vec<LiaisonCodeDto>,
    nuit: Memo<Option<NaiveDate>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let moteur = use_droits_moteur();
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let (code, texte) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
    let erreurs = RwSignal::new(Vec::<super::modele_commun::ErreurChamp>::new());
    let options_codes: Vec<(String, String)> =
        std::iter::once((String::new(), "— choisir —".to_string()))
            .chain(
                codes
                    .into_iter()
                    .filter(|c| c.actif)
                    .map(|c| (c.code, c.libelle)),
            )
            .collect();
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(n) = nuit.get_untracked() else {
            return;
        };
        match composer_liaison(
            eleve.get_untracked().map(|(i, _)| i),
            &code.get_untracked(),
            &texte.get_untracked(),
            n,
            nuit_en_cours(Local::now().naive_local()),
        ) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    let l = session::client().ecrire_liaison_internat(&corps).await?;
                    texte.try_set(String::new());
                    eleve.try_set(None);
                    Ok(l.avertissement
                        .unwrap_or_else(|| "Fait de liaison enregistré.".to_string()))
                });
            }
        }
    };
    view! {
        {move || moteur.get().a("internat.liaison.ecrire").then(|| {
            let options_codes = options_codes.clone();
            view! {
                <h3 class="vs-section-titre">"Écrire un fait de liaison"</h3>
                <Alerte niveau=Niveau::Info titre="N'écrivez aucune information de santé (maladie, traitement, symptôme) : elle n'a pas sa place ici.".to_string()/>
                {move || match eleve.get() {
                    None => view! {
                        <RechercheEleve id="liaison-eleve-q" libelle="Élève (nom, prénom ou classe)"
                            action="Écrire un fait de liaison pour"
                            on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
                        {move || erreur_de(erreurs, "liaison-eleve").get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    }.into_any(),
                    Some((_, nom)) => view! {
                        <p><strong>{nom}</strong>" "
                            <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible="Changer d'élève"
                                on_click=Callback::new(move |_| eleve.set(None))>"Changer d'élève"</Bouton></p>
                    }.into_any(),
                }}
                <form class="ra-formulaire" on:submit=envoyer novalidate aria-label="Écrire un fait de liaison">
                    <Selection id="liaison-code" libelle="Code" valeur=code options=options_codes requis=true erreur=erreur_de(erreurs, "liaison-code")/>
                    <ZoneTexte id="liaison-texte" libelle="Précision (facultatif, 500 caractères)" valeur=texte erreur=erreur_de(erreurs, "liaison-texte")/>
                    <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
                </form>
            }
        })}
    }
}

#[component]
fn LigneEvenement(evenement: EvenementDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let id = evenement.id;
    let complement = RwSignal::new(String::new());
    let transmissible = peut_transmettre(&evenement);
    let intervenable = peut_demander_intervention(&evenement);
    let minimal = evenement.accuse_minimal;
    let titre = libelle_nature(&evenement.nature);
    view! {
        <li class="jvs-ligne">
            <strong>{titre.clone()}</strong>
            <Badge libelle=libelle_niveau(&evenement.niveau) ton=ton_niveau(&evenement.niveau)/>
            <span class="texte-attenue">{date_heure_paris(evenement.a)}</span>
            {evenement.mesures_code.clone().map(|m| view! { <span>{format!("Mesure : {}", libelle_mesure(&m))}</span> })}
            {minimal.then(|| view! { <Badge libelle="Accusé seulement (hors de votre périmètre)" ton=TonEtat::Neutre/> })}
            {evenement.transmis_13_le.map(|t| view! { <Badge libelle=format!("Transmis à la discipline le {}", date_heure_paris(t)) ton=TonEtat::Info/> })}
            {evenement.intervention_demandee_le.map(|t| view! { <Badge libelle=format!("Intervention demandée le {}", date_heure_paris(t)) ton=TonEtat::Avertissement/> })}
            {(evenement.signaux_sante > 0).then(|| view! { <Badge libelle="Renvoyé à l'infirmerie" ton=TonEtat::Info/> })}
            {evenement.avertissement.clone().map(|a| view! { <Alerte niveau=Niveau::Avertissement titre=a/> })}
            <ul>
                {evenement.participants.iter().map(|p| view! {
                    <li>{format!("{} — {}", nom_ligne(&p.prenom, &p.nom, p.protege), libelle_role(&p.role))}</li>
                }).collect_view()}
                {evenement.complements.iter().map(|c| view! {
                    <li class="texte-attenue">{format!("{} : {}", date_heure_paris(c.cree_le), c.texte)}</li>
                }).collect_view()}
            </ul>
            {move || (!minimal && (moteur.get().peut_declarer_evenement_internat() || moteur.get().peut_gerer_internat())).then(|| view! {
                <ZoneTexte id=format!("evt-comp-{id}") libelle="Compléter l'événement (ajout seul)" valeur=complement/>
                <div class="ra-actions">
                    <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        libelle_accessible=format!("Ajouter un complément à l'événement {}", titre)
                        on_click=Callback::new(move |_| match composer_complement(&complement.get_untracked()) {
                            Err(e) => ecriture.erreur.set(e.into_iter().next().map(|(_, m)| m)),
                            Ok(corps) => {
                                ecriture.lancer(async move {
                                    session::client().completer_evenement_internat(id, &corps).await?;
                                    complement.try_set(String::new());
                                    Ok("Complément ajouté.".to_string())
                                });
                            }
                        })>
                        "Ajouter le complément"
                    </Bouton>
                    {(transmissible && moteur.get().peut_gerer_internat()).then(|| view! {
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().transmettre_evenement_internat(id).await?;
                                Ok("Événement transmis à la discipline.".to_string())
                            }))>
                            "Transmettre à la discipline"
                        </Bouton>
                    })}
                    {moteur.get().peut_gerer_internat().then(|| view! {
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().internat_prevenir_famille(id).await?;
                                Ok("Famille prévenue.".to_string())
                            }))>
                            "Prévenir la famille"
                        </Bouton>
                    })}
                    {intervenable.then(|| view! {
                        <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                session::client().demander_intervention_internat(id).await?;
                                Ok("Intervention demandée.".to_string())
                            }))>
                            "Demander une intervention"
                        </Bouton>
                    })}
                </div>
            })}
        </li>
    }
}

#[component]
fn DeclarerEvenement(ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let eleve = RwSignal::new(None::<(Uuid, String)>);
    let (nature, niveau, mesure, role, complement) = (
        RwSignal::new(String::new()),
        RwSignal::new("information".to_string()),
        RwSignal::new(String::new()),
        RwSignal::new("temoin".to_string()),
        RwSignal::new(String::new()),
    );
    let erreurs = RwSignal::new(Vec::<super::modele_commun::ErreurChamp>::new());
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = SaisieEvenement {
            nature: nature.get_untracked(),
            niveau: niveau.get_untracked(),
            mesure: mesure.get_untracked(),
            eleve: eleve.get_untracked().map(|(i, _)| i),
            role: role.get_untracked(),
            complement: complement.get_untracked(),
        };
        match composer_evenement(&saisie) {
            Err(e) => erreurs.set(e),
            Ok(corps) => {
                erreurs.set(Vec::new());
                ecriture.lancer(async move {
                    let e = session::client()
                        .declarer_evenement_internat(&corps)
                        .await?;
                    complement.try_set(String::new());
                    eleve.try_set(None);
                    Ok(e.avertissement
                        .unwrap_or_else(|| "Événement déclaré.".to_string()))
                });
            }
        }
    };
    view! {
        {move || moteur.get().peut_declarer_evenement_internat().then(|| view! {
            <h3 class="vs-section-titre">"Déclarer un événement"</h3>
            <form class="ra-formulaire" on:submit=envoyer novalidate aria-label="Déclarer un événement de nuit">
                <Selection id="evt-nature" libelle="Nature" valeur=nature options=options(&NATURES_EVENEMENT, "— choisir —") requis=true erreur=erreur_de(erreurs, "evt-nature")/>
                <Selection id="evt-niveau" libelle="Niveau" valeur=niveau options=options(&NIVEAUX, "— choisir —") requis=true erreur=erreur_de(erreurs, "evt-niveau")/>
                <Selection id="evt-mesure" libelle="Mesure prise" valeur=mesure options=options(&MESURES, "— aucune précisée —") erreur=erreur_de(erreurs, "evt-mesure")/>
                {move || match eleve.get() {
                    None => view! {
                        <RechercheEleve id="evt-eleve-q" libelle="Élève concerné (facultatif)"
                            action="Ajouter à l'événement"
                            on_choisir=Callback::new(move |e| eleve.set(Some(e)))/>
                        {move || erreur_de(erreurs, "evt-eleve").get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    }.into_any(),
                    Some((_, nom)) => view! {
                        <p><strong>{nom}</strong></p>
                        <Selection id="evt-role" libelle="Rôle de l'élève" valeur=role options=options(&ROLES_PARTICIPANT, "— choisir —") requis=true erreur=erreur_de(erreurs, "evt-role")/>
                        <Bouton variante=Variante::Discret taille=Taille::Compacte libelle_accessible="Retirer l'élève"
                            on_click=Callback::new(move |_| eleve.set(None))>"Retirer l'élève"</Bouton>
                    }.into_any(),
                }}
                <ZoneTexte id="evt-complement" libelle="Faits (facultatif, sans information de santé)" valeur=complement erreur=erreur_de(erreurs, "evt-complement")/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Déclarer l'événement"</Bouton>
            </form>
        })}
    }
}
