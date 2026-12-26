//! Vigilance de la discipline (socle 13, lot D10a) : tableau de bord, alertes de vigilance, élèves suivis et règles.
//!
//! | Écran | Adresse | Qui |
//! |---|---|---|
//! | Vigilance (4 sections) | `/web/discipline/vigilance` | tableau : `discipline.incidents.traiter` ; alertes : `discipline.alertes.lire` ; suivis : `discipline.observer` ; règles : `discipline.parametrer` |
//!
//! Règles d'écran : une règle de vigilance est lisible (« 3 punitions en 15 jours ») et n'a qu'un effet, une alerte à
//! un adulte avec **ses raisons** ; jamais une sanction, un score ni un classement (R-DS14), et jamais visible de la
//! famille ni de l'élève. Les seuils, les raisons, la clôture admise et les droits sont décidés par le serveur ; l'écran
//! affiche son refus tel quel. Les faits comptés ne sont lus qu'à la demande (la lecture est journalisée) et sans
//! texte. Les noms d'élèves viennent des libellés du personnel, jamais d'un identifiant.

use ent_types::discipline_d10::{
    AlerteVigilanceDto, EleveSuiviDto, RegleVigilanceDto, TableauDeBordDto, CLOTURES, SENSIBILITES,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, Dialogue, EnTetePage, EtatVide, LienBouton, Niveau,
    OptionSegment, Segmente, Selection, Squelette, Statistique, TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use super::modele_d10::{
    aide_suivi, corps_regle, identifiants_distincts, jours_restants, jours_suivi, libelle_cloture,
    libelle_etat_alerte, libelle_fait, libelle_indicateur, libelle_sensibilite, lien_eleve,
    lien_synthese, options, peut_clore, peut_prendre_en_charge, phrase_suivi, sections_vigilance,
    ton_etat_alerte, NomsEleves, AVERTISSEMENT_ALERTE,
};
use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{aujourdhui, date_heure_paris, date_longue};

fn ton(code: &str) -> TonEtat {
    match ton_etat_alerte(code) {
        "ok" => TonEtat::Ok,
        "info" => TonEtat::Info,
        "avertissement" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Noms des élèves par **un seul** appel de libellés (personnel). Un échec n'est pas une erreur d'écran : l'écran
/// affiche « Élève ».
pub async fn charger_noms_eleves(ids: Vec<Uuid>) -> NomsEleves {
    let mut noms = NomsEleves::default();
    let ids = identifiants_distincts(ids);
    if ids.is_empty() {
        return noms;
    }
    if let Ok(libelles) = session::client().messagerie_libelles_eleves(&ids).await {
        for l in libelles {
            noms.poser(l.id, l.label);
        }
    }
    noms
}

// ═══════════════════════════════════ Page ═══════════════════════════════════

#[component]
pub fn PageVigilance() -> impl IntoView {
    let moteur = use_droits_moteur();
    let section = RwSignal::new("tableau".to_string());
    let offertes = Memo::new(move |_| {
        let m = moteur.get();
        sections_vigilance(|a| m.a(a))
    });
    // La section choisie suit les droits : si elle n'est pas offerte, on retombe sur la première qui l'est.
    Effect::new(move |_| {
        let o = offertes.get();
        let choisie = section.get_untracked();
        if let Some((premiere, _)) = o.first() {
            if !o.iter().any(|(c, _)| *c == choisie) {
                section.set((*premiere).to_string());
            }
        }
    });
    view! {
        <Title text="Vigilance"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Vigilance".to_string()
            sous_titre="Des règles lisibles qui préviennent un adulte, avec leurs raisons. Jamais une sanction, jamais un score.".to_string()
        >
            <LienBouton href="/web/discipline" variante=Variante::Secondaire>"Incidents à traiter"</LienBouton>
        </EnTetePage>
        {move || {
            let o = offertes.get();
            if o.is_empty() {
                view! { <Squelette lignes=3 libelle="Chargement de la vigilance…"/> }.into_any()
            } else {
                let opts: Vec<OptionSegment> = o.iter().map(|(c, l)| OptionSegment::new(*c, *l)).collect();
                view! {
                    <Segmente nom="dis-vig-section" legende="Section" options=opts valeur=section/>
                    {move || {
                        let choisie = section.get();
                        match choisie.as_str() {
                            "alertes" if offertes.get().iter().any(|(c, _)| *c == "alertes") => view! { <SectionAlertes/> }.into_any(),
                            "suivis" if offertes.get().iter().any(|(c, _)| *c == "suivis") => view! { <SectionSuivis/> }.into_any(),
                            "regles" if offertes.get().iter().any(|(c, _)| *c == "regles") => view! { <SectionRegles/> }.into_any(),
                            "tableau" if offertes.get().iter().any(|(c, _)| *c == "tableau") => view! { <SectionTableau/> }.into_any(),
                            _ => view! { <Squelette lignes=2 libelle="Chargement de la section…"/> }.into_any(),
                        }
                    }}
                }.into_any()
            }
        }}
    }
}

// ═══════════════════════════════ Tableau de bord ═══════════════════════════════

#[component]
fn SectionTableau() -> impl IntoView {
    let tableau =
        LocalResource::new(|| async { session::client().vigilance_tableau_de_bord().await });
    view! {
        <h2 class="dis-titre-section">"Tableau de bord du jour"</h2>
        {move || match tableau.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement du tableau de bord…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| tableau.refetch())/>
            }.into_any(),
            Some(Ok(t)) => view! { <TuilesTableau t=t/> }.into_any(),
        }}
    }
}

