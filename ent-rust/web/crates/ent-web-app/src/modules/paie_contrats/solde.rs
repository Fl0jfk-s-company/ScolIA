//! Solde de tout compte d'un contrat qui finit : la gestionnaire saisit ce que seul un humain sait ; les montants entrent au
//! bulletin du mois de sortie, au calcul.

use ent_web_api::ApiError;
use ent_web_ui::{Bouton, Case, ChampTexte, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::dossier_paie::{corps_solde, phrase_jours, SaisieSolde, EXCLUSIONS_PRECARITE};
use super::modele::{euros, phrase_date};
use super::Geste;
use crate::noyau::ecriture::Ecriture;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

#[component]
pub(super) fn Solde(
    contrat: Uuid,
    geste: RwSignal<Option<Geste>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let faute = RwSignal::new(false);
    let retraite = RwSignal::new(false);
    let exclusion = RwSignal::new(String::new());
    let champ = || RwSignal::new(String::new());
    let (j_prec, j_cours, j_acquis) = (champ(), champ(), champ());
    let (indemnite, reference, preavis) = (champ(), champ(), champ());
    let (hors, hors_cours, hors_prec) = (champ(), champ(), champ());
    let (conventionnelle, remuneration) = (champ(), champ());
    let pension = RwSignal::new(false);
    let options: Vec<(String, String)> = EXCLUSIONS_PRECARITE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let etablir = Callback::new(move |_| {
        let saisie = SaisieSolde {
            faute_grave: faute.get_untracked(),
            mise_a_la_retraite: retraite.get_untracked(),
            exclusion: exclusion.get_untracked(),
            jours_precedents: j_prec.get_untracked(),
            jours_en_cours: j_cours.get_untracked(),
            jours_acquis: j_acquis.get_untracked(),
            indemnite: indemnite.get_untracked(),
            conventionnelle: conventionnelle.get_untracked(),
            remuneration_annuelle: remuneration.get_untracked(),
            droit_pension: pension.get_untracked(),
            reference: reference.get_untracked(),
            preavis: preavis.get_untracked(),
            hors: hors.get_untracked(),
            hors_en_cours: hors_cours.get_untracked(),
            hors_precedent: hors_prec.get_untracked(),
        };
        ecriture.lancer(async move {
            let corps = corps_solde(&saisie).map_err(ApiError::Invalide)?;
            session::client().paie_etablir_solde(contrat, &corps).await?;
            geste.set(None);
            Ok("Solde de tout compte enregistré : il sera payé avec le bulletin du mois de sortie.".to_string())
        });
    });
    view! {
        <section class="rhe-preuve" aria-label="Solde de tout compte">
            <strong>"Établir le solde de tout compte"</strong>
            <p>"Saisissez les jours de congés restants (0 s'il n'y en a pas). Les montants laissés vides sont calculés ou restent à zéro."</p>
            <ChampTexte id="sol-prec" libelle="Congés non pris de la période précédente (jours, comme au compteur)" valeur=j_prec requis=true/>
            <ChampTexte id="sol-cours" libelle="Congés restant à prendre de la période en cours (jours, comme au compteur)" valeur=j_cours requis=true/>
            <ChampTexte id="sol-acquis" libelle="Congés acquis sur la période en cours (jours, comme au compteur)" valeur=j_acquis requis=true/>
            <Selection id="sol-exclusion" libelle="Indemnité de fin de CDD non due parce que" valeur=exclusion options=options/>
            <Case id="sol-faute" libelle="Faute grave ou lourde" coche=faute/>
            <Case id="sol-retraite" libelle="Mise à la retraite par l'employeur" coche=retraite/>
            <ChampTexte id="sol-indemnite" libelle="Indemnité de rupture en euros (vide : minimum légal)" valeur=indemnite/>
            <ChampTexte id="sol-conventionnelle" libelle="Minimum prévu par la convention ou l'accord, en euros (facultatif)" valeur=conventionnelle/>
            <ChampTexte id="sol-remuneration" libelle="Rémunération brute de l'année précédente, en euros (vide : lue aux bulletins)" valeur=remuneration/>
            <Case id="sol-pension" libelle="Rupture conventionnelle : le salarié a droit à une pension de retraite" coche=pension/>
            <ChampTexte id="sol-reference" libelle="Salaire de référence plus favorable en euros (facultatif)" valeur=reference/>
            <ChampTexte id="sol-preavis" libelle="Préavis dispensé par l'employeur, en euros" valeur=preavis/>
            <ChampTexte id="sol-hors" libelle="Brut du contrat payé hors de ScolIA, en euros" valeur=hors/>
            <ChampTexte id="sol-hors-cours" libelle="Dont sur la période de congés en cours, en euros" valeur=hors_cours/>
            <ChampTexte id="sol-hors-prec" libelle="Dont sur la période précédente, en euros" valeur=hors_prec/>
            <div class="rhe-actions">
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=etablir>"Enregistrer le solde"</Bouton>
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| geste.set(None))>"Retour"</Bouton>
            </div>
        </section>
    }
}

/// Les soldes en vigueur d'un salarié, avec ce qui reste à faire hors de ScolIA.
#[component]
pub(super) fn Soldes(
    salarie: Uuid,
    version: RwSignal<u32>,
    annuler: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let soldes = LocalResource::new(move || {
        let _ = version.get();
        async move { session::client().paie_soldes(salarie).await }
    });
    view! {
        {move || match soldes.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement des soldes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| soldes.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => ().into_any(),
            Some(Ok(l)) => view! {
                <section class="rhe-preuve" aria-label="Soldes de tout compte">
                    <strong>"Soldes de tout compte"</strong>
                    <ul class="rhe-liste">
                        {l.into_iter().map(|s| {
                            let id = s.id;
                            view! {
                                <li class="rhe-ligne">
                                    <strong>{format!("Fin du contrat le {}", phrase_date(s.fin_le))}</strong>
                                    <span>{format!(
                                        "Indemnité de rupture {} ; préavis {} ; congés {} + {} jours{}",
                                        euros(s.indemnite_rupture_centimes),
                                        euros(s.preavis_centimes),
                                        phrase_jours(s.cp_jours_precedents_milli),
                                        phrase_jours(s.cp_jours_en_cours_milli),
                                        if s.precarite_due { " ; indemnité de fin de CDD due" } else { "" },
                                    )}</span>
                                    <ul>{s.avertissements.into_iter().map(|a| view! { <li class="texte-attenue">{a}</li> }).collect_view()}</ul>
                                    {annuler.then(|| view! {
                                        <p class="rhe-actions">
                                            <a href=ent_web_api::lien_certificat_travail(id) target="_blank" rel="external noopener noreferrer">"Certificat de travail, PDF (nouvel onglet)"</a>
                                            <a href=ent_web_api::lien_recu_solde(id) target="_blank" rel="external noopener noreferrer">"Reçu pour solde de tout compte, PDF (nouvel onglet)"</a>
                                        </p>
                                        <p class="texte-attenue">"Le reçu reprend le bulletin du mois de sortie : il faut qu'il soit validé."</p>
                                    })}
                                    {annuler.then(|| view! {
                                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                                            ecriture.lancer(async move {
                                                session::client().paie_annuler_solde(id).await?;
                                                Ok("Solde annulé.".to_string())
                                            });
                                        })>"Annuler ce solde"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            }.into_any(),
        }}
    }
}
