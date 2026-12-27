//! Suivi des agents (`/web/personnels/suivi`), pour qui gère les personnels : habilitations à renouveler (qui
//! détient quoi, jusqu'à quand) et liste de contrôle des arrivées.

use chrono::NaiveDate;
use ent_types::personnels::{AgentResumeDto, QualificationBody};
use ent_types::personnels_suivi::*;
use ent_web_ui::{
    Bouton, ChampTexte, EnTetePage, EtatVide, LienBouton, Selection, Squelette, Taille, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

const CODES: &[(&str, &str)] = &[
    ("sst", "Sauveteur secouriste du travail"),
    ("secourisme", "Secourisme"),
    ("ssiap", "Sécurité incendie (SSIAP)"),
    ("habilitation_electrique", "Habilitation électrique"),
    ("haccp", "Hygiène alimentaire (HACCP)"),
    ("caces", "Conduite d'engins (CACES)"),
    ("permis_b", "Permis B"),
    ("permis_transport", "Permis de transport"),
    ("encadrement_sortie", "Encadrement de sortie"),
    ("surveillance_baignade", "Surveillance de baignade"),
    ("bnssa", "Sauvetage aquatique (BNSSA)"),
    ("bafa", "BAFA"),
    ("langue", "Langue"),
    ("autre", "Autre"),
];

/// Seuil à partir duquel on prévient qu'il faut renouveler.
const BIENTOT_JOURS: i64 = 90;

pub fn libelle_code(c: &str) -> &str {
    CODES.iter().find(|x| x.0 == c).map_or(c, |x| x.1)
}

/// L'alerte d'une habilitation : rien, bientôt, ou expirée.
pub fn alerte(jours: Option<i64>) -> Option<String> {
    match jours? {
        j if j < 0 => Some("Expirée".to_string()),
        0 => Some("Expire aujourd'hui".to_string()),
        j if j <= BIENTOT_JOURS => Some(format!("Expire dans {j} jour(s)")),
        _ => None,
    }
}

#[component]
pub fn PageSuiviPersonnels() -> impl IntoView {
    let moteur = use_droits_moteur();
    view! {
        <Title text="Suivi des agents"/>
        <EnTetePage
            surtitre="Personnels".to_string()
            titre="Suivi des agents".to_string()
            sous_titre="Habilitations à renouveler et arrivées en cours.".to_string()
        />
        {move || if moteur.get().peut_gerer_personnels() {
            view! { <Habilitations/> <Arrivees/> }.into_any()
        } else {
            view! { <EtatVide titre="Accès réservé" message="Cette page est tenue par qui gère les personnels."/> }.into_any()
        }}
    }
}

#[component]
fn Habilitations() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().habilitations().await });
    let agents =
        LocalResource::new(|| async { session::client().annuaire_personnel("", "actif").await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let filtre = RwSignal::new(String::new());
    let mut options = vec![(String::new(), "Toutes".to_string())];
    options.extend(CODES.iter().map(|(a, b)| (a.to_string(), b.to_string())));
    view! {
        <section class="classe-section" aria-labelledby="su-hab">
            <h2 id="su-hab">"Habilitations"</h2>
            <RetourEcriture ecriture=ecriture/>
            <Selection id="su-filtre" libelle="Chercher qui détient" valeur=filtre options=options/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des habilitations…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let f = filtre.get();
                    let vus: Vec<HabilitationDto> = l.into_iter().filter(|h| f.is_empty() || h.code == f).collect();
                    let a_renouveler = vus.iter().filter(|h| alerte(h.jours_restants).is_some()).count();
                    view! {
                        <p role="status">{format!("{} habilitation(s), dont {} à renouveler.", vus.len(), a_renouveler)}</p>
                        <ul class="ui-liste">
                            {vus.into_iter().map(|h| view! { <Habilitation h=h ecriture=ecriture/> }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }}
            {move || view! { <Ajouter agents=agents.get().and_then(Result::ok).unwrap_or_default() ecriture=ecriture/> }}
        </section>
    }
}

#[component]
fn Habilitation(h: HabilitationDto, ecriture: Ecriture) -> impl IntoView {
    let id = h.id;
    let nom = format!("Retirer : {}, {}", h.agent_nom, libelle_code(&h.code));
    let titre = h
        .precision
        .clone()
        .unwrap_or_else(|| libelle_code(&h.code).to_string());
    view! {
        <li class="ui-liste__element">
            <div class="ui-liste__principal">
                <span class="ui-liste__titre">{format!("{} : {titre}", h.agent_nom)}</span>
                {h.valable_jusqu_au.map(|d| view! { <span class="ui-liste__detail">{format!("Valable jusqu'au {}", d.format("%d/%m/%Y"))}</span> })}
                {alerte(h.jours_restants).map(|a| view! { <span class="ui-champ__erreur">{a}</span> })}
            </div>
            <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=nom
                on_click=Callback::new(move |_| ecriture.lancer(async move {
                    session::client().qualification_annuler(id).await?;
                    Ok("Habilitation retirée.".to_string())
                }))>"Retirer"</Bouton>
        </li>
    }
}

#[component]
fn Ajouter(agents: Vec<AgentResumeDto>, ecriture: Ecriture) -> impl IntoView {
    let agent = RwSignal::new(String::new());
    let code = RwSignal::new("sst".to_string());
    let precision = RwSignal::new(String::new());
    let obtenue = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let enregistrer = Callback::new(move |_| {
        let Ok(a) = Uuid::parse_str(&agent.get_untracked()) else {
            ecriture.erreur.set(Some("Choisissez la personne.".into()));
            return;
        };
        let date = |s: RwSignal<String>| s.get_untracked().parse::<NaiveDate>().ok();
        let corps = QualificationBody {
            code: code.get_untracked(),
            precision: Some(precision.get_untracked()).filter(|p| !p.trim().is_empty()),
            obtenue_le: date(obtenue),
            valable_jusqu_au: date(fin),
        };
        ecriture.lancer(async move {
            session::client().qualification_ajouter(a, &corps).await?;
            Ok("Habilitation enregistrée.".to_string())
        });
    });
    let mut opt_agents = vec![(String::new(), "Choisir".to_string())];
    opt_agents.extend(
        agents
            .into_iter()
            .map(|a| (a.agent_id.to_string(), a.nom_affiche)),
    );
    let opt_codes = CODES
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect::<Vec<_>>();
    view! {
        <details>
            <summary>"Ajouter une habilitation"</summary>
            <Selection id="su-agent" libelle="Personne" valeur=agent options=opt_agents/>
            <Selection id="su-code" libelle="Habilitation" valeur=code options=opt_codes/>
            <ChampTexte id="su-precision" libelle="Précision (facultatif)" valeur=precision/>
            <ChampTexte id="su-obtenue" libelle="Obtenue le" genre="date" valeur=obtenue/>
            <ChampTexte id="su-fin" libelle="Valable jusqu'au" genre="date" valeur=fin/>
            <Bouton en_cours=ecriture.en_cours on_click=enregistrer>"Enregistrer"</Bouton>
        </details>
    }
}

#[component]
fn Arrivees() -> impl IntoView {
    let lu = LocalResource::new(|| async { session::client().arrivees().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| lu.refetch()));
    let nouveau = RwSignal::new(String::new());
    let ajouter = Callback::new(move |_| {
        let corps = PointArriveeBody {
            libelle: nouveau.get_untracked(),
        };
        ecriture.lancer(async move {
            session::client().arrivee_point_ajouter(&corps).await?;
            nouveau.set(String::new());
            Ok("Point ajouté.".to_string())
        });
    });
    view! {
        <section class="classe-section" aria-labelledby="su-arr">
            <h2 id="su-arr">"Arrivées"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match lu.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement des arrivées…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| lu.refetch())/> }.into_any(),
                Some(Ok(a)) => {
                    let points = a.points.clone();
                    view! {
                        {a.arrivants.is_empty().then(|| view! { <p class="texte-attenue">"Aucune arrivée ces quatre derniers mois."</p> })}
                        {a.arrivants.into_iter().map(|x| view! { <Arrivant x=x points=points.clone() ecriture=ecriture/> }).collect_view()}
                        <details>
                            <summary>"Régler les points de la liste"</summary>
                            <ul class="ui-liste">
                                {a.points.into_iter().map(|p| {
                                    let id = p.id;
                                    let nom = format!("Retirer le point {}", p.libelle);
                                    view! {
                                        <li class="ui-liste__element">
                                            <div class="ui-liste__principal"><span class="ui-liste__titre">{p.libelle}</span></div>
                                            <Bouton taille=Taille::Compacte variante=Variante::Secondaire libelle_accessible=nom
                                                on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                    session::client().arrivee_point_retirer(id).await?;
                                                    Ok("Point retiré.".to_string())
                                                }))>"Retirer"</Bouton>
                                        </li>
                                    }
                                }).collect_view()}
                            </ul>
                            <ChampTexte id="su-point" libelle="Nouveau point" valeur=nouveau/>
                            <Bouton en_cours=ecriture.en_cours on_click=ajouter>"Ajouter"</Bouton>
                        </details>
                    }.into_any()
                }
            }}
        </section>
    }
}

