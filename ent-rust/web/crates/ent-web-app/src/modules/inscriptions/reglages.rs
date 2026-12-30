//! `/web/inscriptions/reglages` : offres et places, prolongation des échéances, fermetures du
//! secrétariat et droits ouverts par type de lien (socle 3, lot I14). Le serveur revérifie tout.

use ent_web_api::types_inscriptions::{
    FermetureBody, OffreBody, OffreOccupationDto, ParametreLienDto, ProlongationBody,
};
use ent_web_api::ApiError;
use ent_web_ui::{
    use_notifications, AccesRefuse, Alerte, Bouton, Case, ChampTexte, Dialogue, EnTetePage,
    EtatVide, LienBouton, Niveau, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos::task::spawn_local;
use leptos_meta::Title;
use uuid::Uuid;

use super::message_echec;
use super::modele::{capacite_saisie, libelle_lien, libelle_places, libelle_regime, REGIMES};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub fn PageReglagesInscriptions() -> impl IntoView {
    let campagnes =
        LocalResource::new(|| async { session::client().campagnes_inscription().await });
    let recharger = Callback::new(move |_| campagnes.refetch());
    view! {
        <Title text="Offres et réglages des inscriptions"/>
        <EnTetePage titre="Offres et réglages" sous_titre="Places, échéances, fermetures du secrétariat et droits des responsables".to_string()>
            <LienBouton href="/web/inscriptions" variante=Variante::Secondaire>"Campagnes et dossiers"</LienBouton>
        </EnTetePage>
        {move || match campagnes.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(ApiError::Interdit(_))) => view! {
                <AccesRefuse message="Les réglages des inscriptions sont réservés aux personnes qui les gèrent."/>
            }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) => {
                let choix: Vec<(String, String)> = std::iter::once((String::new(), "Choisir une campagne".to_string()))
                    .chain(l.iter().map(|c| (c.id.to_string(), format!("{} ({})", c.libelle, c.annee_cible))))
                    .collect();
                let choisie = RwSignal::new(String::new());
                view! {
                    <section class="pile carte" aria-labelledby="ins-offres">
                        <h2 id="ins-offres">"Offres et places"</h2>
                        <Selection id="ins-reg-campagne" libelle="Campagne" valeur=choisie options=choix/>
                        {move || choisie.get().parse::<Uuid>().ok().map(|id| view! {
                            <Offres campagne_id=id/>
                            <Prolongation campagne_id=id/>
                            <super::regles_pieces::ReglesPieces campagne_id=id/>
                        })}
                    </section>
                }.into_any()
            }
        }}
        <Fermetures/>
        <Liens/>
    }
}

#[component]
fn Offres(campagne_id: Uuid) -> impl IntoView {
    let offres =
        LocalResource::new(
            move || async move { session::client().offres_campagne(campagne_id).await },
        );
    let recharger = Callback::new(move |_| offres.refetch());
    view! {
        {move || match offres.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement des offres…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! {
                <EtatVide titre="Aucune offre" message="Ajoutez ci-dessous un niveau, avec son régime et sa capacité."/>
            }.into_any(),
            Some(Ok(l)) => view! { <TableOffres offres=l recharger=recharger/> }.into_any(),
        }}
        <NouvelleOffre campagne_id=campagne_id recharger=recharger/>
    }
}

/// Corps d'une offre existante : la clé (niveau, parcours, régime) et les unités sont reprises.
fn corps_offre(o: &OffreOccupationDto) -> OffreBody {
    OffreBody {
        niveau_code: o.niveau_code.clone(),
        parcours_code: o.parcours_code.clone(),
        regime: o.regime.clone(),
        libelle_public: o.libelle_public.clone(),
        capacite: o.capacite,
        places_reservees_reinscription: Some(o.places_reservees_reinscription),
        ouverte_candidature: Some(o.ouverte_candidature),
        conditions_acces: o.conditions_acces.clone(),
        motif: None,
        unites: o.unites.clone(),
    }
}