#[component]
fn TuilesTableau(t: TableauDeBordDto) -> impl IntoView {
    let ton_graves = if t.incidents_graves_a_traiter > 0 {
        TonEtat::Mal
    } else {
        TonEtat::Neutre
    };
    let ton_traiter = if t.incidents_a_traiter > 0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Neutre
    };
    let alertes = t.alertes_ouvertes;
    let rappels = t.rappels_faits_etablissement;
    let ton_alertes = if alertes.unwrap_or(0) > 0 {
        TonEtat::Avertissement
    } else {
        TonEtat::Neutre
    };
    let ton_rappels = if rappels.unwrap_or(0) > 0 {
        TonEtat::Mal
    } else {
        TonEtat::Neutre
    };
    view! {
        <p class="texte-attenue">{format!("Situation du {}.", date_longue(t.jour))}</p>
        <div class="dis-stats">
            <Statistique libelle="Incidents du jour" valeur=t.incidents_du_jour.to_string()/>
            <Statistique libelle="Incidents à traiter" valeur=t.incidents_a_traiter.to_string() ton=ton_traiter/>
            <Statistique libelle="Dont graves" valeur=t.incidents_graves_a_traiter.to_string() ton=ton_graves/>
            <Statistique libelle="Exclusions de cours du jour" valeur=t.exclusions_cours_du_jour.to_string()/>
            <Statistique libelle="Retenues du jour" valeur=t.retenues_du_jour.to_string()/>
            <Statistique libelle="Élèves attendus en retenue" valeur=t.eleves_en_retenue_du_jour.to_string()/>
            <Statistique libelle="Procédures à échéance (7 jours)" valeur=t.procedures_a_echeance.to_string()/>
            <Statistique libelle="Suivis à bilan (14 jours)" valeur=t.suivis_a_bilan.to_string()/>
            <Statistique libelle="Mesures à bilan (14 jours)" valeur=t.mesures_a_bilan.to_string()/>
            {alertes.map(|n| view! { <Statistique libelle="Alertes de vigilance ouvertes" valeur=n.to_string() ton=ton_alertes/> })}
            {rappels.map(|n| view! { <Statistique libelle="Rappels « Faits établissement »" valeur=n.to_string() ton=ton_rappels/> })}
        </div>
        <div class="dis-actions">
            <LienBouton href="/web/discipline" variante=Variante::Secondaire>"Incidents à traiter"</LienBouton>
            <LienBouton href="/web/discipline/procedures" variante=Variante::Secondaire>"Procédures"</LienBouton>
            <LienBouton href="/web/discipline/retenues" variante=Variante::Secondaire>"Retenues"</LienBouton>
        </div>
    }
}

