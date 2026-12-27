//! Sécurité des locaux (socle 44, lot RM7) : tableau, registre de sécurité imprimable, vérifications, commission,
//! prescriptions, dangers graves et imminents. L'écran n'ajoute aucune règle : droits et échéances viennent du serveur.
//! Tout le personnel signale un danger et lève ses prescriptions ; la saisie et le registre sont au gestionnaire.
//! À l'impression, les formulaires (classe `fiche-urgence__actions`) sont masqués.

mod modele;

use ent_web_ui::{Bouton, ChampTexte, EnTetePage, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use ent_types::materiel_securite::*;
use modele::*;

#[cfg(feature = "hydrate")]
fn imprimer() {
    if let Some(w) = web_sys::window() {
        let _ = w.print();
    }
}

#[cfg(not(feature = "hydrate"))]
fn imprimer() {}

#[component]
pub fn PageSecuriteLocaux() -> impl IntoView {
    let moteur = use_droits_moteur();
    let prescriptions =
        LocalResource::new(|| async { session::client().securite_prescriptions().await });
    let registre = LocalResource::new(move || {
        let gerer = moteur.get().a("agenda.lieux.gerer");
        async move {
            match gerer {
                true => session::client().securite_registre().await.map(Some),
                false => Ok(None),
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        prescriptions.refetch();
        registre.refetch();
    }));
    view! {
        <Title text="Sécurité des locaux"/>
        <EnTetePage
            surtitre="Vie de l'établissement".to_string()
            titre="Sécurité des locaux".to_string()
            sous_titre="Registre de sécurité, vérifications, commission et prescriptions.".to_string()
        />
        <RetourEcriture ecriture=ecriture/>
        <Danger ecriture=ecriture/>
        <section aria-labelledby="secu-prescriptions">
            <h2 id="secu-prescriptions" class="vs-section-titre">"Prescriptions"</h2>
            {move || match prescriptions.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des prescriptions…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| prescriptions.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune prescription."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|p| view! { <Prescription p=p ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
        {move || match registre.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du registre…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| registre.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(r))) => view! { <Registre r=r ecriture=ecriture/> }.into_any(),
        }}
        {move || moteur.get().a("agenda.lieux.gerer").then(|| view! { <Dangers ecriture=ecriture/> })}
    }
}

#[component]
fn Prescription(p: SecuPrescriptionDto, ecriture: Ecriture) -> impl IntoView {
    let id = p.id;
    let texte = ligne_prescription(&p);
    let justificatif = RwSignal::new(String::new());
    let ouverte = p.levee_le.is_none();
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {ouverte.then(|| view! {
                <div class="fiche-urgence__actions">
                    <ChampTexte id=format!("secu-levee-{id}") libelle="Justificatif (facture, attestation, photo)" valeur=justificatif/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let s = SecuLeveeDto { justificatif: justificatif.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().securite_prescription_lever(id, &s).await?;
                            Ok("Prescription levée.".to_string())
                        })
                    })>"Lever"</Bouton>
                </div>
            })}
        </li>
    }
}

#[component]
fn Danger(ecriture: Ecriture) -> impl IntoView {
    let lieu = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    view! {
        <section aria-labelledby="secu-danger" class="fiche-urgence__actions">
            <h2 id="secu-danger" class="vs-section-titre">"Signaler un danger grave et imminent"</h2>
            <p class="texte-attenue">"En cas de danger immédiat, appliquez d'abord les consignes et appelez les secours. Cette inscription ne remplace pas la procédure d'alerte et de retrait."</p>
            <ChampTexte id="secu-dgi-lieu" libelle="Lieu" valeur=lieu/>
            <ZoneTexte id="secu-dgi-desc" libelle="Ce que vous constatez" valeur=description/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                let s = SecuDgiSaisieDto { lieu: lieu.get_untracked(), description: description.get_untracked() };
                ecriture.lancer(async move {
                    session::client().securite_dgi_signaler(&s).await?;
                    lieu.set(String::new());
                    description.set(String::new());
                    Ok("Danger inscrit au registre, les responsables sont prévenus.".to_string())
                })
            })>"Inscrire"</Bouton>
        </section>
    }
}