#[component]
fn TableOffres(offres: Vec<OffreOccupationDto>, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let ouvert = RwSignal::new(false);
    let retrait = RwSignal::new(false);
    let cible = StoredValue::new(None::<OffreOccupationDto>);
    let nom = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let capacite = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let reserve = RwSignal::new(true);
    let candidature = RwSignal::new(true);
    let erreur = RwSignal::new(None::<String>);
    let enregistrer = Callback::new(move |_| {
        let Some(o) = cible.get_value() else { return };
        let cap = match capacite_saisie(&capacite.get_untracked()) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        let mut b = corps_offre(&o);
        b.libelle_public = libelle.get_untracked();
        b.capacite = cap;
        b.places_reservees_reinscription = Some(reserve.get_untracked());
        b.ouverte_candidature = Some(candidature.get_untracked());
        let m = motif.get_untracked();
        b.motif = (!m.trim().is_empty()).then_some(m);
        spawn_local(async move {
            match session::client().modifier_offre(o.id, &b).await {
                Ok(_) => {
                    ouvert.set(false);
                    notifications.succes("Offre enregistrée.");
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let retirer = Callback::new(move |_| {
        let Some(o) = cible.get_value() else { return };
        retrait.set(false);
        spawn_local(async move {
            match session::client().archiver_offre(o.id).await {
                Ok(()) => {
                    notifications.succes("Offre retirée.");
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    });
    view! {
        <table class="tableau"><caption class="ui-sr">"Offres de la campagne et occupation des places"</caption>
            <thead><tr>
                <th scope="col">"Offre"</th><th scope="col">"Niveau"</th><th scope="col">"Régime"</th>
                <th scope="col">"Places"</th><th scope="col">"Demandes"</th><th scope="col">"Admis"</th>
                <th scope="col">"Confirmés et validés"</th><th scope="col">"Attente"</th><th scope="col">"Actions"</th>
            </tr></thead>
            <tbody>
                {offres.into_iter().map(|o| {
                    let pour_modifier = o.clone();
                    let modifier = Callback::new(move |_| {
                        let o = pour_modifier.clone();
                        libelle.set(o.libelle_public.clone());
                        capacite.set(o.capacite.map(|c| c.to_string()).unwrap_or_default());
                        reserve.set(o.places_reservees_reinscription);
                        candidature.set(o.ouverte_candidature);
                        motif.set(String::new());
                        erreur.set(None);
                        nom.set(o.libelle_public.clone());
                        cible.set_value(Some(o));
                        ouvert.set(true);
                    });
                    let pour_retirer = o.clone();
                    let demander_retrait = Callback::new(move |_| {
                        nom.set(pour_retirer.libelle_public.clone());
                        cible.set_value(Some(pour_retirer.clone()));
                        retrait.set(true);
                    });
                    view! {
                        <tr>
                            <th scope="row">{o.libelle_public.clone()}{(!o.ouverte_candidature).then_some(" (fermée aux candidatures)")}</th>
                            <td>{o.niveau_code.clone()}</td>
                            <td>{o.regime.as_deref().map(libelle_regime).unwrap_or("Tous")}</td>
                            <td>{libelle_places(o.capacite, o.disponibles)}</td>
                            <td>{o.demandes}</td>
                            <td>{o.proposees}</td>
                            <td>{o.confirmees + o.validees}</td>
                            <td>{o.liste_attente}</td>
                            <td>
                                <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=modifier>"Modifier"</Bouton>
                                <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=demander_retrait>"Retirer"</Bouton>
                            </td>
                        </tr>
                    }
                }).collect_view()}
            </tbody>
        </table>
        <Dialogue ouvert=ouvert titre="Modifier l'offre" id="ins-offre-modifier">
            <p>{move || nom.get()}</p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id="ins-off-libelle" libelle="Libellé montré aux familles" valeur=libelle/>
            <ChampTexte id="ins-off-capacite" libelle="Capacité (vide : sans limite)" valeur=capacite inputmode="numeric"/>
            <ChampTexte id="ins-off-motif" libelle="Motif du changement de capacité" valeur=motif/>
            <Case id="ins-off-reserve" libelle="Garder les places des réinscrits" coche=reserve/>
            <Case id="ins-off-candidature" libelle="Ouverte aux candidatures" coche=candidature/>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=enregistrer>"Enregistrer"</Bouton>
            </div>
        </Dialogue>
        <Dialogue ouvert=retrait titre="Retirer l'offre" id="ins-offre-retirer">
            <p>{move || format!("Retirer « {} » ? Une offre à laquelle se rattachent des vœux ne peut pas l'être.", nom.get())}</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| retrait.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=retirer>"Retirer l'offre"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn NouvelleOffre(campagne_id: Uuid, recharger: Callback<()>) -> impl IntoView {
    let notifications = use_notifications();
    let niveau = RwSignal::new(String::new());
    let parcours = RwSignal::new(String::new());
    let regime = RwSignal::new(String::new());
    let libelle = RwSignal::new(String::new());
    let capacite = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let regimes: Vec<(String, String)> =
        std::iter::once((String::new(), "Tous les régimes".to_string()))
            .chain(
                REGIMES
                    .iter()
                    .map(|r| (r.to_string(), libelle_regime(r).to_string())),
            )
            .collect();
    let creer = move || {
        let cap = match capacite_saisie(&capacite.get_untracked()) {
            Ok(c) => c,
            Err(m) => return erreur.set(Some(m)),
        };
        let code = niveau.get_untracked().trim().to_string();
        if code.is_empty() || libelle.get_untracked().trim().is_empty() {
            return erreur.set(Some("Indiquez le niveau et le libellé.".into()));
        }
        let p = parcours.get_untracked().trim().to_string();
        let r = regime.get_untracked();
        let b = OffreBody {
            niveau_code: code,
            parcours_code: (!p.is_empty()).then_some(p),
            regime: (!r.is_empty()).then_some(r),
            libelle_public: libelle.get_untracked(),
            capacite: cap,
            places_reservees_reinscription: None,
            ouverte_candidature: None,
            conditions_acces: None,
            motif: None,
            unites: Vec::new(),
        };
        erreur.set(None);
        spawn_local(async move {
            match session::client().creer_offre(campagne_id, &b).await {
                Ok(_) => {
                    notifications.succes("Offre ajoutée.");
                    libelle.set(String::new());
                    capacite.set(String::new());
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    };
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); creer(); }>
            <h3>"Ajouter une offre"</h3>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <ChampTexte id="ins-new-niveau" libelle="Code du niveau (6EME, 2NDE…)" valeur=niveau requis=true/>
            <ChampTexte id="ins-new-parcours" libelle="Parcours (facultatif : bilangue, section…)" valeur=parcours/>
            <Selection id="ins-new-regime" libelle="Régime" valeur=regime options=regimes/>
            <ChampTexte id="ins-new-libelle" libelle="Libellé montré aux familles" valeur=libelle requis=true/>
            <ChampTexte id="ins-new-capacite" libelle="Capacité (vide : sans limite)" valeur=capacite inputmode="numeric"/>
            <Bouton variante=Variante::Secondaire soumettre=true>"Ajouter l'offre"</Bouton>
        </form>
    }
}

#[component]
fn Prolongation(campagne_id: Uuid) -> impl IntoView {
    let notifications = use_notifications();
    let objet = RwSignal::new("date_limite_famille".to_string());
    let date = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let confirmer = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let demander = move || {
        if date.get_untracked().parse::<chrono::NaiveDate>().is_err() {
            return erreur.set(Some("Choisissez la nouvelle date.".into()));
        }
        if motif.get_untracked().trim().chars().count() < 3 {
            return erreur.set(Some("Indiquez le motif, lu par les familles.".into()));
        }
        erreur.set(None);
        confirmer.set(true);
    };
    let appliquer = Callback::new(move |_| {
        let Ok(nouvelle_date) = date.get_untracked().parse() else {
            return;
        };
        confirmer.set(false);
        let b = ProlongationBody {
            objet: objet.get_untracked(),
            nouvelle_date,
            motif_public: motif.get_untracked(),
            dossiers: Vec::new(),
        };
        spawn_local(async move {
            match session::client().prolonger_echeance(campagne_id, &b).await {
                Ok(p) => {
                    notifications.succes(format!(
                        "Échéance prolongée : {} dossier(s), {} famille(s) prévenue(s).",
                        p.nb_dossiers, p.familles_prevenues
                    ));
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    });
    let options = vec![
        (
            "date_limite_famille".to_string(),
            "Date limite de réponse des familles".to_string(),
        ),
        ("cloture".to_string(), "Clôture des dépôts".to_string()),
        (
            "echeance_dossiers".to_string(),
            "Échéance des dossiers ouverts".to_string(),
        ),
    ];
    view! {
        <form class="pile" on:submit=move |ev| { ev.prevent_default(); demander(); }>
            <h3>"Prolonger une échéance"</h3>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Selection id="ins-pro-objet" libelle="Échéance" valeur=objet options=options/>
            <ChampTexte id="ins-pro-date" libelle="Nouvelle date" genre="date" valeur=date/>
            <ChampTexte id="ins-pro-motif" libelle="Motif communiqué aux familles" valeur=motif/>
            <Bouton variante=Variante::Secondaire soumettre=true>"Prolonger…"</Bouton>
        </form>
        <Dialogue ouvert=confirmer titre="Prolonger l'échéance" id="ins-pro-confirmer">
            <p>{move || format!("La nouvelle date est le {} (reportée après une fermeture du secrétariat). Les familles concernées reçoivent un message avec votre motif. Une échéance ne recule jamais.", date.get())}</p>
            <div class="ui-dialogue__actions">
                <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| confirmer.set(false))>"Annuler"</Bouton>
                <Bouton variante=Variante::Primaire on_click=appliquer>"Prolonger et prévenir"</Bouton>
            </div>
        </Dialogue>
    }
}

#[component]
fn Fermetures() -> impl IntoView {
    let notifications = use_notifications();
    let liste = LocalResource::new(|| async { session::client().fermetures_secretariat().await });
    let recharger = Callback::new(move |_| liste.refetch());
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let report = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let urgence = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let declarer = move || {
        let (Ok(date_debut), Ok(date_fin)) =
            (debut.get_untracked().parse(), fin.get_untracked().parse())
        else {
            return erreur.set(Some("Choisissez les deux dates.".into()));
        };
        let r = report.get_untracked();
        let report_jours = match r.trim() {
            "" => None,
            v => match v.parse::<i16>() {
                Ok(n) if n >= 0 => Some(n),
                _ => return erreur.set(Some("Report : un nombre de jours.".into())),
            },
        };
        let u = urgence.get_untracked();
        let b = FermetureBody {
            date_debut,
            date_fin,
            report_jours,
            motif_public: motif.get_untracked(),
            contact_urgence: (!u.trim().is_empty()).then_some(u),
        };
        erreur.set(None);
        spawn_local(async move {
            match session::client().declarer_fermeture_secretariat(&b).await {
                Ok(f) => {
                    notifications.succes(format!(
                        "Fermeture enregistrée : {} échéance(s) reportée(s).",
                        f.echeances_reportees
                    ));
                    recharger.run(());
                }
                Err(e) => erreur.set(Some(message_echec(e))),
            }
        })
    };
    let annuler = move |id: Uuid| {
        spawn_local(async move {
            match session::client().annuler_fermeture_secretariat(id).await {
                Ok(()) => {
                    notifications.succes("Fermeture annulée.");
                    recharger.run(());
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    };
    view! {
        <section class="pile carte" aria-labelledby="ins-fermetures">
            <h2 id="ins-fermetures">"Fermetures du secrétariat"</h2>
            <p>"Pendant une fermeture, les délais des familles sont suspendus et repoussés après la réouverture."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="liste">
                        {l.into_iter().map(|f| {
                            let id = f.id;
                            view! {
                                <li>
                                    {format!("Du {} au {} : {} (report de {} jour(s))", f.date_debut.format("%d/%m/%Y"), f.date_fin.format("%d/%m/%Y"), f.motif_public, f.report_jours)}
                                    " "
                                    <Bouton taille=Taille::Compacte variante=Variante::Discret on_click=Callback::new(move |_| annuler(id))>"Annuler"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <form class="pile" on:submit=move |ev| { ev.prevent_default(); declarer(); }>
                <h3>"Déclarer une fermeture"</h3>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <ChampTexte id="ins-fer-debut" libelle="Premier jour fermé" genre="date" valeur=debut requis=true/>
                <ChampTexte id="ins-fer-fin" libelle="Dernier jour fermé" genre="date" valeur=fin requis=true/>
                <ChampTexte id="ins-fer-report" libelle="Jours de report après la réouverture (facultatif)" valeur=report inputmode="numeric"/>
                <ChampTexte id="ins-fer-motif" libelle="Message montré aux familles" valeur=motif requis=true/>
                <ChampTexte id="ins-fer-urgence" libelle="Contact en cas d'urgence (facultatif)" valeur=urgence/>
                <Bouton variante=Variante::Secondaire soumettre=true>"Déclarer"</Bouton>
            </form>
        </section>
    }
}

#[component]
fn Liens() -> impl IntoView {
    let liste =
        LocalResource::new(|| async { session::client().parametres_liens_inscription().await });
    let recharger = Callback::new(move |_| liste.refetch());
    view! {
        <section class="pile carte" aria-labelledby="ins-liens">
            <h2 id="ins-liens">"Droits ouverts à la validation, par type de lien"</h2>
            <p>"Valeurs proposées aux responsables d'un élève lors de la validation d'une inscription. Elles restent modifiables fiche par fiche."</p>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(ApiError::Interdit(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(l)) => l.into_iter().map(|p| view! { <LigneLien droits=p/> }).collect_view().into_any(),
            }}
        </section>
    }
}

#[component]
fn LigneLien(droits: ParametreLienDto) -> impl IntoView {
    let notifications = use_notifications();
    let lien = droits.lien.clone();
    let notes = RwSignal::new(droits.peut_voir_notes);
    let vs = RwSignal::new(droits.peut_voir_vs);
    let justifier = RwSignal::new(droits.peut_justifier_absence);
    let sorties = RwSignal::new(droits.peut_autoriser_sorties);
    let enregistrer = Callback::new(move |_| {
        let b = ParametreLienDto {
            lien: lien.clone(),
            peut_voir_notes: notes.get_untracked(),
            peut_voir_vs: vs.get_untracked(),
            peut_justifier_absence: justifier.get_untracked(),
            peut_autoriser_sorties: sorties.get_untracked(),
        };
        spawn_local(async move {
            match session::client().definir_parametre_lien(&b).await {
                Ok(()) => {
                    notifications.succes("Droits enregistrés.");
                }
                Err(e) => {
                    notifications.info(message_echec(e));
                }
            }
        })
    });
    let cle = droits.lien.clone();
    view! {
        <fieldset class="pile">
            <legend>{libelle_lien(&droits.lien)}</legend>
            <Case id=format!("ins-lien-{cle}-notes") libelle="Voir les notes" coche=notes/>
            <Case id=format!("ins-lien-{cle}-vs") libelle="Voir la vie scolaire" coche=vs/>
            <Case id=format!("ins-lien-{cle}-justifier") libelle="Justifier une absence" coche=justifier/>
            <Case id=format!("ins-lien-{cle}-sorties") libelle="Autoriser les sorties" coche=sorties/>
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire on_click=enregistrer>"Enregistrer"</Bouton>
        </fieldset>
    }
}
