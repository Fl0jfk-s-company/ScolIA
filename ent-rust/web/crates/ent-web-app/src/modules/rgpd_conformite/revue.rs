//! `/web/rgpd/revue-annuelle` : la revue annuelle de la protection des données (RGP-237) et le rapport à présenter au
//! conseil d'administration (RGP-239). Les faits sont préparés par ScolIA ; la personne dit seulement ce qu'elle a revu.

use ent_web_api::rgpd_conformite_types::{
    FaitRevueDto, PointRevueDto, RapportAnnuelDto, RevueAnnuelleBody, RevueFaiteDto,
};
use ent_web_ui::{Alerte, Bouton, EnTetePage, Niveau, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use leptos_meta::Title;

use super::modele::{non_vide, options};
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::date_heure_paris;

const CONSTATS: &[(&str, &str)] = &[
    ("revu_sans_suite", "Revu, rien à faire"),
    ("suite_a_donner", "Une suite à donner"),
];

#[component]
pub fn PageRevueAnnuelle() -> impl IntoView {
    let revue = LocalResource::new(|| async { session::client().revue_annuelle().await });
    let rapport = LocalResource::new(|| async { session::client().rapport_annuel().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {
        revue.refetch();
        rapport.refetch();
    }));
    view! {
        <Title text="Revue et rapport annuels"/>
        <EnTetePage
            surtitre="Protection des données".to_string()
            titre="Revue et rapport annuels".to_string()
            sous_titre="Une fois par année scolaire : relire les quatre points, puis présenter le rapport.".to_string()
        />
        <p><a href="/web/rgpd">"Retour à la protection des données"</a></p>
        <div class="rgpd-retour"><RetourEcriture ecriture=ecriture/></div>
        {move || match revue.get() {
            None => view! { <Squelette lignes=6 libelle="Préparation de la revue…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| revue.refetch())/>
            }.into_any(),
            Some(Ok(r)) => match r.faite {
                Some(f) => view! { <Faite f=f faits=r.faits annee=r.annee_scolaire/> }.into_any(),
                None => view! { <Saisie faits=r.faits annee=r.annee_scolaire ecriture=ecriture/> }.into_any(),
            },
        }}
        {move || match rapport.get() {
            None => view! { <Squelette lignes=4 libelle="Préparation du rapport…"/> }.into_any(),
            Some(Err(e)) => view! {
                <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| rapport.refetch())/>
            }.into_any(),
            Some(Ok(r)) => view! { <Rapport r=r/> }.into_any(),
        }}
    }
}

fn annee_en_clair(annee: i32) -> String {
    format!("{annee}-{}", annee + 1)
}

#[component]
fn Saisie(faits: Vec<FaitRevueDto>, annee: i32, ecriture: Ecriture) -> impl IntoView {
    let valider = use_droits_moteur().with_untracked(|m| m.a_etablissement("conformite.valider"));
    let observations = RwSignal::new(String::new());
    let lignes: Vec<_> = faits
        .into_iter()
        .map(|f| {
            let constat = RwSignal::new(CONSTATS[0].0.to_string());
            let commentaire = RwSignal::new(String::new());
            (f, constat, commentaire)
        })
        .collect();
    let saisies = StoredValue::new(
        lignes
            .iter()
            .map(|(f, c, t)| (f.code.clone(), *c, *t))
            .collect::<Vec<_>>(),
    );
    let enregistrer = Callback::new(move |_| {
        let points: Vec<PointRevueDto> = saisies.with_value(|v| {
            v.iter()
                .map(|(code, c, t)| PointRevueDto {
                    code: code.clone(),
                    constat: c.get_untracked(),
                    commentaire: non_vide(&t.get_untracked()),
                })
                .collect()
        });
        if points
            .iter()
            .any(|p| p.constat == "suite_a_donner" && p.commentaire.is_none())
        {
            ecriture
                .erreur
                .set(Some("Dites quelle suite donner.".into()));
            return;
        }
        let b = RevueAnnuelleBody {
            points,
            observations: non_vide(&observations.get_untracked()),
        };
        ecriture.lancer(async move {
            session::client()
                .revue_annuelle_enregistrer(&b)
                .await
                .map(|_| "Revue enregistrée.".to_string())
        })
    });
    view! {
        <section class="classe-section" aria-labelledby="revue-saisie">
            <h2 id="revue-saisie">{format!("Revue {}", annee_en_clair(annee))}</h2>
            {(!valider).then(|| view! {
                <p>"L'enregistrement revient à la personne chargée de valider la conformité."</p>
            })}
            {lignes.into_iter().map(|(f, constat, commentaire)| view! {
                <div class="rgpd-carte">
                    <h3>{f.libelle.clone()}</h3>
                    <ul>{f.constats.into_iter().map(|c| view! { <li>{c}</li> }).collect_view()}</ul>
                    {valider.then(|| view! {
                        <Selection id=format!("revue-{}", f.code) libelle="Constat" valeur=constat
                            options=options(CONSTATS)/>
                        <ZoneTexte id=format!("revue-{}-texte", f.code) libelle="Commentaire" valeur=commentaire/>
                    })}
                </div>
            }).collect_view()}
            {valider.then(|| view! {
                <ZoneTexte id="revue-observations" libelle="Observations générales" valeur=observations/>
                <p class="texte-attenue">"Une revue enregistrée ne se modifie plus."</p>
                <Bouton variante=Variante::Primaire en_cours=ecriture.en_cours on_click=enregistrer>
                    "Enregistrer la revue"
                </Bouton>
            })}
        </section>
    }
}