#[component]
fn Dangers(ecriture: Ecriture) -> impl IntoView {
    let dgi = LocalResource::new(|| async { session::client().securite_dgi().await });
    view! {
        <section aria-labelledby="secu-dgi" class="fiche-urgence__actions">
            <h2 id="secu-dgi" class="vs-section-titre">"Registre des dangers graves et imminents"</h2>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| dgi.refetch())>"Actualiser"</Bouton>
            {move || match dgi.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des dangers…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dgi.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <p class="texte-attenue">"Aucune inscription."</p> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="voy-liste voy-liste--simple">
                        {l.into_iter().map(|d| {
                            let id = d.id;
                            let mesures = RwSignal::new(d.mesures.clone().unwrap_or_default());
                            let clos = d.clos_le.is_some();
                            let texte = format!(
                                "n° {} · {} · {} · {} · signalé par {}{}",
                                d.numero,
                                d.signale_le.format("%d/%m/%Y"),
                                d.lieu,
                                d.description,
                                d.signale_par_nom,
                                if clos { format!(" · clos · {}", d.mesures.clone().unwrap_or_default()) } else { String::new() }
                            );
                            let suivre = move |clore: bool| {
                                let s = SecuDgiSuiviDto { mesures: mesures.get_untracked(), clore };
                                ecriture.lancer(async move {
                                    session::client().securite_dgi_suivre(id, &s).await?;
                                    dgi.refetch();
                                    Ok("Suivi enregistré.".to_string())
                                })
                            };
                            view! {
                                <li class="voy-ligne">
                                    <span>{texte}</span>
                                    {(!clos).then(|| view! {
                                        <ZoneTexte id=format!("secu-dgi-mesures-{id}") libelle="Mesures prises" valeur=mesures/>
                                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| suivre(false))>"Enregistrer les mesures"</Bouton>
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| suivre(true))>"Clore"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Registre(r: SecuRegistreDto, ecriture: Ecriture) -> impl IntoView {
    let alertes = alertes(&r.tableau);
    let edite = format!("Édité le {}.", date_fr(r.edite_le));
    let actifs: Vec<(String, String)> = r
        .controles
        .iter()
        .filter(|c| c.actif)
        .map(|c| (c.id.to_string(), c.libelle.clone()))
        .collect();
    let mut origines = vec![(String::new(), "Sans origine précise".to_string())];
    origines.extend(r.commissions.iter().map(|c| {
        (
            format!("c:{}", c.id),
            format!("Commission du {}", date_fr(c.passee_le)),
        )
    }));
    origines.extend(
        r.verifications
            .iter()
            .filter(|v| v.resultat != "conforme")
            .map(|v| {
                (
                    format!("v:{}", v.id),
                    format!("{} du {}", v.controle_libelle, date_fr(v.realisee_le)),
                )
            }),
    );
    let entrees = r.entrees.clone();
    let rubriques = RUBRIQUES
        .iter()
        .filter(|(c, _)| *c != "exercice")
        .map(|(code, titre)| {
            let l: Vec<SecuEntreeDto> = entrees.iter().filter(|e| e.rubrique == *code).cloned().collect();
            view! {
                <h3 class="vs-section-titre">{(*titre).to_string()}</h3>
                {if l.is_empty() {
                    view! { <p class="texte-attenue">"Rien d'inscrit."</p> }.into_any()
                } else {
                    view! { <ul class="voy-liste voy-liste--simple">{l.into_iter().map(|e| view! { <Entree e=e ecriture=ecriture/> }).collect_view()}</ul> }.into_any()
                }}
            }
        })
        .collect_view();
    let saisies_exercice: Vec<SecuEntreeDto> = r
        .entrees
        .iter()
        .filter(|e| e.rubrique == "exercice")
        .cloned()
        .collect();
    view! {
        {(!alertes.is_empty()).then(|| view! {
            <ul class="voy-liste voy-liste--simple fiche-urgence__actions" role="status">
                {alertes.into_iter().map(|a| view! { <li class="voy-ligne"><strong>{a}</strong></li> }).collect_view()}
            </ul>
        })}
        <Saisies r=r.tableau.reglage.clone() controles=actifs origines=origines ecriture=ecriture/>
        <section aria-labelledby="secu-registre" class="fiche-urgence">
            <h2 id="secu-registre" class="vs-section-titre">"Registre de sécurité"</h2>
            <p>{edite}</p>
            <div class="fiche-urgence__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| imprimer())>"Imprimer le registre"</Bouton>
            </div>
            {rubriques}
            <h3 class="vs-section-titre">"Vérifications et échéances"</h3>
            <ul class="voy-liste voy-liste--simple">
                {r.controles.iter().map(|c| view! { <li class="voy-ligne">{ligne_controle(c)}</li> }).collect_view()}
            </ul>
            <h3 class="vs-section-titre">"Vérifications réalisées"</h3>
            <ul class="voy-liste voy-liste--simple">
                {r.verifications.iter().map(|v| view! {
                    <li class="voy-ligne">{format!(
                        "{} · {} · {} · {}{}",
                        date_fr(v.realisee_le),
                        v.controle_libelle,
                        v.organisme.clone().unwrap_or_else(|| "organisme non précisé".into()),
                        libelle(&RESULTATS, &v.resultat),
                        v.rapport_ref.as_ref().map(|x| format!(" · rapport {x}")).unwrap_or_default()
                    )}</li>
                }).collect_view()}
            </ul>
            <h3 class="vs-section-titre">"Visites de la commission de sécurité"</h3>
            <ul class="voy-liste voy-liste--simple">
                {r.commissions.iter().map(|c| view! {
                    <li class="voy-ligne">{format!(
                        "{} · {} · avis {}{}",
                        date_fr(c.passee_le),
                        libelle(&VISITES, &c.type_visite),
                        libelle(&AVIS, &c.avis).to_lowercase(),
                        c.pv_ref.as_ref().map(|x| format!(" · PV {x}")).unwrap_or_default()
                    )}</li>
                }).collect_view()}
            </ul>
            <h3 class="vs-section-titre">"Prescriptions"</h3>
            <ul class="voy-liste voy-liste--simple">
                {r.prescriptions.iter().map(|p| view! { <li class="voy-ligne">{ligne_prescription(p)}</li> }).collect_view()}
            </ul>
            <h3 class="vs-section-titre">"Exercices d'évacuation"</h3>
            <ul class="voy-liste voy-liste--simple">
                {r.exercices.iter().map(|e| view! {
                    <li class="voy-ligne">{format!("{} · {}{}", date_fr(e.date), e.libelle, if e.de_nuit { " · de nuit" } else { "" })}</li>
                }).collect_view()}
            </ul>
            <ul class="voy-liste voy-liste--simple fiche-urgence__actions">
                {saisies_exercice.into_iter().map(|e| view! { <Entree e=e ecriture=ecriture/> }).collect_view()}
            </ul>
        </section>
    }
}

#[component]
fn Entree(e: SecuEntreeDto, ecriture: Ecriture) -> impl IntoView {
    let id = e.id;
    let motif = RwSignal::new(String::new());
    let annulee = e.motif_annulation.clone();
    let mut texte = format!("{} · {}", date_fr(e.date), e.libelle);
    for suite in [&e.entreprise, &e.detail].into_iter().flatten() {
        texte.push_str(&format!(" · {suite}"));
    }
    if let Some(m) = &annulee {
        texte.push_str(&format!(" · ANNULÉ : {m}"));
    }
    view! {
        <li class="voy-ligne">
            <span>{texte}</span>
            {annulee.is_none().then(|| view! {
                <details class="fiche-urgence__actions">
                    <summary>"Annuler cette écriture"</summary>
                    <ChampTexte id=format!("secu-annul-{id}") libelle="Motif" valeur=motif/>
                    <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let s = SecuAnnulationDto { motif: motif.get_untracked() };
                        ecriture.lancer(async move {
                            session::client().securite_entree_annuler(id, &s).await?;
                            Ok("Écriture annulée.".to_string())
                        })
                    })>"Annuler"</Bouton>
                </details>
            })}
        </li>
    }
}

/// Formulaires du gestionnaire.
#[component]
fn Saisies(
    r: SecuReglageDto,
    controles: Vec<(String, String)>,
    origines: Vec<(String, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let erreur = RwSignal::new(None::<String>);
    let s = |v: &str| RwSignal::new(v.to_string());
    let premier = controles.first().map(|c| c.0.clone()).unwrap_or_default();

    let (e_rub, e_date, e_nom, e_detail, e_ent) = (s("travaux"), s(""), s(""), s(""), s(""));
    let (c_type, c_nom, c_qui, c_per, c_der) =
        (s("extincteurs"), s(""), s("etablissement"), s(""), s(""));
    let (v_ctl, v_date, v_org, v_res, v_rap) = (s(&premier), s(""), s(""), s("conforme"), s(""));
    let (m_ctl, m_date, m_suivi, m_actif) = (s(&premier), s(""), s(""), s("oui"));
    let (k_date, k_type, k_avis, k_pv) = (s(""), s("periodique"), s("favorable"), s(""));
    let (p_nom, p_qui, p_date, p_orig) = (s(""), s(""), s(""), s(""));
    let (g_cat, g_heb, g_com, g_exe, g_rap) = (
        s(&r.categorie_erp.map(|c| c.to_string()).unwrap_or_default()),
        s(if r.hebergement { "oui" } else { "non" }),
        s(&r.commission_mois.map(|m| m.to_string()).unwrap_or_default()),
        s(&r.exercices_par_an.to_string()),
        s(&r.rappel_jours.to_string()),
    );
    let responsables =
        LocalResource::new(|| async { session::client().securite_responsables().await });
    let tous = LocalResource::new(|| async { session::client().securite_controles().await });

    let categories: Vec<(String, String)> =
        std::iter::once((String::new(), "Non renseignée".to_string()))
            .chain((1..=5).map(|c| (c.to_string(), format!("{c}e catégorie"))))
            .collect();
    let oui_non = options(&[("non", "Non"), ("oui", "Oui")]);
    let suivi_oui_non = options(&[("oui", "Oui"), ("non", "Non, retirer du suivi")]);
    let controles_modif = controles.clone();

    view! {
        <div class="fiche-urgence__actions">
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <details>
                <summary>"Inscrire au registre (travaux, personnel, consignes, exercice)"</summary>
                <Selection id="secu-e-rub" libelle="Rubrique" valeur=e_rub options=options(&RUBRIQUES)/>
                <ChampTexte id="secu-e-date" libelle="Date" valeur=e_date genre="date"/>
                <ChampTexte id="secu-e-nom" libelle="Nature, personne et fonction, ou consigne" valeur=e_nom/>
                <ZoneTexte id="secu-e-detail" libelle="Précisions (formation, déroulé, durée d'évacuation)" valeur=e_detail/>
                <ChampTexte id="secu-e-ent" libelle="Entreprise (travaux)" valeur=e_ent/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_entree(&e_rub.get_untracked(), &e_date.get_untracked(), &e_nom.get_untracked(), &e_detail.get_untracked(), &e_ent.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(x) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().securite_entree_creer(&x).await?;
                            Ok("Inscrit au registre.".to_string())
                        }) }
                    }
                })>"Inscrire"</Bouton>
            </details>
            <details>
                <summary>"Ajouter un équipement à vérifier"</summary>
                <Selection id="secu-c-type" libelle="Type" valeur=c_type options=options(&TYPES)/>
                <ChampTexte id="secu-c-nom" libelle="Équipement et emplacement" valeur=c_nom/>
                <Selection id="secu-c-qui" libelle="Qui commande la vérification" valeur=c_qui options=options(&COMMANDITAIRES)/>
                <ChampTexte id="secu-c-per" libelle="Périodicité en mois (vide : celle du type)" valeur=c_per genre="number"/>
                <ChampTexte id="secu-c-der" libelle="Dernière vérification connue" valeur=c_der genre="date"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_controle(&c_type.get_untracked(), &c_nom.get_untracked(), &c_qui.get_untracked(), &c_per.get_untracked(), &c_der.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(x) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().securite_controle_creer(&x).await?;
                            Ok("Équipement ajouté.".to_string())
                        }) }
                    }
                })>"Ajouter"</Bouton>
            </details>
            <details>
                <summary>"Enregistrer une vérification réalisée"</summary>
                <Selection id="secu-v-ctl" libelle="Équipement" valeur=v_ctl options=controles/>
                <ChampTexte id="secu-v-date" libelle="Réalisée le" valeur=v_date genre="date"/>
                <ChampTexte id="secu-v-org" libelle="Organisme ou technicien" valeur=v_org/>
                <Selection id="secu-v-res" libelle="Résultat" valeur=v_res options=options(&RESULTATS)/>
                <ChampTexte id="secu-v-rap" libelle="Référence du rapport" valeur=v_rap/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let Ok(id) = uuid::Uuid::parse_str(&v_ctl.get_untracked()) else {
                        erreur.set(Some("Choisissez l'équipement.".into()));
                        return;
                    };
                    match composer_verification(&v_date.get_untracked(), &v_org.get_untracked(), &v_res.get_untracked(), &v_rap.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(x) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().securite_verifier(id, &x).await?;
                            Ok("Vérification enregistrée, échéance suivante calculée.".to_string())
                        }) }
                    }
                })>"Enregistrer"</Bouton>
            </details>
            <details>
                <summary>"Commande, relance ou retrait d'un équipement"</summary>
                <Selection id="secu-m-ctl" libelle="Équipement" valeur=m_ctl options=controles_modif/>
                <ChampTexte id="secu-m-suivi" libelle="Action en cours (commande passée, collectivité relancée)" valeur=m_suivi/>
                <ChampTexte id="secu-m-date" libelle="Nouvelle échéance (vide : inchangée)" valeur=m_date genre="date"/>
                <Selection id="secu-m-actif" libelle="Toujours suivi" valeur=m_actif options=suivi_oui_non/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    let choisi = m_ctl.get_untracked();
                    let actuel = tous.get_untracked().and_then(Result::ok).and_then(|l| l.into_iter().find(|c| c.id.to_string() == choisi));
                    let Some(c) = actuel else {
                        erreur.set(Some("Choisissez l'équipement.".into()));
                        return;
                    };
                    let x = SecuControleModifDto {
                        version: c.version,
                        periodicite_mois: c.periodicite_mois,
                        prochaine_le: chrono::NaiveDate::parse_from_str(m_date.get_untracked().trim(), "%Y-%m-%d").unwrap_or(c.prochaine_le),
                        commandee_par: c.commandee_par,
                        suivi: Some(m_suivi.get_untracked()),
                        actif: m_actif.get_untracked() == "oui",
                    };
                    erreur.set(None);
                    ecriture.lancer(async move {
                        session::client().securite_controle_modifier(c.id, &x).await?;
                        Ok("Équipement mis à jour.".to_string())
                    })
                })>"Mettre à jour"</Bouton>
            </details>
            <details>
                <summary>"Visite de la commission de sécurité"</summary>
                <ChampTexte id="secu-k-date" libelle="Date de la visite" valeur=k_date genre="date"/>
                <Selection id="secu-k-type" libelle="Type de visite" valeur=k_type options=options(&VISITES)/>
                <Selection id="secu-k-avis" libelle="Avis" valeur=k_avis options=options(&AVIS)/>
                <ChampTexte id="secu-k-pv" libelle="Référence du procès-verbal" valeur=k_pv/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_commission(&k_date.get_untracked(), &k_type.get_untracked(), &k_avis.get_untracked(), &k_pv.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(x) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().securite_commission_creer(&x).await?;
                            Ok("Visite enregistrée.".to_string())
                        }) }
                    }
                })>"Enregistrer"</Bouton>
            </details>
            <details>
                <summary>"Nouvelle prescription à lever"</summary>
                <ZoneTexte id="secu-p-nom" libelle="Prescription ou observation" valeur=p_nom/>
                {move || {
                    let mut o = vec![(String::new(), "Choisir".to_string())];
                    if let Some(Ok(l)) = responsables.get() {
                        o.extend(l.into_iter().map(|p| (p.user_id.to_string(), p.nom)));
                    }
                    view! { <Selection id="secu-p-qui" libelle="Responsable" valeur=p_qui options=o/> }
                }}
                <ChampTexte id="secu-p-date" libelle="À lever avant le" valeur=p_date genre="date"/>
                <Selection id="secu-p-orig" libelle="Origine" valeur=p_orig options=origines/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_prescription(&p_nom.get_untracked(), &p_qui.get_untracked(), &p_date.get_untracked(), &p_orig.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(x) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().securite_prescription_creer(&x).await?;
                            Ok("Prescription créée.".to_string())
                        }) }
                    }
                })>"Créer"</Bouton>
            </details>
            <details>
                <summary>"Réglages de l'établissement"</summary>
                <Selection id="secu-g-cat" libelle="Catégorie de l'établissement recevant du public" valeur=g_cat options=categories/>
                <Selection id="secu-g-heb" libelle="Locaux à sommeil (internat)" valeur=g_heb options=oui_non/>
                <ChampTexte id="secu-g-com" libelle="Visites de la commission, en mois (vide : selon la catégorie)" valeur=g_com genre="number"/>
                <ChampTexte id="secu-g-exe" libelle="Exercices d'évacuation par an" valeur=g_exe genre="number"/>
                <ChampTexte id="secu-g-rap" libelle="Rappeler les échéances avant (jours)" valeur=g_rap genre="number"/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match composer_reglage(&g_cat.get_untracked(), &g_heb.get_untracked(), &g_com.get_untracked(), &g_exe.get_untracked(), &g_rap.get_untracked()) {
                        Err(m) => erreur.set(Some(m)),
                        Ok(x) => { erreur.set(None); ecriture.lancer(async move {
                            session::client().securite_regler(&x).await?;
                            Ok("Réglages enregistrés.".to_string())
                        }) }
                    }
                })>"Enregistrer"</Bouton>
            </details>
        </div>
    }
}
