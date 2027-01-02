//! **Réglages des notes** (`/web/parametres/notes`) : règles de calcul de l'année et coefficients des
//! matières par niveau, avec exception par classe.
//!
//! Aucune règle ici : droits, dates et refus sont jugés par `ent-api` (`/evaluations/regles`,
//! `/evaluations/coefficients`) et par la base (un coefficient n'est jamais rétroactif).

pub mod modele;

use ent_types::evaluations::{ChoixNomDto, CoefSousMatiereDto, CoefficientsDto, ReglesCalculDto};
use ent_web_ui::{Alerte, Bouton, Case, ChampTexte, EnTetePage, Niveau, Selection, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

use modele::{
    effectif, lire_cible, matieres_de, options_cibles, preparer_lignes, preparer_regles,
    preparer_sous_matieres, texte_coef, Cible, Effectif, SaisieLigne, SaisieRegles,
};

fn choix(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    crate::modules::reglages_etablissement::modele::options(liste)
}

#[component]
pub fn PageReglagesNotes() -> impl IntoView {
    let droits = use_droits_moteur();
    view! {
        <Title text="Réglages des notes"/>
        <EnTetePage
            surtitre="Paramètres".to_string()
            titre="Notes, moyennes et coefficients".to_string()
            sous_titre="Les valeurs de départ conviennent à la plupart des établissements.".to_string()
        />
        <Show when=move || droits.with(|d| d.a("periodes.verrouiller"))>
            <Regles/>
        </Show>
        <Show when=move || droits.with(|d| d.a("matieres.gerer"))>
            <Coefficients/>
        </Show>
    }
}

#[component]
fn Regles() -> impl IntoView {
    let lues = LocalResource::new(|| async { session::client().regles_calcul().await });
    let recharger = Callback::new(move |_| lues.refetch());
    view! {
        <section class="reg-section" aria-labelledby="reg-regles">
            <h2 id="reg-regles">"Règles de calcul de l'année"</h2>
            <p>"Une absence à une évaluation n'est jamais comptée zéro."</p>
            {move || match lues.get() {
                None => view! { <Squelette lignes=5 libelle="Chargement des règles…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(r)) => view! { <FormulaireRegles r=r recharger=recharger/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn FormulaireRegles(r: ReglesCalculDto, recharger: Callback<()>) -> impl IntoView {
    let figees = r.figees;
    let s = SaisieRegles::depuis(&r);
    let arrondi = RwSignal::new(s.arrondi);
    let non_rendu = RwSignal::new(s.non_rendu);
    let bonus = RwSignal::new(s.bonus);
    let seuil = RwSignal::new(s.bonus_seuil);
    let generale = RwSignal::new(s.generale);
    let annuelle = RwSignal::new(s.annuelle);
    let arret_auto = RwSignal::new(s.arret_auto);
    let erreur = RwSignal::new(None::<String>);
    let ecriture = Ecriture::nouveau(recharger);
    let envoyer = move || match preparer_regles(&SaisieRegles {
        arrondi: arrondi.get_untracked(),
        non_rendu: non_rendu.get_untracked(),
        bonus: bonus.get_untracked(),
        bonus_seuil: seuil.get_untracked(),
        generale: generale.get_untracked(),
        annuelle: annuelle.get_untracked(),
        arret_auto: arret_auto.get_untracked(),
    }) {
        Err(m) => erreur.set(Some(m)),
        Ok(dto) => {
            erreur.set(None);
            ecriture.lancer(async move {
                session::client()
                    .definir_regles_calcul(&dto)
                    .await
                    .map(|_| "Règles de calcul enregistrées.".to_string())
            });
        }
    };
    view! {
        <form class="reg-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            <Selection
                id="notes-arrondi"
                libelle="Moyennes affichées"
                valeur=arrondi
                options=choix(&[("centieme", "Au centième"), ("dixieme", "Au dixième"), ("demi_point", "Au demi-point")])
            />
            <Selection
                id="notes-non-rendu"
                libelle="Devoir non rendu"
                valeur=non_rendu
                options=choix(&[("exclu", "Ne compte pas dans la moyenne"), ("zero", "Compte zéro")])
            />
            <Selection
                id="notes-bonus"
                libelle="Évaluations en bonus"
                valeur=bonus
                options=choix(&[
                    ("ignore", "Ne changent pas la moyenne"),
                    ("comme_normale", "Comptent comme les autres"),
                    ("points_au_dessus", "Seuls les points au-dessus d'un seuil comptent"),
                ])
            />
            <Show when=move || bonus.get() == "points_au_dessus">
                <ChampTexte id="notes-bonus-seuil" libelle="Les points comptent au-dessus de" valeur=seuil inputmode="decimal"/>
            </Show>
            <Selection
                id="notes-generale"
                libelle="Moyenne générale"
                valeur=generale
                options=choix(&[("ponderee", "Avec les coefficients des matières"), ("non_ponderee", "Toutes les matières à égalité")])
            />
            <Selection
                id="notes-annuelle"
                libelle="Moyenne de l'année"
                valeur=annuelle
                desactive=Signal::derive(move || figees)
                options=choix(&[("moyenne_periodes", "Moyenne des périodes"), ("toutes_evaluations", "Toutes les évaluations de l'année")])
            />
            {figees.then(|| view! {
                <p class="reg-aide">"La méthode de l'année est fixée depuis le premier arrêt de période."</p>
            })}
            <Case id="notes-arret-auto" libelle="Arrêter les notes automatiquement à la date prévue" coche=arret_auto/>
            <p class="reg-aide">
                "Ce jour-là, les évaluations encore cachées sont montrées aux familles, sauf celles retirées ou en cours "
                "de correction. Décochée : la direction arrête les notes elle-même."
            </p>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <RetourEcriture ecriture=ecriture/>
            <div class="reg-actions">
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer les règles"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Coefficients() -> impl IntoView {
    let lus = LocalResource::new(|| async { session::client().coefficients_matieres().await });
    let recharger = Callback::new(move |_| lus.refetch());
    // Gardés ici pour survivre au rechargement qui suit un enregistrement.
    let cible = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(recharger);
    view! {
        <section class="reg-section" aria-labelledby="reg-coefs">
            <h2 id="reg-coefs">"Coefficients des matières"</h2>
            <p>
                "Réglez un niveau, puis seulement les classes qui font exception. Sans réglage, le coefficient est 1. "
                "Un changement vaut à partir d'aujourd'hui. Une erreur saisie aujourd'hui se corrige tant qu'aucun bulletin n'est publié."
            </p>
            {move || match lus.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des coefficients…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
                Some(Ok(d)) => {
                    let sous = d.sous_matieres.clone();
                    view! {
                        <Tableau d=d cible=cible ecriture=ecriture/>
                        {(!sous.is_empty()).then(|| view! { <SousMatieres lignes=sous ecriture=ecriture/> })}
                    }
                    .into_any()
                }
            }}
            <RetourEcriture ecriture=ecriture/>
        </section>
    }
}

/// Poids des sous-matières (l'oral et l'écrit d'une langue, par exemple) dans la moyenne de leur matière.
#[component]
fn SousMatieres(lignes: Vec<CoefSousMatiereDto>, ecriture: Ecriture) -> impl IntoView {
    let lignes = lignes
        .into_iter()
        .map(|l| {
            let texte = RwSignal::new(l.coef.map(texte_coef).unwrap_or_default());
            (l, texte)
        })
        .collect::<Vec<_>>();
    let champs = lignes
        .iter()
        .map(|(l, texte)| {
            view! {
                <ChampTexte
                    id=format!("coef-sous-{}", l.id)
                    libelle=format!("{} : {}", l.matiere_libelle, l.libelle)
                    valeur=*texte
                    inputmode="decimal"
                />
            }
        })
        .collect_view();
    let lignes = StoredValue::new(lignes);
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move || {
        let saisies = lignes.with_value(|l| {
            l.iter()
                .map(|(l, t)| (l.clone(), t.get_untracked()))
                .collect::<Vec<_>>()
        });
        match preparer_sous_matieres(&saisies) {
            Err(m) => erreur.set(Some(m)),
            Ok(envois) if envois.is_empty() => erreur.set(Some("Rien n'a été modifié.".into())),
            Ok(envois) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let client = session::client();
                    let n = envois.len();
                    for corps in &envois {
                        client.definir_coefficient_sous_matiere(corps).await?;
                    }
                    Ok(format!("{n} coefficient(s) enregistré(s)."))
                });
            }
        }
    };
    view! {
        <h3>"Poids des sous-matières"</h3>
        <p>"Il compte dans la moyenne de la matière. Champ vide : la sous-matière pèse 1."</p>
        <form class="reg-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            {champs}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="reg-actions">
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer les poids"</Bouton>
            </div>
        </form>
    }
}

#[component]
fn Tableau(d: CoefficientsDto, cible: RwSignal<String>, ecriture: Ecriture) -> impl IntoView {
    let options = options_cibles(&d);
    let d = StoredValue::new(d);
    view! {
        <Selection id="coef-cible" libelle="Niveau ou classe" valeur=cible options=options/>
        {move || lire_cible(&cible.get()).map(|c| d.with_value(|d| {
            let lignes = matieres_de(d, c)
                .into_iter()
                .map(|m| {
                    let e = effectif(d, c, m.id);
                    let texte = RwSignal::new(texte_coef(e.coef));
                    let hors = RwSignal::new(e.hors_moyenne);
                    (m, e, texte, hors, RwSignal::new(false))
                })
                .collect::<Vec<_>>();
            view! { <Lignes lignes=lignes cible=c ecriture=ecriture/> }
        }))}
    }
}

type Ligne = (
    ChoixNomDto,
    Effectif,
    RwSignal<String>,
    RwSignal<bool>,
    RwSignal<bool>,
);

/// Un seul bouton pour toutes les lignes : aucune saisie n'est perdue en cours de route.
#[component]
fn Lignes(lignes: Vec<Ligne>, cible: Cible, ecriture: Ecriture) -> impl IntoView {
    let champs = lignes
        .iter()
        .map(|(m, e, texte, hors, revenir)| {
            let id = m.id;
            let exception = e.propre && matches!(cible, Cible::Classe(_));
            view! {
                <fieldset class="reg-parametre">
                    <ChampTexte
                        id=format!("coef-{id}")
                        libelle=m.libelle.clone()
                        valeur=*texte
                        inputmode="decimal"
                        aide=if e.propre { "Réglé ici.".to_string() } else { "Valeur héritée.".to_string() }
                    />
                    <Case id=format!("coef-hors-{id}") libelle="Hors moyenne générale" coche=*hors/>
                    {exception.then(|| view! {
                        <Case id=format!("coef-revenir-{id}") libelle="Revenir au coefficient du niveau" coche=*revenir/>
                    })}
                </fieldset>
            }
        })
        .collect_view();
    let lignes = StoredValue::new(lignes);
    let erreur = RwSignal::new(None::<String>);
    let envoyer = move || {
        let saisies = lignes.with_value(|l| {
            l.iter()
                .map(|(m, e, texte, hors, revenir)| SaisieLigne {
                    matiere: m.clone(),
                    lu: e.clone(),
                    texte: texte.get_untracked(),
                    hors_moyenne: hors.get_untracked(),
                    revenir: revenir.get_untracked(),
                })
                .collect::<Vec<_>>()
        });
        match preparer_lignes(cible, &saisies) {
            Err(m) => erreur.set(Some(m)),
            Ok(envois) if envois.is_empty() => erreur.set(Some("Rien n'a été modifié.".into())),
            Ok(envois) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    let client = session::client();
                    let n = envois.len();
                    for corps in &envois {
                        client.definir_coefficient(corps).await?;
                    }
                    Ok(format!("{n} coefficient(s) enregistré(s)."))
                });
            }
        }
    };
    view! {
        <form class="reg-formulaire" on:submit=move |ev| { ev.prevent_default(); envoyer(); }>
            {champs}
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <div class="reg-actions">
                <Bouton soumettre=true en_cours=Signal::derive(move || ecriture.en_cours.get())>"Enregistrer les coefficients"</Bouton>
            </div>
        </form>
    }
}
