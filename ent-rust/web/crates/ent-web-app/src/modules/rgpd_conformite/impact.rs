//! `/web/rgpd/analyse-impact` : quelques questions, une analyse rédigée par ScolIA, une validation. Une réponse que ScolIA
//! connaît déjà n'est pas demandée.

use ent_web_api::rgpd_conformite_types::{
    AnalyseImpactDto, CritereDto, LierTraitementBody, QuestionDto, RedactionBody, VersionAipdDto,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, TonEtat, Variante,
    ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{options, reponse_connue, reponses_a_envoyer, valeur_affichee, ETAPES};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

#[component]
pub fn PageAnalyseImpact() -> impl IntoView {
    let analyse = LocalResource::new(|| async { session::client().analyse_impact().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| analyse.refetch()));
    view! {
        <Title text="Analyse d'impact"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Analyse d'impact".to_string()
            sous_titre="Répondez à quelques questions : ScolIA rédige l'analyse, vous la complétez et la validez.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || match analyse.get() {
            None => view! { <Squelette lignes=8 libelle="Chargement de l'analyse…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| analyse.refetch())/>
            }.into_any(),
            Some(Ok(a)) => view! { <Analyse a=a ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Analyse(a: AnalyseImpactDto, ecriture: Ecriture) -> impl IntoView {
    let moteur = use_droits_moteur();
    let gerer = moteur.with(|m| m.a_etablissement("conformite.gerer"));
    let valider = moteur.with(|m| m.a_etablissement("conformite.valider"));
    let etat = a.analyse;
    let en_vigueur = etat
        .en_vigueur
        .as_ref()
        .is_some_and(|v| v.etat == "validee" && v.a_jour);
    let niveau = if en_vigueur {
        Niveau::Succes
    } else {
        Niveau::Info
    };
    let validee = etat.en_vigueur.as_ref().and_then(|v| {
        v.valide_le
            .map(|d| format!("Version {} validée le {}.", v.version, date_heure_paris(d)))
    });
    let complet = etat.a_declarer.is_empty();
    view! {
        <Alerte niveau=niveau titre=etat.texte>{validee.map(|v| view! { <p>{v}</p> })}</Alerte>
        <Questions questions=a.questionnaire.questions ecriture=ecriture gerer=gerer/>
        <section class="classe-section" aria-labelledby="aipd-criteres">
            <h2 id="aipd-criteres">"Pourquoi une analyse"</h2>
            <p>"Deux critères remplis suffisent à la rendre obligatoire."</p>
            <ul class="ui-liste">{etat.criteres.iter().map(ligne_critere).collect_view()}</ul>
        </section>
        <section class="classe-section" aria-labelledby="aipd-mesures">
            <h2 id="aipd-mesures">"Mesures de ScolIA"</h2>
            <ul>{etat.mesures_plateforme.into_iter().map(|m| view! { <li>{m}</li> }).collect_view()}</ul>
        </section>
        <Redaction brouillon=etat.brouillon en_vigueur=etat.en_vigueur fiches=a.fiches complet=complet
            gerer=gerer valider=valider ecriture=ecriture/>
    }
}

fn ligne_critere(c: &CritereDto) -> impl IntoView {
    let (libelle, ton) = match (c.source.as_str(), c.rempli) {
        ("a_declarer", _) => ("À préciser", TonEtat::Avertissement),
        (_, true) => ("Oui", TonEtat::Info),
        (_, false) => ("Non", TonEtat::Neutre),
    };
    view! {
        <li class="ui-liste__element">
            <span class="ui-liste__principal">{c.libelle.clone()}</span>
            <Badge libelle=libelle ton=ton/>
        </li>
    }
}

#[component]
fn Questions(questions: Vec<QuestionDto>, ecriture: Ecriture, gerer: bool) -> impl IntoView {
    let champs: Vec<(String, RwSignal<String>)> = questions
        .iter()
        .map(|q| {
            (
                q.code.clone(),
                RwSignal::new(valeur_affichee(q.valeur.as_ref())),
            )
        })
        .collect();
    let sq = StoredValue::new(questions);
    let sc = StoredValue::new(champs);
    let enregistrer = move || {
        let saisies: Vec<(String, String)> = sc.with_value(|c| {
            c.iter()
                .map(|(code, s)| (code.clone(), s.get_untracked()))
                .collect()
        });
        match sq.with_value(|q| reponses_a_envoyer(q, &saisies)) {
            Err(m) => ecriture.erreur.set(Some(m)),
            Ok(l) if l.is_empty() => ecriture
                .erreur
                .set(Some("Vous n'avez rien modifié.".into())),
            Ok(l) => ecriture.lancer(async move {
                for r in &l {
                    session::client().analyse_impact_repondre(r).await?;
                }
                Ok("Réponses enregistrées.".to_string())
            }),
        }
    };
    view! {
        <section class="classe-section" aria-labelledby="aipd-questions">
            <h2 id="aipd-questions">"Votre établissement"</h2>
            <form class="rgpd-formulaire" on:submit=move |ev| { ev.prevent_default(); enregistrer(); }>
                {ETAPES.iter().map(|(etape, titre)| {
                    let titre = *titre;
                    let lignes = sq.with_value(|q| {
                        q.iter().filter(|q| q.etape == *etape).cloned().collect::<Vec<_>>()
                    });
                    view! {
                        <fieldset class="rgpd-choix">
                            <legend>{titre}</legend>
                            {lignes.into_iter().map(|q| {
                                let valeur = sc.with_value(|c| {
                                    c.iter().find(|(code, _)| *code == q.code).map(|(_, s)| *s)
                                });
                                valeur.map(|v| champ_question(q, v, gerer))
                            }).collect_view()}
                        </fieldset>
                    }
                }).collect_view()}
                {gerer.then(|| view! {
                    <div class="rgpd-carte__actions">
                        <Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer les réponses"</Bouton>
                    </div>
                })}
            </form>
        </section>
    }
}

fn champ_question(q: QuestionDto, valeur: RwSignal<String>, gerer: bool) -> AnyView {
    let id = format!("aipd-{}", q.code.replace('_', "-"));
    let fige = Signal::stored(!gerer);
    if q.statut == "connu" {
        let reponse = reponse_connue(&q);
        return view! {
            <p>{q.libelle}" "<strong>{reponse}</strong>" "<span class="texte-attenue">"(connu de ScolIA)"</span></p>
        }
        .into_any();
    }
    if q.code == "profil_etablissement" {
        return view! {
            <p>{q.libelle}" : "<a href="/web/rgpd/durees">"confirmez-le avec les durées de conservation"</a></p>
        }
        .into_any();
    }
    let libelle = if q.obligatoire {
        q.libelle
    } else {
        format!("{} (facultatif)", q.libelle)
    };
    match q.type_question.as_str() {
        "oui_non" => view! {
            <Selection id=id libelle=libelle valeur=valeur desactive=fige
                options=options(&[("", "À préciser"), ("oui", "Oui"), ("non", "Non")])/>
        }
        .into_any(),
        "nombre" => view! {
            <ChampTexte id=id libelle=libelle valeur=valeur inputmode="numeric" desactive=fige/>
        }
        .into_any(),
        _ => view! { <ZoneTexte id=id libelle=libelle valeur=valeur desactive=fige/> }.into_any(),
    }
}

#[component]
fn Redaction(
    brouillon: Option<VersionAipdDto>,
    en_vigueur: Option<VersionAipdDto>,
    fiches: Vec<(String, String)>,
    complet: bool,
    gerer: bool,
    valider: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    // Une nouvelle version repart des mesures de la version en vigueur.
    let depart = brouillon
        .as_ref()
        .or(en_vigueur.as_ref())
        .and_then(|v| v.mesures_locales.clone())
        .unwrap_or_default();
    let mesures = RwSignal::new(depart);
    let perime = brouillon.as_ref().is_some_and(|b| !b.a_jour);
    let pret = complet && brouillon.as_ref().is_some_and(|b| b.a_jour);
    let existe = brouillon.is_some();
    let couvertes = brouillon
        .as_ref()
        .or(en_vigueur.as_ref())
        .map(|v| v.traitements.clone())
        .unwrap_or_default();
    let rediger = move || {
        let b = RedactionBody {
            mesures_locales: Some(mesures.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .analyse_impact_rediger(&b)
                .await
                .map(|_| "Analyse enregistrée.".to_string())
        });
    };
    let signer = Callback::new(move |_| {
        ecriture.lancer(async move {
            session::client()
                .analyse_impact_valider()
                .await
                .map(|_| "Analyse d'impact validée.".to_string())
        })
    });
    view! {
        <section class="classe-section" aria-labelledby="aipd-redaction">
            <h2 id="aipd-redaction">"L'analyse"</h2>
            {(!complet).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Répondez d'abord aux questions restées « À préciser »."/>
            })}
            {(complet && perime).then(|| view! {
                <Alerte niveau=Niveau::Avertissement titre="Vos réponses ont changé : enregistrez de nouveau l'analyse avant de la valider."/>
            })}
            <form class="rgpd-formulaire" on:submit=move |ev| { ev.prevent_default(); rediger(); }>
                <ZoneTexte id="aipd-mesures-locales" libelle="Vos propres mesures (facultatif)" valeur=mesures
                    aide="Armoires fermées, accès au serveur, formation des personnels…" desactive=Signal::stored(!gerer)/>
                {gerer.then(|| view! {
                    <div class="rgpd-carte__actions">
                        <Bouton soumettre=true variante=Variante::Secondaire en_cours=ecriture.en_cours
                            desactive=Signal::stored(!complet)>
                            {if existe { "Enregistrer l'analyse" } else { "Rédiger l'analyse" }}
                        </Bouton>
                    </div>
                })}
            </form>
            <Couverture fiches=fiches couvertes=couvertes modifiable=gerer && existe ecriture=ecriture/>
            {(valider && existe).then(|| view! {
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours desactive=Signal::stored(!pret)
                    on_click=signer>
                    "Valider l'analyse"
                </Bouton>
            })}
        </section>
    }
}

/// Les fiches du registre que l'analyse couvre : ScolIA coche celles qui l'exigent, l'établissement en ajoute.
#[component]
fn Couverture(
    fiches: Vec<(String, String)>,
    couvertes: Vec<String>,
    modifiable: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    if couvertes.is_empty() && !modifiable {
        return ().into_any();
    }
    view! {
        <fieldset class="rgpd-choix">
            <legend>"Traitements couverts"</legend>
            {fiches.into_iter().map(|(code, libelle)| {
                let coche = couvertes.contains(&code);
                let id = format!("aipd-fiche-{code}");
                let pour = id.clone();
                let code = StoredValue::new(code);
                view! {
                    <label class="ui-case" for=pour>
                        <input type="checkbox" id=id prop:checked=coche
                            disabled=move || !modifiable || ecriture.en_cours.get()
                            on:change=move |ev| {
                                let b = LierTraitementBody { code: code.get_value(), lier: event_target_checked(&ev) };
                                ecriture.lancer(async move {
                                    session::client()
                                        .analyse_impact_lier(&b)
                                        .await
                                        .map(|_| "Traitements couverts mis à jour.".to_string())
                                });
                            }/>
                        <span>{libelle}</span>
                    </label>
                }
            }).collect_view()}
        </fieldset>
    }
    .into_any()
}
