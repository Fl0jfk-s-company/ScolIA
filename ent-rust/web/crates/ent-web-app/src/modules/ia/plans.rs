//! **Actions à la suite** (socle 30, lot CH6) : de 2 à 5 étapes, réponses à envoyer ou absences annoncées à enregistrer. Chaque
//! étape a sa carte, confirmée à part (R-CH17) ; la suivante ne se prépare qu'après la précédente. Rien ne s'exécute ici.

use ent_web_api::ia_types::{EtapePlanIaDto, NouveauPlanIaBody, PlanIaDto};
use ent_web_ui::{
    Alerte, Badge, Bouton, EnTetePage, EtatVide, LienBouton, Niveau, Selection, Squelette, TonEtat,
    Variante, ZoneTexte,
};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_navigate, use_params_map};
use uuid::Uuid;

use crate::noyau::droits_moteur::DroitsMoteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Les actions que l'assistant sait enchaîner.
const MESSAGE: &str = "message.envoyer_brouillon";
const ABSENCE: &str = "assiduite.absence.declarer";
const ACTIONS: [(&str, &str); 2] = [(MESSAGE, "Message"), (ABSENCE, "Absence annoncée")];

pub const RACINE: &str = "/web/assistant/enchainements";

pub fn libelle_action(commande: &str) -> &'static str {
    ACTIONS
        .iter()
        .find(|(c, _)| *c == commande)
        .map_or("Action", |(_, l)| l)
}

/// Une absence ne se propose qu'à qui peut l'enregistrer (le serveur la refuserait).
pub fn actions_offertes(absences: bool) -> Vec<(String, String)> {
    ACTIONS
        .iter()
        .filter(|(c, _)| absences || *c != ABSENCE)
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_etape(etat: &str) -> &'static str {
    match etat {
        "prevue" => "À préparer",
        "preparee" => "Carte à confirmer",
        "executee" => "Fait",
        "abandonnee" => "Arrêté",
        "echec" => "Échec",
        _ => "—",
    }
}

/// « 1 étape faite sur 3 » : ce que dit la liste des enchaînements.
pub fn avancement(etapes: &[EtapePlanIaDto]) -> String {
    let n = etapes.iter().filter(|e| e.etat == "executee").count();
    let s = if n > 1 { "s" } else { "" };
    format!("{n} étape{s} faite{s} sur {}", etapes.len())
}

/// L'étape où l'on en est : la première qui n'est pas terminée.
pub fn etape_courante(p: &PlanIaDto) -> Option<&EtapePlanIaDto> {
    p.etapes
        .iter()
        .find(|e| matches!(e.etat.as_str(), "prevue" | "preparee"))
}

