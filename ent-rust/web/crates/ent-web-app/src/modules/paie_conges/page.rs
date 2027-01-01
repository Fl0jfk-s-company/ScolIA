//! Page `/web/paie/conges-arrets` : IJSS, indemnité de congés payés, provision. Le serveur revérifie droits et règles.

use ent_types::paie_rh::DecompteCongesBody;
use ent_web_api::ApiError;
use ent_web_ui::{
    AccesRefuse, Bouton, Case, ChampTexte, Confirmation, EnTetePage, EtatVide, Selection,
    Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele::{
    jours_en_milli, lire_date, phrase_decompte, phrase_indemnite, phrase_jours,
    phrase_regularisation, pourcent_en_pm, AVIS_TEMPS_PARTIEL, FERIES_TRAVAILLABLES,
};
use crate::modules::paie_bulletins::modele::libelle_rubrique;
use crate::modules::paie_variables::modele::{euros, libelle_salarie, montant_en_centimes};
use crate::noyau::coquille::{use_droits, use_droits_moteur};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageCongesArrets() -> impl IntoView {
    let droits = use_droits();
    let moteur = use_droits_moteur();
    view! {
        <Title text="Arrêts et congés payés"/>
        <EnTetePage
            surtitre="Paie".to_string()
            titre="Arrêts et congés payés".to_string()
            sous_titre="Relevés d'IJSS, indemnité de congés payés et provision de congés.".to_string()
        />
        {move || if droits.get().personnel && (moteur.get().peut_lire_calculs_paie() || moteur.get().peut_calculer_paie()) {
            view! { <Contenu/> }.into_any()
        } else {
            view! { <AccesRefuse message="Cette page est réservée à qui lit ou lance les calculs de paie."/> }.into_any()
        }}
    }
}

fn invalide(m: &str) -> ApiError {
    ApiError::Invalide(m.into())
}

#[component]
fn Contenu() -> impl IntoView {
    let moteur = use_droits_moteur();
    let version = RwSignal::new(0u32);
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let salaries = LocalResource::new(|| async { session::client().rh_salaries().await });
    let employeurs = LocalResource::new(|| async { session::client().rh_employeurs().await });
    let salarie = RwSignal::new(String::new());
    let employeur = RwSignal::new(String::new());

    // Arrêts
    let arrets = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_arrets(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let a_du = RwSignal::new(String::new());
    let a_au = RwSignal::new(String::new());
    let a_pro = RwSignal::new(false);
    let declarer = Callback::new(move |_| {
        let (s, d, a, p) = (
            salarie.get_untracked(),
            a_du.get_untracked(),
            a_au.get_untracked(),
            a_pro.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s.parse().map_err(|_| invalide("Choisissez un salarié."))?;
            let d = lire_date(&d).ok_or_else(|| invalide("Début invalide (AAAA-MM-JJ)."))?;
            let a = lire_date(&a).ok_or_else(|| invalide("Fin invalide (AAAA-MM-JJ)."))?;
            session::client().paie_declarer_arret(s, d, a, p).await?;
            Ok("Arrêt déclaré.".to_string())
        });
    });

    // IJSS
    let ijss = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_ijss(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let subrogation = RwSignal::new(false);
    let saisir = Callback::new(move |_| {
        let (s, d, a, m, sub) = (
            salarie.get_untracked(),
            du.get_untracked(),
            au.get_untracked(),
            montant.get_untracked(),
            subrogation.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s.parse().map_err(|_| invalide("Choisissez un salarié."))?;
            let d = lire_date(&d).ok_or_else(|| invalide("Début invalide (AAAA-MM-JJ)."))?;
            let a = lire_date(&a).ok_or_else(|| invalide("Fin invalide (AAAA-MM-JJ)."))?;
            let m = montant_en_centimes(&m)
                .ok_or_else(|| invalide("Montant invalide (exemple : 125,50)."))?;
            session::client().paie_saisir_ijss(s, d, a, m, sub).await?;
            Ok("Relevé d'IJSS enregistré.".to_string())
        });
    });
    let recu_le = RwSignal::new(String::new());

    // Indemnité de congés payés
    let indemnites = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_indemnites_conges(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let annee = RwSignal::new(String::new());
    let jours = RwSignal::new(String::new());
    let calculer = Callback::new(move |_| {
        let (s, a, j) = (
            salarie.get_untracked(),
            annee.get_untracked(),
            jours.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s.parse().map_err(|_| invalide("Choisissez un salarié."))?;
            let a: i32 = a
                .trim()
                .parse()
                .map_err(|_| invalide("Année de référence invalide (exemple : 2025)."))?;
            let j = jours_en_milli(&j)
                .ok_or_else(|| invalide("Jours invalides (exemple : 5 ou 2,5)."))?;
            let i = session::client()
                .paie_calculer_indemnite_conges(s, a, j)
                .await?;
            Ok(phrase_indemnite(&i, euros))
        });
    });

    // Provision
    let provisions = LocalResource::new(move || {
        let _ = version.get();
        let e = employeur.get();
        async move {
            match e.parse::<Uuid>() {
                Ok(id) => session::client().paie_provisions_conges(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let date_prov = RwSignal::new(String::new());
    let taux = RwSignal::new(String::new());
    let provisionner = Callback::new(move |_| {
        let (e, d, t) = (
            employeur.get_untracked(),
            date_prov.get_untracked(),
            taux.get_untracked(),
        );
        ecriture.lancer(async move {
            let e: Uuid = e
                .parse()
                .map_err(|_| invalide("Choisissez un employeur."))?;
            let d = lire_date(&d).ok_or_else(|| invalide("Date invalide (AAAA-MM-JJ)."))?;
            let t = pourcent_en_pm(&t)
                .ok_or_else(|| invalide("Taux de charges invalide (exemple : 45)."))?;
            let p = session::client()
                .paie_calculer_provision_conges(e, d, t)
                .await?;
            Ok(format!(
                "Provision calculée : {} d'indemnités et {} de charges pour {} salarié(s).",
                euros(p.indemnites_centimes),
                euros(p.charges_centimes),
                p.nb_salaries
            ))
        });
    });

    // Annualisation
    let annualisations = LocalResource::new(move || {
        let _ = version.get();
        let s = salarie.get();
        async move {
            match s.parse::<Uuid>() {
                Ok(id) => session::client().paie_annualisations(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let n_du = RwSignal::new(String::new());
    let n_au = RwSignal::new(String::new());
    let n_heures = RwSignal::new(String::new());
    let annualiser = Callback::new(move |_| {
        let (s, d, a) = (
            salarie.get_untracked(),
            n_du.get_untracked(),
            n_au.get_untracked(),
        );
        ecriture.lancer(async move {
            let s: Uuid = s.parse().map_err(|_| invalide("Choisissez un salarié."))?;
            let d = lire_date(&d).ok_or_else(|| invalide("Début invalide (AAAA-MM-JJ)."))?;
            let a = lire_date(&a).ok_or_else(|| invalide("Fin invalide (AAAA-MM-JJ)."))?;
            session::client()
                .paie_declarer_annualisation(s, d, a)
                .await?;
            Ok("Période d'annualisation déclarée : la rémunération est lissée.".to_string())
        });
    });

    // Journal de paie
    let calculs = LocalResource::new(|| async { session::client().paie_calculs().await });
    let calcul = RwSignal::new(String::new());
    let journal = LocalResource::new(move || {
        let c = calcul.get();
        async move {
            match c.parse::<Uuid>() {
                Ok(id) => session::client().paie_journal(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });

    // Écritures comptables (journal)
    let ecriture_journal = LocalResource::new(move || {
        let _ = version.get();
        let c = calcul.get();
        async move {
            match c.parse::<Uuid>() {
                Ok(id) => session::client().paie_ecriture_journal(id).await.map(Some),
                Err(_) => Ok(None),
            }
        }
    });
    let transmettre_journal = Callback::new(move |_| {
        let c = calcul.get_untracked();
        ecriture.lancer(async move {
            let c: Uuid = c
                .parse()
                .map_err(|_| invalide("Choisissez un calcul validé."))?;
            session::client().paie_transmettre_journal(c).await?;
            Ok(
                "Écriture créée en brouillard dans la comptabilité : elle reste à valider là-bas."
                    .to_string(),
            )
        });
    });
    let schema = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_schema_comptable().await }
    });
    let role_compte = RwSignal::new(String::new());
    let numero_compte = RwSignal::new(String::new());
    let definir_compte = Callback::new(move |_| {
        let (r, n) = (role_compte.get_untracked(), numero_compte.get_untracked());
        ecriture.lancer(async move {
            if r.is_empty() {
                return Err(invalide("Choisissez le rôle du compte."));
            }
            session::client().paie_definir_compte(&r, n.trim()).await?;
            Ok("Compte du schéma enregistré.".to_string())
        });
    });

    // Taxe sur les salaires
    let taxes = LocalResource::new(move || {
        let _ = version.get();
        let e = employeur.get();
        async move {
            match e.parse::<Uuid>() {
                Ok(id) => session::client().paie_taxes_salaires(id).await,
                Err(_) => Ok(Vec::new()),
            }
        }
    });
    let annee_taxe = RwSignal::new(String::new());
    let coefficient = RwSignal::new(String::new());
    let taxer = Callback::new(move |_| {
        let (e, a, c) = (
            employeur.get_untracked(),
            annee_taxe.get_untracked(),
            coefficient.get_untracked(),
        );
        ecriture.lancer(async move {
            let e: Uuid = e
                .parse()
                .map_err(|_| invalide("Choisissez un employeur."))?;
            let a: i32 = a
                .trim()
                .parse()
                .map_err(|_| invalide("Année invalide (exemple : 2026)."))?;
            let c = pourcent_en_pm(&c)
                .ok_or_else(|| invalide("Coefficient invalide (en %, exemple : 100)."))?;
            let t = session::client()
                .paie_calculer_taxe_salaires(e, a, c)
                .await?;
            Ok(format!(
                "Taxe sur les salaires {} : {}.",
                t.annee,
                euros(t.taxe_centimes)
            ))
        });
    });

    // Gestes définitifs : confirmés avant envoi.
    let arret_a_annuler = RwSignal::new(None::<Uuid>);
    let confirmer_arret = RwSignal::new(false);
    let annuler_arret = Callback::new(move |_| {
        if let Some(id) = arret_a_annuler.get_untracked() {
            ecriture.lancer(async move {
                session::client().paie_annuler_arret(id).await?;
                Ok("Arrêt annulé.".to_string())
            });
        }
    });
    let annualisation_a_annuler = RwSignal::new(None::<Uuid>);
    let confirmer_annualisation = RwSignal::new(false);
    let annuler_annualisation = Callback::new(move |_| {
        if let Some(id) = annualisation_a_annuler.get_untracked() {
            ecriture.lancer(async move {
                session::client().paie_annuler_annualisation(id).await?;
                Ok("Période annulée.".to_string())
            });
        }
    });

    view! {
        <RetourEcriture ecriture=ecriture/>
        <Confirmation
            ouvert=confirmer_arret
            id="cg-confirmer-arret"
            titre="Annuler cet arrêt ?"
            message="L'annulation est définitive : l'arrêt ne comptera plus au calcul."
            libelle_confirmer="Annuler l'arrêt"
            libelle_annuler="Garder l'arrêt"
            danger=true
            on_confirmer=annuler_arret
        />
        <Confirmation
            ouvert=confirmer_annualisation
            id="cg-confirmer-annualisation"
            titre="Annuler cette période d'annualisation ?"
            message="L'annulation est définitive : la rémunération ne sera plus lissée sur cette période."
            libelle_confirmer="Annuler la période"
            libelle_annuler="Garder la période"
            danger=true
            on_confirmer=annuler_annualisation
        />
        <section class="rh-section" aria-labelledby="cg-salarie">
            <h3 id="cg-salarie" class="vs-section-titre">"Salarié"</h3>
            {move || {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                match salaries.get() {
                    Some(Err(e)) => return view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| salaries.refetch())/> }.into_any(),
                    Some(Ok(l)) => options.extend(l.iter().map(|s| (s.id.to_string(), libelle_salarie(s)))),
                    None => {}
                }
                view! { <Selection id="cg-s" libelle="Salarié concerné" valeur=salarie options=options requis=true/> }.into_any()
            }}
        </section>
        <section class="rh-section" aria-labelledby="cg-arrets">
            <h3 id="cg-arrets" class="vs-section-titre">"Arrêts déclarés"</h3>
            <p class="texte-attenue">"Dates et origine seulement, aucune donnée médicale. Ils servent au maintien de salaire légal sur le bulletin (nature d'absence réglée sur « Maintien légal »). Sans arrêt déclaré ni relevé d'IJSS du mois, le calcul se bloque. Avec subrogation, le calcul se bloque aussi : traitement à confirmer par l'expert paie."</p>
            {move || match arrets.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des arrêts…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| arrets.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun arrêt" message="Aucun arrêt déclaré pour ce salarié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let annuler = Callback::new(move |_| {
                                arret_a_annuler.set(Some(id));
                                confirmer_arret.set(true);
                            });
                            view! {
                                <li class="rh-carte">
                                    {format!("Du {} au {}{}{}", x.du.format("%d/%m/%Y"), x.au.format("%d/%m/%Y"),
                                        if x.professionnel { " · origine professionnelle" } else { "" },
                                        if x.annule { " · annulé" } else { "" })}
                                    {(!x.annule).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=annuler>"Annuler cet arrêt"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cg-a-du" libelle="Premier jour d'arrêt (AAAA-MM-JJ)" valeur=a_du requis=true/>
            <ChampTexte id="cg-a-au" libelle="Dernier jour d'arrêt (AAAA-MM-JJ)" valeur=a_au requis=true/>
            <Case id="cg-a-pro" libelle="Accident du travail ou maladie professionnelle (pas de carence)" coche=a_pro/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=declarer>"Déclarer l'arrêt"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-ijss">
            <h3 id="cg-ijss" class="vs-section-titre">"Indemnités journalières de la Sécurité sociale"</h3>
            <p class="texte-attenue">"Montant et dates du relevé uniquement : aucune donnée médicale. Jamais pour sa propre paie."</p>
            {move || match ijss.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des relevés…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ijss.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun relevé" message="Aucun relevé d'IJSS pour ce salarié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let percue = x.percue_le;
                            let sub = x.subrogation;
                            let recevoir = Callback::new(move |_| {
                                let d = recu_le.get_untracked();
                                ecriture.lancer(async move {
                                    let d = lire_date(&d).ok_or_else(|| invalide("Date de réception invalide (AAAA-MM-JJ)."))?;
                                    session::client().paie_ijss_percue(id, d).await?;
                                    Ok("Réception des IJSS notée.".to_string())
                                });
                            });
                            view! {
                                <li class="rh-carte">
                                    {format!("Du {} au {} : {}", x.du.format("%d/%m/%Y"), x.au.format("%d/%m/%Y"), euros(x.montant_centimes))}
                                    {if sub { " · subrogation" } else { " · versées au salarié" }}
                                    {match percue {
                                        Some(d) => format!(" · reçues le {}", d.format("%d/%m/%Y")),
                                        None if sub => " · en attente de réception".to_string(),
                                        None => String::new(),
                                    }}
                                    {(sub && percue.is_none()).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=recevoir>"Noter la réception"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <ChampTexte id="cg-recu" libelle="Date de réception (AAAA-MM-JJ), pour « Noter la réception »" valeur=recu_le/>
                }.into_any(),
            }}
            <ChampTexte id="cg-du" libelle="Début de l'arrêt indemnisé (AAAA-MM-JJ)" valeur=du requis=true/>
            <ChampTexte id="cg-au" libelle="Fin (AAAA-MM-JJ)" valeur=au requis=true/>
            <ChampTexte id="cg-montant" libelle="Montant des IJSS en euros" valeur=montant requis=true inputmode="decimal"/>
            <Case id="cg-sub" libelle="Subrogation : l'employeur perçoit les IJSS à la place du salarié" coche=subrogation/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=saisir>"Enregistrer le relevé"</Bouton>
            </div>
        </section>
        <SectionDecompte ecriture=ecriture version=version/>
        <section class="rh-section" aria-labelledby="cg-conges">
            <h3 id="cg-conges" class="vs-section-titre">"Indemnité de congés payés"</h3>
            <p class="texte-attenue">"Le plus favorable du maintien de salaire et du dixième de la rémunération de la période de référence (juin à mai). Les valeurs doivent être validées au référentiel ; à faire confirmer par l'expert paie."</p>
            {move || match indemnites.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des calculs…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| indemnites.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun calcul" message="Aucune indemnité de congés calculée pour ce salarié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|i| view! {
                            <li class="rh-carte">
                                {format!("Période du {} au {} · {} : ", i.ref_debut.format("%d/%m/%Y"), i.ref_fin.format("%d/%m/%Y"), phrase_jours(i.jours_pris_milli))}
                                {phrase_indemnite(&i, euros)}
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cg-annee" libelle="Année de juin de la période de référence (2025 = juin 2025 à mai 2026)" valeur=annee requis=true inputmode="numeric"/>
            <ChampTexte id="cg-jours" libelle="Jours de congés pris (dans le décompte de l'employeur)" valeur=jours requis=true inputmode="decimal"/>
            <p class="texte-attenue">{AVIS_TEMPS_PARTIEL}</p>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=calculer>"Calculer l'indemnité"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-prov">
            <h3 id="cg-prov" class="vs-section-titre">"Provision de congés payés"</h3>
            <p class="texte-attenue">"Résultat agrégé par employeur : aucune ligne par personne. Le taux de charges patronales est votre choix, à confirmer par l'expert paie."</p>
            {move || {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                match employeurs.get() {
                    Some(Err(e)) => return view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| employeurs.refetch())/> }.into_any(),
                    Some(Ok(l)) => options.extend(l.iter().map(|e| (e.id.to_string(), e.raison_sociale.clone()))),
                    None => {}
                }
                view! { <Selection id="cg-e" libelle="Employeur" valeur=employeur options=options requis=true/> }.into_any()
            }}
            {move || match provisions.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des provisions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| provisions.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune provision" message="Aucune provision calculée pour cet employeur."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|p| view! {
                            <li class="rh-carte">
                                {format!("Au {} : {} salarié(s), {} de congés, {} d'indemnités, {} de charges.",
                                    p.au.format("%d/%m/%Y"), p.nb_salaries, phrase_jours(p.jours_milli), euros(p.indemnites_centimes), euros(p.charges_centimes))}
                                {
                                    let id = p.id;
                                    let transmettre = Callback::new(move |_| {
                                        ecriture.lancer(async move {
                                            session::client().paie_transmettre_provision(id).await?;
                                            Ok("Écriture de provision créée en brouillard dans la comptabilité.".to_string())
                                        });
                                    });
                                    view! { <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=transmettre>"Transmettre l'écriture en brouillard"</Bouton> }
                                }
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cg-date" libelle="Provision au (AAAA-MM-JJ)" valeur=date_prov requis=true/>
            <ChampTexte id="cg-taux" libelle="Taux de charges patronales en %" valeur=taux requis=true inputmode="decimal"/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=provisionner>"Calculer la provision"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-annual">
            <h3 id="cg-annual" class="vs-section-titre">"Annualisation du temps de travail"</h3>
            <p class="texte-attenue">"Pendant la période, le bulletin paie chaque mois le salaire de base du contrat (rémunération lissée). À la fin, saisissez les heures réellement effectuées : ScolIA propose une régularisation, sans rien appliquer au bulletin. À faire valider par l'expert paie."</p>
            {move || match annualisations.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des périodes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| annualisations.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune période" message="Aucune annualisation déclarée pour ce salarié."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|x| {
                            let id = x.id;
                            let annuler = Callback::new(move |_| {
                                annualisation_a_annuler.set(Some(id));
                                confirmer_annualisation.set(true);
                            });
                            let regulariser = Callback::new(move |_| {
                                let h = n_heures.get_untracked();
                                ecriture.lancer(async move {
                                    let h = montant_en_centimes(&h).or(if h.trim() == "0" { Some(0) } else { None })
                                        .ok_or_else(|| invalide("Heures invalides (exemple : 1598,5)."))?;
                                    let r = session::client().paie_calculer_regularisation(id, h).await?;
                                    Ok(phrase_regularisation(&r, euros))
                                });
                            });
                            view! {
                                <li class="rh-carte">
                                    {format!("Du {} au {}{}", x.du.format("%d/%m/%Y"), x.au.format("%d/%m/%Y"), if x.annule { " · annulée" } else { "" })}
                                    <Propositions annualisation=id ecriture=ecriture/>
                                    {(!x.annule).then(|| view! {
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=regulariser>"Proposer la régularisation"</Bouton>
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=annuler>"Annuler"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                    <ChampTexte id="cg-n-heures" libelle="Heures effectuées sur la période, pour « Proposer la régularisation »" valeur=n_heures inputmode="decimal"/>
                }.into_any(),
            }}
            <ChampTexte id="cg-n-du" libelle="Début de la période (AAAA-MM-JJ)" valeur=n_du requis=true/>
            <ChampTexte id="cg-n-au" libelle="Fin de la période (AAAA-MM-JJ)" valeur=n_au requis=true/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=annualiser>"Déclarer la période"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-journal">
            <h3 id="cg-journal" class="vs-section-titre">"Journal de paie"</h3>
            <p class="texte-attenue">"Totaux par rubrique d'un calcul validé, lus aux bulletins (jamais saisis). Les écritures comptables par compte restent à valider avec un expert-comptable avant la transmission à la comptabilité."</p>
            {move || {
                let mut options = vec![(String::new(), "Choisir…".to_string())];
                match calculs.get() {
                    Some(Err(e)) => return view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| calculs.refetch())/> }.into_any(),
                    Some(Ok(d)) => options.extend(d.calculs.iter().filter(|c| c.etat == "valide")
                        .map(|c| (c.id.to_string(), format!("{} · {:02}/{}", c.employeur, c.mois, c.annee)))),
                    None => {}
                }
                view! { <Selection id="cg-calcul" libelle="Calcul validé" valeur=calcul options=options requis=true/> }.into_any()
            }}
            {move || match journal.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du journal…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| journal.refetch())/> }.into_any(),
                Some(Ok(None)) => view! { <EtatVide titre="Aucun calcul choisi" message="Choisissez un calcul validé pour lire son journal."/> }.into_any(),
                Some(Ok(Some(j))) => view! {
                    <p>{format!("{} bulletin(s) · brut {} · cotisations salariales {} · patronales {} · coût employeur {}",
                        j.nb_bulletins, euros(j.brut_centimes), euros(j.cotisations_sal_centimes), euros(j.cotisations_pat_centimes),
                        euros(j.cout_employeur_centimes))}</p>
                    // Le serveur met ces deux totaux à zéro sans le droit de calculer (R-RH58).
                    {moteur.get_untracked().peut_calculer_paie().then(|| view! {
                        <p>{format!("Prélèvement à la source {} · net à payer {}", euros(j.pas_centimes), euros(j.net_a_payer_centimes))}</p>
                    })}
                    {(!j.controles.is_empty()).then(|| view! {
                        <ul class="rh-liste">
                            {j.controles.iter().map(|c| view! { <li class="rh-carte">{format!("À examiner : {c}")}</li> }).collect_view()}
                        </ul>
                    })}
                    <ul class="rh-liste">
                        {j.lignes.into_iter().map(|l| view! {
                            <li class="rh-carte">{format!("{} : salarié {} · employeur {}", libelle_rubrique(&l.rubrique), euros(l.montant_sal_centimes), euros(l.montant_pat_centimes))}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            {move || match ecriture_journal.get() {
                None | Some(Ok(None)) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ecriture_journal.refetch())/> }.into_any(),
                Some(Ok(Some(d))) => view! {
                    <h4 class="vs-section-titre">"Écriture comptable (brouillard)"</h4>
                    <ul class="rh-liste">
                        {d.lignes.iter().map(|l| view! {
                            <li class="rh-carte">{format!("{} · {} : débit {} · crédit {}", l.compte_numero, l.libelle, euros(l.debit_centimes), euros(l.credit_centimes))}</li>
                        }).collect_view()}
                    </ul>
                    {(d.ecart_centimes != 0).then(|| view! { <p>{format!("Écriture déséquilibrée de {} : à revoir avec l'expert-comptable avant de transmettre.", euros(d.ecart_centimes.abs()))}</p> })}
                    {(!d.comptes_manquants.is_empty()).then(|| view! { <p>{format!("Comptes absents du plan de l'entité comptable : {}.", d.comptes_manquants.join(", "))}</p> })}
                    {match d.ecriture_id {
                        Some(_) => view! { <p>"Écriture déjà transmise en brouillard à la comptabilité."</p> }.into_any(),
                        None => view! {
                            <div class="rh-actions">
                                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=transmettre_journal>"Transmettre en brouillard à la comptabilité"</Bouton>
                            </div>
                        }.into_any(),
                    }}
                }.into_any(),
            }}
            <h4 class="vs-section-titre">"Schéma des comptes de la paie"</h4>
            <p class="texte-attenue">"Comptes usuels du plan comptable général, à confirmer par l'expert-comptable. Les écritures ne sont jamais validées ici."</p>
            {move || match schema.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement du schéma…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| schema.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(l.iter().map(|x| (x.role.clone(), x.libelle.clone())));
                    view! {
                        <ul class="rh-liste">
                            {l.into_iter().map(|x| view! {
                                <li class="rh-carte">{format!("{} : {}{}", x.libelle, x.compte_numero, if x.par_defaut { " (par défaut)" } else { "" })}</li>
                            }).collect_view()}
                        </ul>
                        <Selection id="cg-c-role" libelle="Rôle à modifier" valeur=role_compte options=options requis=true/>
                    }.into_any()
                }
            }}
            <ChampTexte id="cg-c-num" libelle="Numéro de compte (comme dans le plan de l'entité)" valeur=numero_compte requis=true inputmode="numeric"/>
            <div class="rh-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=definir_compte>"Enregistrer le compte"</Bouton>
            </div>
        </section>
        <section class="rh-section" aria-labelledby="cg-taxe">
            <h3 id="cg-taxe" class="vs-section-titre">"Taxe sur les salaires"</h3>
            <p class="texte-attenue">"Barème par tranches appliqué à la rémunération annuelle de chaque salarié, résultat agrégé. Les seuils, l'abattement des associations et le coefficient d'assujettissement doivent être saisis au référentiel et validés par une autre personne ; sinon le calcul refuse. À faire confirmer par l'expert paie ou comptable. Employeur choisi dans la section « Provision »."</p>
            {move || match taxes.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des calculs de taxe…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| taxes.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun calcul" message="Aucune taxe calculée pour cet employeur."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="rh-liste">
                        {l.into_iter().map(|t| view! {
                            <li class="rh-carte">{format!("{} : {} salarié(s), base {}, taxe brute {}, abattement {}, taxe due {}",
                                t.annee, t.nb_salaries, euros(t.base_centimes), euros(t.taxe_brute_centimes), euros(t.abattement_centimes), euros(t.taxe_centimes))}</li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <ChampTexte id="cg-t-annee" libelle="Année" valeur=annee_taxe requis=true inputmode="numeric"/>
            <ChampTexte id="cg-t-coef" libelle="Coefficient d'assujettissement en %" valeur=coefficient requis=true inputmode="decimal"/>
            <div class="rh-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=taxer>"Calculer la taxe"</Bouton>
            </div>
        </section>
    }
}

/// Réglage de l'employeur : décompte des congés payés et fériés travaillés (`rh.parametrer`, revérifié par le serveur).
#[component]
fn SectionDecompte(ecriture: Ecriture, version: RwSignal<u32>) -> impl IntoView {
    let employeurs = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().rh_employeurs().await }
    });
    let employeur = RwSignal::new(String::new());
    let mode = RwSignal::new("ouvrables".to_string());
    let feries: Vec<(&'static str, &'static str, RwSignal<bool>)> = FERIES_TRAVAILLABLES
        .iter()
        .map(|(c, l)| (*c, *l, RwSignal::new(false)))
        .collect();
    let a_compter = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    // Le formulaire reprend le réglage enregistré de l'employeur choisi.
    let cases = feries.clone();
    // La date et l'accord de conversion ne passent jamais d'un employeur à l'autre.
    Effect::new(move |precedent: Option<String>| {
        let id = employeur.get();
        if precedent.is_some_and(|p| p != id) {
            a_compter.set(String::new());
            confirmer.set(false);
        }
        if let Some(Ok(l)) = employeurs.get() {
            if let Some(e) = l.iter().find(|e| e.id.to_string() == id) {
                mode.set(e.conges_mode.clone());
                for (c, _, coche) in &cases {
                    coche.set(e.feries_travailles.iter().any(|x| x == c));
                }
            }
        }
        id
    });
    let cases = feries.clone();
    let enregistrer = Callback::new(move |_| {
        let id = employeur.get_untracked();
        let date = a_compter.get_untracked();
        let corps = DecompteCongesBody {
            mode: mode.get_untracked(),
            feries_travailles: cases
                .iter()
                .filter(|(_, _, coche)| coche.get_untracked())
                .map(|(c, _, _)| c.to_string())
                .collect(),
            a_compter_du: lire_date(&date),
            confirmer_conversion: confirmer.get_untracked(),
        };
        ecriture.lancer(async move {
            let id: Uuid = id
                .parse()
                .map_err(|_| invalide("Choisissez un employeur."))?;
            if !date.trim().is_empty() && corps.a_compter_du.is_none() {
                return Err(invalide("Date invalide (AAAA-MM-JJ)."));
            }
            session::client()
                .rh_regler_decompte_conges(id, &corps)
                .await?;
            Ok("Décompte des congés enregistré.".to_string())
        });
    });
    view! {
        <section class="rh-section" aria-labelledby="cg-mode">
            <h3 id="cg-mode" class="vs-section-titre">"Décompte des congés payés"</h3>
            <p class="texte-attenue">"Le même mode vaut pour l'acquisition, le décompte, le solde et l'indemnité. Il ne change rien aux congés déjà comptés ; avec des soldes existants, il ne change qu'au 1er juin, avant toute acquisition ou prise de la période, et les soldes sont convertis."</p>
            {move || {
                // Rien n'est choisi d'office : le réglage affiché serait celui d'un employeur que personne n'a désigné.
                let mut options = vec![(String::new(), "Choisir un employeur…".to_string())];
                if let Some(Ok(l)) = employeurs.get() {
                    options.extend(l.iter().map(|e| (e.id.to_string(), e.raison_sociale.clone())));
                }
                view! { <Selection id="cg-mode-e" libelle="Employeur" valeur=employeur options=options requis=true/> }
            }}
            <Selection id="cg-mode-m" libelle="Mode de décompte" valeur=mode options=vec![
                ("ouvrables".to_string(), "Jours ouvrables (30 par an)".to_string()),
                ("ouvres".to_string(), "Jours ouvrés (25 par an)".to_string()),
            ]/>
            <p>{move || phrase_decompte(&mode.get())}</p>
            <p class="texte-attenue">{AVIS_TEMPS_PARTIEL}</p>
            <fieldset>
                <legend>"Jours fériés travaillés (décomptés comme des jours ordinaires)"</legend>
                {feries.iter().map(|(c, l, coche)| view! {
                    <Case id=format!("cg-ferie-{c}") libelle=l.to_string() coche=*coche/>
                }).collect_view()}
            </fieldset>
            <ChampTexte id="cg-mode-du" libelle="Changement de mode : à compter du 1er juin (AAAA-MM-JJ)" valeur=a_compter/>
            <Case id="cg-mode-ok" libelle="Convertir les soldes existants (5/6 ou 6/5, arrondi en faveur du salarié)" coche=confirmer/>
            <div class="rh-actions">
                <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer le décompte"</Bouton>
            </div>
        </section>
    }
}

/// Les propositions déjà calculées pour une période : on les relit sans les recalculer.
#[component]
fn Propositions(annualisation: Uuid, ecriture: Ecriture) -> impl IntoView {
    let lues = LocalResource::new(move || {
        // Relire après une écriture.
        let _ = ecriture.en_cours.get();
        async move { session::client().paie_regularisations(annualisation).await }
    });
    view! {
        {move || lues.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| view! {
            <ul aria-label="Régularisations déjà proposées">
                {l.into_iter().map(|r| view! { <li>{phrase_regularisation(&r, euros)}</li> }).collect_view()}
            </ul>
        })}
    }
}