#[component]
fn Arrivant(x: ArriveeDto, points: Vec<PointArriveeDto>, ecriture: Ecriture) -> impl IntoView {
    let agent = x.agent_id;
    let faits = points.iter().filter(|p| x.faits.contains(&p.id)).count();
    let total = points.len();
    view! {
        <details>
            <summary>{format!("{} (depuis le {}) : {faits} sur {total}", x.agent_nom, x.du.format("%d/%m/%Y"))}</summary>
            {points.into_iter().map(|p| {
                let id = p.id;
                let fait = x.faits.contains(&id);
                let pour = format!("su-{agent}-{id}");
                let cible = pour.clone();
                view! {
                    <label class="ui-case" for=cible>
                        <input id=pour type="checkbox" prop:checked=fait on:change=move |ev| {
                            let corps = CocherArriveeBody { point_id: id, fait: event_target_checked(&ev) };
                            ecriture.lancer(async move {
                                session::client().arrivee_cocher(agent, &corps).await?;
                                Ok("Liste mise à jour.".to_string())
                            });
                        }/>
                        <span>{p.libelle}</span>
                    </label>
                }
            }).collect_view()}
            <LienBouton href=format!("/web/personnels/agents/{agent}/dossier-arrivee") variante=Variante::Secondaire>"Pièces et prise de fonctions"</LienBouton>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_habilitation_previent_trois_mois_avant() {
        assert_eq!(alerte(None), None);
        assert_eq!(alerte(Some(91)), None);
        assert_eq!(alerte(Some(90)).as_deref(), Some("Expire dans 90 jour(s)"));
        assert_eq!(alerte(Some(0)).as_deref(), Some("Expire aujourd'hui"));
        assert_eq!(alerte(Some(-1)).as_deref(), Some("Expirée"));
        assert_eq!(libelle_code("sst"), "Sauveteur secouriste du travail");
    }
}