#[component]
fn Faite(f: RevueFaiteDto, faits: Vec<FaitRevueDto>, annee: i32) -> impl IntoView {
    let libelle = move |code: &str| {
        faits
            .iter()
            .find(|x| x.code == code)
            .map(|x| x.libelle.clone())
            .unwrap_or_else(|| code.to_string())
    };
    view! {
        <section class="classe-section" aria-labelledby="revue-faite">
            <h2 id="revue-faite">{format!("Revue {}", annee_en_clair(annee))}</h2>
            <Alerte niveau=Niveau::Succes titre=format!("Enregistrée le {}.", date_heure_paris(f.faite_le))/>
            <ul class="ui-liste">
                {f.points.into_iter().map(|p| view! {
                    <li class="ui-liste__element">
                        <div class="ui-liste__principal">
                            <span class="ui-liste__titre">{libelle(&p.code)}</span>
                            <span class="ui-liste__detail">{super::modele::libelle(CONSTATS, &p.constat)}</span>
                            {p.commentaire.map(|c| view! { <span class="ui-liste__detail">{c}</span> })}
                        </div>
                    </li>
                }).collect_view()}
            </ul>
            {f.observations.map(|o| view! { <p>{o}</p> })}
        </section>
    }
}

#[component]
fn Rapport(r: RapportAnnuelDto) -> impl IntoView {
    let chiffres = [
        (
            "Fiches du registre validées",
            format!("{} sur {}", r.fiches_validees, r.fiches_actives),
        ),
        (
            "Durées de conservation validées",
            format!("{} sur {}", r.regles_validees, r.regles_total),
        ),
        (
            "Mentions d'information publiées",
            r.mentions_publiees.to_string(),
        ),
        ("Demandes de droits reçues", r.demandes_recues.to_string()),
        ("Closes", r.demandes_closes.to_string()),
        ("En cours", r.demandes_en_cours.to_string()),
        ("Hors délai", r.demandes_hors_delai.to_string()),
        (
            "Sous-traitants de ScolIA",
            r.soustraitants_plateforme.to_string(),
        ),
        (
            "Sous-traitants de l'établissement",
            r.soustraitants_locaux.to_string(),
        ),
        ("Analyse d'impact", r.aipd),
    ];
    view! {
        <section class="classe-section" aria-labelledby="rapport">
            <h2 id="rapport">{format!("Rapport {}", annee_en_clair(r.annee_scolaire))}</h2>
            <p>{r.texte}</p>
            <dl class="rgpd-definitions">
                {chiffres.into_iter().map(|(t, v)| view! { <dt>{t}</dt><dd>{v}</dd> }).collect_view()}
            </dl>
        </section>
    }
}