// ═══════════════════════════════════ Alertes ═══════════════════════════════════

type Alertes = Result<(Vec<AlerteVigilanceDto>, NomsEleves), ApiError>;

#[component]
fn SectionAlertes() -> impl IntoView {
    let closes = RwSignal::new(false);
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        let closes = closes.get();
        async move {
            let alertes = session::client().vigilance_alertes(closes).await?;
            let noms = charger_noms_eleves(alertes.iter().map(|a| a.eleve_id).collect()).await;
            Alertes::Ok((alertes, noms))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    view! {
        <h2 class="dis-titre-section">"Alertes de vigilance"</h2>
        <Alerte niveau=Niveau::Info titre=AVERTISSEMENT_ALERTE.to_string()/>
        <RetourEcriture ecriture=ecriture/>
        <Case id="vig-closes" libelle="Voir aussi les alertes closes" coche=closes/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des alertes…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok((l, _))) if l.is_empty() => view! {
                <EtatVide titre="Aucune alerte" message="Aucune règle de vigilance n'a relevé de situation à regarder."/>
            }.into_any(),
            Some(Ok((l, noms))) => view! {
                <ul class="dis-personnes">
                    {l.into_iter().map(|a| {
                        let nom = noms.nom(a.eleve_id);
                        view! { <LigneAlerte a=a nom=nom ecriture=ecriture/> }
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneAlerte(a: AlerteVigilanceDto, nom: String, ecriture: Ecriture) -> impl IntoView {
    let id = a.id;
    let etat = a.etat.clone();
    let faits_ouverts = RwSignal::new(false);
    let cloture_ouverte = RwSignal::new(false);
    let suite = RwSignal::new(String::new());
    let confirmer = move |_| {
        let choix = suite.get();
        if !CLOTURES.iter().any(|(c, _)| *c == choix) {
            ecriture
                .erreur
                .set(Some("Choisissez la suite donnée à l'alerte.".to_string()));
            return;
        }
        cloture_ouverte.set(false);
        ecriture.lancer(async move {
            session::client()
                .vigilance_clore(id, &choix)
                .await
                .map(|_| "Alerte close.".to_string())
        });
    };
    let prendre = move |_| {
        ecriture.lancer(async move {
            session::client()
                .vigilance_prendre_en_charge(id)
                .await
                .map(|_| "Alerte prise en charge.".to_string())
        });
    };
    let mut choix = vec![(String::new(), "Choisir la suite…".to_string())];
    choix.extend(options(&CLOTURES));
    let regle = if a.regle.is_empty() {
        libelle_indicateur(&a.indicateur)
    } else {
        a.regle.clone()
    };
    let cloture = a.cloture.as_deref().map(libelle_cloture);
    let prise_en_charge = peut_prendre_en_charge(&etat);
    let cloturable = peut_clore(&etat);
    view! {
        <li class="dis-personne">
            <p>
                <strong><a href=lien_eleve(a.eleve_id)>{nom.clone()}</a></strong>" "
                <Badge libelle=libelle_etat_alerte(&etat) ton=ton(&etat)/>
            </p>
            <p>{regle}</p>
            <p class="dis-texte">{a.raisons.clone()}</p>
            <p><a href=lien_synthese(a.eleve_id)>"Synthèse pour le conseil de classe"</a></p>
            <p class="texte-attenue">{format!("Constatée le {}", date_longue(a.constatee_le))}</p>
            {a.pris_en_charge_le.map(|le| view! { <p class="texte-attenue">{format!("Prise en charge le {}", date_heure_paris(le))}</p> })}
            {cloture.map(|c| view! { <p>"Suite donnée : "{c}</p> })}
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| faits_ouverts.update(|o| *o = !*o))>
                    "Voir les faits comptés"
                </Bouton>
                {prise_en_charge.then(|| view! {
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(prendre)>"Prendre en charge"</Bouton>
                })}
                {cloturable.then(|| view! {
                    <Bouton variante=Variante::Primaire on_click=Callback::new(move |_| cloture_ouverte.set(true))>"Clore"</Bouton>
                })}
            </div>
            {move || faits_ouverts.get().then(|| view! { <FaitsAlerte id=id/> })}
            <Dialogue ouvert=cloture_ouverte titre=format!("Clore l'alerte : {nom}") id=format!("vig-clore-{id}")>
                <p>"La suite est choisie dans une liste : aucun texte sur l'élève n'est saisi."</p>
                <Selection id=format!("vig-suite-{id}") libelle="Suite donnée".to_string() valeur=suite options=choix requis=true/>
                <div class="ui-dialogue__actions">
                    <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| cloture_ouverte.set(false))>"Retour"</Bouton>
                    <Bouton variante=Variante::Primaire on_click=Callback::new(confirmer)>"Clore l'alerte"</Bouton>
                </div>
            </Dialogue>
        </li>
    }
}

#[component]
fn FaitsAlerte(id: Uuid) -> impl IntoView {
    let detail =
        LocalResource::new(move || async move { session::client().vigilance_alerte(id).await });
    view! {
        {move || match detail.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement des faits comptés…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| detail.refetch())/>
            }.into_any(),
            Some(Ok(d)) => view! {
                <p class="texte-attenue">"Natures et dates seulement, jamais le texte. Cette lecture est enregistrée."</p>
                <ul>
                    {d.faits.into_iter().map(|f| view! {
                        <li>{format!("{} · {}", libelle_fait(&f.objet_type), date_longue(f.fait_le))}</li>
                    }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

// ═══════════════════════════════ Élèves suivis ═══════════════════════════════

type Suivis = Result<(Vec<EleveSuiviDto>, NomsEleves), ApiError>;

#[component]
fn SectionSuivis() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let liste = LocalResource::new(move || {
        let _ = version.get();
        async move {
            let suivis = session::client().vigilance_eleves_suivis().await?;
            let noms = charger_noms_eleves(suivis.iter().map(|s| s.eleve_id).collect()).await;
            Suivis::Ok((suivis, noms))
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let duree = RwSignal::new(String::new());
    let suivre = Callback::new(move |(eleve, nom): (Uuid, String)| {
        match jours_suivi(&duree.get_untracked()) {
            Ok(jours) => ecriture.lancer(async move {
                session::client()
                    .vigilance_suivre(eleve, jours)
                    .await
                    .map(|_| format!("Vous suivez maintenant {nom}."))
            }),
            Err(m) => ecriture.erreur.set(Some(m.to_string())),
        }
    });
    view! {
        <h2 class="dis-titre-section">"Élèves que je suis"</h2>
        <p class="texte-attenue">
            "Suivre un élève que vous observez vous prévient de ses nouvelles punitions et de ses incidents. \
             Vous seul voyez ce suivi, vous pouvez l'arrêter quand vous voulez."
        </p>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des élèves suivis…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/>
            }.into_any(),
            Some(Ok((l, _))) if l.is_empty() => view! {
                <EtatVide titre="Aucun élève suivi" message="Vous ne suivez aucun élève en ce moment."/>
            }.into_any(),
            Some(Ok((l, noms))) => {
                let auj = aujourdhui();
                view! {
                    <ul class="dis-personnes">
                        {l.into_iter().map(|s| {
                            let nom = noms.nom(s.eleve_id);
                            let reste = jours_restants(s.fin, auj);
                            view! { <LigneSuivi s=s nom=nom reste=reste ecriture=ecriture/> }
                        }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <h3 class="dis-titre-section">"Suivre un élève"</h3>
        <ChampTexte id="vig-duree" libelle="Durée du suivi, en jours".to_string() valeur=duree genre="number"
            aide=aide_suivi() inputmode="numeric".to_string()/>
        <RechercheEleve id="vig-eleve".to_string() libelle="Chercher un élève (nom ou prénom)".to_string()
            action="Suivre l'élève".to_string() on_choisir=suivre/>
    }
}

#[component]
fn LigneSuivi(s: EleveSuiviDto, nom: String, reste: i64, ecriture: Ecriture) -> impl IntoView {
    let id = s.id;
    let arreter = move |_| {
        ecriture.lancer(async move {
            session::client()
                .vigilance_arreter_suivi(id)
                .await
                .map(|_| "Suivi arrêté.".to_string())
        });
    };
    let libelle_arret = format!("Arrêter le suivi de {nom}");
    view! {
        <li class="dis-personne">
            <p><strong><a href=lien_eleve(s.eleve_id)>{nom}</a></strong></p>
            <p>{phrase_suivi(s.punitions, s.incidents, s.dernier_fait_le)}</p>
            <p><a href=lien_synthese(s.eleve_id)>"Synthèse pour le conseil de classe"</a></p>
            <p class="texte-attenue">
                {format!("Du {} au {} ({} jour(s) restant(s)).", date_longue(s.debut), date_longue(s.fin), reste)}
            </p>
            <div class="dis-actions">
                <Bouton variante=Variante::Secondaire libelle_accessible=libelle_arret on_click=Callback::new(arreter)>
                    "Arrêter le suivi"
                </Bouton>
            </div>
        </li>
    }
}

// ═══════════════════════════════════ Règles ═══════════════════════════════════

#[component]
fn SectionRegles() -> impl IntoView {
    let version = RwSignal::new(0u32);
    let regles = LocalResource::new(move || {
        let _ = version.get();
        async { session::client().vigilance_regles().await }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| version.update(|v| *v += 1)));
    let sensibilite = RwSignal::new("normale".to_string());
    let confirmation = RwSignal::new(false);
    let appliquer = move |_| {
        let choix = sensibilite.get();
        confirmation.set(false);
        ecriture.lancer(async move {
            session::client()
                .vigilance_sensibilite(&choix)
                .await
                .map(|_| format!("Sensibilité « {} » appliquée.", libelle_sensibilite(&choix)))
        });
    };
    let evaluer = move |_| {
        ecriture.lancer(async move {
            session::client()
                .vigilance_evaluer()
                .await
                .map(|e| match e.alertes_creees {
                    0 => "Évaluation faite : aucune nouvelle alerte.".to_string(),
                    1 => "Évaluation faite : 1 nouvelle alerte.".to_string(),
                    n => format!("Évaluation faite : {n} nouvelles alertes."),
                })
        });
    };
    view! {
        <h2 class="dis-titre-section">"Règles de vigilance"</h2>
        <p class="texte-attenue">
            "Cinq indicateurs, aucun ne lit les notes ni les moyennes. Une règle compte des faits dans une fenêtre de \
             jours glissante ; au seuil, un adulte est prévenu, avec ses raisons. L'évaluation tourne toutes les heures."
        </p>
        <RetourEcriture ecriture=ecriture/>
        {move || match regles.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des règles…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| regles.refetch())/>
            }.into_any(),
            Some(Ok(l)) => {
                let toutes_inactives = l.iter().all(|r| !r.actif);
                view! {
                    {toutes_inactives.then(|| view! {
                        <Alerte niveau=Niveau::Avertissement titre="Aucune règle n'est active : aucune alerte ne sera créée.".to_string()>
                            "Choisissez une sensibilité ci-dessous, ou réglez une règle. Rien n'est actif tant que la vie scolaire ou la direction ne l'a pas décidé."
                        </Alerte>
                    })}
                    <ul class="dis-personnes">
                        {l.into_iter().map(|r| view! { <LigneRegle r=r ecriture=ecriture/> }).collect_view()}
                    </ul>
                }.into_any()
            }
        }}
        <h3 class="dis-titre-section">"Réglage d'ensemble"</h3>
        <Selection id="vig-sensibilite" libelle="Sensibilité".to_string() valeur=sensibilite options=options(&SENSIBILITES)
            aide="Normale : 3 punitions en 15 jours, 2 exclusions de cours en 30, 5 observations négatives en 30, 2 retenues manquées en 30, 3 incidents en 30. Haute abaisse chaque seuil d'un, basse le relève d'un.".to_string()/>
        <div class="dis-actions">
            <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmation.set(true))>"Appliquer la sensibilité"</Bouton>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(evaluer)>"Lancer l'évaluation maintenant"</Bouton>
        </div>
        <Dialogue ouvert=confirmation titre="Appliquer cette sensibilité".to_string() id="vig-sensibilite-dialogue".to_string()>
            <p>"Le seuil et la fenêtre de chacune des cinq règles sont remplacés par ce préréglage, et les règles sont activées. Les réglages faits à la main sont écrasés."</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmation.set(false))>"Retour"</Bouton>
                <Bouton variante=Variante::Primaire on_click=Callback::new(appliquer)>"Appliquer"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn LigneRegle(r: RegleVigilanceDto, ecriture: Ecriture) -> impl IntoView {
    let indicateur = r.indicateur.clone();
    let seuil = RwSignal::new(r.seuil.to_string());
    let fenetre = RwSignal::new(r.fenetre_jours.to_string());
    let actif = RwSignal::new(r.actif);
    let code = indicateur.clone();
    let enregistrer = move |_| match corps_regle(&code, &seuil.get(), &fenetre.get(), actif.get()) {
        Ok(corps) => ecriture.lancer(async move {
            session::client()
                .vigilance_regler(&corps)
                .await
                .map(|r| format!("Règle enregistrée : {}.", r.libelle))
        }),
        Err(m) => ecriture.erreur.set(Some(m.to_string())),
    };
    let sensibilite = r.sensibilite.as_deref().map(libelle_sensibilite);
    let titre = libelle_indicateur(&indicateur);
    let phrase = if r.libelle.is_empty() {
        titre.clone()
    } else {
        r.libelle.clone()
    };
    let etat = if r.actif {
        ("Active", TonEtat::Ok)
    } else {
        ("Inactive", TonEtat::Neutre)
    };
    let libelle_enregistrer = format!("Enregistrer la règle : {titre}");
    view! {
        <li class="dis-personne">
            <p><strong>{titre}</strong>" "<Badge libelle=etat.0 ton=etat.1/></p>
            <p>{phrase}</p>
            {sensibilite.map(|s| view! { <p class="texte-attenue">{format!("Dernier réglage d'ensemble : {s}.")}</p> })}
            <div class="dis-ligne">
                <ChampTexte id=format!("vig-seuil-{indicateur}") libelle="Seuil (2 à 20 faits)".to_string() valeur=seuil genre="number"
                    inputmode="numeric".to_string()/>
                <ChampTexte id=format!("vig-fenetre-{indicateur}") libelle="Fenêtre (7 à 120 jours)".to_string() valeur=fenetre genre="number"
                    inputmode="numeric".to_string()/>
            </div>
            <Case id=format!("vig-actif-{indicateur}") libelle="Règle active" coche=actif/>
            <div class="dis-actions">
                <Bouton variante=Variante::Primaire libelle_accessible=libelle_enregistrer on_click=Callback::new(enregistrer)>"Enregistrer"</Bouton>
            </div>
        </li>
    }
}
