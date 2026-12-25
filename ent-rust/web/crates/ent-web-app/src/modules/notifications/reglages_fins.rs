//! Réglages par sujet (EQ010) et heures calmes de fin de semaine (EQ037).

use ent_types::communication::{LigneNotifDto, ReglagesFinsDto};
use ent_web_ui::{Bouton, Case, ChampTexte, Squelette, Variante};
use leptos::prelude::*;

use super::modele::{hhmm, minutes};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

fn libelle_ligne(code: &str) -> &'static str {
    match code {
        "absences" => "Absences et retards",
        "travail" => "Notes et travail",
        "argent" => "Argent et documents",
        _ => "Vie de l'établissement",
    }
}

#[component]
pub fn ReglagesFins() -> impl IntoView {
    let donnees =
        LocalResource::new(|| async { session::client().reglages_fins_notification().await });
    view! {
        <section class="ra-section" aria-labelledby="notif-sujets">
            <h2 id="notif-sujets" class="vs-section-titre">"Selon le sujet"</h2>
            <p class="texte-attenue">
                "Sans rien cocher ici, chaque sujet suit votre réglage ci-dessus. Les alertes de santé et de sécurité partent toujours tout de suite."
            </p>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des réglages…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/>
                }
                .into_any(),
                Some(Ok(r)) => view! { <Formulaire initial=r/> }.into_any(),
            }}
        </section>
    }
}

#[derive(Clone, Copy)]
struct Ligne {
    personnalise: RwSignal<bool>,
    email: RwSignal<bool>,
    push: RwSignal<bool>,
    sms: RwSignal<bool>,
    quotidien: RwSignal<bool>,
}

#[component]
fn Formulaire(initial: ReglagesFinsDto) -> impl IntoView {
    let lignes: Vec<(String, Ligne)> = initial
        .lignes
        .iter()
        .map(|l| {
            let signaux = Ligne {
                personnalise: RwSignal::new(l.personnalise),
                email: RwSignal::new(l.email),
                push: RwSignal::new(l.push),
                sms: RwSignal::new(l.sms),
                quotidien: RwSignal::new(l.quotidien),
            };
            (l.ligne.clone(), signaux)
        })
        .collect();
    let we = RwSignal::new(initial.calme_we_debut.is_some());
    let debut = RwSignal::new(
        initial
            .calme_we_debut
            .map(hhmm)
            .unwrap_or_else(|| "22:00".into()),
    );
    let fin = RwSignal::new(
        initial
            .calme_we_fin
            .map(hhmm)
            .unwrap_or_else(|| "09:00".into()),
    );
    let ecriture = Ecriture::nouveau(Callback::new(move |_| {}));
    let erreur = RwSignal::new(None::<String>);
    let saisies = StoredValue::new(lignes.clone());
    let enregistrer = move || {
        let (mut d, mut f) = (None, None);
        if we.get_untracked() {
            (d, f) = (
                minutes(&debut.get_untracked()),
                minutes(&fin.get_untracked()),
            );
            if d.is_none() || f.is_none() || d == f {
                erreur.set(Some("Heures calmes de fin de semaine invalides.".into()));
                return;
            }
        }
        let lignes: Vec<LigneNotifDto> = saisies.with_value(|v| {
            v.iter()
                .map(|(code, l)| LigneNotifDto {
                    ligne: code.clone(),
                    personnalise: l.personnalise.get_untracked(),
                    email: l.email.get_untracked(),
                    sms: l.sms.get_untracked(),
                    push: l.push.get_untracked(),
                    quotidien: l.quotidien.get_untracked(),
                })
                .collect()
        });
        if lignes
            .iter()
            .any(|l| l.personnalise && !(l.email || l.sms || l.push))
        {
            erreur.set(Some("Gardez au moins un canal sur chaque sujet.".into()));
            return;
        }
        erreur.set(None);
        let corps = ReglagesFinsDto {
            calme_we_debut: d,
            calme_we_fin: f,
            lignes,
        };
        ecriture.lancer(async move {
            session::client()
                .definir_reglages_fins_notification(&corps)
                .await?;
            Ok("Réglages par sujet enregistrés.".to_string())
        });
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <form on:submit=move |ev| {
            ev.prevent_default();
            enregistrer();
        }>
            {lignes.into_iter().map(|(code, l)| {
                let id = |suffixe: &str| format!("sujet-{code}-{suffixe}");
                let (perso, email, push, sms, resume) =
                    (id("perso"), id("email"), id("push"), id("sms"), id("resume"));
                view! {
                    <fieldset class="ui-champ">
                        <legend class="ui-champ__libelle">{libelle_ligne(&code)}</legend>
                        <Case id=perso libelle="Réglage particulier" coche=l.personnalise/>
                        {move || l.personnalise.get().then(|| view! {
                            <div class="ra-actions">
                                <Case id=email.clone() libelle="E-mail" coche=l.email/>
                                <Case id=push.clone() libelle="Mobile" coche=l.push/>
                                <Case id=sms.clone() libelle="SMS" coche=l.sms/>
                                <Case id=resume.clone() libelle="Résumé chaque matin" coche=l.quotidien/>
                            </div>
                        })}
                    </fieldset>
                }
            }).collect_view()}
            <Case id="pref-we" libelle="Heures calmes différentes le samedi et le dimanche" coche=we/>
            {move || we.get().then(|| view! {
                <div class="ra-actions">
                    <ChampTexte id="pref-we-debut" libelle="Début" valeur=debut genre="time"/>
                    <ChampTexte id="pref-we-fin" libelle="Fin" valeur=fin genre="time"/>
                </div>
            })}
            {move || erreur.get().map(|m| view! { <p class="ui-champ__erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>
                "Enregistrer les sujets"
            </Bouton>
        </form>
    }
}