#[component]
pub fn PageEnchainementsIa() -> impl IntoView {
    view! {
        <Title text="Actions à la suite"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Actions à la suite".to_string()
            sous_titre="De 2 à 5 étapes, une carte à la fois : chacune ne s'exécute que quand vous la confirmez.".to_string()
        />
        <super::formation::PorteIa><Liste/></super::formation::PorteIa>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let plans = LocalResource::new(|| async { session::client().ia_plans().await });
    let moteur = use_context::<Signal<DroitsMoteur>>();
    let absences =
        Memo::new(move |_| moteur.is_some_and(|m| m.get().a_etablissement("absences.declarer")));
    let nombre = RwSignal::new("2".to_string());
    let actions: [RwSignal<String>; 5] =
        std::array::from_fn(|_| RwSignal::new(MESSAGE.to_string()));
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let navigate = use_navigate();
    let creer = Callback::new(move |_| {
        let n = nombre.get_untracked().parse::<usize>().unwrap_or(2);
        let navigate = navigate.clone();
        ecriture.lancer(async move {
            let b = NouveauPlanIaBody {
                commandes: actions.iter().take(n).map(|a| a.get_untracked()).collect(),
            };
            let p = session::client()
                .ia_plan_creer(&b)
                .await
                .map_err(super::modele::erreur_assistant)?;
            navigate(&format!("{RACINE}/{}", p.id), Default::default());
            Ok("Enchaînement créé.".to_string())
        });
    });
    let choix = (2..=5)
        .map(|n| (n.to_string(), format!("{n} étapes")))
        .collect::<Vec<_>>();
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-plan-nouveau">
            <h2 id="ia-plan-nouveau">"Nouvel enchaînement"</h2>
            <Selection id="ia-plan-nombre" libelle="Combien d'étapes ?" valeur=nombre options=choix/>
            {move || actions.into_iter().enumerate().map(|(i, action)| {
                let options = actions_offertes(absences.get());
                view! {
                    <Show when={move || nombre.get().parse::<usize>().is_ok_and(|n| i < n)}>
                        <Selection id=format!("ia-plan-action-{}", i + 1) libelle=format!("Étape {}", i + 1) valeur=action options=options.clone()/>
                    </Show>
                }
            }).collect_view()}
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=creer>
                "Commencer"
            </Bouton>
        </section>
        <section class="classe-section ia-section" aria-labelledby="ia-plans">
            <h2 id="ia-plans">"En cours"</h2>
            {move || match plans.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des enchaînements…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plans.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucun enchaînement en cours" message="Commencez-en un ci-dessus."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ia-taches">
                        {l.into_iter().map(|p| view! {
                            <li class="ia-tache">
                                <LienBouton href=format!("{RACINE}/{}", p.id) variante=Variante::Secondaire>{avancement(&p.etapes)}</LienBouton>
                            </li>
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
        </section>
    }
}

#[component]
pub fn PageEnchainementIa() -> impl IntoView {
    let params = use_params_map();
    let id = Memo::new(move |_| {
        params
            .with(|p| p.get("id"))
            .and_then(|i| i.parse::<Uuid>().ok())
    });
    view! {
        <Title text="Actions à la suite"/>
        <EnTetePage
            surtitre="Assistant".to_string()
            titre="Actions à la suite".to_string()
            sous_titre="Préparez une étape, confirmez sa carte, puis passez à la suivante.".to_string()
        >
            <LienBouton href=RACINE.to_string() variante=Variante::Secondaire>"Mes enchaînements"</LienBouton>
        </EnTetePage>
        <super::formation::PorteIa>
            {move || match id.get() {
                None => view! { <EtatVide titre="Enchaînement introuvable" message="Revenez à la liste."/> }.into_any(),
                Some(i) => view! { <Plan id=i/> }.into_any(),
            }}
        </super::formation::PorteIa>
    }
}

#[component]
fn Plan(id: Uuid) -> impl IntoView {
    let plan = LocalResource::new(move || async move { session::client().ia_plan(id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| plan.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match plan.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement de l'enchaînement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| plan.refetch())/> }.into_any(),
            Some(Ok(p)) => view! { <Etapes plan=p ecriture=ecriture/> }.into_any(),
        }}
    }
}

#[component]
fn Etapes(plan: PlanIaDto, ecriture: Ecriture) -> impl IntoView {
    let id = plan.id;
    let courante = etape_courante(&plan).cloned();
    let arret = courante.as_ref().map(|e| e.rang);
    let envoyes = avancement(&plan.etapes);
    view! {
        <ol class="ia-taches">
            {plan.etapes.iter().map(|e| {
                let ton = if e.etat == "executee" { TonEtat::Info } else { TonEtat::Neutre };
                view! {
                    <li class="ia-tache">
                        {format!("Étape {} · {} ", e.rang, libelle_action(&e.commande_code))}
                        <Badge libelle=libelle_etape(&e.etat).to_string() ton=ton/>
                    </li>
                }
            }).collect_view()}
        </ol>
        {match courante {
            None => view! { <Alerte niveau=Niveau::Info titre=format!("Terminé : {envoyes}.")/> }.into_any(),
            Some(e) => match e.brouillon_id {
                Some(carte) => view! {
                    <p>{format!("La carte de l'étape {} attend votre confirmation.", e.rang)}</p>
                    <LienBouton href=format!("/web/assistant/brouillons/{carte}?plan={id}") variante=Variante::Primaire>
                        "Ouvrir la carte"
                    </LienBouton>
                }.into_any(),
                None if e.commande_code == ABSENCE => view! {
                    <h2>{format!("Étape {} : absence annoncée", e.rang)}</h2>
                    <super::absence::Formulaire etape=Some((id, e.rang))/>
                }.into_any(),
                None => view! { <Preparer plan=id rang=e.rang/> }.into_any(),
            },
        }}
        {arret.map(|rang| view! {
            <Bouton variante=Variante::Secondaire en_cours=Signal::derive(move || ecriture.en_cours.get())
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().ia_plan_arreter(id, rang).await.map_err(super::modele::erreur_assistant)?;
                    Ok("Enchaînement arrêté : les étapes déjà faites le restent.".to_string())
                }))>
                "Arrêter l'enchaînement"
            </Bouton>
        })}
    }
}

#[component]
fn Preparer(plan: Uuid, rang: i32) -> impl IntoView {
    let fils = LocalResource::new(|| async { session::client().fils_messages().await });
    let fil = RwSignal::new(String::new());
    let texte = RwSignal::new(String::new());
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let navigate = use_navigate();
    let preparer = Callback::new(move |_| {
        let t = texte.get_untracked().trim().to_string();
        let Ok(f) = Uuid::parse_str(&fil.get_untracked()) else {
            return ecriture
                .erreur
                .set(Some("Choisissez la conversation.".into()));
        };
        if t.is_empty() {
            return ecriture.erreur.set(Some("Écrivez le message.".into()));
        }
        let navigate = navigate.clone();
        ecriture.lancer(async move {
            let carte = session::client()
                .ia_plan_preparer_message(plan, rang, f, &t)
                .await
                .map_err(super::modele::erreur_assistant)?;
            navigate(
                &format!("/web/assistant/brouillons/{carte}?plan={plan}"),
                Default::default(),
            );
            Ok("Carte préparée : relisez-la avant de confirmer.".to_string())
        });
    });
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="classe-section ia-section" aria-labelledby="ia-plan-etape">
            <h2 id="ia-plan-etape">{format!("Étape {rang} : message")}</h2>
            {move || match fils.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement des conversations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| fils.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut options = vec![(String::new(), "Choisir…".to_string())];
                    options.extend(l.iter().filter(|f| !f.archive).map(|f| {
                        let libelle = match &f.eleve_label {
                            Some(e) => format!("{} · {e}", f.sujet),
                            None => f.sujet.clone(),
                        };
                        (f.id.to_string(), libelle)
                    }));
                    view! { <Selection id="ia-plan-fil" libelle="Répondre dans la conversation" valeur=fil options=options/> }.into_any()
                }
            }}
            <ZoneTexte id="ia-plan-texte".to_string() libelle="Votre message".to_string() valeur=texte requis=true/>
            <Bouton variante=Variante::Primaire en_cours=Signal::derive(move || ecriture.en_cours.get()) on_click=preparer>
                "Préparer la carte"
            </Bouton>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn etape(rang: i32, etat: &str) -> EtapePlanIaDto {
        EtapePlanIaDto {
            rang,
            commande_code: MESSAGE.into(),
            etat: etat.into(),
            brouillon_id: None,
        }
    }

    #[test]
    fn avancement_et_etape_courante() {
        let p = PlanIaDto {
            id: Uuid::nil(),
            etapes: vec![
                etape(1, "executee"),
                etape(2, "preparee"),
                etape(3, "prevue"),
            ],
            termine: false,
            prochaine: Some(3),
        };
        assert_eq!(avancement(&p.etapes), "1 étape faite sur 3");
        assert_eq!(etape_courante(&p).map(|e| e.rang), Some(2));
        assert_eq!(libelle_etape("preparee"), "Carte à confirmer");
        assert_eq!(libelle_action(ABSENCE), "Absence annoncée");
    }

    #[test]
    fn l_absence_ne_se_propose_qu_avec_le_droit() {
        assert_eq!(actions_offertes(false).len(), 1);
        assert!(actions_offertes(true).iter().any(|(c, _)| c == ABSENCE));
    }
}
